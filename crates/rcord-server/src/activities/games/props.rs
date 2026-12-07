use super::bots::{connect4_ai, house_chess, BotAnswer, BotJob, BotRequest, Limits};
use super::chess::board::{square_name, Position};
use super::{create, GameEffect, GameEngine, Member, Table};
use rand::rngs::StdRng;
use rand::seq::SliceRandom;
use rand::{Rng, SeedableRng};
use rcord_proto::activity::{CHESS_ACTIVITY, CONNECT4_ACTIVITY, SKETCH_ACTIVITY, TRIVIA_ACTIVITY};
use rcord_proto::ids::UserId;
use serde_json::{json, Value};
use std::sync::atomic::AtomicBool;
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
    answers: usize,
}

fn requested(effects: &[GameEffect]) -> Option<BotRequest> {
    effects.iter().find_map(|effect| match effect {
        GameEffect::Think(request) => Some(request.clone()),
        _ => None,
    })
}

fn bot_reply(rng: &mut StdRng, request: &BotRequest) -> BotAnswer {
    let cancel = AtomicBool::new(false);
    let limits = Limits {
        nodes: 4_000,
        deadline: None,
        cancel: &cancel,
    };
    let roll = rng.gen_range(0..10);
    match &request.job {
        _ if roll == 0 => BotAnswer::Failed,
        BotJob::Connect4 { .. } if roll == 1 => BotAnswer::Column(rng.gen_range(0..12)),
        BotJob::ChessMove { .. } if roll == 1 => {
            BotAnswer::Move(format!("{}{}", random_square(rng), random_square(rng)))
        }
        BotJob::ChessMove { fen, .. } => {
            house_chess::choose_fen(fen, house_chess::NOVICE, request.seed, &limits)
                .map_or(BotAnswer::Failed, BotAnswer::Move)
        }
        BotJob::ChessDraw { .. } => BotAnswer::Draw(rng.gen_bool(0.5)),
        BotJob::Connect4 {
            cells, seat, bot, ..
        } => connect4_ai::choose(cells, *seat, *bot, request.seed, &limits)
            .map_or(BotAnswer::Failed, BotAnswer::Column),
        BotJob::Poker { view, level, .. } => BotAnswer::Poker(
            crate::activities::games::poker::ai::decide(view, *level, request.seed),
        ),
    }
}

fn with_bot(mut action: Value, bot: Option<&str>) -> Value {
    if let (Some(level), Some(options)) = (
        bot,
        action.get_mut("options").and_then(Value::as_object_mut),
    ) {
        options.insert("bot".into(), Value::from(level));
    }
    action
}

fn run(activity: &str, seed: u64, steps: usize, bot: Option<&str>, coverage: &mut Coverage) {
    let mut world = World::new(seed);
    let mut engine =
        create(activity, &json!({}), super::bots::Engines::default()).expect("a native game");
    let mut premoves: [Vec<String>; 3] = [Vec::new(), Vec::new(), Vec::new()];
    let mut pending: Option<BotRequest> = None;
    if let Some(level) = bot {
        let table = world.table();
        engine
            .apply(
                ALICE,
                &json!({ "type": "configure", "options": { "bot": level } }),
                &table,
            )
            .expect("a bot level");
    }
    for _ in 0..steps {
        let roll = world.rng.gen_range(0..100);
        let effects = if roll < 3 {
            world.shuffle_roster();
            let table = world.table();
            engine.roster(&table)
        } else if roll < 10 {
            world.now += Duration::from_millis(world.rng.gen_range(0..40_000));
            let table = world.table();
            engine.tick(&table)
        } else if roll < 40 && pending.is_some() {
            let request = pending.take().expect("a pending request");
            let answer = bot_reply(&mut world.rng, &request);
            let token = if world.rng.gen_bool(0.1) {
                request.token.wrapping_add(7)
            } else {
                request.token
            };
            coverage.answers += 1;
            let table = world.table();
            engine.bot_answer(token, answer, &table)
        } else {
            let user = PEOPLE[world.rng.gen_range(0..PEOPLE.len())];
            let table = world.table();
            let view = engine.state_for(user, 0, &table);
            let action = with_bot(
                if activity == CHESS_ACTIVITY {
                    chess_action(&mut world.rng, &view)
                } else {
                    connect4_action(&mut world.rng, &view)
                },
                bot,
            );
            let before: Vec<Value> = PEOPLE
                .iter()
                .map(|viewer| engine.state_for(*viewer, 0, &table))
                .collect();
            match engine.apply(user, &action, &table) {
                Ok(effects) => effects,
                Err(_) => {
                    let after: Vec<Value> = PEOPLE
                        .iter()
                        .map(|viewer| engine.state_for(*viewer, 0, &table))
                        .collect();
                    assert_eq!(before, after, "a refused {action} changed the game");
                    Vec::new()
                }
            }
        };
        if let Some(request) = requested(&effects) {
            pending = Some(request);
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
        run(CONNECT4_ACTIVITY, seed, 600, None, &mut coverage);
    }
    assert!(coverage.moves >= 20, "games were played");
    assert!(coverage.finished > 0, "matches were finished");
}

#[test]
fn random_chess_actions_never_break_the_game() {
    let mut coverage = Coverage::default();
    for seed in 0..12 {
        run(CHESS_ACTIVITY, 1_000 + seed, 500, None, &mut coverage);
    }
    assert!(coverage.moves >= 20, "games were played");
    assert!(coverage.finished > 0, "matches were finished");
}

#[test]
fn random_answers_from_a_connect_four_bot_never_break_the_game() {
    let mut coverage = Coverage::default();
    for (index, level) in ["easy", "medium", "hard", "master"].iter().enumerate() {
        for seed in 0..4 {
            run(
                CONNECT4_ACTIVITY,
                2_000 + 10 * index as u64 + seed,
                400,
                Some(level),
                &mut coverage,
            );
        }
    }
    assert!(coverage.answers >= 50, "the bot was asked to play");
    assert!(coverage.moves >= 10, "games were played");
}

#[test]
fn random_answers_from_a_chess_bot_never_break_the_game() {
    let mut coverage = Coverage::default();
    for (index, level) in ["400", "800"].iter().enumerate() {
        for seed in 0..5 {
            run(
                CHESS_ACTIVITY,
                3_000 + 10 * index as u64 + seed,
                300,
                Some(level),
                &mut coverage,
            );
        }
    }
    assert!(coverage.answers >= 50, "the bot was asked to play");
    assert!(coverage.moves >= 10, "games were played");
}

const SKETCH_WORDS: [&str; 4] = ["zorglub", "kwyjibo", "flibustier", "gloubiboulga"];

fn check_shared(engine: &dyn GameEngine, table: &Table) -> Vec<Value> {
    let views: Vec<Value> = PEOPLE
        .iter()
        .map(|viewer| engine.state_for(*viewer, 0, table))
        .collect();
    for (index, view) in views.iter().enumerate() {
        let phase = view["phase"].as_str().unwrap_or_default();
        assert!(
            ["lobby", "playing", "match_over"].contains(&phase),
            "{view}"
        );
        let entries = view["journal"]["entries"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        assert_eq!(entries.len(), engine.journal_len(), "{view}");
        let cut = entries.len() / 2;
        let delta = engine.delta_for(PEOPLE[index], cut, table);
        assert_eq!(
            delta["journal"]["entries"],
            Value::from(entries[cut..].to_vec()),
            "{view}"
        );
        assert_eq!(delta["journal"]["round"], view["journal"]["round"]);
    }
    views
}

fn sketch_word(engine: &dyn GameEngine, table: &Table) -> Option<String> {
    let drawer = engine.state_for(ALICE, 0, table)["board"]["turn"]["drawer"].as_u64()?;
    engine.state_for(UserId::from_u64(drawer), 0, table)["board"]["turn"]["word"]
        .as_str()
        .map(str::to_string)
}

fn sketch_op(rng: &mut StdRng) -> Value {
    let id = ["a", "b", "c", "d", "bad id"][rng.gen_range(0..5)];
    match rng.gen_range(0..10) {
        0 => json!({ "kind": "remove", "id": id }),
        1 => json!({ "kind": "restore", "id": id }),
        2 => json!({ "kind": "clear" }),
        3 => {
            json!({ "kind": "background", "color": (["#ffeedd", "#000000", "rouge"][rng.gen_range(0..3)]) })
        }
        4 => {
            json!({ "kind": "text", "id": id, "color": "#000000", "size": 12, "at": [1, 1], "text": "zorglub" })
        }
        _ => {
            let count = rng.gen_range(0..300);
            let points: Vec<[i32; 2]> = (0..count)
                .map(|_| [rng.gen_range(-10..1_610), rng.gen_range(-10..910)])
                .collect();
            json!({ "kind": "stroke", "id": id, "tool": (["pen", "eraser", "laser"][rng.gen_range(0..3)]), "color": "#223344", "width": rng.gen_range(0..40), "points": points, "done": rng.gen_bool(0.5) })
        }
    }
}

fn sketch_action(rng: &mut StdRng, word: Option<&str>) -> Value {
    let word = word.unwrap_or("zorglub");
    match rng.gen_range(0..30) {
        0 => json!({ "type": "start" }),
        1 => json!({ "type": "rematch" }),
        2 => json!({ "type": "lobby" }),
        3 => json!({ "type": "stop" }),
        4 => json!({ "type": "next" }),
        5 => json!({ "type": "finish" }),
        6 => json!({
            "type": "configure",
            "options": {
                "rounds": rng.gen_range(1..7),
                "draw_s": ([30, 60, 75, 90][rng.gen_range(0..4)]),
                "hints": rng.gen_range(0..5),
                "pack": (["general", "animaux", "inconnu"][rng.gen_range(0..3)]),
                "custom_only": rng.gen_bool(0.9),
                "solo_s": ([0, 45, 60, 90][rng.gen_range(0..4)]),
                "gallery": rng.gen_bool(0.5)
            }
        }),
        7 => {
            json!({ "type": "words", "words": (if rng.gen_bool(0.8) { SKETCH_WORDS.join(", ") } else { "<b>x</b>".to_string() }) })
        }
        8..=10 => json!({ "type": "choose", "index": rng.gen_range(0..4) }),
        11..=18 => {
            let ops: Vec<Value> = (0..rng.gen_range(1..5)).map(|_| sketch_op(rng)).collect();
            json!({ "type": "draw", "ops": ops })
        }
        19 => json!({ "type": "vote", "up": rng.gen_bool(0.5) }),
        _ => {
            let mut near: Vec<char> = word.chars().collect();
            let last = near.len().saturating_sub(1);
            if let Some(letter) = near.get_mut(last) {
                *letter = if *letter == 'q' { 'w' } else { 'q' };
            }
            let text = match rng.gen_range(0..6) {
                0 => word.to_uppercase(),
                1 => near.into_iter().collect(),
                2 => format!("le {word}"),
                3 => "bonjour".to_string(),
                4 => " ".to_string(),
                _ => "x".repeat(120),
            };
            json!({ "type": "guess", "text": text })
        }
    }
}

fn check_sketch(views: &[Value], word: Option<&str>) {
    for (index, view) in views.iter().enumerate() {
        let knows = !view["board"]["turn"]["word"].is_null();
        let entries = view["journal"]["entries"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        for entry in &entries {
            match entry["t"].as_str() {
                Some("close") => assert_eq!(entry["user"], json!(PEOPLE[index]), "{view}"),
                Some("finders") => assert!(knows, "{view}"),
                _ => {}
            }
        }
        if let (Some(word), false) = (word, knows) {
            assert!(!view.to_string().contains(word), "{word} leaked: {view}");
        }
        let mask = view["board"]["turn"]["mask"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        let shown = mask.iter().filter(|cell| !cell.is_null()).count();
        if let (Some(word), false) = (word, knows) {
            let letters = word.chars().filter(|letter| letter.is_alphabetic()).count();
            assert!(shown <= letters / 2, "{view}");
        }
    }
}

fn trivia_action(rng: &mut StdRng) -> Value {
    match rng.gen_range(0..24) {
        0 => json!({ "type": "start" }),
        1 => json!({ "type": "rematch" }),
        2 => json!({ "type": "review" }),
        3 => json!({ "type": "lobby" }),
        4 => json!({ "type": "stop" }),
        5 => json!({ "type": "import_clear" }),
        6 => json!({
            "type": "configure",
            "options": {
                "count": ([5, 10, 3][rng.gen_range(0..3)]),
                "answer_s": ([15, 20, 30][rng.gen_range(0..3)]),
                "categories": (if rng.gen_bool(0.5) { json!(["sports", "arts"]) } else { json!([]) }),
                "source": (["bank", "import"][rng.gen_range(0..2)]),
                "review": rng.gen_bool(0.8)
            }
        }),
        7..=10 => json!({ "type": "next" }),
        11 => json!({ "type": "answer", "choice": "A" }),
        _ => json!({ "type": "answer", "choice": rng.gen_range(0..5) }),
    }
}

fn quiz_source(rng: &mut StdRng) -> String {
    if rng.gen_bool(0.2) {
        return r#"{"questions":[{"question":"<b>?</b>","choices":["a","b","c","d"],"answer":0}]}"#
            .to_string();
    }
    let questions: Vec<Value> = (0..rng.gen_range(1..6))
        .map(|index| json!({ "question": format!("Question {index} ?"), "choices": ["Un", "Deux", "Trois", "Quatre"], "answer": rng.gen_range(0..4), "explanation": "Parce que.", "source": "Atlas" }))
        .collect();
    json!({ "title": "Maison", "questions": questions }).to_string()
}

fn check_trivia(views: &[Value]) {
    for view in views {
        let open = view["phase"] == "playing" && view["board"]["stage"] == "question";
        if open {
            assert!(view["board"]["question"]["reveal"].is_null(), "{view}");
            let text = view["board"]["question"].to_string();
            assert!(!text.contains("\"explanation\""), "{view}");
            assert!(!text.contains("\"counts\""), "{view}");
        }
        let answered = view["board"]["question"]["answered"].as_u64().unwrap_or(0);
        let players = view["board"]["ranking"].as_array().map_or(0, Vec::len) as u64;
        assert!(answered <= players.max(1) + 2, "{view}");
    }
}

fn run_party(activity: &str, seed: u64, steps: usize, coverage: &mut Coverage) {
    let mut world = World::new(seed);
    let mut engine =
        create(activity, &json!({}), super::bots::Engines::default()).expect("a native game");
    {
        let table = world.table();
        if activity == SKETCH_ACTIVITY {
            engine
                .apply(
                    ALICE,
                    &json!({ "type": "configure", "options": { "custom_only": true } }),
                    &table,
                )
                .expect("custom words only");
            engine
                .apply(
                    ALICE,
                    &json!({ "type": "words", "words": SKETCH_WORDS.join(", ") }),
                    &table,
                )
                .expect("custom words");
        }
    }
    for _ in 0..steps {
        let roll = world.rng.gen_range(0..100);
        if roll < 3 {
            world.shuffle_roster();
            let table = world.table();
            engine.roster(&table);
        } else if roll < 12 {
            world.now += Duration::from_millis(world.rng.gen_range(0..30_000));
            let table = world.table();
            engine.tick(&table);
        } else {
            let user = PEOPLE[world.rng.gen_range(0..PEOPLE.len())];
            let table = world.table();
            let before: Vec<Value> = PEOPLE
                .iter()
                .map(|viewer| engine.state_for(*viewer, 0, &table))
                .collect();
            let outcome = if activity == TRIVIA_ACTIVITY && world.rng.gen_range(0..20) == 0 {
                let raw = quiz_source(&mut world.rng);
                engine.import(user, &raw, &table)
            } else {
                let action = if activity == SKETCH_ACTIVITY {
                    let word = sketch_word(engine.as_ref(), &table);
                    sketch_action(&mut world.rng, word.as_deref())
                } else {
                    trivia_action(&mut world.rng)
                };
                engine.apply(user, &action, &table)
            };
            if outcome.is_err() {
                let after: Vec<Value> = PEOPLE
                    .iter()
                    .map(|viewer| engine.state_for(*viewer, 0, &table))
                    .collect();
                assert_eq!(before, after, "a refused action changed the game");
            }
        }
        let table = world.table();
        let views = check_shared(engine.as_ref(), &table);
        coverage.moves = coverage.moves.max(engine.journal_len());
        if views[0]["phase"] == "match_over" {
            coverage.finished += 1;
        }
        if activity == SKETCH_ACTIVITY {
            let word = sketch_word(engine.as_ref(), &table);
            check_sketch(&views, word.as_deref());
        } else {
            check_trivia(&views);
        }
    }
}

#[test]
fn random_sketch_actions_never_leak_the_word() {
    let mut coverage = Coverage::default();
    for seed in 0..16 {
        run_party(SKETCH_ACTIVITY, 4_000 + seed, 700, &mut coverage);
    }
    assert!(coverage.moves >= 5, "strokes were drawn");
    assert!(coverage.finished > 0, "games were finished");
}

#[test]
fn random_quiz_actions_never_leak_the_answer() {
    let mut coverage = Coverage::default();
    for seed in 0..16 {
        run_party(TRIVIA_ACTIVITY, 5_000 + seed, 700, &mut coverage);
    }
    assert!(coverage.finished > 0, "quizzes were finished");
}
