use super::*;
use crate::activities::games::Member;
use std::collections::BTreeSet;

const ALICE: UserId = UserId::from_u64(1);
const BOB: UserId = UserId::from_u64(2);
const CAROL: UserId = UserId::from_u64(3);
const DAVE: UserId = UserId::from_u64(4);
const WATCHER: UserId = UserId::from_u64(9);

fn table(now: Instant, players: &[UserId]) -> Table {
    let mut members: Vec<Member> = players
        .iter()
        .map(|user_id| Member {
            user_id: *user_id,
            player: true,
            connected: true,
        })
        .collect();
    members.push(Member {
        user_id: WATCHER,
        player: false,
        connected: true,
    });
    Table {
        host_id: ALICE,
        members,
        now,
        wall_ms: 1_796_569_000_000,
        coin: false,
    }
}

fn act(game: &mut Gartic, user: UserId, action: Value, at: &Table) -> Vec<GameEffect> {
    game.apply(user, &action, at).expect("accepted action")
}

fn started(players: &[UserId], options: Value, seed: u64) -> (Gartic, Table) {
    let at = table(Instant::now(), players);
    let mut game = Gartic::seeded(&options, seed);
    act(&mut game, ALICE, json!({ "type": "start" }), &at);
    (game, at)
}

fn stroke(id: &str) -> Value {
    json!({
        "kind": "stroke",
        "id": id,
        "tool": "pen",
        "color": "#1f2937",
        "width": 6,
        "points": [[10, 10], [200, 120], [400, 300]],
        "done": true,
    })
}

fn sentence(user: UserId) -> String {
    format!("La phrase secrète de {user}")
}

fn write_all(game: &mut Gartic, at: &Table) -> Vec<GameEffect> {
    let mut last = Vec::new();
    for user in game.order.clone() {
        act(
            game,
            user,
            json!({ "type": "write", "text": sentence(user) }),
            at,
        );
        last = act(game, user, json!({ "type": "done" }), at);
    }
    last
}

fn draw_all(game: &mut Gartic, at: &Table) -> Vec<GameEffect> {
    let mut last = Vec::new();
    for user in game.order.clone() {
        act(
            game,
            user,
            json!({ "type": "draw", "ops": [stroke(&format!("s{user}"))] }),
            at,
        );
        last = act(game, user, json!({ "type": "done" }), at);
    }
    last
}

#[test]
fn the_notebook_rotation_is_a_latin_square_for_every_table_size() {
    for players in 2..=12 {
        let steps = steps_for(players);
        let mut seen: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); players];
        for step in 0..steps {
            let handled: BTreeSet<usize> = (0..players)
                .map(|slot| notebook_of(players, slot, step))
                .collect();
            assert_eq!(
                handled.len(),
                players,
                "step {step} of {players} is a permutation"
            );
            for (slot, read) in seen.iter_mut().enumerate() {
                let notebook = notebook_of(players, slot, step);
                assert_eq!(author_of(players, notebook, step), slot);
                if players >= 3 {
                    assert!(
                        read.insert(notebook),
                        "{players}: slot {slot} sees {notebook} once"
                    );
                }
                if step > 0 {
                    assert_ne!(
                        author_of(players, notebook, step - 1),
                        slot,
                        "two pages in a row are never by the same hand"
                    );
                }
            }
        }
        for (slot, read) in seen.iter().enumerate() {
            assert_eq!(
                notebook_of(players, slot, 0),
                slot,
                "everyone starts their own notebook"
            );
            if players >= 3 {
                assert_eq!(read.len(), players);
            }
        }
        assert_eq!(steps, if players == 2 { DUO_STEPS } else { players });
    }
    assert_eq!(steps_for(1), SOLO_STEPS);
    assert_eq!(task_at(false, 0), Task::Write);
    assert_eq!(task_at(false, 1), Task::Draw);
    assert_eq!(task_at(false, 2), Task::Write);
    assert_eq!(task_at(true, 0), Task::Draw);
}

#[test]
fn each_player_sees_only_the_previous_page_of_the_notebook_in_hand() {
    let (mut game, at) = started(&[ALICE, BOB, CAROL, DAVE], json!({}), 5);
    for viewer in [ALICE, BOB, CAROL, DAVE] {
        let view = game.state_for(viewer, 0, &at);
        assert_eq!(view["play"]["task"], "write");
        assert!(view["play"]["prompt"].is_null());
    }
    write_all(&mut game, &at);
    assert_eq!(game.step, 1);
    for viewer in [ALICE, BOB, CAROL, DAVE] {
        let (notebook, page) = game.handled(viewer).expect("in hand");
        assert_eq!(page, 1);
        let owner = game.notebooks[notebook].owner;
        assert_ne!(owner, viewer);
        let view = game.state_for(viewer, 0, &at);
        assert_eq!(view["play"]["task"], "draw");
        assert_eq!(view["play"]["prompt"]["text"], sentence(owner));
        let text = view.to_string();
        for other in [ALICE, BOB, CAROL, DAVE] {
            if other != owner {
                assert!(
                    !text.contains(&sentence(other)),
                    "{viewer} never reads {other}"
                );
            }
        }
    }
    let spectator = game.state_for(WATCHER, 0, &at).to_string();
    for other in [ALICE, BOB, CAROL, DAVE] {
        assert!(!spectator.contains(&sentence(other)));
    }
    let effects = act(
        &mut game,
        ALICE,
        json!({ "type": "draw", "ops": [stroke("a1")] }),
        &at,
    );
    assert_eq!(effects, vec![GameEffect::Echo(ALICE)]);
    assert_eq!(game.journal_len_for(ALICE), 1);
    assert_eq!(game.journal_len_for(BOB), 0);
    assert_eq!(game.journal_len_for(WATCHER), 0);
    for user in [BOB, CAROL, DAVE] {
        act(
            &mut game,
            user,
            json!({ "type": "draw", "ops": [stroke(&format!("x{user}"))] }),
            &at,
        );
    }
    for user in [ALICE, BOB, CAROL, DAVE] {
        act(&mut game, user, json!({ "type": "done" }), &at);
    }
    assert_eq!(game.step, 2);
    for viewer in [ALICE, BOB, CAROL, DAVE] {
        let (notebook, _) = game.handled(viewer).expect("in hand");
        let drawer = game.notebooks[notebook].pages[1].author.expect("drawer");
        let journal = game.state_for(viewer, 0, &at)["journal"].clone();
        let entries = journal["entries"].as_array().expect("entries");
        assert_eq!(entries.len(), 1, "only the drawing in hand");
        let id = entries[0]["op"]["id"].as_str().expect("id");
        let expected = if drawer == ALICE {
            "a1".to_string()
        } else {
            format!("x{drawer}")
        };
        assert_eq!(id, expected);
    }
}

#[test]
fn the_timer_seals_drafts_and_a_disconnected_player_never_blocks() {
    let (mut game, at) = started(&[ALICE, BOB, CAROL], json!({ "pace": "express" }), 7);
    act(
        &mut game,
        ALICE,
        json!({ "type": "write", "text": "Un chat sur la lune" }),
        &at,
    );
    assert_eq!(
        game.apply(BOB, &json!({ "type": "done" }), &at),
        Err(GameError::InvalidAnswer),
        "an empty sentence is not finished"
    );
    let mut later = at.clone();
    later.now = at.now + Duration::from_secs(29);
    assert!(game.tick(&later).is_empty());
    later.now = at.now + Duration::from_secs(31);
    assert!(!game.tick(&later).is_empty());
    assert_eq!(game.step, 1);
    let blank = game
        .notebooks
        .iter()
        .filter(|notebook| notebook.pages[0].blank)
        .count();
    assert_eq!(blank, 2, "two empty sentences sealed blank");
    assert!(game.notebooks.iter().all(|notebook| notebook.pages[0].done));
    let mut dropped = later.clone();
    for member in &mut dropped.members {
        if member.user_id == CAROL {
            member.connected = false;
        }
    }
    act(
        &mut game,
        ALICE,
        json!({ "type": "draw", "ops": [stroke("a")] }),
        &dropped,
    );
    act(&mut game, ALICE, json!({ "type": "done" }), &dropped);
    let advanced = act(&mut game, BOB, json!({ "type": "done" }), &dropped);
    assert!(advanced.contains(&GameEffect::Public));
    assert_eq!(game.step, 2, "carol's absence does not hold the step");
}

#[test]
fn the_host_drives_a_shared_album_and_the_end_records_who_played() {
    let (mut game, at) = started(&[ALICE, BOB, CAROL], json!({ "post_summary": true }), 11);
    write_all(&mut game, &at);
    draw_all(&mut game, &at);
    write_all(&mut game, &at);
    assert_eq!(game.phase, Phase::Reveal);
    assert_eq!(game.phase(), ActivityPhase::Playing);
    let first_key = game.journal_key_for(WATCHER);
    assert_eq!(
        game.journal_key_for(ALICE),
        first_key,
        "everyone shares the album"
    );
    assert_eq!(game.journal_len_for(BOB), 1);
    assert_eq!(
        game.apply(BOB, &json!({ "type": "album", "move": "next" }), &at),
        Err(GameError::NotHost)
    );
    act(
        &mut game,
        ALICE,
        json!({ "type": "album", "move": "next" }),
        &at,
    );
    assert_eq!(game.album.cursor, 2);
    assert_eq!(
        game.journal_len_for(WATCHER),
        1 + 1 + 1,
        "header, header and one op"
    );
    act(
        &mut game,
        ALICE,
        json!({ "type": "album", "move": "prev" }),
        &at,
    );
    assert_eq!(game.album.cursor, 1);
    assert_eq!(
        game.journal_len_for(WATCHER),
        3,
        "going back appends nothing"
    );
    act(
        &mut game,
        BOB,
        json!({ "type": "react", "page": 0, "reaction": "rire" }),
        &at,
    );
    assert_eq!(
        game.apply(
            BOB,
            &json!({ "type": "react", "page": 2, "reaction": "rire" }),
            &at
        ),
        Err(GameError::IllegalMove),
        "an unrevealed page has no reaction"
    );
    let album = game.state_for(CAROL, 0, &at)["album"].clone();
    assert_eq!(album["pages"][0]["reactions"]["rire"], 1);
    act(
        &mut game,
        ALICE,
        json!({ "type": "album", "move": "notebook" }),
        &at,
    );
    assert_eq!(game.album.notebook, 1);
    assert_ne!(game.journal_key_for(WATCHER), first_key);
    act(
        &mut game,
        ALICE,
        json!({ "type": "album", "move": "notebook" }),
        &at,
    );
    let ending = act(
        &mut game,
        ALICE,
        json!({ "type": "album", "move": "notebook" }),
        &at,
    )
    .into_iter()
    .find_map(|effect| match effect {
        GameEffect::Concluded(ending) => Some(ending),
        _ => None,
    })
    .expect("an ending");
    assert_eq!(game.phase, Phase::Over);
    assert_eq!(ending.standings.len(), 3);
    assert!(ending
        .standings
        .iter()
        .all(|standing| !standing.won && standing.score.is_none()));
    let excerpt = &ending.summary["notebook"];
    assert_eq!(excerpt["pages"].as_array().map(Vec::len), Some(3));
    assert!(excerpt.to_string().len() <= EXCERPT_BYTES_MAX);
    assert_eq!(excerpt["pages"][1]["task"], "draw");
    assert_eq!(
        excerpt["pages"][1]["strokes"][0]["p"],
        json!([2, 2, 40, 24, 80, 60])
    );
}

#[test]
fn the_excerpt_stays_off_without_the_host_consent_and_bounded_with_it() {
    let (mut game, at) = started(&[ALICE, BOB, CAROL], json!({}), 13);
    write_all(&mut game, &at);
    draw_all(&mut game, &at);
    write_all(&mut game, &at);
    act(
        &mut game,
        ALICE,
        json!({ "type": "album", "move": "finish" }),
        &at,
    );
    assert!(game.summary(&at)["notebook"].is_null());

    let (mut game, at) = started(&[ALICE, BOB, CAROL], json!({ "post_summary": true }), 17);
    write_all(&mut game, &at);
    for user in game.order.clone() {
        for batch in 0..20_i32 {
            let ops: Vec<Value> = (0..24_i32)
                .map(|item| {
                    let points: Vec<[i32; 2]> = (0..12_i32)
                        .map(|step| [(batch * 40 + step * 3) % 1600, (item * 30 + step) % 900])
                        .collect();
                    json!({
                        "kind": "stroke",
                        "id": format!("{user}-{batch}-{item}"),
                        "tool": "pen",
                        "color": "#1f2937",
                        "width": 4,
                        "points": points,
                        "done": true,
                    })
                })
                .collect();
            act(&mut game, user, json!({ "type": "draw", "ops": ops }), &at);
        }
        act(&mut game, user, json!({ "type": "done" }), &at);
    }
    write_all(&mut game, &at);
    act(
        &mut game,
        ALICE,
        json!({ "type": "album", "move": "finish" }),
        &at,
    );
    let excerpt = game.summary(&at)["notebook"].clone();
    assert!(excerpt.to_string().len() <= EXCERPT_BYTES_MAX);
    let drawn: usize = excerpt["pages"][1]["strokes"]
        .as_array()
        .expect("strokes")
        .iter()
        .map(|stroke| stroke["p"].as_array().map_or(0, Vec::len) / 2)
        .sum();
    assert!(drawn <= EXCERPT_POINTS_PER_PAGE, "{drawn} points kept");
    assert!(drawn >= EXCERPT_POINTS_PER_PAGE / 2, "{drawn} points kept");
}

#[test]
fn a_page_refuses_more_ink_than_its_bound() {
    let (mut game, at) = started(&[ALICE, BOB, CAROL], json!({}), 19);
    write_all(&mut game, &at);
    let mut refused = None;
    for batch in 0..100_i32 {
        let ops: Vec<Value> = (0..24_i32)
            .map(|item| {
                let points: Vec<[i32; 2]> = (0..10_i32).map(|step| [step * 10, item * 10]).collect();
                json!({ "kind": "stroke", "id": format!("b{batch}-{item}"), "tool": "pen", "color": "#1f2937", "width": 4, "points": points, "done": true })
            })
            .collect();
        if let Err(error) = game.apply(ALICE, &json!({ "type": "draw", "ops": ops }), &at) {
            refused = Some(error);
            break;
        }
    }
    assert_eq!(refused, Some(GameError::CanvasFull));
    assert_eq!(
        game.apply(ALICE, &json!({ "type": "write", "text": "trop tard" }), &at),
        Err(GameError::WrongPhase)
    );
    assert_eq!(
        game.apply(
            WATCHER,
            &json!({ "type": "draw", "ops": [stroke("w")] }),
            &at
        ),
        Err(GameError::NotAPlayer)
    );
}

#[test]
fn practice_alone_draws_bank_prompts_and_never_ranks() {
    let (mut game, at) = started(&[ALICE], json!({}), 23);
    assert!(game.solo);
    assert_eq!(game.steps, SOLO_STEPS);
    let mut prompts = BTreeSet::new();
    for _ in 0..SOLO_STEPS {
        let view = game.state_for(ALICE, 0, &at);
        assert_eq!(view["play"]["task"], "draw");
        let prompt = view["play"]["prompt"]["text"]
            .as_str()
            .expect("a prompt")
            .to_string();
        assert!(!prompt.is_empty());
        prompts.insert(prompt);
        act(
            &mut game,
            ALICE,
            json!({ "type": "draw", "ops": [stroke("p")] }),
            &at,
        );
        act(&mut game, ALICE, json!({ "type": "done" }), &at);
    }
    assert_eq!(prompts.len(), SOLO_STEPS, "no prompt twice");
    assert_eq!(game.phase, Phase::Reveal);
    assert_eq!(game.notebooks[0].pages.len(), SOLO_STEPS * 2);
    let effects = act(
        &mut game,
        ALICE,
        json!({ "type": "album", "move": "finish" }),
        &at,
    );
    assert!(!effects
        .iter()
        .any(|effect| matches!(effect, GameEffect::Concluded(_))));
}

#[test]
fn two_players_alternate_over_four_pages() {
    let (mut game, at) = started(&[ALICE, BOB], json!({}), 29);
    assert_eq!(game.steps, DUO_STEPS);
    write_all(&mut game, &at);
    draw_all(&mut game, &at);
    write_all(&mut game, &at);
    draw_all(&mut game, &at);
    assert_eq!(game.phase, Phase::Reveal);
    for notebook in &game.notebooks {
        assert_eq!(notebook.pages.len(), DUO_STEPS);
        for pair in notebook.pages.windows(2) {
            assert_ne!(pair[0].author, pair[1].author);
        }
    }
}

#[test]
fn options_follow_the_pace_presets_and_refuse_odd_durations() {
    let express =
        GarticOptions::parse(&json!({ "pace": "express", "write_s": 120 })).expect("express");
    assert_eq!((express.write_s, express.draw_s), EXPRESS);
    let custom = GarticOptions::parse(&json!({ "pace": "custom", "write_s": 20, "draw_s": 180 }))
        .expect("custom");
    assert_eq!((custom.write_s, custom.draw_s), (20, 180));
    assert!(GarticOptions::parse(&json!({ "pace": "custom", "write_s": 21 })).is_none());
    assert!(GarticOptions::parse(&json!({ "surprise": true })).is_none());
    assert_eq!(
        clean_sentence("  Un   chat\tbleu "),
        Some("Un chat bleu".into())
    );
    assert_eq!(clean_sentence(&"a".repeat(SENTENCE_MAX_CHARS + 1)), None);
}
