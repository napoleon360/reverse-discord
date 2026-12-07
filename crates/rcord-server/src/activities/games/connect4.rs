use super::bots::{BotAnswer, BotJob, Connect4Bot, Engines, LevelInfo};
use super::clock::Countdown;
use super::duel::{Outcome, Rules, Step};
use rcord_proto::activity::GameError;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::time::{Duration, Instant};

pub const COLUMNS: usize = 7;
pub const ROWS: usize = 6;
pub const TURN_CHOICES: [u32; 4] = [0, 15, 30, 60];
pub const AFK_STRIKES: u8 = 2;
const CENTER_FIRST: [usize; COLUMNS] = [3, 2, 4, 1, 5, 0, 6];
const DIRECTIONS: [(isize, isize); 4] = [(1, 0), (0, 1), (1, 1), (1, -1)];

const fn default_turn() -> u32 {
    30
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Connect4Options {
    #[serde(default = "default_turn")]
    pub turn_s: u32,
}

impl Default for Connect4Options {
    fn default() -> Self {
        Self {
            turn_s: default_turn(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Disc {
    pub column: usize,
    pub row: usize,
    pub seat: usize,
    pub auto: bool,
}

pub struct Connect4 {
    grid: [[Option<usize>; ROWS]; COLUMNS],
    turn: usize,
    starter: usize,
    discs: Vec<Disc>,
    limit: Option<Duration>,
    timer: Countdown,
    strikes: [u8; 2],
    winning: Vec<[usize; 2]>,
    over: bool,
}

impl Connect4 {
    fn height(&self, column: usize) -> usize {
        self.grid[column]
            .iter()
            .filter(|cell| cell.is_some())
            .count()
    }

    fn full(&self, column: usize) -> bool {
        self.height(column) == ROWS
    }

    fn owner(&self, column: isize, row: isize) -> Option<usize> {
        if column < 0 || row < 0 || column >= COLUMNS as isize || row >= ROWS as isize {
            return None;
        }
        self.grid[column as usize][row as usize]
    }

    fn lines_through(&self, column: usize, row: usize, seat: usize) -> Vec<[usize; 2]> {
        let mut winning: Vec<[usize; 2]> = Vec::new();
        for (column_step, row_step) in DIRECTIONS {
            let mut line = vec![[column, row]];
            for sign in [1isize, -1] {
                let mut cursor = (column as isize, row as isize);
                loop {
                    cursor = (cursor.0 + column_step * sign, cursor.1 + row_step * sign);
                    if self.owner(cursor.0, cursor.1) != Some(seat) {
                        break;
                    }
                    line.push([cursor.0 as usize, cursor.1 as usize]);
                }
            }
            if line.len() >= 4 {
                for cell in line {
                    if !winning.contains(&cell) {
                        winning.push(cell);
                    }
                }
            }
        }
        winning.sort_unstable();
        winning
    }

    fn drop_disc(
        &mut self,
        seat: usize,
        column: usize,
        auto: bool,
        now: Instant,
    ) -> Result<Step, GameError> {
        if self.over {
            return Err(GameError::WrongPhase);
        }
        if seat != self.turn {
            return Err(GameError::NotYourTurn);
        }
        if column >= COLUMNS {
            return Err(GameError::Malformed);
        }
        if self.full(column) {
            return Err(GameError::ColumnFull);
        }
        let row = self.height(column);
        self.grid[column][row] = Some(seat);
        self.discs.push(Disc {
            column,
            row,
            seat,
            auto,
        });
        if !auto {
            self.strikes[seat] = 0;
        }
        let winning = self.lines_through(column, row, seat);
        if !winning.is_empty() {
            self.winning = winning;
            return Ok(Step::Over(Outcome::win(seat, "four_in_a_row")));
        }
        if self.discs.len() == COLUMNS * ROWS {
            return Ok(Step::Over(Outcome::draw("board_full")));
        }
        self.turn = 1 - seat;
        self.timer = Countdown::arm(self.limit, now);
        Ok(Step::Public)
    }

    pub fn grid(&self) -> &[[Option<usize>; ROWS]; COLUMNS] {
        &self.grid
    }

    pub fn winning(&self) -> &[[usize; 2]] {
        &self.winning
    }

    pub fn turn(&self) -> usize {
        self.turn
    }
}

impl Rules for Connect4 {
    type Options = Connect4Options;
    const KIND: &'static str = "connect4";

    fn valid(options: &Self::Options) -> bool {
        TURN_CHOICES.contains(&options.turn_s)
    }

    fn begin(options: &Self::Options, starter: usize, now: Instant) -> Self {
        let limit = (options.turn_s > 0).then(|| Duration::from_secs(u64::from(options.turn_s)));
        Self {
            grid: [[None; ROWS]; COLUMNS],
            turn: starter,
            starter,
            discs: Vec::new(),
            limit,
            timer: Countdown::arm(limit, now),
            strikes: [0, 0],
            winning: Vec::new(),
            over: false,
        }
    }

    fn act(
        &mut self,
        seat: usize,
        kind: &str,
        action: &Value,
        now: Instant,
    ) -> Result<Step, GameError> {
        if kind != "drop" {
            return Err(GameError::Malformed);
        }
        let column = action
            .get("column")
            .and_then(Value::as_u64)
            .and_then(|column| usize::try_from(column).ok())
            .ok_or(GameError::Malformed)?;
        self.drop_disc(seat, column, false, now)
    }

    fn tick(&mut self, now: Instant) -> Step {
        if self.over || !self.timer.expired(now) {
            return Step::Unchanged;
        }
        let seat = self.turn;
        self.strikes[seat] = self.strikes[seat].saturating_add(1);
        if self.strikes[seat] >= AFK_STRIKES {
            return Step::Over(Outcome::win(1 - seat, "inactivity"));
        }
        let Some(column) = CENTER_FIRST
            .iter()
            .copied()
            .find(|column| !self.full(*column))
        else {
            return Step::Over(Outcome::draw("board_full"));
        };
        self.drop_disc(seat, column, true, now)
            .unwrap_or(Step::Unchanged)
    }

    fn conclude(&mut self, _outcome: Outcome, _now: Instant) {
        self.over = true;
        self.timer.disarm();
    }

    fn view(&self, _viewer: Option<usize>, now: Instant) -> Value {
        let columns: Vec<Vec<Option<usize>>> =
            self.grid.iter().map(|column| column.to_vec()).collect();
        let full: Vec<bool> = (0..COLUMNS).map(|column| self.full(column)).collect();
        json!({
            "grid": columns,
            "turn": self.turn,
            "starter": self.starter,
            "winning": self.winning,
            "last": self.discs.last(),
            "timer_ms": if self.over { None } else { self.timer.left_ms(now) },
            "turn_ms": self.limit.map(super::clock::millis),
            "strikes": self.strikes,
            "moves": self.discs.len(),
            "full": full,
            "over": self.over,
        })
    }

    fn journal_len(&self) -> usize {
        self.discs.len()
    }

    fn journal(&self, from: usize) -> Vec<Value> {
        self.discs
            .iter()
            .skip(from)
            .map(|disc| serde_json::to_value(disc).unwrap_or(Value::Null))
            .collect()
    }

    fn bot_levels(_engines: &Engines) -> Vec<LevelInfo> {
        Connect4Bot::levels()
    }

    fn bot_job(&self, seat: usize, level: &str, _now: Instant) -> Option<BotJob> {
        if self.over || self.turn != seat {
            return None;
        }
        let bot = Connect4Bot::parse(level)?;
        let budget = self
            .limit
            .map_or(bot.budget(), |limit| bot.budget().min(limit / 4));
        Some(BotJob::Connect4 {
            cells: Box::new(self.grid),
            seat,
            bot,
            budget,
        })
    }

    fn bot_auto(&mut self, _seat: usize, _now: Instant) -> Option<Step> {
        None
    }

    fn bot_apply(
        &mut self,
        seat: usize,
        answer: &BotAnswer,
        now: Instant,
    ) -> Result<Step, GameError> {
        match answer {
            BotAnswer::Column(column) => self.drop_disc(seat, *column, false, now),
            BotAnswer::Move(_) | BotAnswer::Draw(_) | BotAnswer::Poker(_) | BotAnswer::Failed => {
                Err(GameError::Malformed)
            }
        }
    }

    fn moves(&self) -> usize {
        self.discs.len()
    }

    fn record(&self) -> Value {
        json!({ "moves": self.discs.len(), "winning": self.winning })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::activities::games::duel::{Duel, NEXT_ROUND_DELAY};
    use crate::activities::games::{GameEffect, GameEngine, Member, Table};
    use rcord_proto::activity::ActivityPhase;
    use rcord_proto::ids::UserId;

    const ALICE: UserId = UserId::from_u64(1);
    const BOB: UserId = UserId::from_u64(2);
    const CAROL: UserId = UserId::from_u64(3);

    fn board(now: Instant) -> Connect4 {
        Connect4::begin(&Connect4Options { turn_s: 0 }, 0, now)
    }

    fn play(game: &mut Connect4, columns: &[usize], now: Instant) -> Step {
        let mut last = Step::Unchanged;
        for column in columns {
            last = game
                .drop_disc(game.turn, *column, false, now)
                .expect("legal drop");
        }
        last
    }

    fn table(now: Instant, players: &[UserId], spectators: &[UserId]) -> Table {
        let mut members: Vec<Member> = players
            .iter()
            .map(|user_id| Member {
                user_id: *user_id,
                player: true,
                connected: true,
            })
            .collect();
        members.extend(spectators.iter().map(|user_id| Member {
            user_id: *user_id,
            player: false,
            connected: true,
        }));
        Table {
            host_id: ALICE,
            members,
            now,
            wall_ms: 1_000,
            coin: false,
        }
    }

    fn act(
        duel: &mut Duel<Connect4>,
        user: UserId,
        action: Value,
        table: &Table,
    ) -> Vec<GameEffect> {
        duel.apply(user, &action, table).expect("accepted")
    }

    #[test]
    fn four_in_a_row_wins_in_every_direction_with_every_cell_returned() {
        let now = Instant::now();
        let mut horizontal = board(now);
        let step = play(&mut horizontal, &[0, 0, 1, 1, 2, 2, 3], now);
        assert_eq!(step, Step::Over(Outcome::win(0, "four_in_a_row")));
        assert_eq!(horizontal.winning(), [[0, 0], [1, 0], [2, 0], [3, 0]]);

        let mut vertical = board(now);
        let step = play(&mut vertical, &[4, 5, 4, 5, 4, 5, 4], now);
        assert_eq!(step, Step::Over(Outcome::win(0, "four_in_a_row")));
        assert_eq!(vertical.winning(), [[4, 0], [4, 1], [4, 2], [4, 3]]);

        let mut rising = board(now);
        let step = play(&mut rising, &[0, 1, 1, 2, 2, 3, 2, 3, 3, 6, 3], now);
        assert_eq!(step, Step::Over(Outcome::win(0, "four_in_a_row")));
        assert_eq!(rising.winning(), [[0, 0], [1, 1], [2, 2], [3, 3]]);

        let mut falling = board(now);
        let step = play(&mut falling, &[6, 5, 5, 4, 4, 3, 4, 3, 3, 0, 3], now);
        assert_eq!(step, Step::Over(Outcome::win(0, "four_in_a_row")));
        assert_eq!(falling.winning(), [[3, 3], [4, 2], [5, 1], [6, 0]]);

        let mut double = board(now);
        let step = play(&mut double, &[0, 0, 1, 1, 2, 2, 4, 4, 5, 5, 6, 6, 3], now);
        assert_eq!(step, Step::Over(Outcome::win(0, "four_in_a_row")));
        assert_eq!(
            double.winning().len(),
            7,
            "a seven long line is highlighted whole"
        );
    }

    #[test]
    fn a_full_board_is_a_draw_and_full_columns_refuse_discs() {
        let now = Instant::now();
        let mut game = board(now);
        let order = [
            0, 1, 0, 1, 0, 1, 1, 0, 1, 0, 1, 0, 2, 3, 2, 3, 2, 3, 3, 2, 3, 2, 3, 2, 4, 5, 4, 5, 4,
            5, 5, 4, 5, 4, 5, 4, 6, 6, 6, 6, 6,
        ];
        let step = play(&mut game, &order, now);
        assert_eq!(step, Step::Public);
        assert_eq!(
            game.drop_disc(game.turn, 0, false, now),
            Err(GameError::ColumnFull)
        );
        assert_eq!(
            game.drop_disc(1 - game.turn, 6, false, now),
            Err(GameError::NotYourTurn)
        );
        assert_eq!(
            game.drop_disc(game.turn, 7, false, now),
            Err(GameError::Malformed)
        );
        let last = game
            .drop_disc(game.turn, 6, false, now)
            .expect("the last cell");
        assert_eq!(last, Step::Over(Outcome::draw("board_full")));
        assert!(game.winning().is_empty());
    }

    #[test]
    fn the_turn_timer_plays_for_an_idle_player_then_forfeits_them() {
        let start = Instant::now();
        let mut game = Connect4::begin(&Connect4Options { turn_s: 15 }, 1, start);
        assert_eq!(game.turn(), 1);
        assert_eq!(game.tick(start + Duration::from_secs(14)), Step::Unchanged);
        let auto = start + Duration::from_secs(15);
        assert_eq!(game.tick(auto), Step::Public);
        assert_eq!(game.grid()[3][0], Some(1), "the centre column first");
        assert_eq!(game.turn(), 0);
        game.drop_disc(0, 3, false, auto).expect("manual");
        assert_eq!(game.tick(auto + Duration::from_secs(14)), Step::Unchanged);
        assert_eq!(
            game.tick(auto + Duration::from_secs(15)),
            Step::Over(Outcome::win(0, "inactivity")),
            "a second timeout in a row forfeits"
        );
        let mut reset = Connect4::begin(&Connect4Options { turn_s: 30 }, 0, start);
        reset.tick(start + Duration::from_secs(30));
        reset
            .drop_disc(1, 1, false, start + Duration::from_secs(31))
            .expect("bob");
        reset
            .drop_disc(0, 1, false, start + Duration::from_secs(32))
            .expect("alice plays herself");
        assert_eq!(reset.strikes, [0, 0]);
        assert!(!Connect4::valid(&Connect4Options { turn_s: 45 }));
        assert!(Connect4::valid(&Connect4Options { turn_s: 0 }));
    }

    #[test]
    fn a_best_of_three_alternates_the_first_player_and_a_rematch_swaps_it_again() {
        let start = Instant::now();
        let mut duel = Duel::<Connect4>::new(
            &json!({
                "series": "bo3",
                "opening": "host",
                "rules": { "turn_s": 0 }
            }),
            Engines::default(),
        );
        let seated = table(start, &[ALICE, BOB], &[CAROL]);
        assert_eq!(
            duel.apply(BOB, &json!({ "type": "start" }), &seated),
            Err(GameError::NotHost)
        );
        let lonely = table(start, &[ALICE], &[CAROL]);
        assert_eq!(
            duel.apply(ALICE, &json!({ "type": "start" }), &lonely),
            Err(GameError::NeedTwoPlayers)
        );
        let started = act(&mut duel, ALICE, json!({ "type": "start" }), &seated);
        assert!(started.contains(&GameEffect::Phase(ActivityPhase::Playing)));
        let view = duel.state_for(ALICE, 0, &seated);
        assert_eq!(view["starter"], 0);
        assert_eq!(view["seats"], json!([ALICE, BOB]));
        assert_eq!(
            duel.apply(BOB, &json!({ "type": "drop", "column": 0 }), &seated),
            Err(GameError::NotYourTurn)
        );
        assert_eq!(
            duel.apply(CAROL, &json!({ "type": "drop", "column": 0 }), &seated),
            Err(GameError::NotAPlayer)
        );
        let win_alice = [
            (ALICE, 0),
            (BOB, 6),
            (ALICE, 1),
            (BOB, 6),
            (ALICE, 2),
            (BOB, 6),
            (ALICE, 3),
        ];
        let mut last = Vec::new();
        for (user, column) in win_alice {
            last = act(
                &mut duel,
                user,
                json!({ "type": "drop", "column": column }),
                &seated,
            );
        }
        assert_eq!(last, vec![GameEffect::Public]);
        let view = duel.state_for(CAROL, 0, &seated);
        assert_eq!(view["phase"], "round_over");
        assert_eq!(view["score"], json!([2, 0]));
        assert_eq!(view["result"]["winner"], 0);
        assert_eq!(
            view["board"]["winning"],
            json!([[0, 0], [1, 0], [2, 0], [3, 0]])
        );
        assert!(duel
            .tick(&table(start + Duration::from_secs(4), &[ALICE, BOB], &[]))
            .is_empty());
        let next = table(start + NEXT_ROUND_DELAY, &[ALICE, BOB], &[]);
        assert_eq!(duel.tick(&next), vec![GameEffect::Public]);
        let view = duel.state_for(BOB, 7, &next);
        assert_eq!(view["starter"], 1, "the first player alternates each round");
        assert_eq!(
            view["journal"],
            json!({ "round": 2, "from": 0, "entries": [] })
        );
        let win_bob = [
            (BOB, 0),
            (ALICE, 6),
            (BOB, 1),
            (ALICE, 6),
            (BOB, 2),
            (ALICE, 6),
            (BOB, 3),
        ];
        for (user, column) in win_bob {
            act(
                &mut duel,
                user,
                json!({ "type": "drop", "column": column }),
                &next,
            );
        }
        assert_eq!(duel.state_for(BOB, 0, &next)["score"], json!([2, 2]));
        let third = table(next.now + NEXT_ROUND_DELAY, &[ALICE, BOB], &[]);
        duel.tick(&third);
        assert_eq!(duel.state_for(BOB, 0, &third)["starter"], 0);
        for (user, column) in win_alice {
            last = act(
                &mut duel,
                user,
                json!({ "type": "drop", "column": column }),
                &third,
            );
        }
        assert!(last.contains(&GameEffect::Phase(ActivityPhase::Finished)));
        let concluded = last.iter().find_map(|effect| match effect {
            GameEffect::Concluded(ending) => Some(ending.summary.clone()),
            _ => None,
        });
        let summary = concluded.expect("a summary for the card");
        assert_eq!(summary["winner"], json!(ALICE));
        assert_eq!(summary["score"], json!([4, 2]));
        assert_eq!(summary["rounds"].as_array().map(Vec::len), Some(3));
        let view = duel.state_for(ALICE, 0, &third);
        assert_eq!(view["phase"], "match_over");
        assert_eq!(view["concluded"]["winner"], 0);

        assert_eq!(
            act(&mut duel, BOB, json!({ "type": "rematch" }), &third),
            vec![GameEffect::Public]
        );
        assert_eq!(
            duel.state_for(ALICE, 0, &third)["rematch"],
            json!([false, true])
        );
        let again = act(&mut duel, ALICE, json!({ "type": "rematch" }), &third);
        assert!(again.contains(&GameEffect::Phase(ActivityPhase::Playing)));
        let view = duel.state_for(ALICE, 0, &third);
        assert_eq!(
            view["starter"], 1,
            "the rematch alternates the first player"
        );
        assert_eq!(view["score"], json!([0, 0]));
        assert_eq!(view["match"], 2);
    }

    #[test]
    fn a_best_of_five_counts_half_points_and_stops_once_clinched() {
        let start = Instant::now();
        let mut duel = Duel::<Connect4>::new(
            &json!({
                "series": "bo5",
                "opening": "host",
                "rules": { "turn_s": 0 }
            }),
            Engines::default(),
        );
        let mut at = table(start, &[ALICE, BOB], &[]);
        act(&mut duel, ALICE, json!({ "type": "start" }), &at);
        let plan = [Some(BOB), None, Some(BOB), Some(BOB)];
        for (index, resigner) in plan.into_iter().enumerate() {
            let effects = match resigner {
                Some(user) => act(&mut duel, user, json!({ "type": "resign" }), &at),
                None => {
                    let fill = [
                        0, 1, 0, 1, 0, 1, 1, 0, 1, 0, 1, 0, 2, 3, 2, 3, 2, 3, 3, 2, 3, 2, 3, 2, 4,
                        5, 4, 5, 4, 5, 5, 4, 5, 4, 5, 4, 6, 6, 6, 6, 6, 6,
                    ];
                    let mut last = Vec::new();
                    for column in fill {
                        let view = duel.state_for(ALICE, 0, &at);
                        let turn = view["board"]["turn"].as_u64().unwrap_or(0);
                        let user = if turn == 0 { ALICE } else { BOB };
                        last = act(
                            &mut duel,
                            user,
                            json!({ "type": "drop", "column": column }),
                            &at,
                        );
                    }
                    last
                }
            };
            let view = duel.state_for(ALICE, 0, &at);
            if index < 3 {
                assert_eq!(view["phase"], "round_over", "round {index}");
                assert!(!effects.contains(&GameEffect::Phase(ActivityPhase::Finished)));
                at = table(at.now + NEXT_ROUND_DELAY, &[ALICE, BOB], &[]);
                duel.tick(&at);
            } else {
                assert!(effects.contains(&GameEffect::Phase(ActivityPhase::Finished)));
            }
        }
        let view = duel.state_for(BOB, 0, &at);
        assert_eq!(view["phase"], "match_over");
        assert_eq!(
            view["score"],
            json!([7, 1]),
            "three wins and a draw in half points"
        );
        assert_eq!(view["rounds"].as_array().map(Vec::len), Some(4));
        assert_eq!(view["rounds"][1]["reason"], "board_full");
        assert_eq!(view["concluded"]["winner"], 0);
    }

    #[test]
    fn a_resignation_a_departure_and_the_lobby_close_the_match_cleanly() {
        let start = Instant::now();
        let mut duel = Duel::<Connect4>::new(
            &json!({ "opening": "guest", "announce": false }),
            Engines::default(),
        );
        let seated = table(start, &[ALICE, BOB], &[]);
        act(&mut duel, ALICE, json!({ "type": "start" }), &seated);
        assert_eq!(duel.state_for(ALICE, 0, &seated)["starter"], 1);
        assert!(duel.holds(BOB) && !duel.holds(CAROL));
        let resigned = act(&mut duel, BOB, json!({ "type": "resign" }), &seated);
        let ending = resigned
            .iter()
            .find_map(|effect| match effect {
                GameEffect::Concluded(ending) => Some(ending.clone()),
                _ => None,
            })
            .expect("a ranked ending even without a card");
        assert!(!ending.announce, "announce is off");
        assert!(ending.ranked());
        assert!(ending
            .standings
            .iter()
            .any(|standing| standing.user_id == ALICE && standing.won));
        assert!(ending
            .standings
            .iter()
            .any(|standing| standing.user_id == BOB && !standing.won));
        assert_eq!(duel.state_for(ALICE, 0, &seated)["concluded"]["winner"], 0);
        assert_eq!(
            duel.apply(ALICE, &json!({ "type": "resign" }), &seated),
            Err(GameError::WrongPhase)
        );
        assert_eq!(
            duel.apply(BOB, &json!({ "type": "lobby" }), &seated),
            Err(GameError::NotHost)
        );
        act(&mut duel, ALICE, json!({ "type": "lobby" }), &seated);
        assert_eq!(duel.state_for(ALICE, 0, &seated)["phase"], "lobby");
        act(&mut duel, ALICE, json!({ "type": "start" }), &seated);
        let left = table(start, &[ALICE], &[BOB]);
        let abandoned = duel.roster(&left);
        assert!(abandoned.contains(&GameEffect::Phase(ActivityPhase::Finished)));
        let view = duel.state_for(ALICE, 0, &left);
        assert_eq!(view["concluded"]["reason"], "abandon");
        assert_eq!(view["concluded"]["winner"], 0);
        assert_eq!(
            duel.apply(ALICE, &json!({ "type": "rematch" }), &left),
            Err(GameError::NeedTwoPlayers)
        );
        assert_eq!(
            duel.apply(
                ALICE,
                &json!({ "type": "configure", "options": { "rules": { "turn_s": 15 } } }),
                &left
            ),
            Err(GameError::WrongPhase)
        );
    }

    #[test]
    fn lobby_options_are_validated_and_mirrored() {
        let start = Instant::now();
        let mut duel =
            Duel::<Connect4>::new(&json!({ "rules": { "turn_s": 7 } }), Engines::default());
        assert_eq!(
            duel.options()["rules"]["turn_s"],
            30,
            "invalid launch settings fall back"
        );
        let seated = table(start, &[ALICE, BOB], &[]);
        let changed = act(
            &mut duel,
            ALICE,
            json!({ "type": "configure", "options": { "series": "bo5", "opening": "random", "rules": { "turn_s": 60 } } }),
            &seated,
        );
        assert!(matches!(&changed[1], GameEffect::Settings(value) if value["series"] == "bo5"));
        assert!(act(
            &mut duel,
            ALICE,
            json!({ "type": "configure", "options": { "series": "bo5", "opening": "random", "rules": { "turn_s": 60 } } }),
            &seated,
        )
        .is_empty());
        for refused in [
            json!({ "type": "configure", "options": { "series": "bo7" } }),
            json!({ "type": "configure", "options": { "rules": { "turn_s": 20 } } }),
            json!({ "type": "configure", "options": { "colour": "red" } }),
            json!({ "type": "configure" }),
        ] {
            assert_eq!(
                duel.apply(ALICE, &refused, &seated),
                Err(GameError::InvalidOptions),
                "{refused}"
            );
        }
        assert_eq!(
            duel.apply(BOB, &json!({ "type": "configure", "options": {} }), &seated),
            Err(GameError::NotHost)
        );
        assert_eq!(
            duel.apply(ALICE, &json!({ "kind": "start" }), &seated),
            Err(GameError::Malformed)
        );
        assert_eq!(
            duel.apply(ALICE, &json!({ "type": "drop", "column": 1 }), &seated),
            Err(GameError::WrongPhase)
        );
    }
}
