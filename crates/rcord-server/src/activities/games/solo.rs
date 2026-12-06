use super::bots::stockfish::EloRange;
use super::bots::{house_chess, BotAnswer, BotJob, BotRequest, Engines, Limits};
use super::chess::{self, Chess};
use super::connect4::Connect4;
use super::duel::{Duel, BOT_USER, ENGINE_FAILURE, THINK_WATCHDOG};
use super::{GameEffect, GameEngine, Member, Table};
use rcord_proto::activity::{ActivityPhase, GameError};
use rcord_proto::ids::UserId;
use serde_json::{json, Value};
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

const ALICE: UserId = UserId::from_u64(1);
const BOB: UserId = UserId::from_u64(2);

fn table(now: Instant, members: &[(UserId, bool)]) -> Table {
    Table {
        host_id: ALICE,
        members: members
            .iter()
            .map(|(user_id, player)| Member {
                user_id: *user_id,
                player: *player,
                connected: true,
            })
            .collect(),
        now,
        wall_ms: 1_796_569_000_000,
        coin: false,
    }
}

fn alone(now: Instant) -> Table {
    table(now, &[(ALICE, true)])
}

fn think(effects: &[GameEffect]) -> Option<BotRequest> {
    effects.iter().find_map(|effect| match effect {
        GameEffect::Think(request) => Some(request.clone()),
        _ => None,
    })
}

fn house_answer(request: &BotRequest) -> BotAnswer {
    let cancel = AtomicBool::new(false);
    let limits = Limits {
        nodes: 20_000,
        deadline: None,
        cancel: &cancel,
    };
    match &request.job {
        BotJob::ChessMove {
            fen,
            bot: super::bots::ChessBot::House(elo),
            ..
        } => BotAnswer::Move(
            house_chess::choose_fen(fen, *elo, request.seed, &limits).expect("move"),
        ),
        BotJob::Connect4 {
            cells, seat, bot, ..
        } => BotAnswer::Column(
            super::bots::connect4_ai::choose(cells, *seat, *bot, request.seed, &limits)
                .expect("column"),
        ),
        other => panic!("unexpected job {other:?}"),
    }
}

fn chess_solo(options: Value, engines: Engines, now: Instant) -> (Duel<Chess>, Vec<GameEffect>) {
    let mut duel = Duel::<Chess>::new(&json!({}), engines);
    let at = alone(now);
    duel.apply(
        ALICE,
        &json!({ "type": "configure", "options": options }),
        &at,
    )
    .expect("configure");
    let effects = duel
        .apply(ALICE, &json!({ "type": "start" }), &at)
        .expect("start");
    (duel, effects)
}

fn board(duel: &Duel<Chess>, viewer: UserId, now: Instant) -> Value {
    duel.state_for(viewer, 0, &alone(now))
}

#[test]
fn a_solo_chess_game_starts_alone_and_the_house_bot_answers_each_move() {
    let start = Instant::now();
    let (mut duel, effects) = chess_solo(
        json!({ "opening": "host", "bot": "800", "rules": { "base_s": 300 } }),
        Engines::default(),
        start,
    );
    assert!(effects.contains(&GameEffect::Phase(ActivityPhase::Playing)));
    assert_eq!(think(&effects), None);
    let view = board(&duel, ALICE, start);
    assert_eq!(view["seats"], json!([ALICE, BOT_USER]));
    assert_eq!(view["bot"]["label"], "Bot rcord (800 Elo)");
    assert_eq!(view["you"], 0);
    let at = alone(start + Duration::from_secs(1));
    let moved = duel
        .apply(ALICE, &json!({ "type": "move", "uci": "e2e4" }), &at)
        .expect("move");
    let request = think(&moved).expect("the bot thinks");
    assert!(matches!(request.job, BotJob::ChessMove { .. }));
    assert_eq!(duel.thinking(), Some(request.token));
    let answer = house_answer(&request);
    let replied = duel.bot_answer(
        request.token,
        answer,
        &alone(start + Duration::from_secs(2)),
    );
    assert!(replied.contains(&GameEffect::Public));
    let view = board(&duel, ALICE, start + Duration::from_secs(2));
    assert_eq!(view["board"]["plies"], 2);
    assert_eq!(duel.thinking(), None);
    assert_eq!(view["thinking"], false);
}

#[test]
fn the_bot_opens_as_white_and_stale_answers_are_dropped() {
    let start = Instant::now();
    let (mut duel, effects) = chess_solo(
        json!({ "opening": "guest", "bot": "400", "rules": { "base_s": 0 } }),
        Engines::default(),
        start,
    );
    let request = think(&effects).expect("the bot moves first");
    let stale = duel.bot_answer(
        request.token + 7,
        BotAnswer::Move("e2e4".into()),
        &alone(start),
    );
    assert!(stale.is_empty());
    assert_eq!(
        duel.apply(
            ALICE,
            &json!({ "type": "move", "uci": "e7e5" }),
            &alone(start)
        ),
        Err(GameError::NotYourTurn)
    );
    let answer = house_answer(&request);
    duel.bot_answer(request.token, answer, &alone(start));
    let view = board(&duel, ALICE, start);
    assert_eq!(view["board"]["plies"], 1);
    assert_eq!(view["board"]["white"], 1);
}

#[test]
fn an_illegal_engine_move_counts_as_a_failure_and_two_failures_abort_the_game() {
    let start = Instant::now();
    let (mut duel, effects) = chess_solo(
        json!({ "opening": "guest", "bot": "400", "rules": { "base_s": 0 } }),
        Engines::default(),
        start,
    );
    let first = think(&effects).expect("think");
    let retry = duel.bot_answer(first.token, BotAnswer::Move("e2e5".into()), &alone(start));
    let second = think(&retry).expect("one retry");
    assert_ne!(second.token, first.token);
    let ended = duel.bot_answer(second.token, BotAnswer::Failed, &alone(start));
    assert!(ended.contains(&GameEffect::Phase(ActivityPhase::Finished)));
    assert!(!ended
        .iter()
        .any(|effect| matches!(effect, GameEffect::Concluded(_))));
    let view = board(&duel, ALICE, start);
    assert_eq!(view["phase"], "match_over");
    assert_eq!(view["concluded"]["reason"], ENGINE_FAILURE);
    assert_eq!(view["concluded"]["aborted"], true);
}

#[test]
fn a_takeback_against_the_bot_goes_back_two_half_moves() {
    let start = Instant::now();
    let (mut duel, _) = chess_solo(
        json!({ "opening": "host", "bot": "800", "rules": { "base_s": 0, "takeback": true } }),
        Engines::default(),
        start,
    );
    let at = alone(start);
    let moved = duel
        .apply(ALICE, &json!({ "type": "move", "uci": "d2d4" }), &at)
        .expect("move");
    let request = think(&moved).expect("think");
    duel.bot_answer(request.token, house_answer(&request), &at);
    assert_eq!(board(&duel, ALICE, start)["board"]["plies"], 2);
    let undone = duel
        .apply(ALICE, &json!({ "type": "takeback" }), &at)
        .expect("takeback");
    assert!(undone.contains(&GameEffect::Public));
    let view = board(&duel, ALICE, start);
    assert_eq!(view["board"]["plies"], 0);
    assert_eq!(view["board"]["takeback"], Value::Null);
    assert_eq!(view["board"]["turn"], "white");
    assert_eq!(duel.thinking(), None);
}

#[test]
fn a_draw_offer_is_weighed_by_the_bot_before_it_moves() {
    let start = Instant::now();
    let (mut duel, _) = chess_solo(
        json!({ "opening": "host", "bot": "400", "rules": { "base_s": 0 } }),
        Engines::default(),
        start,
    );
    let at = alone(start);
    duel.apply(ALICE, &json!({ "type": "move", "uci": "e2e4" }), &at)
        .expect("move");
    let offered = duel
        .apply(ALICE, &json!({ "type": "draw_offer" }), &at)
        .expect("offer");
    let request = think(&offered).expect("the bot weighs the offer");
    assert!(matches!(request.job, BotJob::ChessDraw { .. }));
    let declined = duel.bot_answer(request.token, BotAnswer::Draw(false), &at);
    assert_eq!(
        board(&duel, ALICE, start)["board"]["draw_offer"],
        Value::Null
    );
    let next = think(&declined).expect("then it moves");
    assert!(matches!(next.job, BotJob::ChessMove { .. }));
    duel.bot_answer(next.token, house_answer(&next), &at);
    let at = alone(start + Duration::from_secs(1));
    duel.apply(ALICE, &json!({ "type": "move", "uci": "d2d4" }), &at)
        .expect("move");
    let offered = duel
        .apply(ALICE, &json!({ "type": "draw_offer" }), &at)
        .expect("offer");
    let request = think(&offered).expect("think");
    let accepted = duel.bot_answer(request.token, BotAnswer::Draw(true), &at);
    assert!(accepted.contains(&GameEffect::Phase(ActivityPhase::Finished)));
    assert_eq!(
        board(&duel, ALICE, start)["concluded"]["reason"],
        "agreement"
    );
}

#[test]
fn the_pgn_names_the_bot_with_its_elo() {
    let start = Instant::now();
    let (mut duel, _) = chess_solo(
        json!({ "opening": "host", "bot": "800", "rules": { "base_s": 0 } }),
        Engines::default(),
        start,
    );
    let at = alone(start);
    let moved = duel
        .apply(ALICE, &json!({ "type": "move", "uci": "f2f3" }), &at)
        .expect("move");
    let request = think(&moved).expect("think");
    duel.bot_answer(request.token, BotAnswer::Move("e7e5".into()), &at);
    duel.apply(ALICE, &json!({ "type": "resign" }), &at)
        .expect("resign");
    let summary = duel.summary(&at);
    assert_eq!(summary["bot"]["seat"], 1);
    let names = [String::from("alice"), String::from("Bot rcord (800 Elo)")];
    let pgn = chess::export(&summary, &names).expect("pgn");
    assert!(pgn.contains("[White \"alice\"]"), "{pgn}");
    assert!(pgn.contains("[Black \"Bot rcord (800 Elo)\"]"), "{pgn}");
    assert!(pgn.contains("1. f3 e5"), "{pgn}");
}

#[test]
fn stockfish_levels_need_an_engine_that_covers_them() {
    let start = Instant::now();
    let mut duel = Duel::<Chess>::new(&json!({}), Engines::default());
    let at = alone(start);
    assert_eq!(
        duel.apply(
            ALICE,
            &json!({ "type": "configure", "options": { "bot": "1800" } }),
            &at
        ),
        Err(GameError::BotUnavailable)
    );
    assert_eq!(
        duel.apply(
            ALICE,
            &json!({ "type": "configure", "options": { "bot": "1700" } }),
            &at
        ),
        Err(GameError::InvalidOptions)
    );
    let levels = board(&duel, ALICE, start)["bot_levels"].clone();
    let stockfish: Vec<&Value> = levels
        .as_array()
        .expect("levels")
        .iter()
        .filter(|level| level["engine"] == "stockfish")
        .collect();
    assert_eq!(stockfish.len(), 5);
    assert!(stockfish
        .iter()
        .all(|level| level["available"] == false && level["note"] == "stockfish_missing"));
    let engines = Engines {
        stockfish: Some(EloRange {
            min: 1400,
            max: 3190,
        }),
    };
    let (mut duel, effects) = chess_solo(
        json!({ "opening": "guest", "bot": "1800", "rules": { "base_s": 180 } }),
        engines,
        start,
    );
    let request = think(&effects).expect("think");
    match request.job {
        BotJob::ChessMove { bot, budget, .. } => {
            assert_eq!(bot, super::bots::ChessBot::Stockfish(1800));
            assert_eq!(budget, Duration::from_millis(500));
        }
        other => panic!("{other:?}"),
    }
    let levels = board(&duel, ALICE, start)["bot_levels"].clone();
    let lowest = levels
        .as_array()
        .expect("levels")
        .iter()
        .find(|level| level["key"] == "1350")
        .expect("1350");
    assert_eq!(lowest["available"], false);
    assert_eq!(lowest["note"], "out_of_range");
    duel.bot_answer(request.token, BotAnswer::Move("e2e4".into()), &at);
    assert_eq!(board(&duel, ALICE, start)["board"]["plies"], 1);
}

#[test]
fn the_watchdog_reissues_a_lost_computation_and_a_departure_ends_the_game() {
    let start = Instant::now();
    let (mut duel, effects) = chess_solo(
        json!({ "opening": "guest", "bot": "400", "rules": { "base_s": 0 } }),
        Engines::default(),
        start,
    );
    let first = think(&effects).expect("think");
    assert!(think(&duel.tick(&alone(start + Duration::from_secs(5)))).is_none());
    let reissued = think(&duel.tick(&alone(start + THINK_WATCHDOG + Duration::from_secs(1))))
        .expect("reissued");
    assert_ne!(reissued.token, first.token);
    let gone = table(start + Duration::from_secs(30), &[(BOB, true)]);
    let ended = duel.roster(&gone);
    assert!(ended.contains(&GameEffect::Phase(ActivityPhase::Finished)));
    assert_eq!(duel.thinking(), None);
}

#[test]
fn a_rematch_against_the_bot_starts_at_once_and_swaps_colours() {
    let start = Instant::now();
    let (mut duel, _) = chess_solo(
        json!({ "opening": "host", "bot": "400", "rules": { "base_s": 0 } }),
        Engines::default(),
        start,
    );
    let at = alone(start);
    duel.apply(ALICE, &json!({ "type": "resign" }), &at)
        .expect("resign");
    assert_eq!(board(&duel, ALICE, start)["rematch"], json!([false, true]));
    let effects = duel
        .apply(ALICE, &json!({ "type": "rematch" }), &at)
        .expect("rematch");
    assert!(effects.contains(&GameEffect::Phase(ActivityPhase::Playing)));
    assert!(think(&effects).is_some());
    assert_eq!(board(&duel, ALICE, start)["board"]["white"], 1);
}

#[test]
fn spectators_watch_a_solo_game_without_a_seat() {
    let start = Instant::now();
    let mut duel = Duel::<Chess>::new(&json!({ "bot": "800" }), Engines::default());
    let crowd = table(start, &[(ALICE, true), (BOB, true)]);
    duel.apply(ALICE, &json!({ "type": "start" }), &crowd)
        .expect("start");
    let view = duel.state_for(BOB, 0, &crowd);
    assert_eq!(view["you"], Value::Null);
    assert_eq!(
        duel.apply(BOB, &json!({ "type": "move", "uci": "e2e4" }), &crowd),
        Err(GameError::NotAPlayer)
    );
    assert!(!duel.holds(BOT_USER));
}

#[test]
fn connect_four_solo_plays_against_every_level() {
    for level in ["easy", "medium", "hard", "master"] {
        let start = Instant::now();
        let mut duel = Duel::<Connect4>::new(
            &json!({ "opening": "host", "bot": level, "rules": { "turn_s": 15 } }),
            Engines::default(),
        );
        let at = alone(start);
        duel.apply(ALICE, &json!({ "type": "start" }), &at)
            .expect("start");
        let dropped = duel
            .apply(ALICE, &json!({ "type": "drop", "column": 3 }), &at)
            .expect("drop");
        let request = think(&dropped).expect("think");
        match &request.job {
            BotJob::Connect4 { budget, seat, .. } => {
                assert_eq!(*seat, 1);
                assert!(*budget <= Duration::from_millis(3_750));
            }
            other => panic!("{other:?}"),
        }
        duel.bot_answer(request.token, house_answer(&request), &at);
        let view = duel.state_for(ALICE, 0, &at);
        assert_eq!(view["board"]["moves"], 2, "{level}");
        assert_eq!(view["board"]["turn"], 0, "{level}");
        assert_eq!(
            view["bot"]["label"]
                .as_str()
                .map(|label| label.starts_with("Bot rcord (")),
            Some(true)
        );
    }
}
