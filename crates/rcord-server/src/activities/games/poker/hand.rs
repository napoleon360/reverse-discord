use super::cards::Card;
use super::eval::{evaluate, Made};
use super::pots::{self, Award, Pot, Share};
use rcord_proto::activity::GameError;
use serde::Serialize;
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Street {
    Preflop,
    Flop,
    Turn,
    River,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    Fold,
    Check,
    Call,
    Bet(u64),
    Raise(u64),
    AllIn,
}

impl Move {
    pub fn parse(value: &Value) -> Option<Self> {
        let kind = value.get("kind").and_then(Value::as_str)?;
        let to = || value.get("to").and_then(Value::as_u64);
        match kind {
            "fold" => Some(Self::Fold),
            "check" => Some(Self::Check),
            "call" => Some(Self::Call),
            "bet" => to().map(Self::Bet),
            "raise" => to().map(Self::Raise),
            "all_in" => Some(Self::AllIn),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Act {
    SmallBlind,
    BigBlind,
    Fold,
    Check,
    Call,
    Bet,
    Raise,
    AllIn,
    Returned,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Logged {
    pub street: Street,
    pub seat: usize,
    pub act: Act,
    pub amount: u64,
    pub to: u64,
    pub auto: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Seating {
    pub seat: usize,
    pub stack: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Positions {
    pub button: usize,
    pub sb: Option<usize>,
    pub bb: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Player {
    pub seat: usize,
    pub hole: [Card; 2],
    pub start: u64,
    pub stack: u64,
    pub street: u64,
    pub total: u64,
    pub folded: bool,
    pub all_in: bool,
    pub shown: bool,
    pub last: Option<Act>,
    acted: bool,
    faced: u64,
}

impl Player {
    pub const fn able(&self) -> bool {
        !self.folded && !self.all_in
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Range {
    pub min: u64,
    pub max: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Legal {
    pub fold: bool,
    pub check: bool,
    pub call: Option<u64>,
    pub bet: Option<Range>,
    pub raise: Option<Range>,
    pub all_in: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flow {
    Act(usize),
    Runout,
    Showdown,
    Won(usize),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Showdown {
    pub awards: Vec<Award>,
    pub shown: Vec<usize>,
    pub mucked: Vec<usize>,
    pub made: Vec<Option<Made>>,
}

#[derive(Clone, Debug)]
pub struct Hand {
    pub players: Vec<Player>,
    pub positions: Positions,
    pub small_blind: u64,
    pub big_blind: u64,
    pub board: Vec<Card>,
    deck: Vec<Card>,
    pub street: Street,
    pub current: u64,
    pub full_raise: u64,
    pub to_act: Option<usize>,
    pub preflop_raiser: Option<usize>,
    pub street_aggressor: Option<usize>,
    pub river_aggressor: Option<usize>,
    pub raises: u32,
    pub tabled: bool,
    pub log: Vec<Logged>,
}

impl Hand {
    pub fn deal(
        seating: &[Seating],
        positions: Positions,
        small_blind: u64,
        big_blind: u64,
        deck: Vec<Card>,
    ) -> (Self, Flow) {
        let mut ordered: Vec<Seating> = seating.iter().copied().filter(|s| s.stack > 0).collect();
        ordered.sort_by_key(|s| s.seat);
        let mut hand = Self {
            players: ordered
                .iter()
                .map(|s| Player {
                    seat: s.seat,
                    hole: [Card::from_index(0); 2],
                    start: s.stack,
                    stack: s.stack,
                    street: 0,
                    total: 0,
                    folded: false,
                    all_in: false,
                    shown: false,
                    last: None,
                    acted: false,
                    faced: 0,
                })
                .collect(),
            positions,
            small_blind,
            big_blind,
            board: Vec::with_capacity(5),
            deck,
            street: Street::Preflop,
            current: 0,
            full_raise: big_blind,
            to_act: None,
            preflop_raiser: None,
            street_aggressor: None,
            river_aggressor: None,
            raises: 0,
            tabled: false,
            log: Vec::new(),
        };
        let order = hand.order_from(positions.button);
        for round in 0..2 {
            for index in &order {
                let card = hand.draw();
                hand.players[*index].hole[round] = card;
            }
        }
        if let Some(index) = positions.sb.and_then(|seat| hand.index_of(seat)) {
            hand.post(index, small_blind, Act::SmallBlind);
        }
        if let Some(index) = hand.index_of(positions.bb) {
            hand.post(index, big_blind, Act::BigBlind);
        }
        hand.current = big_blind;
        hand.full_raise = big_blind;
        let flow = hand.advance(positions.bb);
        (hand, flow)
    }

    fn draw(&mut self) -> Card {
        self.deck.pop().unwrap_or(Card::from_index(0))
    }

    pub fn index_of(&self, seat: usize) -> Option<usize> {
        self.players.iter().position(|player| player.seat == seat)
    }

    pub fn order_from(&self, seat: usize) -> Vec<usize> {
        let mut after: Vec<usize> = (0..self.players.len())
            .filter(|index| self.players[*index].seat > seat)
            .collect();
        after.extend((0..self.players.len()).filter(|index| self.players[*index].seat <= seat));
        after
    }

    fn post(&mut self, index: usize, amount: u64, act: Act) {
        let player = &mut self.players[index];
        let paid = amount.min(player.stack);
        player.stack -= paid;
        player.street += paid;
        player.total += paid;
        if player.stack == 0 {
            player.all_in = true;
        }
        player.last = Some(act);
        let to = player.street;
        let seat = player.seat;
        self.log.push(Logged {
            street: self.street,
            seat,
            act,
            amount: paid,
            to,
            auto: true,
        });
    }

    fn others_able(&self, index: usize) -> bool {
        self.players
            .iter()
            .enumerate()
            .any(|(other, player)| other != index && player.able())
    }

    fn owed(&self, index: usize) -> u64 {
        let cap = self
            .players
            .iter()
            .enumerate()
            .filter(|(other, player)| *other != index && !player.folded)
            .map(|(_, player)| player.street + player.stack)
            .max()
            .unwrap_or(0);
        self.current
            .min(cap)
            .saturating_sub(self.players[index].street)
    }

    fn needs(&self, index: usize) -> bool {
        let player = &self.players[index];
        player.able() && (self.owed(index) > 0 || (!player.acted && self.others_able(index)))
    }

    fn next_from(&self, seat: usize) -> Option<usize> {
        self.order_from(seat)
            .into_iter()
            .find(|index| self.needs(*index))
    }

    pub fn live(&self) -> Vec<usize> {
        (0..self.players.len())
            .filter(|index| !self.players[*index].folded)
            .collect()
    }

    pub fn legal(&self, index: usize) -> Legal {
        let Some(player) = self.players.get(index) else {
            return Legal {
                fold: false,
                check: false,
                call: None,
                bet: None,
                raise: None,
                all_in: None,
            };
        };
        let max = player.street + player.stack;
        let to_call = self.owed(index);
        let others = self.others_able(index);
        let reopened =
            !player.acted || self.current.saturating_sub(player.faced) >= self.full_raise;
        let bet = (self.current == 0 && others && player.stack > 0).then(|| Range {
            min: self.big_blind.min(max),
            max,
        });
        let raise = (self.current > 0 && others && reopened && max > self.current).then(|| Range {
            min: (self.current + self.full_raise).min(max),
            max,
        });
        let all_in = (player.stack > 0
            && (max <= self.current || bet.is_some() || raise.is_some()))
        .then_some(max);
        Legal {
            fold: true,
            check: to_call == 0,
            call: (to_call > 0).then(|| to_call.min(player.stack)),
            bet,
            raise,
            all_in,
        }
    }

    fn put(&mut self, index: usize, to: u64) -> u64 {
        let player = &mut self.players[index];
        let added = to.saturating_sub(player.street).min(player.stack);
        player.stack -= added;
        player.street += added;
        player.total += added;
        if player.stack == 0 {
            player.all_in = true;
        }
        added
    }

    fn raise_to(&mut self, index: usize, to: u64) {
        let increment = to.saturating_sub(self.current);
        if self.current == 0 {
            if to >= self.big_blind {
                self.full_raise = to;
            }
        } else if increment >= self.full_raise {
            self.full_raise = increment;
        }
        self.current = to;
        self.raises += 1;
        self.street_aggressor = Some(index);
        match self.street {
            Street::Preflop => self.preflop_raiser = Some(index),
            Street::River => self.river_aggressor = Some(index),
            Street::Flop | Street::Turn => {}
        }
    }

    pub fn act(&mut self, index: usize, intent: Move, auto: bool) -> Result<Flow, GameError> {
        if self.to_act != Some(index) {
            return Err(GameError::NotYourTurn);
        }
        let legal = self.legal(index);
        let (street, stack) = {
            let player = &self.players[index];
            (player.street, player.stack)
        };
        let max = street + stack;
        let resolved = match intent {
            Move::AllIn => {
                let to = legal.all_in.ok_or(GameError::IllegalMove)?;
                if to <= self.current {
                    Move::Call
                } else if self.current == 0 {
                    Move::Bet(to)
                } else {
                    Move::Raise(to)
                }
            }
            other => other,
        };
        let act = match resolved {
            Move::Fold => {
                self.players[index].folded = true;
                (Act::Fold, 0)
            }
            Move::Check => {
                if !legal.check {
                    return Err(GameError::IllegalMove);
                }
                (Act::Check, 0)
            }
            Move::Call => {
                let Some(amount) = legal.call else {
                    return Err(GameError::IllegalMove);
                };
                let added = self.put(index, street + amount);
                (Act::Call, added)
            }
            Move::Bet(to) => {
                let range = legal.bet.ok_or(GameError::IllegalMove)?;
                if to < range.min || to > range.max {
                    return Err(GameError::InvalidBet);
                }
                let added = self.put(index, to);
                self.raise_to(index, to);
                (Act::Bet, added)
            }
            Move::Raise(to) => {
                let range = legal.raise.ok_or(GameError::IllegalMove)?;
                if to > range.max || to <= self.current || (to < range.min && to != max) {
                    return Err(GameError::InvalidBet);
                }
                let added = self.put(index, to);
                self.raise_to(index, to);
                (Act::Raise, added)
            }
            Move::AllIn => return Err(GameError::IllegalMove),
        };
        let current = self.current;
        let player = &mut self.players[index];
        player.acted = true;
        player.faced = current;
        let kind = if player.all_in && act.0 != Act::Fold {
            Act::AllIn
        } else {
            act.0
        };
        player.last = Some(kind);
        let entry = Logged {
            street: self.street,
            seat: player.seat,
            act: kind,
            amount: act.1,
            to: player.street,
            auto,
        };
        let seat = player.seat;
        self.log.push(entry);
        Ok(self.advance(seat))
    }

    pub fn fold_out(&mut self, index: usize) -> Option<Flow> {
        let player = self.players.get(index)?;
        if player.folded || player.all_in || self.to_act.is_none() {
            return None;
        }
        if self.to_act == Some(index) {
            return self.act(index, Move::Fold, true).ok();
        }
        let seat = player.seat;
        let player = &mut self.players[index];
        player.folded = true;
        player.last = Some(Act::Fold);
        self.log.push(Logged {
            street: self.street,
            seat,
            act: Act::Fold,
            amount: 0,
            to: 0,
            auto: true,
        });
        let live = self.live();
        if live.len() == 1 {
            self.refund();
            self.to_act = None;
            return Some(Flow::Won(live[0]));
        }
        None
    }

    fn refund(&mut self) {
        let Some((top, max)) = self
            .players
            .iter()
            .enumerate()
            .map(|(index, player)| (index, player.street))
            .max_by_key(|(_, street)| *street)
        else {
            return;
        };
        let second = self
            .players
            .iter()
            .enumerate()
            .filter(|(index, _)| *index != top)
            .map(|(_, player)| player.street)
            .max()
            .unwrap_or(0);
        if max <= second || self.players[top].folded {
            return;
        }
        let back = max - second;
        let player = &mut self.players[top];
        player.stack += back;
        player.street -= back;
        player.total -= back;
        if player.stack > 0 {
            player.all_in = false;
        }
        let seat = player.seat;
        let to = player.street;
        self.log.push(Logged {
            street: self.street,
            seat,
            act: Act::Returned,
            amount: back,
            to,
            auto: true,
        });
    }

    fn advance(&mut self, from_seat: usize) -> Flow {
        let live = self.live();
        if live.len() == 1 {
            self.refund();
            self.to_act = None;
            return Flow::Won(live[0]);
        }
        if let Some(next) = self.next_from(from_seat) {
            self.to_act = Some(next);
            return Flow::Act(next);
        }
        self.to_act = None;
        self.refund();
        let able = live
            .iter()
            .filter(|index| self.players[**index].able())
            .count();
        let all_in = live.iter().any(|index| self.players[*index].all_in);
        if all_in && (able <= 1 || self.street == Street::River) {
            self.tabled = true;
            for index in &live {
                self.players[*index].shown = true;
            }
        }
        if self.street == Street::River {
            return Flow::Showdown;
        }
        if able <= 1 {
            return Flow::Runout;
        }
        self.next_street();
        match self.next_from(self.positions.button) {
            Some(next) => {
                self.to_act = Some(next);
                Flow::Act(next)
            }
            None => Flow::Runout,
        }
    }

    fn next_street(&mut self) {
        let (street, cards) = match self.street {
            Street::Preflop => (Street::Flop, 3),
            Street::Flop => (Street::Turn, 1),
            Street::Turn | Street::River => (Street::River, 1),
        };
        self.draw();
        for _ in 0..cards {
            let card = self.draw();
            self.board.push(card);
        }
        self.street = street;
        self.current = 0;
        self.full_raise = self.big_blind;
        self.raises = 0;
        self.street_aggressor = None;
        for player in &mut self.players {
            player.street = 0;
            player.acted = false;
            player.faced = 0;
            if !player.folded && !player.all_in {
                player.last = None;
            }
        }
    }

    pub fn run_next(&mut self) -> bool {
        if self.board.len() >= 5 {
            return false;
        }
        self.next_street();
        true
    }

    pub fn complete(&self) -> bool {
        self.board.len() >= 5
    }

    pub fn pot(&self) -> u64 {
        self.players.iter().map(|player| player.total).sum()
    }

    pub fn collected(&self) -> Vec<Pot> {
        let totals: Vec<u64> = self
            .players
            .iter()
            .map(|player| player.total - player.street)
            .collect();
        let folded: Vec<bool> = self.players.iter().map(|player| player.folded).collect();
        pots::build(&totals, &folded)
    }

    pub fn final_pots(&self) -> Vec<Pot> {
        let totals: Vec<u64> = self.players.iter().map(|player| player.total).collect();
        let folded: Vec<bool> = self.players.iter().map(|player| player.folded).collect();
        pots::build(&totals, &folded)
    }

    pub fn award_uncontested(&mut self, winner: usize) -> Vec<Award> {
        let amount = self.pot();
        self.players[winner].stack += amount;
        vec![Award {
            amount,
            eligible: vec![winner],
            winners: vec![Share {
                index: winner,
                amount,
            }],
            score: None,
        }]
    }

    pub fn showdown_order(&self) -> Vec<usize> {
        let live = self.live();
        let start = self
            .river_aggressor
            .filter(|index| live.contains(index))
            .or_else(|| {
                self.order_from(self.positions.button)
                    .into_iter()
                    .find(|index| live.contains(index))
            });
        let Some(start) = start else {
            return live;
        };
        let seat = self.players[start].seat;
        let mut order = vec![start];
        order.extend(
            self.order_from(seat)
                .into_iter()
                .filter(|index| *index != start && live.contains(index)),
        );
        order
    }

    pub fn showdown(&mut self, show_losers: &dyn Fn(usize) -> bool) -> Showdown {
        let made: Vec<Option<Made>> = self
            .players
            .iter()
            .map(|player| {
                (!player.folded).then(|| {
                    let mut seven = Vec::with_capacity(7);
                    seven.extend_from_slice(&player.hole);
                    seven.extend_from_slice(&self.board);
                    evaluate(&seven)
                })
            })
            .collect();
        let pots = self.final_pots();
        let mut best: Vec<Option<u32>> = vec![None; pots.len()];
        let mut shown = Vec::new();
        let mut mucked = Vec::new();
        for index in self.showdown_order() {
            let Some(score) = made[index].map(|made| made.score) else {
                continue;
            };
            let mine: Vec<usize> = (0..pots.len())
                .filter(|pot| pots[*pot].eligible.contains(&index))
                .collect();
            let contending = mine
                .iter()
                .any(|pot| best[*pot].is_none_or(|top| score >= top));
            if self.tabled || contending || show_losers(index) {
                shown.push(index);
                self.players[index].shown = true;
                for pot in mine {
                    best[pot] = Some(best[pot].map_or(score, |top| top.max(score)));
                }
            } else {
                mucked.push(index);
            }
        }
        let scores: Vec<Option<u32>> = (0..self.players.len())
            .map(|index| {
                if shown.contains(&index) {
                    made[index].map(|made| made.score)
                } else {
                    None
                }
            })
            .collect();
        let order = self.order_from(self.positions.button);
        let awards = pots::award(&pots, &scores, &order);
        for award in &awards {
            for share in &award.winners {
                self.players[share.index].stack += share.amount;
            }
        }
        Showdown {
            awards,
            shown,
            mucked,
            made,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::activities::games::poker::cards::Card;

    fn cards(codes: &str) -> Vec<Card> {
        codes
            .split_whitespace()
            .map(|code| Card::parse(code).expect("card"))
            .collect()
    }

    fn rigged(button: usize, holes: &[&str], board: &str) -> Vec<Card> {
        let count = holes.len();
        let hole_cards: Vec<Vec<Card>> = holes.iter().map(|hole| cards(hole)).collect();
        let order: Vec<usize> = (button + 1..count).chain(0..=button).collect();
        let mut dealt: Vec<Card> = Vec::new();
        for round in [0, 1] {
            dealt.extend(order.iter().map(|player| hole_cards[*player][round]));
        }
        let board_cards = cards(board);
        let burns = cards("2c 2d 2h");
        dealt.push(burns[0]);
        dealt.extend_from_slice(&board_cards[..3]);
        dealt.push(burns[1]);
        dealt.push(board_cards[3]);
        dealt.push(burns[2]);
        dealt.push(board_cards[4]);
        dealt.reverse();
        dealt
    }

    fn seats(stacks: &[u64]) -> Vec<Seating> {
        stacks
            .iter()
            .enumerate()
            .map(|(seat, stack)| Seating {
                seat,
                stack: *stack,
            })
            .collect()
    }

    fn chips(hand: &Hand) -> u64 {
        hand.players
            .iter()
            .map(|player| player.stack + player.total)
            .sum()
    }

    fn stacks(hand: &Hand) -> Vec<u64> {
        hand.players.iter().map(|player| player.stack).collect()
    }

    const NINE: Positions = Positions {
        button: 0,
        sb: Some(1),
        bb: 2,
    };

    #[test]
    fn heads_up_the_button_posts_the_small_blind_and_speaks_first_preflop_then_last() {
        let positions = Positions {
            button: 0,
            sb: Some(0),
            bb: 1,
        };
        let deck = rigged(0, &["As Ks", "Qd Qh"], "2s 7d 9c Jh 3c");
        let (mut hand, flow) = Hand::deal(&seats(&[1000, 1000]), positions, 10, 20, deck);
        assert_eq!(hand.players[0].hole.to_vec(), cards("As Ks"));
        assert_eq!(hand.players[1].hole.to_vec(), cards("Qd Qh"));
        assert_eq!(hand.players[0].street, 10);
        assert_eq!(hand.players[1].street, 20);
        assert_eq!(flow, Flow::Act(0));
        assert_eq!(hand.act(0, Move::Call, false), Ok(Flow::Act(1)));
        assert_eq!(hand.act(1, Move::Check, false), Ok(Flow::Act(1)));
        assert_eq!(hand.street, Street::Flop);
        assert_eq!(hand.board, cards("2s 7d 9c"));
        assert_eq!(hand.act(1, Move::Check, false), Ok(Flow::Act(0)));
        assert_eq!(hand.act(0, Move::Check, false), Ok(Flow::Act(1)));
        assert_eq!(hand.street, Street::Turn);
        assert_eq!(chips(&hand), 2000);
    }

    #[test]
    fn the_minimum_raise_is_the_size_of_the_last_full_raise() {
        let deck = rigged(0, &["As Ks", "Qd Qh", "7c 8c", "Jd Td"], "2s 7d 9c Jh 3c");
        let (mut hand, flow) = Hand::deal(&seats(&[1000, 1000, 1000, 1000]), NINE, 10, 20, deck);
        assert_eq!(flow, Flow::Act(3));
        assert_eq!(hand.legal(3).raise, Some(Range { min: 40, max: 1000 }));
        assert_eq!(
            hand.act(3, Move::Raise(30), false),
            Err(GameError::InvalidBet)
        );
        assert_eq!(hand.act(3, Move::Raise(60), false), Ok(Flow::Act(0)));
        assert_eq!(
            hand.legal(0).raise,
            Some(Range {
                min: 100,
                max: 1000
            })
        );
        assert_eq!(
            hand.act(0, Move::Raise(99), false),
            Err(GameError::InvalidBet)
        );
        assert_eq!(hand.act(0, Move::Raise(200), false), Ok(Flow::Act(1)));
        assert_eq!(
            hand.legal(1).raise,
            Some(Range {
                min: 340,
                max: 1000
            })
        );
        assert_eq!(hand.legal(1).call, Some(190));
        assert_eq!(
            hand.act(1, Move::Bet(400), false),
            Err(GameError::IllegalMove)
        );
        assert_eq!(hand.act(1, Move::Check, false), Err(GameError::IllegalMove));
        assert_eq!(hand.act(2, Move::Fold, false), Err(GameError::NotYourTurn));
        assert_eq!(
            hand.act(1, Move::Raise(1_001), false),
            Err(GameError::InvalidBet)
        );
    }

    #[test]
    fn an_incomplete_all_in_does_not_reopen_the_betting_for_players_who_already_spoke() {
        let deck = rigged(0, &["As Ks", "Qd Qh", "7c 8c", "Jd Td"], "2s 7d 9c Jh 3c");
        let (mut hand, flow) = Hand::deal(&seats(&[1000, 1000, 1000, 350]), NINE, 50, 100, deck);
        assert_eq!(flow, Flow::Act(3));
        assert_eq!(hand.act(3, Move::Call, false), Ok(Flow::Act(0)));
        assert_eq!(hand.act(0, Move::Raise(300), false), Ok(Flow::Act(1)));
        assert_eq!(hand.act(1, Move::Fold, false), Ok(Flow::Act(2)));
        assert_eq!(hand.act(2, Move::Call, false), Ok(Flow::Act(3)));
        assert_eq!(hand.legal(3).raise, Some(Range { min: 350, max: 350 }));
        assert_eq!(hand.act(3, Move::AllIn, false), Ok(Flow::Act(0)));
        assert_eq!(hand.players[3].last, Some(Act::AllIn));
        assert_eq!(hand.current, 350);
        assert_eq!(hand.full_raise, 200);
        let facing = hand.legal(0);
        assert_eq!(facing.raise, None);
        assert_eq!(facing.call, Some(50));
        assert_eq!(facing.all_in, None);
        assert_eq!(
            hand.act(0, Move::Raise(600), false),
            Err(GameError::IllegalMove)
        );
        assert_eq!(hand.act(0, Move::AllIn, false), Err(GameError::IllegalMove));
        assert_eq!(hand.act(0, Move::Call, false), Ok(Flow::Act(2)));
        assert_eq!(hand.legal(2).raise, None);
        assert_eq!(hand.act(2, Move::Call, false), Ok(Flow::Act(2)));
        assert_eq!(hand.street, Street::Flop);
        assert!(!hand.tabled);
        assert!(hand.players.iter().all(|player| !player.shown));
        assert_eq!(chips(&hand), 3_350);
    }

    #[test]
    fn short_all_ins_reopen_the_betting_only_once_they_add_up_to_a_full_raise() {
        let deck = rigged(
            0,
            &["As Ks", "Qd Qh", "7c 8c", "Jd Td", "4h 4d"],
            "2s 7d 9c Jh 3c",
        );
        let (mut hand, _) = Hand::deal(&seats(&[2000, 2000, 2000, 2000, 450]), NINE, 50, 100, deck);
        assert_eq!(hand.act(3, Move::Raise(300), false), Ok(Flow::Act(4)));
        assert_eq!(hand.act(4, Move::AllIn, false), Ok(Flow::Act(0)));
        assert_eq!(hand.current, 450);
        assert_eq!(hand.full_raise, 200);
        assert_eq!(
            hand.legal(0).raise,
            Some(Range {
                min: 650,
                max: 2000
            })
        );
        assert_eq!(
            hand.act(0, Move::Raise(560), false),
            Err(GameError::InvalidBet)
        );
        assert_eq!(hand.act(0, Move::Call, false), Ok(Flow::Act(1)));
        assert_eq!(hand.act(1, Move::Fold, false), Ok(Flow::Act(2)));
        assert_eq!(hand.act(2, Move::Fold, false), Ok(Flow::Act(3)));
        let short = hand.legal(3);
        assert_eq!(short.raise, None);
        assert_eq!(short.call, Some(150));
        let deck = rigged(
            0,
            &["As Ks", "Qd Qh", "7c 8c", "Jd Td", "4h 4d", "5h 5d"],
            "2s 7d 9c Jh 3c",
        );
        let (mut stacked, _) = Hand::deal(
            &seats(&[2000, 2000, 2000, 2000, 450, 560]),
            NINE,
            50,
            100,
            deck,
        );
        assert_eq!(stacked.act(3, Move::Raise(300), false), Ok(Flow::Act(4)));
        assert_eq!(stacked.act(4, Move::AllIn, false), Ok(Flow::Act(5)));
        assert_eq!(stacked.act(5, Move::AllIn, false), Ok(Flow::Act(0)));
        assert_eq!(stacked.current, 560);
        assert_eq!(stacked.act(0, Move::Call, false), Ok(Flow::Act(1)));
        assert_eq!(stacked.act(1, Move::Fold, false), Ok(Flow::Act(2)));
        assert_eq!(stacked.act(2, Move::Fold, false), Ok(Flow::Act(3)));
        assert_eq!(
            stacked.legal(3).raise,
            Some(Range {
                min: 760,
                max: 2000
            })
        );
        assert_eq!(stacked.act(3, Move::Raise(760), false), Ok(Flow::Act(0)));
        assert_eq!(chips(&stacked), 9_010);
    }

    #[test]
    fn an_uncalled_bet_goes_back_and_a_fold_ends_the_hand_without_showing() {
        let deck = rigged(0, &["As Ks", "Qd Qh", "7c 8c"], "2s 7d 9c Jh 3c");
        let (mut hand, flow) = Hand::deal(&seats(&[1000, 1000, 1000]), NINE, 10, 20, deck);
        assert_eq!(flow, Flow::Act(0));
        assert_eq!(hand.act(0, Move::Raise(500), false), Ok(Flow::Act(1)));
        assert_eq!(hand.act(1, Move::Fold, false), Ok(Flow::Act(2)));
        assert_eq!(hand.act(2, Move::Fold, false), Ok(Flow::Won(0)));
        assert_eq!(hand.players[0].total, 20);
        assert_eq!(hand.players[0].stack, 980);
        assert!(hand
            .log
            .iter()
            .any(|entry| entry.act == Act::Returned && entry.amount == 480));
        let awards = hand.award_uncontested(0);
        assert_eq!(awards[0].amount, 50);
        assert_eq!(stacks(&hand), vec![1_030, 990, 980]);
        assert!(hand.players.iter().all(|player| !player.shown));
    }

    #[test]
    fn three_different_all_ins_build_side_pots_and_the_hands_are_tabled() {
        let deck = rigged(0, &["Ah Ad", "Kh Kd", "Qh Qd", "Jh Jd"], "2s 7c 9s 4h 3c");
        let (mut hand, _) = Hand::deal(&seats(&[100, 250, 600, 900]), NINE, 5, 10, deck);
        assert_eq!(hand.act(3, Move::Raise(600), false), Ok(Flow::Act(0)));
        assert_eq!(hand.act(0, Move::AllIn, false), Ok(Flow::Act(1)));
        assert_eq!(hand.act(1, Move::AllIn, false), Ok(Flow::Act(2)));
        assert_eq!(hand.act(2, Move::AllIn, false), Ok(Flow::Runout));
        assert!(hand.tabled);
        assert!(hand.players.iter().all(|player| player.shown));
        assert_eq!(hand.players[3].stack, 300);
        while hand.run_next() {}
        assert_eq!(hand.board, cards("2s 7c 9s 4h 3c"));
        let result = hand.showdown(&|_| false);
        let amounts: Vec<u64> = result.awards.iter().map(|award| award.amount).collect();
        assert_eq!(amounts, vec![400, 450, 700]);
        assert_eq!(stacks(&hand), vec![400, 450, 700, 300]);
        assert!(result.mucked.is_empty());
        assert_eq!(stacks(&hand).iter().sum::<u64>(), 1_850);
    }

    #[test]
    fn the_last_river_aggressor_shows_first_and_a_beaten_hand_may_be_mucked() {
        let deck = rigged(0, &["Ah Ad", "7h 7d", "Kh Kd"], "2s 5c 9s Jh 3c");
        let (mut hand, _) = Hand::deal(&seats(&[1000, 1000, 1000]), NINE, 10, 20, deck);
        hand.act(0, Move::Call, false).expect("call");
        hand.act(1, Move::Call, false).expect("call");
        hand.act(2, Move::Check, false).expect("check");
        for _ in 0..2 {
            hand.act(1, Move::Check, false).expect("check");
            hand.act(2, Move::Check, false).expect("check");
            hand.act(0, Move::Check, false).expect("check");
        }
        assert_eq!(hand.street, Street::River);
        hand.act(1, Move::Check, false).expect("check");
        hand.act(2, Move::Bet(40), false).expect("bet");
        hand.act(0, Move::Call, false).expect("call");
        assert_eq!(hand.act(1, Move::Call, false), Ok(Flow::Showdown));
        assert!(!hand.tabled);
        assert_eq!(hand.showdown_order(), vec![2, 0, 1]);
        let result = hand.showdown(&|_| false);
        assert_eq!(result.shown, vec![2, 0]);
        assert_eq!(result.mucked, vec![1]);
        assert!(!hand.players[1].shown);
        assert_eq!(
            result.awards[0].winners,
            vec![Share {
                index: 0,
                amount: 180
            }]
        );
        let deck = rigged(0, &["7h 7d", "Ah Ad", "Kh Kd"], "2s 5c 9s Jh 3c");
        let (mut open, _) = Hand::deal(&seats(&[1000, 1000, 1000]), NINE, 10, 20, deck);
        open.act(0, Move::Call, false).expect("call");
        open.act(1, Move::Call, false).expect("call");
        open.act(2, Move::Check, false).expect("check");
        for _ in 0..3 {
            open.act(1, Move::Check, false).expect("check");
            open.act(2, Move::Check, false).expect("check");
            open.act(0, Move::Check, false).expect("check");
        }
        assert_eq!(open.showdown_order(), vec![1, 2, 0]);
        let shown = open.showdown(&|index| index == 2);
        assert_eq!(shown.shown, vec![1, 2]);
        assert_eq!(shown.mucked, vec![0]);
        assert_eq!(stacks(&open), vec![980, 1_040, 980]);
    }

    #[test]
    fn a_tie_splits_the_pot_and_the_odd_chip_goes_left_of_the_button() {
        let positions = Positions {
            button: 2,
            sb: Some(0),
            bb: 1,
        };
        let holes = ["Ah 4d", "Ad 4h", "2h 3d"];
        let board = "Ks Qs Js Ts 8c";
        let (mut hand, flow) = Hand::deal(
            &seats(&[1000, 1000, 1000]),
            positions,
            5,
            10,
            rigged(2, &holes, board),
        );
        assert_eq!(flow, Flow::Act(2));
        hand.act(2, Move::Call, false).expect("call");
        hand.act(0, Move::Raise(25), false).expect("raise");
        hand.act(1, Move::Call, false).expect("call");
        hand.act(2, Move::Fold, false).expect("fold");
        for _ in 0..3 {
            hand.act(0, Move::Check, false).expect("check");
            hand.act(1, Move::Check, false).expect("check");
        }
        let result = hand.showdown(&|_| false);
        assert_eq!(result.awards[0].amount, 60);
        assert_eq!(stacks(&hand), vec![1_005, 1_005, 990]);
        let (mut odd, _) = Hand::deal(
            &seats(&[1000, 1000, 1000]),
            positions,
            5,
            10,
            rigged(2, &holes, board),
        );
        odd.act(2, Move::Raise(21), false).expect("raise");
        odd.act(0, Move::Call, false).expect("call");
        odd.act(1, Move::Call, false).expect("call");
        odd.act(0, Move::Check, false).expect("check");
        odd.act(1, Move::Check, false).expect("check");
        odd.act(2, Move::Bet(10), false).expect("bet");
        odd.act(0, Move::Call, false).expect("call");
        odd.act(1, Move::Call, false).expect("call");
        assert_eq!(odd.street, Street::Turn);
        odd.act(0, Move::Bet(10), false).expect("bet");
        odd.act(1, Move::Call, false).expect("call");
        assert_eq!(odd.act(2, Move::Fold, false), Ok(Flow::Act(0)));
        odd.act(0, Move::Check, false).expect("check");
        assert_eq!(odd.act(1, Move::Check, false), Ok(Flow::Showdown));
        let result = odd.showdown(&|_| false);
        assert_eq!(result.awards[0].amount, 113);
        assert_eq!(
            result.awards[0].winners,
            vec![
                Share {
                    index: 0,
                    amount: 57
                },
                Share {
                    index: 1,
                    amount: 56
                }
            ]
        );
        assert_eq!(stacks(&odd).iter().sum::<u64>(), 3_000);
    }

    #[test]
    fn a_player_who_drops_out_of_turn_folds_and_can_hand_the_pot_over() {
        let deck = rigged(0, &["As Ks", "Qd Qh", "7c 8c"], "2s 7d 9c Jh 3c");
        let (mut hand, _) = Hand::deal(&seats(&[1000, 1000, 1000]), NINE, 10, 20, deck);
        assert_eq!(hand.fold_out(2), None);
        assert!(hand.players[2].folded);
        assert_eq!(hand.to_act, Some(0));
        assert_eq!(hand.act(0, Move::Fold, false), Ok(Flow::Won(1)));
        assert_eq!(hand.fold_out(1), None);
        let awards = hand.award_uncontested(1);
        assert_eq!(awards[0].amount, 30);
        assert_eq!(stacks(&hand), vec![1000, 1_020, 980]);
        let deck = rigged(0, &["As Ks", "Qd Qh", "7c 8c"], "2s 7d 9c Jh 3c");
        let (mut solo, _) = Hand::deal(&seats(&[1000, 1000, 1000]), NINE, 10, 20, deck);
        assert_eq!(solo.fold_out(1), None);
        assert_eq!(solo.fold_out(2), Some(Flow::Won(0)));
        assert_eq!(solo.to_act, None);
    }

    #[test]
    fn a_big_blind_all_in_for_less_than_the_small_blind_leaves_nothing_to_decide() {
        let positions = Positions {
            button: 0,
            sb: Some(0),
            bb: 1,
        };
        let deck = rigged(0, &["As Ks", "Qd Qh"], "2s 7d 9c Jh 3c");
        let (hand, flow) = Hand::deal(&seats(&[1000, 8]), positions, 10, 20, deck);
        assert_eq!(flow, Flow::Runout);
        assert_eq!(hand.players[0].total, 8);
        assert_eq!(hand.players[0].stack, 992);
        assert!(hand.tabled);
        let deck = rigged(0, &["As Ks", "Qd Qh"], "2s 7d 9c Jh 3c");
        let (mut short, flow) = Hand::deal(&seats(&[1000, 15]), positions, 10, 20, deck);
        assert_eq!(flow, Flow::Act(0));
        assert_eq!(short.legal(0).call, Some(5));
        assert_eq!(short.legal(0).raise, None);
        assert_eq!(short.act(0, Move::Call, false), Ok(Flow::Runout));
        assert_eq!(short.players[0].total, 15);
        let deck = rigged(0, &["As Ks", "Qd Qh", "7c 8c"], "2s 7d 9c Jh 3c");
        let (three, flow) = Hand::deal(&seats(&[1000, 1000, 15]), NINE, 10, 20, deck);
        assert_eq!(flow, Flow::Act(0));
        assert_eq!(three.legal(0).call, Some(20));
    }

    #[test]
    fn moves_parse_from_the_wire() {
        use serde_json::json;
        assert_eq!(Move::parse(&json!({"kind": "fold"})), Some(Move::Fold));
        assert_eq!(
            Move::parse(&json!({"kind": "raise", "to": 80})),
            Some(Move::Raise(80))
        );
        assert_eq!(Move::parse(&json!({"kind": "bet"})), None);
        assert_eq!(Move::parse(&json!({"kind": "bet", "to": -1})), None);
        assert_eq!(Move::parse(&json!({"kind": "steal"})), None);
        assert_eq!(Move::parse(&json!({"kind": "all_in"})), Some(Move::AllIn));
    }
}
