use super::codenames::Codenames;
use super::gartic::Gartic;
use super::petitbac::PetitBac;
use super::{GameEffect, GameEngine, Member, Table};
use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};
use rcord_proto::ids::UserId;
use serde_json::{json, Value};
use std::time::{Duration, Instant};

const PEOPLE: [UserId; 6] = [
    UserId::from_u64(21),
    UserId::from_u64(22),
    UserId::from_u64(23),
    UserId::from_u64(24),
    UserId::from_u64(25),
    UserId::from_u64(26),
];

struct World {
    rng: StdRng,
    now: Instant,
    wall: i64,
    members: Vec<Member>,
}

impl World {
    fn new(seed: u64, players: usize) -> Self {
        Self {
            rng: StdRng::seed_from_u64(seed),
            now: Instant::now(),
            wall: 1_796_569_000_000,
            members: PEOPLE
                .iter()
                .enumerate()
                .map(|(index, user_id)| Member {
                    user_id: *user_id,
                    player: index < players,
                    connected: true,
                })
                .collect(),
        }
    }

    fn table(&self) -> Table {
        Table {
            host_id: PEOPLE[0],
            members: self.members.clone(),
            now: self.now,
            wall_ms: self.wall,
            coin: false,
        }
    }

    fn wait(&mut self) {
        let step = self.rng.gen_range(0..40_000u64);
        self.now += Duration::from_millis(step);
        self.wall += i64::try_from(step).unwrap_or(0);
    }

    fn flicker(&mut self) {
        let index = self.rng.gen_range(1..self.members.len());
        let member = &mut self.members[index];
        member.connected = !member.connected;
    }

    fn someone(&mut self) -> UserId {
        PEOPLE[self.rng.gen_range(0..PEOPLE.len())]
    }
}

fn views(engine: &dyn GameEngine, table: &Table) -> Vec<Value> {
    PEOPLE
        .iter()
        .map(|viewer| engine.state_for(*viewer, 0, table))
        .collect()
}

fn drive(
    seed: u64,
    steps: usize,
    players: usize,
    engine: &mut dyn GameEngine,
    mut action: impl FnMut(&mut World, &dyn GameEngine, &Table) -> Value,
    mut check: impl FnMut(&dyn GameEngine, &Table),
) -> usize {
    let mut world = World::new(seed, players);
    let mut finished = 0;
    for _ in 0..steps {
        let roll = world.rng.gen_range(0..100);
        let effects = if roll < 2 {
            world.flicker();
            engine.roster(&world.table())
        } else if roll < 10 {
            world.wait();
            engine.tick(&world.table())
        } else {
            let table = world.table();
            let user = if world.rng.gen_bool(0.2) {
                PEOPLE[0]
            } else {
                world.someone()
            };
            let chosen = action(&mut world, engine, &table);
            let before = views(engine, &table);
            match engine.apply(user, &chosen, &table) {
                Ok(effects) => effects,
                Err(_) => {
                    assert_eq!(
                        before,
                        views(engine, &table),
                        "a refused {chosen} changed the game"
                    );
                    Vec::new()
                }
            }
        };
        if effects
            .iter()
            .any(|effect| matches!(effect, GameEffect::Concluded(_)))
        {
            finished += 1;
        }
        let table = world.table();
        for viewer in PEOPLE {
            let full = engine.state_for(viewer, 0, &table);
            let entries = full["journal"]["entries"]
                .as_array()
                .cloned()
                .unwrap_or_default();
            assert_eq!(entries.len(), engine.journal_len_for(viewer));
            let cut = entries.len() / 2;
            let delta = engine.delta_for(viewer, cut, &table);
            if delta.get("delta").is_some() {
                assert_eq!(
                    delta["journal"]["entries"],
                    Value::from(entries[cut..].to_vec())
                );
            }
        }
        check(engine, &table);
    }
    finished
}

fn codenames_action(world: &mut World, engine: &dyn GameEngine, table: &Table) -> Value {
    let rng = &mut world.rng;
    let view = engine.state_for(PEOPLE[0], 0, table);
    let card = rng.gen_range(0..26);
    let grid_word = view["board"]["cards"][rng.gen_range(0..25)]["word"]
        .as_str()
        .unwrap_or("arbre")
        .to_string();
    match rng.gen_range(0..14) {
        0 => json!({ "type": "start" }),
        1 => json!({ "type": "balance" }),
        2 => json!({ "type": "shuffle" }),
        3 => json!({
            "type": "seat",
            "team": (["red", "blue"][rng.gen_range(0..2)]),
            "role": (["spymaster", "agent"][rng.gen_range(0..2)]),
        }),
        4 => json!({ "type": "clue", "word": grid_word, "number": rng.gen_range(0..12) }),
        5 => {
            json!({ "type": "clue", "word": "Hurluberlu", "number": (if rng.gen_bool(0.5) { json!("inf") } else { json!(rng.gen_range(0..10)) }) })
        }
        6 | 7 => json!({ "type": "reveal", "card": card }),
        8 => json!({ "type": "pick", "card": card }),
        9 => json!({ "type": "pass" }),
        10 => {
            json!({ "type": "configure", "options": { "timer_s": ([0, 60, 90, 120, 45][rng.gen_range(0..5)]), "coop_turns": rng.gen_range(4..14) } })
        }
        11 => json!({ "type": "rematch" }),
        12 => json!({ "type": "lobby" }),
        _ => json!({ "type": "stop" }),
    }
}

fn check_codenames(engine: &dyn GameEngine, table: &Table) {
    let views = views(engine, table);
    for view in &views {
        let board = &view["board"];
        let Some(cards) = board["cards"].as_array() else {
            continue;
        };
        assert_eq!(cards.len(), 25);
        let spymaster = view["you"]["role"] == "spymaster" && board["mode"] == "versus";
        let over = view["phase"] == "match_over";
        let key = board["key"].as_bool().unwrap_or(false);
        assert_eq!(key, over || spymaster, "{view}");
        for card in cards {
            let hidden = !card["revealed"].as_bool().unwrap_or(false);
            if hidden && !key {
                assert!(card["color"].is_null(), "a hidden colour leaked: {view}");
            }
        }
        let seats = view["seats"].as_array().cloned().unwrap_or_default();
        for team in ["red", "blue"] {
            let leaders = seats
                .iter()
                .filter(|seat| seat["team"] == team && seat["role"] == "spymaster")
                .count();
            assert!(leaders <= 1, "{view}");
        }
    }
}

#[test]
fn random_codenames_actions_never_leak_the_key() {
    let mut finished = 0;
    for seed in 0..12 {
        let players = 1 + usize::try_from(seed % 6).unwrap_or(0);
        let mut game = Codenames::seeded(&json!({}), seed);
        finished += drive(
            seed,
            900,
            players,
            &mut game,
            codenames_action,
            check_codenames,
        );
    }
    assert!(finished > 0, "games were finished");
}

fn marker(user: UserId, serial: u32) -> String {
    format!("phrase{user}x{serial}")
}

fn gartic_action(world: &mut World) -> Value {
    let rng = &mut world.rng;
    match rng.gen_range(0..16) {
        0 => json!({ "type": "start" }),
        1..=4 => json!({ "type": "done", "done": rng.gen_bool(0.85) }),
        5..=8 => {
            let x = rng.gen_range(-20..1700);
            let y = rng.gen_range(-20..950);
            json!({ "type": "draw", "ops": [{
                "kind": "stroke",
                "id": format!("s{}", rng.gen_range(0..50)),
                "tool": "pen",
                "color": "#1f2937",
                "width": rng.gen_range(1..60),
                "points": [[x, y], [x / 2, y / 2]],
                "done": true,
            }] })
        }
        9 => {
            json!({ "type": "album", "move": (["next", "prev", "notebook", "auto", "finish", "jump"][rng.gen_range(0..6)]) })
        }
        10 => {
            json!({ "type": "react", "page": rng.gen_range(0..6), "reaction": (["rire", "coeur", "boom"][rng.gen_range(0..3)]) })
        }
        11 => {
            json!({ "type": "configure", "options": { "pace": (["classic", "express", "custom"][rng.gen_range(0..3)]), "write_s": ([20, 30, 25][rng.gen_range(0..3)]), "draw_s": 60 } })
        }
        12 => json!({ "type": "lobby" }),
        13 => json!({ "type": "stop" }),
        _ => json!({ "type": "write", "text": "" }),
    }
}

#[test]
fn random_gartic_actions_keep_every_notebook_sealed() {
    let mut finished = 0;
    for seed in 0..10 {
        let players = 1 + usize::try_from(seed % 6).unwrap_or(0);
        let mut game = Gartic::seeded(&json!({ "pace": "express" }), seed);
        let mut serial = 0u32;
        let mut world_rng = StdRng::seed_from_u64(seed ^ 0xabc);
        finished += drive(
            seed,
            900,
            players,
            &mut game,
            |world, _, _| {
                if world.rng.gen_bool(0.25) {
                    serial += 1;
                    let user = PEOPLE[world_rng.gen_range(0..PEOPLE.len())];
                    return json!({ "type": "write", "text": marker(user, serial) });
                }
                gartic_action(world)
            },
            |engine, table| {
                for viewer in PEOPLE {
                    let view = engine.state_for(viewer, 0, table);
                    if view["phase"] != "playing" {
                        continue;
                    }
                    let text = view.to_string();
                    let allowed: Vec<String> = [
                        &view["play"]["prompt"]["text"],
                        &view["play"]["draft"]["text"],
                    ]
                    .iter()
                    .filter_map(|value| value.as_str().map(str::to_string))
                    .collect();
                    for (index, _) in text.match_indices("phrase") {
                        let found: String = text[index..]
                            .chars()
                            .take_while(|letter| letter.is_alphanumeric())
                            .collect();
                        assert!(
                            allowed.iter().any(|known| known.contains(&found)),
                            "{viewer} reads a page that is not in hand: {found}"
                        );
                    }
                }
            },
        );
    }
    assert!(finished > 0, "albums were closed");
}

fn petitbac_action(world: &mut World, engine: &dyn GameEngine, table: &Table) -> Value {
    let letter = engine.state_for(PEOPLE[0], 0, table)["round"]["letter"]
        .as_str()
        .unwrap_or("A")
        .to_string();
    let rng = &mut world.rng;
    match rng.gen_range(0..14) {
        0 => json!({ "type": "start" }),
        1..=5 => json!({
            "type": "answer",
            "category": rng.gen_range(0..8),
            "text": format!("{letter}{}", ["mot", "ami", "or", ""][rng.gen_range(0..4)]),
        }),
        6 => {
            json!({ "type": "answer", "texts": vec![format!("{letter}ravo"); rng.gen_range(0..9)] })
        }
        7 => json!({ "type": "bac" }),
        8 => {
            json!({ "type": "contest", "category": rng.gen_range(0..8), "user_id": PEOPLE[rng.gen_range(0..PEOPLE.len())] })
        }
        9 => json!({ "type": "vote", "contest": rng.gen_range(0..3), "keep": rng.gen_bool(0.5) }),
        10 => json!({ "type": "next" }),
        11 => json!({ "type": "rematch" }),
        12 => {
            json!({ "type": "configure", "options": { "rounds": rng.gen_range(2..10), "timer_s": ([60, 75, 90, 30][rng.gen_range(0..4)]) } })
        }
        _ => json!({ "type": "lobby" }),
    }
}

fn check_petitbac(engine: &dyn GameEngine, table: &Table) {
    for viewer in PEOPLE {
        let view = engine.state_for(viewer, 0, table);
        let round = &view["round"];
        if round.is_null() {
            continue;
        }
        if round["stage"] != "review" && view["phase"] == "playing" {
            assert!(
                round["answers"].is_null(),
                "answers leak before the review: {view}"
            );
        }
        for row in round["answers"].as_array().cloned().unwrap_or_default() {
            for points in row["points"].as_array().cloned().unwrap_or_default() {
                assert!(
                    [0, 5, 10].contains(&points.as_u64().unwrap_or(99)),
                    "{view}"
                );
            }
        }
        let history = view["history"].as_array().cloned().unwrap_or_default();
        for entry in view["ranking"].as_array().cloned().unwrap_or_default() {
            let user = entry["user_id"].clone();
            let key = user
                .as_str()
                .map(str::to_string)
                .unwrap_or_else(|| user.to_string());
            let summed: u64 = history
                .iter()
                .map(|record| record["points"][&key].as_u64().unwrap_or(0))
                .sum();
            assert_eq!(entry["score"].as_u64(), Some(summed), "{view}");
        }
    }
}

#[test]
fn random_petitbac_actions_keep_grids_private_and_totals_exact() {
    let mut finished = 0;
    for seed in 0..12 {
        let players = 1 + usize::try_from(seed % 6).unwrap_or(0);
        let mut game = PetitBac::seeded(&json!({ "rounds": 3, "timer_s": 60 }), seed);
        finished += drive(
            seed,
            900,
            players,
            &mut game,
            petitbac_action,
            check_petitbac,
        );
    }
    assert!(finished > 0, "games were finished");
}
