use super::cards::{ordered_deck, Card};
use super::eval::{evaluate, Category};
use super::hand::{Hand, Legal, Move, Street};
use rand::rngs::StdRng;
use rand::seq::SliceRandom;
use rand::{Rng, SeedableRng};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    Beginner,
    Intermediate,
    Confirmed,
    Expert,
}

impl Level {
    pub const ALL: [Self; 4] = [
        Self::Beginner,
        Self::Intermediate,
        Self::Confirmed,
        Self::Expert,
    ];

    pub const fn key(self) -> &'static str {
        match self {
            Self::Beginner => "beginner",
            Self::Intermediate => "intermediate",
            Self::Confirmed => "confirmed",
            Self::Expert => "expert",
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Beginner => "Débutant",
            Self::Intermediate => "Intermédiaire",
            Self::Confirmed => "Confirmé",
            Self::Expert => "Expert",
        }
    }

    const fn samples(self) -> usize {
        match self {
            Self::Beginner => 0,
            Self::Intermediate => 150,
            Self::Confirmed => 400,
            Self::Expert => 800,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BotView {
    pub hole: [Card; 2],
    pub board: Vec<Card>,
    pub street: Street,
    pub pot: u64,
    pub to_call: u64,
    pub stack: u64,
    pub committed: u64,
    pub current: u64,
    pub big_blind: u64,
    pub legal: Legal,
    pub opponents: u8,
    pub seated: u8,
    pub place: u8,
    pub raiser: bool,
    pub raises: u32,
}

impl BotView {
    pub fn cards(&self) -> Vec<Card> {
        let mut cards = self.hole.to_vec();
        cards.extend_from_slice(&self.board);
        cards
    }

    pub fn key(&self) -> String {
        let cards: Vec<String> = self.cards().iter().map(|card| card.code()).collect();
        format!(
            "poker:{}:{}:{}:{}",
            cards.join(""),
            self.pot,
            self.to_call,
            self.stack
        )
    }

    const fn checked_to(&self) -> bool {
        self.current == 0
    }

    const fn late(&self) -> bool {
        self.place + 2 >= self.seated
    }

    const fn early(&self) -> bool {
        self.seated > 3 && self.place * 3 < self.seated
    }

    fn odds(&self) -> u64 {
        if self.to_call == 0 {
            return 0;
        }
        self.to_call * 1000 / (self.pot + self.to_call).max(1)
    }

    fn pot_to(&self, percent: u64) -> u64 {
        let base = (self.pot + self.to_call) * percent / 100;
        if self.checked_to() {
            base.max(self.big_blind)
        } else {
            self.current + base
        }
    }

    fn open_to(&self, times: u64) -> u64 {
        if self.current <= self.big_blind {
            self.big_blind * times
        } else {
            self.current * 3
        }
    }
}

const fn half_up(doubled: i32) -> i32 {
    (doubled + 1).div_euclid(2)
}

pub fn chen(hole: [Card; 2]) -> i32 {
    let (high, low) = if hole[0].rank() >= hole[1].rank() {
        (hole[0].rank(), hole[1].rank())
    } else {
        (hole[1].rank(), hole[0].rank())
    };
    let doubled = |rank: u8| -> i32 {
        match rank {
            14 => 20,
            13 => 16,
            12 => 14,
            11 => 12,
            other => i32::from(other),
        }
    };
    let mut score = doubled(high);
    if high == low {
        return half_up((score * 2).max(10));
    }
    if hole[0].suit() == hole[1].suit() {
        score += 4;
    }
    let gap = i32::from(high - low) - 1;
    score -= match gap {
        0 => 0,
        1 => 2,
        2 => 4,
        3 => 8,
        _ => 10,
    };
    if gap <= 1 && high < 12 {
        score += 2;
    }
    half_up(score)
}

pub fn equity(
    hole: [Card; 2],
    board: &[Card],
    opponents: u8,
    samples: usize,
    rng: &mut StdRng,
) -> u64 {
    let opponents = usize::from(opponents.clamp(1, 7));
    let mut rest: Vec<Card> = ordered_deck()
        .into_iter()
        .filter(|card| !hole.contains(card) && !board.contains(card))
        .collect();
    let missing = 5usize.saturating_sub(board.len());
    let needed = missing + 2 * opponents;
    if samples == 0 || rest.len() < needed {
        return 0;
    }
    let mut won = 0u64;
    let mut seven = [hole[0]; 7];
    for _ in 0..samples {
        let (drawn, _) = rest.partial_shuffle(rng, needed);
        let mut full = [hole[0]; 5];
        full[..board.len().min(5)].copy_from_slice(&board[..board.len().min(5)]);
        full[board.len().min(5)..].copy_from_slice(&drawn[..missing]);
        seven[..2].copy_from_slice(&hole);
        seven[2..].copy_from_slice(&full);
        let mine = evaluate(&seven).score;
        let mut best_other = 0;
        let mut ties = 0u64;
        for opponent in 0..opponents {
            let start = missing + 2 * opponent;
            seven[..2].copy_from_slice(&drawn[start..start + 2]);
            let theirs = evaluate(&seven).score;
            if theirs > best_other {
                best_other = theirs;
                ties = 0;
            }
            if theirs == mine {
                ties += 1;
            }
        }
        if mine > best_other {
            won += 1000;
        } else if mine == best_other {
            won += 1000 / (ties + 1);
        }
    }
    won / samples as u64
}

fn wet(board: &[Card]) -> bool {
    let mut suits = [0u8; 4];
    let mut mask = 0u16;
    for card in board {
        suits[usize::from(card.suit())] += 1;
        mask |= 1 << card.rank();
        if card.rank() == 14 {
            mask |= 1 << 1;
        }
    }
    let flushy = suits.iter().any(|count| *count >= 3);
    let straighty = (1u8..=10).any(|low| ((mask >> low) & 0b1_1111).count_ones() >= 3);
    flushy || straighty
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Plan {
    Fold,
    Passive,
    To(u64),
}

fn legalize(legal: &Legal, plan: Plan) -> Move {
    match plan {
        Plan::Fold if legal.check => Move::Check,
        Plan::Fold => Move::Fold,
        Plan::Passive if legal.check => Move::Check,
        Plan::Passive if legal.call.is_some() => Move::Call,
        Plan::Passive => Move::Fold,
        Plan::To(to) => match (legal.bet, legal.raise) {
            (Some(range), _) | (None, Some(range)) => {
                let to = to.clamp(range.min, range.max);
                if to >= range.max && legal.all_in.is_some() {
                    Move::AllIn
                } else if legal.bet.is_some() {
                    Move::Bet(to)
                } else {
                    Move::Raise(to)
                }
            }
            (None, None) => legalize(legal, Plan::Passive),
        },
    }
}

fn chance(rng: &mut StdRng, percent: u32) -> bool {
    rng.gen_range(0..100) < percent
}

fn beginner(view: &BotView, rng: &mut StdRng) -> Plan {
    if view.street == Street::Preflop {
        let [a, b] = view.hole;
        let premium = (a.rank() == b.rank() && a.rank() >= 11) || a.rank().min(b.rank()) >= 13;
        if premium && chance(rng, 35) {
            return Plan::To(view.open_to(3));
        }
        if view.to_call == 0 {
            return Plan::Passive;
        }
        if chen(view.hole) < 2 && view.to_call * 3 > view.stack {
            return Plan::Fold;
        }
        return Plan::Passive;
    }
    let category = evaluate(&view.cards()).category;
    if category >= Category::TwoPair {
        if view.checked_to() && chance(rng, 50) {
            return Plan::To(view.pot_to(50));
        }
        if !view.checked_to() && category >= Category::Straight && chance(rng, 25) {
            return Plan::To(0);
        }
        return Plan::Passive;
    }
    if category >= Category::Pair || view.to_call == 0 || chance(rng, 55) {
        return Plan::Passive;
    }
    Plan::Fold
}

fn intermediate(view: &BotView, rng: &mut StdRng) -> Plan {
    if view.street == Street::Preflop {
        let score = chen(view.hole);
        if score >= 10 {
            return Plan::To(view.open_to(3));
        }
        if score >= 8 || (score >= 7 && view.to_call <= view.big_blind * 4) {
            return Plan::Passive;
        }
        if view.to_call == 0 || (score >= 5 && view.to_call <= view.big_blind) {
            return Plan::Passive;
        }
        return Plan::Fold;
    }
    let strength = equity(
        view.hole,
        &view.board,
        view.opponents,
        Level::Intermediate.samples(),
        rng,
    );
    if strength > 750 {
        return Plan::To(view.pot_to(75));
    }
    if strength > 550 {
        if view.checked_to() {
            return Plan::To(view.pot_to(50));
        }
        return Plan::Passive;
    }
    if view.to_call == 0 || (strength > 350 && view.to_call * 2 <= view.pot) {
        return Plan::Passive;
    }
    Plan::Fold
}

fn confirmed(view: &BotView, rng: &mut StdRng) -> Plan {
    let late = view.late();
    if view.street == Street::Preflop {
        let score = chen(view.hole) + i32::from(late);
        if score >= 11 {
            return Plan::To(view.open_to(3));
        }
        if score >= 9 && view.raises <= 1 {
            if view.current <= view.big_blind {
                return Plan::To(view.open_to(3));
            }
            return Plan::Passive;
        }
        if (score >= 7 && view.to_call <= view.big_blind * 3) || view.to_call == 0 {
            return Plan::Passive;
        }
        return Plan::Fold;
    }
    if view.raiser
        && view.street == Street::Flop
        && view.checked_to()
        && view.opponents <= 2
        && chance(rng, 65)
    {
        return Plan::To(view.pot_to(50));
    }
    let strength = equity(
        view.hole,
        &view.board,
        view.opponents,
        Level::Confirmed.samples(),
        rng,
    );
    if strength > 700 {
        return Plan::To(view.pot_to(if view.checked_to() { 66 } else { 100 }));
    }
    if strength > 550 && view.checked_to() {
        return Plan::To(view.pot_to(50));
    }
    let margin = if late { 0 } else { 50 };
    if view.to_call == 0 || strength > view.odds() + margin {
        return Plan::Passive;
    }
    Plan::Fold
}

fn expert(view: &BotView, rng: &mut StdRng) -> Plan {
    if view.street == Street::Preflop {
        let score = chen(view.hole);
        let open_need = if view.early() {
            9
        } else if view.late() {
            6
        } else {
            8
        };
        let three_bet = if view.late() { 10 } else { 11 };
        if view.current > view.big_blind {
            if score >= 12 || (score >= three_bet && chance(rng, 50)) {
                return Plan::To(view.current * 3);
            }
            if score > open_need && view.to_call * 10 <= view.stack {
                return Plan::Passive;
            }
            return Plan::Fold;
        }
        if score >= open_need {
            return Plan::To(view.big_blind * if view.late() { 5 } else { 6 } / 2);
        }
        if view.to_call == 0 {
            return Plan::Passive;
        }
        return Plan::Fold;
    }
    let texture = wet(&view.board);
    let size = if texture { 75 } else { 40 };
    let strength = equity(
        view.hole,
        &view.board,
        view.opponents,
        Level::Expert.samples(),
        rng,
    );
    let odds = view.odds();
    if strength > 800 {
        return Plan::To(view.pot_to(if view.checked_to() { size + 10 } else { 90 }));
    }
    if strength > 600 {
        if view.checked_to() {
            return Plan::To(view.pot_to(size));
        }
        if strength > odds + 100 {
            return Plan::Passive;
        }
        return Plan::Fold;
    }
    if view.street != Street::River && (300..450).contains(&strength) && chance(rng, 20) {
        return Plan::To(view.pot_to(if view.checked_to() { size } else { 80 }));
    }
    if view.raiser
        && view.street == Street::Flop
        && view.checked_to()
        && view.opponents == 1
        && !texture
        && chance(rng, 70)
    {
        return Plan::To(view.pot_to(33));
    }
    if view.street == Street::River
        && view.checked_to()
        && view.opponents == 1
        && strength < 200
        && chance(rng, 18)
    {
        return Plan::To(view.pot_to(60));
    }
    if view.to_call == 0 {
        return Plan::Passive;
    }
    let need = odds + if view.raises >= 2 { 150 } else { 60 };
    if strength > need {
        return Plan::Passive;
    }
    Plan::Fold
}

pub fn bot_view(hand: &Hand, index: usize) -> BotView {
    let player = &hand.players[index];
    let order = hand.order_from(hand.positions.button);
    let count = |value: usize| u8::try_from(value).unwrap_or(u8::MAX);
    BotView {
        hole: player.hole,
        board: hand.board.clone(),
        street: hand.street,
        pot: hand.pot(),
        to_call: hand.current.saturating_sub(player.street),
        stack: player.stack,
        committed: player.street,
        current: hand.current,
        big_blind: hand.big_blind,
        legal: hand.legal(index),
        opponents: count(hand.live().len().saturating_sub(1)),
        seated: count(hand.players.len()),
        place: count(order.iter().position(|seat| *seat == index).unwrap_or(0)),
        raiser: hand.preflop_raiser == Some(index),
        raises: hand.raises,
    }
}

pub fn decide(view: &BotView, level: Level, seed: u64) -> Move {
    let mut rng = StdRng::seed_from_u64(seed);
    let plan = match level {
        Level::Beginner => beginner(view, &mut rng),
        Level::Intermediate => intermediate(view, &mut rng),
        Level::Confirmed => confirmed(view, &mut rng),
        Level::Expert => expert(view, &mut rng),
    };
    legalize(&view.legal, plan)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::activities::games::poker::cards::Shuffler;
    use crate::activities::games::poker::hand::{Flow, Positions, Range, Seating};

    fn hole(codes: &str) -> [Card; 2] {
        let cards: Vec<Card> = codes
            .split_whitespace()
            .map(|code| Card::parse(code).expect("card"))
            .collect();
        [cards[0], cards[1]]
    }

    fn open(legal_raise: bool) -> Legal {
        Legal {
            fold: true,
            check: false,
            call: Some(60),
            bet: None,
            raise: legal_raise.then_some(Range {
                min: 140,
                max: 1000,
            }),
            all_in: Some(1000),
        }
    }

    fn facing_raise(cards: [Card; 2], seated: u8, place: u8) -> BotView {
        BotView {
            hole: cards,
            board: Vec::new(),
            street: Street::Preflop,
            pot: 90,
            to_call: 60,
            stack: 1000,
            committed: 0,
            current: 60,
            big_blind: 20,
            legal: open(true),
            opponents: 2,
            seated,
            place,
            raiser: false,
            raises: 1,
        }
    }

    #[test]
    fn the_chen_score_ranks_the_classic_starting_hands() {
        assert_eq!(chen(hole("As Ah")), 20);
        assert_eq!(chen(hole("Ks Kh")), 16);
        assert_eq!(chen(hole("2s 2h")), 5);
        assert_eq!(chen(hole("As Ks")), 12);
        assert_eq!(chen(hole("As Kh")), 10);
        assert_eq!(chen(hole("Js Ts")), 9);
        assert_eq!(chen(hole("Ts 9s")), 8);
        assert_eq!(chen(hole("7s 2h")), -1);
        assert!(chen(hole("Qs Jh")) > chen(hole("Qs 8h")));
    }

    #[test]
    fn equity_estimates_follow_the_known_matchups() {
        let mut rng = StdRng::seed_from_u64(1);
        let aces = equity(hole("As Ah"), &[], 1, 3000, &mut rng);
        assert!((810..=890).contains(&aces), "{aces}");
        let trash = equity(hole("7s 2h"), &[], 1, 3000, &mut rng);
        assert!((300..=390).contains(&trash), "{trash}");
        let board: Vec<Card> = ["Ks", "Qs", "Js", "Ts", "2d"]
            .iter()
            .map(|code| Card::parse(code).expect("card"))
            .collect();
        assert_eq!(equity(hole("As 3c"), &board, 3, 200, &mut rng), 1000);
        let crowded = equity(hole("As Ah"), &[], 7, 1500, &mut rng);
        assert!(crowded < aces);
    }

    #[test]
    fn a_bot_only_ever_reads_its_own_cards_and_the_board() {
        let mut shuffler = Shuffler::seeded(11);
        for round in 0..40u64 {
            let seating: Vec<Seating> = (0..6).map(|seat| Seating { seat, stack: 1000 }).collect();
            let positions = Positions {
                button: 0,
                sb: Some(1),
                bb: 2,
            };
            let (mut hand, mut flow) = Hand::deal(&seating, positions, 10, 20, shuffler.deck());
            let mut steps = 0u64;
            while let Flow::Act(index) = flow {
                let view = bot_view(&hand, index);
                let mut allowed = hand.players[index].hole.to_vec();
                allowed.extend_from_slice(&hand.board);
                for card in view.cards() {
                    assert!(allowed.contains(&card));
                }
                for (other, player) in hand.players.iter().enumerate() {
                    if other != index {
                        for card in player.hole {
                            assert!(!view.cards().contains(&card), "round {round}");
                            assert!(!view.key().contains(&card.code()), "round {round}");
                        }
                    }
                }
                let level = Level::ALL[((round + steps) % 4) as usize];
                let choice = decide(&view, level, round * 31 + steps);
                flow = hand.act(index, choice, false).expect("bots stay legal");
                steps += 1;
            }
        }
    }

    #[test]
    fn every_level_always_picks_a_legal_move() {
        let mut shuffler = Shuffler::seeded(5);
        for level in Level::ALL {
            let mut decisions = 0u64;
            let mut round = 0u64;
            while decisions < 120 {
                round += 1;
                let players = 2 + (round % 7) as usize;
                let seating: Vec<Seating> = (0..players)
                    .map(|seat| Seating {
                        seat,
                        stack: 40 + (round * 37 + seat as u64 * 113) % 1500,
                    })
                    .collect();
                let positions = Positions {
                    button: 0,
                    sb: Some(if players == 2 { 0 } else { 1 }),
                    bb: if players == 2 { 1 } else { 2 },
                };
                let (mut hand, mut flow) = Hand::deal(&seating, positions, 10, 20, shuffler.deck());
                loop {
                    match flow {
                        Flow::Act(index) => {
                            let view = bot_view(&hand, index);
                            let choice = decide(&view, level, round * 7 + decisions);
                            flow = hand
                                .act(index, choice, false)
                                .unwrap_or_else(|error| panic!("{level:?} {choice:?} {error:?}"));
                            decisions += 1;
                        }
                        Flow::Runout => {
                            while hand.run_next() {}
                            break;
                        }
                        Flow::Showdown | Flow::Won(_) => break,
                    }
                }
            }
        }
    }

    #[test]
    fn the_same_seed_gives_the_same_choice() {
        let view = facing_raise(hole("Ts 9s"), 6, 4);
        for level in Level::ALL {
            assert_eq!(decide(&view, level, 99), decide(&view, level, 99));
        }
    }

    #[test]
    fn the_beginner_plays_far_looser_than_the_expert() {
        let deck = ordered_deck();
        let mut loose = 0;
        let mut tight = 0;
        let mut total = 0;
        for first in 0..52 {
            for second in first + 1..52 {
                let cards = [deck[first], deck[second]];
                let view = facing_raise(cards, 6, 1);
                let seed = (first * 52 + second) as u64;
                if decide(&view, Level::Beginner, seed) != Move::Fold {
                    loose += 1;
                }
                if decide(&view, Level::Expert, seed) != Move::Fold {
                    tight += 1;
                }
                total += 1;
            }
        }
        assert_eq!(total, 1326);
        assert!(loose > 1100, "{loose}");
        assert!(tight < 300, "{tight}");
        let mut beginner_raises = 0;
        let mut expert_raises = 0;
        for seed in 0..200 {
            let view = facing_raise(hole("As Ad"), 6, 1);
            if matches!(
                decide(&view, Level::Beginner, seed),
                Move::Raise(_) | Move::AllIn
            ) {
                beginner_raises += 1;
            }
            if matches!(
                decide(&view, Level::Expert, seed),
                Move::Raise(_) | Move::AllIn
            ) {
                expert_raises += 1;
            }
        }
        assert_eq!(expert_raises, 200);
        assert!(beginner_raises < 120, "{beginner_raises}");
    }

    #[test]
    fn facing_a_big_river_bet_with_air_the_expert_folds_and_the_beginner_often_calls() {
        let board: Vec<Card> = ["Ks", "Qd", "8c", "4h", "2s"]
            .iter()
            .map(|code| Card::parse(code).expect("card"))
            .collect();
        let view = BotView {
            hole: hole("7d 3c"),
            board,
            street: Street::River,
            pot: 400,
            to_call: 200,
            stack: 800,
            committed: 0,
            current: 200,
            big_blind: 20,
            legal: Legal {
                fold: true,
                check: false,
                call: Some(200),
                bet: None,
                raise: Some(Range { min: 400, max: 800 }),
                all_in: Some(800),
            },
            opponents: 1,
            seated: 2,
            place: 0,
            raiser: false,
            raises: 1,
        };
        let calls = |level: Level| {
            (0..200)
                .filter(|seed| decide(&view, level, *seed) != Move::Fold)
                .count()
        };
        assert_eq!(calls(Level::Expert), 0);
        assert_eq!(calls(Level::Confirmed), 0);
        assert!(calls(Level::Beginner) > 70);
    }

    #[test]
    fn a_short_stack_shove_is_an_all_in_and_never_an_oversized_raise() {
        let legal = Legal {
            fold: true,
            check: false,
            call: Some(60),
            bet: None,
            raise: Some(Range { min: 90, max: 90 }),
            all_in: Some(90),
        };
        assert_eq!(legalize(&legal, Plan::To(500)), Move::AllIn);
        assert_eq!(legalize(&legal, Plan::Fold), Move::Fold);
        let no_raise = Legal {
            raise: None,
            all_in: None,
            ..legal
        };
        assert_eq!(legalize(&no_raise, Plan::To(500)), Move::Call);
        let free = Legal {
            check: true,
            call: None,
            bet: Some(Range { min: 20, max: 1000 }),
            raise: None,
            all_in: Some(1000),
            fold: true,
        };
        assert_eq!(legalize(&free, Plan::Fold), Move::Check);
        assert_eq!(legalize(&free, Plan::To(5)), Move::Bet(20));
        assert_eq!(legalize(&free, Plan::To(300)), Move::Bet(300));
        assert!(!wet(&[
            hole("Ks 7d")[0],
            hole("Ks 7d")[1],
            hole("2c 2h")[0]
        ]));
        assert!(wet(&[hole("9s 8s")[0], hole("9s 8s")[1], hole("7s 2h")[0]]));
    }
}
