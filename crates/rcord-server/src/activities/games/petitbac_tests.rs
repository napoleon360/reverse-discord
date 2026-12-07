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

fn act(game: &mut PetitBac, user: UserId, action: Value, at: &Table) -> Vec<GameEffect> {
    game.apply(user, &action, at).expect("accepted action")
}

fn started(players: &[UserId], options: Value, seed: u64) -> (PetitBac, Table) {
    let at = table(Instant::now(), players);
    let mut game = PetitBac::seeded(&options, seed);
    act(&mut game, ALICE, json!({ "type": "start" }), &at);
    (game, at)
}

fn round(game: &PetitBac) -> &Round {
    game.round.as_ref().expect("round")
}

fn word(letter: char, tail: &str) -> String {
    format!("{}{tail}", letter.to_ascii_uppercase())
}

fn later(at: &Table, seconds: u64) -> Table {
    let mut moved = at.clone();
    moved.now = at.now + Duration::from_secs(seconds);
    moved.wall_ms = at.wall_ms + i64::try_from(seconds * 1000).unwrap_or(0);
    moved
}

#[test]
fn the_bank_offers_at_least_twenty_categories_and_seven_per_round() {
    assert!(bank().len() >= 20);
    let names: BTreeSet<String> = bank()
        .iter()
        .map(|category| answer_key(&category.name))
        .collect();
    assert_eq!(names.len(), bank().len());
    for category in bank() {
        assert_eq!(
            clean_category(&category.name).as_deref(),
            Some(category.name.as_str())
        );
    }
    let (game, _) = started(&[ALICE, BOB], json!({}), 3);
    let current = round(&game);
    assert_eq!(current.categories.len(), PER_ROUND);
    let pool = &PetitBacOptions::default().categories;
    let positions: Vec<usize> = current
        .categories
        .iter()
        .map(|name| {
            pool.iter()
                .position(|known| known == name)
                .expect("from the pool")
        })
        .collect();
    assert!(
        positions.windows(2).all(|pair| pair[0] < pair[1]),
        "pool order is kept"
    );
}

#[test]
fn letters_never_repeat_and_rare_ones_stay_out_by_default() {
    for seed in 0..20 {
        let (mut game, at) = started(&[ALICE], json!({ "rounds": 8 }), seed);
        let mut seen = Vec::new();
        let mut moment = at.clone();
        while game.phase == Phase::Playing {
            let letter = round(&game).letter;
            if seen.last() != Some(&letter) {
                assert!(!seen.contains(&letter), "seed {seed}: {letter} twice");
                assert!(!RARE_LETTERS.contains(&letter));
                seen.push(letter);
            }
            moment = later(&moment, 200);
            game.tick(&moment);
        }
        assert_eq!(seen.len(), 8);
    }
    let mut game = PetitBac::seeded(&json!({ "rare_letters": true }), 1);
    game.used = ('a'..='z')
        .filter(|letter| !RARE_LETTERS.contains(letter))
        .collect();
    assert_eq!(game.letters(), RARE_LETTERS.to_vec());
}

#[test]
fn unique_answers_score_ten_shared_five_and_wrong_or_empty_zero() {
    let letter = 'b';
    let answers: BTreeMap<UserId, Vec<String>> = [
        (
            ALICE,
            vec!["Baleine".to_string(), "Bérénice".into(), "".into()],
        ),
        (
            BOB,
            vec!["baleine ".to_string(), "Bob".into(), "Arbre".into()],
        ),
        (
            CAROL,
            vec!["BALEÏNE".to_string(), "B".into(), "Bœuf".into()],
        ),
        (
            DAVE,
            vec!["Bison".to_string(), "Benoît".into(), "Boeuf".into()],
        ),
    ]
    .into_iter()
    .collect();
    let points = score_answers(letter, &answers, 3, &[]);
    assert_eq!(points[&ALICE], vec![5, 10, 0]);
    assert_eq!(
        points[&BOB],
        vec![5, 10, 0],
        "a wrong initial scores nothing"
    );
    assert_eq!(
        points[&CAROL],
        vec![5, 0, 5],
        "one letter is not an answer; œ folds to oe"
    );
    assert_eq!(points[&DAVE], vec![10, 10, 5]);
    let refused = score_answers(letter, &answers, 3, &[(0, answer_key("baleine"))]);
    assert_eq!(refused[&ALICE][0], 0);
    assert_eq!(refused[&DAVE][0], 10);
    assert!(starts_with('e', "Élan"));
    assert!(starts_with('o', "  œillet"));
    assert!(!starts_with('a', "Bateau"));
}

#[test]
fn drafts_stay_private_until_review_and_survive_the_stop() {
    let (mut game, at) = started(&[ALICE, BOB, CAROL], json!({}), 7);
    let letter = round(&game).letter;
    act(
        &mut game,
        BOB,
        json!({ "type": "answer", "category": 0, "text": word(letter, "ob-secret") }),
        &at,
    );
    let view = game.state_for(ALICE, 0, &at);
    assert!(
        !view.to_string().contains("ob-secret"),
        "alice never reads bob's draft"
    );
    assert_eq!(view["round"]["filled"][BOB.to_string()], 1);
    assert_eq!(
        game.state_for(BOB, 0, &at)["round"]["mine"][0],
        word(letter, "ob-secret")
    );
    assert_eq!(
        game.apply(ALICE, &json!({ "type": "bac" }), &at),
        Err(GameError::NotReady),
        "stop needs a full grid"
    );
    let texts: Vec<String> = (0..PER_ROUND)
        .map(|index| word(letter, &format!("lice{index}")))
        .collect();
    act(
        &mut game,
        ALICE,
        json!({ "type": "answer", "texts": texts }),
        &at,
    );
    let soon = later(&at, 3);
    act(&mut game, ALICE, json!({ "type": "bac" }), &soon);
    assert_eq!(round(&game).stage, Stage::Countdown);
    assert_eq!(round(&game).stop_by, Some(ALICE));
    assert_eq!(
        game.state_for(BOB, 0, &soon)["round"]["deadline_ms"],
        json!(soon.wall_ms + 10_000)
    );
    act(
        &mut game,
        CAROL,
        json!({ "type": "answer", "category": 1, "text": word(letter, "arole") }),
        &later(&soon, 5),
    );
    assert!(game.tick(&later(&soon, 9)).is_empty());
    game.tick(&later(&soon, 11));
    assert_eq!(round(&game).stage, Stage::Review);
    let review = game.state_for(WATCHER, 0, &later(&soon, 11));
    assert!(review.to_string().contains("ob-secret"));
    assert_eq!(round(&game).answers[&CAROL][1], word(letter, "arole"));
    assert_eq!(
        game.apply(
            BOB,
            &json!({ "type": "answer", "category": 2, "text": "trop tard" }),
            &later(&soon, 12)
        ),
        Err(GameError::WrongPhase)
    );
}

#[test]
fn a_majority_refuses_a_contested_answer_and_points_follow_at_once() {
    let (mut game, at) = started(&[ALICE, BOB, CAROL, DAVE], json!({}), 11);
    let letter = round(&game).letter;
    act(
        &mut game,
        BOB,
        json!({ "type": "answer", "category": 0, "text": word(letter, "zzz") }),
        &at,
    );
    act(
        &mut game,
        CAROL,
        json!({ "type": "answer", "category": 0, "text": word(letter, "zzz") }),
        &at,
    );
    act(
        &mut game,
        DAVE,
        json!({ "type": "answer", "category": 0, "text": word(letter, "onne") }),
        &at,
    );
    let review = later(&at, 200);
    game.tick(&review);
    assert_eq!(round(&game).stage, Stage::Review);
    assert_eq!(round(&game).points[&BOB][0], SHARED_POINTS);
    assert_eq!(
        game.apply(
            BOB,
            &json!({ "type": "contest", "category": 0, "user_id": CAROL }),
            &review
        ),
        Err(GameError::IllegalMove),
        "an author never judges his own answer"
    );
    act(
        &mut game,
        ALICE,
        json!({ "type": "contest", "category": 0, "user_id": BOB }),
        &review,
    );
    assert_eq!(
        game.apply(
            DAVE,
            &json!({ "type": "contest", "category": 0, "user_id": CAROL }),
            &review
        ),
        Err(GameError::AlreadyAsked)
    );
    assert!(
        round(&game).contests[0].refused,
        "one vote against, none for"
    );
    assert_eq!(round(&game).points[&BOB][0], 0);
    assert_eq!(round(&game).points[&CAROL][0], 0);
    act(
        &mut game,
        DAVE,
        json!({ "type": "vote", "contest": 0, "keep": true }),
        &review,
    );
    assert!(!round(&game).contests[0].refused, "a tie keeps the answer");
    assert_eq!(round(&game).points[&BOB][0], SHARED_POINTS);
    assert_eq!(
        game.apply(
            BOB,
            &json!({ "type": "vote", "contest": 0, "keep": true }),
            &review
        ),
        Err(GameError::IllegalMove)
    );
    assert_eq!(
        game.apply(
            WATCHER,
            &json!({ "type": "vote", "contest": 0, "keep": false }),
            &review
        ),
        Err(GameError::NotAPlayer)
    );
    act(
        &mut game,
        DAVE,
        json!({ "type": "vote", "contest": 0, "keep": false }),
        &review,
    );
    assert!(round(&game).contests[0].refused);
    assert_eq!(round(&game).points[&DAVE][0], UNIQUE_POINTS);
    let closed = later(&review, 46);
    game.tick(&closed);
    assert_eq!(round(&game).number, 2, "the vote never holds the game");
    assert_eq!(game.totals[&DAVE], UNIQUE_POINTS);
    assert_eq!(game.totals[&BOB], 0);
}

#[test]
fn the_last_round_ranks_everyone_and_a_rematch_starts_over() {
    let (mut game, at) = started(&[ALICE, BOB], json!({ "rounds": 3 }), 13);
    let mut moment = at.clone();
    let mut ending = None;
    while game.phase == Phase::Playing {
        let letter = round(&game).letter;
        if round(&game).stage == Stage::Writing {
            act(
                &mut game,
                ALICE,
                json!({ "type": "answer", "category": 0, "text": word(letter, "lpha") }),
                &moment,
            );
        }
        moment = later(&moment, 100);
        for effect in game.tick(&moment) {
            if let GameEffect::Concluded(found) = effect {
                ending = Some(found);
            }
        }
    }
    let ending = ending.expect("an ending");
    assert_eq!(game.history.len(), 3);
    assert_eq!(game.totals[&ALICE], 3 * UNIQUE_POINTS);
    assert!(ending.ranked());
    let alice = ending
        .standings
        .iter()
        .find(|standing| standing.user_id == ALICE)
        .expect("alice");
    assert!(alice.won);
    assert_eq!(alice.score, Some(30));
    assert_eq!(ending.summary["ranking"][0]["user_id"], json!(ALICE));
    act(&mut game, ALICE, json!({ "type": "rematch" }), &moment);
    assert_eq!(game.phase, Phase::Playing);
    assert!(game.history.is_empty());
    assert_eq!(game.totals[&ALICE], 0);
}

#[test]
fn a_solo_time_attack_rewards_speed_and_never_ranks() {
    let (mut game, at) = started(&[ALICE], json!({ "rounds": 3, "timer_s": 60 }), 17);
    assert!(game.solo);
    let letter = round(&game).letter;
    let texts: Vec<String> = (0..PER_ROUND)
        .map(|index| word(letter, &format!("olo{index}")))
        .collect();
    act(
        &mut game,
        ALICE,
        json!({ "type": "answer", "texts": texts }),
        &at,
    );
    act(&mut game, ALICE, json!({ "type": "bac" }), &later(&at, 20));
    assert_eq!(round(&game).stage, Stage::Review);
    assert_eq!(round(&game).bonus[&ALICE], 40);
    assert_eq!(round(&game).total(ALICE), 70 + 40);
    assert_eq!(
        game.apply(
            ALICE,
            &json!({ "type": "contest", "category": 0, "user_id": ALICE }),
            &at
        ),
        Err(GameError::WrongPhase)
    );
    let mut moment = later(&at, 20);
    let mut concluded = false;
    while game.phase == Phase::Playing {
        moment = later(&moment, 100);
        concluded |= game
            .tick(&moment)
            .iter()
            .any(|effect| matches!(effect, GameEffect::Concluded(_)));
    }
    assert!(!concluded);
}

#[test]
fn the_category_editor_keeps_custom_lines_bounded_and_unique() {
    let mut pool: Vec<String> = bank()
        .iter()
        .take(6)
        .map(|category| category.name.clone())
        .collect();
    pool.push("Super-héros".into());
    let options = PetitBacOptions::parse(&json!({ "categories": pool })).expect("seven lines");
    assert_eq!(options.categories.len(), 7);
    let too_few: Vec<String> = pool.iter().take(6).cloned().collect();
    assert_eq!(
        PetitBacOptions::parse(&json!({ "categories": too_few })),
        Err(GameError::InvalidCategories)
    );
    let mut twice = pool.clone();
    twice.push("SUPER HÉROS".into());
    assert_eq!(
        PetitBacOptions::parse(&json!({ "categories": twice })),
        Err(GameError::InvalidCategories)
    );
    let mut many = pool.clone();
    for index in 0..CUSTOM_MAX {
        many.push(format!(
            "Liste perso {}",
            char::from(b'a' + u8::try_from(index).unwrap_or(0))
        ));
    }
    assert_eq!(
        PetitBacOptions::parse(&json!({ "categories": many })),
        Err(GameError::InvalidCategories)
    );
    for bad in [
        "<script>",
        "x",
        "Une catégorie bien trop longue pour tenir",
        "😀😀",
    ] {
        assert!(clean_category(bad).is_none(), "{bad}");
    }
    assert_eq!(
        PetitBacOptions::parse(&json!({ "rounds": 9 })),
        Err(GameError::InvalidOptions)
    );
    assert_eq!(
        PetitBacOptions::parse(&json!({ "timer_s": 45 })),
        Err(GameError::InvalidOptions)
    );
}
