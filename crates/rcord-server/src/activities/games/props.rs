use super::chess::board::{square_name, Position};
use super::{create, GameEngine, Member, Table};
use rand::rngs::StdRng;
use rand::seq::SliceRandom;
use rand::{Rng, SeedableRng};
use rcord_proto::activity::{CHESS_ACTIVITY, CONNECT4_ACTIVITY};
use rcord_proto::ids::UserId;
use serde_json::{json, Value};
use std::time::{Duration, Instant};

const ALICE: UserId = UserId::from_u64(11);
const BOB: UserId = UserId::from_u64(12);
const CAROL: UserId = UserId::from_u64(13);
const PEOPLE: [UserId; 3] = [ALICE, BOB, CAROL];

struct World {
    rng: StdRng,
    now: Instant,
    members: Vec<Member>,
}

impl World {
    fn new(seed: u64) -> Self {
        Self {
            rng: StdRng::seed_from_u64(seed),
            now: Instant::now(),
            members: vec![
                Member {
                    user_id: ALICE,
                    player: true,
                    connected: true,
                },
                Member {
                    user_id: BOB,
                    player: true,
                    connected: true,
                },
                Member {
                    user_id: CAROL,
                    player: false,
                    connected: true,
                },
            ],
        }
    }

    fn table(&mut self) -> Table {
        Table {
            host_id: ALICE,
            members: self.members.clone(),
            now: self.now,
            wall_ms: 1_796_569_000_000,
            coin: self.rng.gen(),
        }
    }

    fn shuffle_roster(&mut self) {
        let index = self.rng.gen_range(0..self.members.len());
        let member = &mut self.members[index];
        if self.rng.gen_bool(0.5) {
            member.player = !member.player;
        } else {
            member.connected = !member.connected;
        }
    }
}

fn random_square(rng: &mut StdRng) -> String {
    square_name(rng.gen_range(0..64))
}

fn steer(rng: &mut StdRng, view: &Value) -> Option<Value> {
    let kind = match view["phase"].as_str() {
        Some("lobby") => "start",
        Some("match_over") => "rematch",
        _ => return None,
    };
    rng.gen_bool(0.3).then(|| json!({ "type": kind }))
}

fn connect4_action(rng: &mut StdRng, view: &Value) -> Value {
    if let Some(action) = steer(rng, view) {
        return action;
    }
    match rng.gen_range(0..40) {
        0 => json!({ "type": "start" }),
        1 => json!({ "type": "resign" }),
        2 => json!({ "type": "rematch" }),
        3 => json!({ "type": "rematch_cancel" }),
        4 => json!({ "type": "lobby" }),
        5 => json!({
            "type": "configure",
            "options": {
                "series": (["single", "bo3", "bo5", "bo9"][rng.gen_range(0..4)]),
                "opening": (["host", "guest", "random"][rng.gen_range(0..3)]),
                "rules": { "turn_s": ([0, 15, 30, 60, 45][rng.gen_range(0..5)]) }
            }
        }),
        6 => json!({ "type": "drop", "column": rng.gen_range(-1i64..9) }),
        7 => json!({ "type": "drop", "column": "3" }),
        8 => json!({ "kind": "drop" }),
        _ => {
            let full = view["board"]["full"]
                .as_array()
                .cloned()
                .unwrap_or_default();
            let open: Vec<usize> = full
                .iter()
                .enumerate()
                .filter(|(_, full)| full.as_bool() == Some(false))
                .map(|(column, _)| column)
                .collect();
            let column = open.choose(rng).copied().unwrap_or(0);
            json!({ "type": "drop", "column": column })
        }
    }
}

fn chess_action(rng: &mut StdRng, view: &Value) -> Value {
    let kinds = [
        "draw_offer",
        "draw_accept",
        "draw_decline",
        "draw_claim",
        "takeback",
        "takeback_accept",
        "takeback_decline",
        "abort",
        "premove_cancel",
        "start",
        "resign",
        "rematch",
        "lobby",
        "teleport",
    ];
    if let Some(action) = steer(rng, view) {
        return action;
    }
    match rng.gen_range(0..20) {
        0..=3 => json!({ "type": kinds[rng.gen_range(0..kinds.len())] }),
        4 => json!({
            "type": "configure",
            "options": {
                "series": (["single", "bo3"][rng.gen_range(0..2)]),
                "opening": (["host", "random"][rng.gen_range(0..2)]),
                "rules": {
                    "base_s": ([0, 60, 180, 5, 20_000][rng.gen_range(0..5)]),
                    "increment_s": ([0, 2, 99][rng.gen_range(0..3)]),
                    "takeback": rng.gen_bool(0.5),
                    "auto_draw": rng.gen_bool(0.5)
                }
            }
        }),
        5 => {
            json!({ "type": "move", "uci": format!("{}{}", random_square(rng), random_square(rng)) })
        }
        6..=8 => json!({
            "type": "premove",
            "uci": format!("{}{}{}", random_square(rng), random_square(rng), (["", "q", "n", "k"][rng.gen_range(0..4)]))
        }),
        9 => json!({ "type": "move", "uci": 42 }),
        _ => {
            let legal = view["board"]["legal"]
                .as_array()
                .cloned()
                .unwrap_or_default();
            let uci = legal
                .choose(rng)
                .and_then(Value::as_str)
                .map_or_else(|| "e2e4".to_string(), str::to_string);
            json!({ "type": "move", "uci": uci })
        }
    }
}

fn check_views(engine: &dyn GameEngine, table: &Table, premoves: &mut [Vec<String>; 3]) {
    let views: Vec<Value> = PEOPLE
        .iter()
        .map(|viewer| engine.state_for(*viewer, 0, table))
        .collect();
    for (index, view) in views.iter().enumerate() {
        let phase = view["phase"].as_str().unwrap_or_default();
        assert!(
            ["lobby", "playing", "round_over", "match_over"].contains(&phase),
            "{view}"
        );
        let entries = view["journal"]["entries"].as_array().map_or(0, Vec::len);
        assert_eq!(entries, engine.journal_len(), "{view}");
        let delta = engine.state_for(PEOPLE[index], entries, table);
        assert_eq!(delta["journal"]["entries"], json!([]));
        let score = view["score"].as_array().cloned().unwrap_or_default();
        let points: u64 = score.iter().filter_map(Value::as_u64).sum();
        let rounds = view["rounds"].as_array().map_or(0, |rounds| {
            rounds
                .iter()
                .filter(|round| round["aborted"] == false)
                .count()
        });
        assert_eq!(points, 2 * rounds as u64, "{view}");
        let own: Vec<String> = view["board"]["premoves"]
            .as_array()
            .map(|list| {
                list.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
        if view["you"].is_null() {
            assert!(own.is_empty(), "a spectator never sees a premove: {view}");
        }
        premoves[index] = own;
    }
    for (index, view) in views.iter().enumerate() {
        let text = view["board"]["premoves"].to_string();
        for (other, list) in premoves.iter().enumerate() {
            if other == index {
                continue;
            }
            for uci in list {
                let own = premoves[index].contains(uci);
                assert!(
                    own || !text.contains(uci.as_str()),
                    "{uci} leaked to viewer {index}"
                );
            }
        }
    }
}

fn check_connect4(view: &Value) {
    let Some(grid) = view["board"]["grid"].as_array() else {
        return;
    };
    let mut counts = [0usize, 0];
    for column in grid {
        let cells = column.as_array().cloned().unwrap_or_default();
        let mut seen_empty = false;
        for cell in cells {
            match cell.as_u64() {
                Some(seat) => {
                    assert!(!seen_empty, "a disc floats above an empty cell: {view}");
                    counts[usize::try_from(seat).unwrap_or(0)] += 1;
                }
                None => seen_empty = true,
            }
        }
    }
    assert!(counts[0].abs_diff(counts[1]) <= 1, "{view}");
    assert_eq!(
        counts[0] + counts[1],
        view["board"]["moves"].as_u64().unwrap_or(0) as usize
    );
}

fn check_chess(view: &Value) {
    let Some(fen) = view["board"]["fen"].as_str() else {
        return;
    };
    let position = Position::from_fen(fen).unwrap_or_else(|error| panic!("{fen}: {error:?}"));
    assert_eq!(position.fen(), fen);
    let legal = view["board"]["legal"].as_array().map_or(0, Vec::len);
    if legal > 0 {
        assert_eq!(legal, position.legal_moves().len(), "{fen}");
    }
    if let Some(entries) = view["journal"]["entries"].as_array() {
        if let Some(last) = entries.last() {
            assert_eq!(last["fen"], fen, "the journal ends on the board");
        }
    }
}

#[derive(Default)]
struct Coverage {
    moves: usize,
    finished: usize,
}

fn run(activity: &str, seed: u64, steps: usize, coverage: &mut Coverage) {
    let mut world = World::new(seed);
    let mut engine = create(activity, &json!({})).expect("a native game");
    let mut premoves: [Vec<String>; 3] = [Vec::new(), Vec::new(), Vec::new()];
    for _ in 0..steps {
        let roll = world.rng.gen_range(0..100);
        if roll < 3 {
            world.shuffle_roster();
            let table = world.table();
            engine.roster(&table);
        } else if roll < 10 {
            world.now += Duration::from_millis(world.rng.gen_range(0..40_000));
            let table = world.table();
            engine.tick(&table);
        } else {
            let user = PEOPLE[world.rng.gen_range(0..PEOPLE.len())];
            let table = world.table();
            let view = engine.state_for(user, 0, &table);
            let action = if activity == CHESS_ACTIVITY {
                chess_action(&mut world.rng, &view)
            } else {
                connect4_action(&mut world.rng, &view)
            };
            let before: Vec<Value> = PEOPLE
                .iter()
                .map(|viewer| engine.state_for(*viewer, 0, &table))
                .collect();
            if engine.apply(user, &action, &table).is_err() {
                let after: Vec<Value> = PEOPLE
                    .iter()
                    .map(|viewer| engine.state_for(*viewer, 0, &table))
                    .collect();
                assert_eq!(before, after, "a refused {action} changed the game");
            }
        }
        let table = world.table();
        check_views(engine.as_ref(), &table, &mut premoves);
        let view = engine.state_for(ALICE, 0, &table);
        coverage.moves = coverage.moves.max(engine.journal_len());
        if view["phase"] == "match_over" {
            coverage.finished += 1;
        }
        if activity == CHESS_ACTIVITY {
            check_chess(&view);
        } else {
            check_connect4(&view);
        }
    }
}

#[test]
fn random_connect_four_actions_never_break_the_game() {
    let mut coverage = Coverage::default();
    for seed in 0..24 {
        run(CONNECT4_ACTIVITY, seed, 600, &mut coverage);
    }
    assert!(coverage.moves >= 20, "games were played");
    assert!(coverage.finished > 0, "matches were finished");
}

#[test]
fn random_chess_actions_never_break_the_game() {
    let mut coverage = Coverage::default();
    for seed in 0..12 {
        run(CHESS_ACTIVITY, 1_000 + seed, 500, &mut coverage);
    }
    assert!(coverage.moves >= 20, "games were played");
    assert!(coverage.finished > 0, "matches were finished");
}
