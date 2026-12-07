use super::*;
use crate::activities::games::Member;
use std::collections::HashSet;

const ALICE: UserId = UserId::from_u64(1);
const BOB: UserId = UserId::from_u64(2);
const CAROL: UserId = UserId::from_u64(3);
const DAVE: UserId = UserId::from_u64(4);
const ERIN: UserId = UserId::from_u64(5);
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

fn act(game: &mut Codenames, user: UserId, action: Value, at: &Table) -> Vec<GameEffect> {
    game.apply(user, &action, at).expect("accepted action")
}

fn versus(seed: u64, options: Value) -> (Codenames, Table) {
    let at = table(Instant::now(), &[ALICE, BOB, CAROL, DAVE]);
    let mut game = Codenames::seeded(&options, seed);
    game.roster(&at);
    act(
        &mut game,
        ALICE,
        json!({ "type": "seat", "team": "red", "role": "spymaster" }),
        &at,
    );
    act(
        &mut game,
        BOB,
        json!({ "type": "seat", "team": "red", "role": "agent" }),
        &at,
    );
    act(
        &mut game,
        CAROL,
        json!({ "type": "seat", "team": "blue", "role": "spymaster" }),
        &at,
    );
    act(
        &mut game,
        DAVE,
        json!({ "type": "seat", "team": "blue", "role": "agent" }),
        &at,
    );
    act(&mut game, ALICE, json!({ "type": "start" }), &at);
    (game, at)
}

fn round(game: &Codenames) -> &Round {
    game.round.as_ref().expect("round")
}

fn spymaster_of(team: Team) -> UserId {
    match team {
        Team::Red => ALICE,
        Team::Blue => CAROL,
    }
}

fn agent_of(team: Team) -> UserId {
    match team {
        Team::Red => BOB,
        Team::Blue => DAVE,
    }
}

fn cards_of(game: &Codenames, color: Color) -> Vec<usize> {
    round(game)
        .cards
        .iter()
        .enumerate()
        .filter(|(_, card)| card.color == color && !card.revealed)
        .map(|(index, _)| index)
        .collect()
}

fn safe_clue(game: &Codenames) -> String {
    [
        "Zygomatique",
        "Quintessence",
        "Hurluberlu",
        "Farfelu",
        "Biscornu",
    ]
    .into_iter()
    .find(|clue| {
        round(game)
            .cards
            .iter()
            .all(|card| !clue_conflict(clue, &card.word))
    })
    .expect("a free clue")
    .to_string()
}

fn give(game: &mut Codenames, number: Value, at: &Table) {
    let team = round(game).turn;
    let word = safe_clue(game);
    act(
        game,
        spymaster_of(team),
        json!({ "type": "clue", "word": word, "number": number }),
        at,
    );
}

#[test]
fn the_bank_holds_six_hundred_unique_single_words_with_themes_and_free_bot_clues() {
    let themes = bank();
    assert!(themes.len() >= 10);
    let words: Vec<&String> = themes.iter().flat_map(|theme| &theme.words).collect();
    assert!(words.len() >= 600, "{} words", words.len());
    let folded: HashSet<String> = words.iter().map(|word| fold_guess(word)).collect();
    assert_eq!(folded.len(), words.len(), "words are unique after folding");
    for word in &words {
        assert!(word.chars().all(char::is_alphabetic), "{word}");
    }
    for theme in themes {
        assert!(!theme.name.is_empty() && !theme.id.is_empty());
        assert!(clean_clue(&theme.clue).is_some(), "{}", theme.clue);
        for word in &words {
            assert!(
                !clue_conflict(&theme.clue, word),
                "{} collides with {word}",
                theme.clue
            );
        }
    }
}

#[test]
fn the_grid_has_nine_eight_seven_and_one_assassin_without_colliding_words() {
    for seed in 0..40 {
        let (game, _) = versus(seed, json!({}));
        let round = round(&game);
        assert_eq!(round.cards.len(), GRID);
        let count = |color: Color| {
            round
                .cards
                .iter()
                .filter(|card| card.color == color)
                .count()
        };
        assert_eq!(count(round.starting.color()), STARTING_CARDS);
        assert_eq!(count(round.starting.other().color()), OTHER_CARDS);
        assert_eq!(count(Color::Neutral), NEUTRAL_CARDS);
        assert_eq!(count(Color::Assassin), 1);
        assert_eq!(round.turn, round.starting);
        for (left, first) in round.cards.iter().enumerate() {
            for second in &round.cards[left + 1..] {
                assert!(!clue_conflict(&first.word, &second.word));
            }
        }
    }
}

#[test]
fn the_key_reaches_spymasters_only_until_the_game_ends() {
    let (mut game, at) = versus(3, json!({}));
    let hidden = |view: &Value| {
        view["board"]["cards"]
            .as_array()
            .expect("cards")
            .iter()
            .filter(|card| !card["revealed"].as_bool().unwrap_or(false))
            .all(|card| card["color"].is_null())
    };
    for viewer in [BOB, DAVE, WATCHER, ERIN] {
        let view = game.state_for(viewer, 0, &at);
        assert!(hidden(&view), "{viewer} sees no key");
        assert_eq!(view["board"]["key"], false);
        let text = view.to_string();
        assert!(
            !text.contains("assassin"),
            "{viewer} never reads the assassin"
        );
    }
    for viewer in [ALICE, CAROL] {
        let view = game.state_for(viewer, 0, &at);
        assert!(!hidden(&view), "{viewer} reads the key");
        assert!(view.to_string().contains("assassin"));
    }
    act(&mut game, ALICE, json!({ "type": "stop" }), &at);
    assert!(!hidden(&game.state_for(WATCHER, 0, &at)));
}

#[test]
fn clues_refuse_grid_words_their_parts_and_close_variants() {
    assert!(clue_conflict("Chat", "chat"));
    assert!(clue_conflict("CHÂTEAUX", "château"));
    assert!(clue_conflict("chaton", "chat"));
    assert!(clue_conflict("chats", "chat"));
    assert!(clue_conflict("chevaux", "cheval"));
    assert!(clue_conflict("Œufs", "oeuf"));
    assert!(clue_conflict("tablette", "table"));
    assert!(clue_conflict("porte-clé", "clé"));
    assert!(!clue_conflict("félin", "chat"));
    assert!(!clue_conflict("rose", "os"));
    assert!(!clue_conflict("lune", "loup"));
    assert_eq!(clean_clue("  Félin "), Some("Félin".into()));
    assert_eq!(clean_clue("deux mots"), None);
    assert_eq!(clean_clue("42"), None);
    assert_eq!(clean_clue("x"), None);
    assert_eq!(clean_clue(&"a".repeat(CLUE_MAX_CHARS + 1)), None);
    let (mut game, at) = versus(5, json!({}));
    let team = round(&game).turn;
    let word = round(&game).cards[0].word.clone();
    let spymaster = spymaster_of(team);
    for refused in [
        json!({ "type": "clue", "word": word, "number": 1 }),
        json!({ "type": "clue", "word": format!("{word}s"), "number": 1 }),
        json!({ "type": "clue", "word": "deux mots", "number": 1 }),
        json!({ "type": "clue", "word": "Farfelu", "number": 10 }),
        json!({ "type": "clue", "word": "Farfelu", "number": -1 }),
        json!({ "type": "clue", "word": "Farfelu" }),
    ] {
        assert_eq!(
            game.apply(spymaster, &refused, &at),
            Err(GameError::InvalidClue),
            "{refused}"
        );
    }
    let other = spymaster_of(team.other());
    assert_eq!(
        game.apply(
            other,
            &json!({ "type": "clue", "word": "Farfelu", "number": 1 }),
            &at
        ),
        Err(GameError::NotYourTeam)
    );
    assert_eq!(
        game.apply(
            agent_of(team),
            &json!({ "type": "clue", "word": "Farfelu", "number": 1 }),
            &at
        ),
        Err(GameError::NotYourTurn)
    );
    give(&mut game, json!(2), &at);
    assert_eq!(round(&game).stage, Stage::Guess);
    assert_eq!(round(&game).history.len(), 1);
}

#[test]
fn a_clue_of_n_allows_n_plus_one_guesses_then_hands_over() {
    let (mut game, at) = versus(7, json!({}));
    let team = round(&game).turn;
    give(&mut game, json!(1), &at);
    let ours = cards_of(&game, team.color());
    assert_eq!(
        game.apply(
            spymaster_of(team),
            &json!({ "type": "reveal", "card": ours[0] }),
            &at
        ),
        Err(GameError::NotYourTurn),
        "a spymaster never guesses"
    );
    assert_eq!(
        game.apply(
            agent_of(team.other()),
            &json!({ "type": "reveal", "card": ours[0] }),
            &at
        ),
        Err(GameError::NotYourTeam)
    );
    act(
        &mut game,
        agent_of(team),
        json!({ "type": "reveal", "card": ours[0] }),
        &at,
    );
    assert_eq!(round(&game).turn, team);
    assert_eq!(round(&game).clue.as_ref().and_then(Clue::left), Some(1));
    act(
        &mut game,
        agent_of(team),
        json!({ "type": "reveal", "card": ours[1] }),
        &at,
    );
    assert_eq!(round(&game).turn, team.other(), "two guesses for a 1");
    assert_eq!(round(&game).ended, Some("limit"));
    assert_eq!(round(&game).stage, Stage::Clue);
}

#[test]
fn zero_and_infinity_leave_guesses_open_until_a_miss_or_a_pass() {
    for number in [json!(0), json!("inf")] {
        let (mut game, at) = versus(11, json!({}));
        let team = round(&game).turn;
        give(&mut game, number.clone(), &at);
        assert_eq!(
            game.apply(agent_of(team), &json!({ "type": "pass" }), &at),
            Err(GameError::NothingPending),
            "one guess before passing"
        );
        let ours = cards_of(&game, team.color());
        for card in &ours[..4] {
            act(
                &mut game,
                agent_of(team),
                json!({ "type": "reveal", "card": card }),
                &at,
            );
            assert_eq!(round(&game).turn, team, "{number} keeps the turn");
        }
        assert_eq!(round(&game).clue.as_ref().and_then(Clue::left), None);
        act(&mut game, agent_of(team), json!({ "type": "pass" }), &at);
        assert_eq!(round(&game).turn, team.other());
        assert_eq!(round(&game).ended, Some("pass"));
    }
}

#[test]
fn a_neutral_or_an_opposing_card_ends_the_turn_and_counts_for_its_owner() {
    let (mut game, at) = versus(13, json!({}));
    let team = round(&game).turn;
    give(&mut game, json!(3), &at);
    let neutral = cards_of(&game, Color::Neutral)[0];
    act(
        &mut game,
        agent_of(team),
        json!({ "type": "reveal", "card": neutral }),
        &at,
    );
    assert_eq!(round(&game).turn, team.other());
    assert_eq!(round(&game).ended, Some("neutral"));
    let second = round(&game).turn;
    give(&mut game, json!(3), &at);
    let before = round(&game).remaining(second.other());
    let theirs = cards_of(&game, second.other().color())[0];
    act(
        &mut game,
        agent_of(second),
        json!({ "type": "reveal", "card": theirs }),
        &at,
    );
    assert_eq!(round(&game).turn, second.other());
    assert_eq!(round(&game).ended, Some("opponent"));
    assert_eq!(round(&game).remaining(second.other()), before - 1);
    let history = &round(&game).history;
    assert_eq!(history.len(), 2);
    assert_eq!(history[1].reveals.len(), 1);
}

#[test]
fn the_assassin_loses_at_once_and_revealing_every_agent_wins() {
    let (mut game, at) = versus(17, json!({}));
    let team = round(&game).turn;
    give(&mut game, json!(2), &at);
    let assassin = cards_of(&game, Color::Assassin)[0];
    let effects = act(
        &mut game,
        agent_of(team),
        json!({ "type": "reveal", "card": assassin }),
        &at,
    );
    assert_eq!(round(&game).winner, Some(team.other()));
    assert_eq!(round(&game).reason, Some("assassin"));
    let ending = effects
        .iter()
        .find_map(|effect| match effect {
            GameEffect::Concluded(ending) => Some(ending.clone()),
            _ => None,
        })
        .expect("an ending");
    assert_eq!(ending.standings.len(), 4);
    let winners: Vec<UserId> = ending
        .standings
        .iter()
        .filter(|standing| standing.won)
        .map(|standing| standing.user_id)
        .collect();
    assert_eq!(winners.len(), 2);
    assert!(winners.contains(&agent_of(team.other())));

    let (mut game, at) = versus(19, json!({}));
    let team = round(&game).turn;
    give(&mut game, json!("inf"), &at);
    for card in cards_of(&game, team.color()) {
        act(
            &mut game,
            agent_of(team),
            json!({ "type": "reveal", "card": card }),
            &at,
        );
    }
    assert_eq!(round(&game).winner, Some(team));
    assert_eq!(round(&game).reason, Some("agents"));
    assert_eq!(game.phase(), ActivityPhase::Finished);
}

#[test]
fn coop_plays_against_a_bot_spymaster_and_never_ranks() {
    let at = table(Instant::now(), &[ALICE, BOB]);
    let mut game = Codenames::seeded(&json!({ "coop_turns": 5 }), 23);
    game.roster(&at);
    act(&mut game, ALICE, json!({ "type": "start" }), &at);
    let round_now = round(&game);
    assert_eq!(round_now.mode, Mode::Coop);
    assert_eq!(round_now.stage, Stage::Guess, "the bot gave a clue");
    let clue = round_now.clue.clone().expect("bot clue");
    assert!(round_now
        .cards
        .iter()
        .all(|card| !clue_conflict(&clue.word, &card.word)));
    assert!(clue.number.unwrap_or(0) >= 1);
    assert_eq!(round_now.history[0].by, None);
    for viewer in [ALICE, BOB, WATCHER] {
        assert_eq!(game.state_for(viewer, 0, &at)["board"]["key"], false);
    }
    let mut ended = Vec::new();
    for _ in 0..5 {
        let neutral = cards_of(&game, Color::Neutral)
            .first()
            .copied()
            .or_else(|| cards_of(&game, Color::Blue).first().copied())
            .expect("a wrong card");
        ended = act(
            &mut game,
            BOB,
            json!({ "type": "reveal", "card": neutral }),
            &at,
        );
        if game.phase() == ActivityPhase::Finished {
            break;
        }
    }
    assert_eq!(round(&game).reason, Some("turns"));
    let ending = ended.iter().find_map(|effect| match effect {
        GameEffect::Concluded(ending) => Some(ending.clone()),
        _ => None,
    });
    assert!(
        ending.is_some_and(|ending| !ending.ranked()),
        "a coop game never ranks"
    );
}

#[test]
fn balance_and_shuffle_give_each_team_one_spymaster_and_rotate_them() {
    let players = [ALICE, BOB, CAROL, DAVE, ERIN];
    let at = table(Instant::now(), &players);
    let mut game = Codenames::seeded(&json!({}), 29);
    game.roster(&at);
    assert_eq!(
        game.apply(BOB, &json!({ "type": "balance" }), &at),
        Err(GameError::NotHost)
    );
    act(&mut game, ALICE, json!({ "type": "balance" }), &at);
    let red = game.team_of(Team::Red).len();
    let blue = game.team_of(Team::Blue).len();
    assert_eq!(red + blue, players.len());
    assert!(red.abs_diff(blue) <= 1);
    assert!(game.spymaster(Team::Red).is_some() && game.spymaster(Team::Blue).is_some());
    act(&mut game, ALICE, json!({ "type": "start" }), &at);
    let first: Vec<UserId> = [Team::Red, Team::Blue]
        .into_iter()
        .filter_map(|team| game.spymaster(team))
        .collect();
    act(&mut game, ALICE, json!({ "type": "stop" }), &at);
    act(&mut game, ALICE, json!({ "type": "shuffle" }), &at);
    assert_eq!(game.phase(), ActivityPhase::Lobby);
    let second: Vec<UserId> = [Team::Red, Team::Blue]
        .into_iter()
        .filter_map(|team| game.spymaster(team))
        .collect();
    assert_eq!(second.len(), 2);
    assert!(
        second.iter().all(|user_id| !first.contains(user_id)),
        "new spymasters"
    );
    let taken = game.apply(
        BOB,
        &json!({ "type": "seat", "team": "red", "role": "spymaster" }),
        &at,
    );
    if game.spymaster(Team::Red) != Some(BOB) {
        assert_eq!(taken, Err(GameError::IllegalMove));
    }
}

#[test]
fn a_versus_start_needs_a_spymaster_and_an_agent_in_each_team() {
    let at = table(Instant::now(), &[ALICE, BOB, CAROL, DAVE]);
    let mut game = Codenames::seeded(&json!({}), 31);
    game.roster(&at);
    act(
        &mut game,
        ALICE,
        json!({ "type": "seat", "team": "red", "role": "spymaster" }),
        &at,
    );
    assert_eq!(
        game.apply(ALICE, &json!({ "type": "start" }), &at),
        Err(GameError::TeamsUnbalanced)
    );
    assert_eq!(game.phase(), ActivityPhase::Lobby);
}

#[test]
fn the_turn_timer_hands_over_and_a_deserted_team_forfeits() {
    let (mut game, at) = versus(37, json!({ "timer_s": 60 }));
    let team = round(&game).turn;
    let deadline = game.state_for(ALICE, 0, &at)["board"]["deadline_ms"].clone();
    assert_eq!(deadline, json!(at.wall_ms + 60_000));
    let mut later = at.clone();
    later.now = at.now + Duration::from_secs(59);
    assert!(game.tick(&later).is_empty());
    later.now = at.now + Duration::from_secs(61);
    assert!(!game.tick(&later).is_empty());
    assert_eq!(round(&game).turn, team.other());
    assert_eq!(round(&game).ended, Some("timeout"));
    let mut gone = later.clone();
    gone.members
        .retain(|member| ![ALICE, BOB].contains(&member.user_id));
    gone.host_id = CAROL;
    game.roster(&gone);
    assert_eq!(round(&game).winner, Some(Team::Blue));
    assert_eq!(round(&game).reason, Some("forfeit"));
}

#[test]
fn a_missing_spymaster_is_replaced_by_a_teammate() {
    let at = table(Instant::now(), &[ALICE, BOB, CAROL, DAVE, ERIN]);
    let mut game = Codenames::seeded(&json!({}), 41);
    game.roster(&at);
    act(
        &mut game,
        ALICE,
        json!({ "type": "seat", "team": "red", "role": "spymaster" }),
        &at,
    );
    act(
        &mut game,
        BOB,
        json!({ "type": "seat", "team": "red", "role": "agent" }),
        &at,
    );
    act(
        &mut game,
        ERIN,
        json!({ "type": "seat", "team": "red", "role": "agent" }),
        &at,
    );
    act(
        &mut game,
        CAROL,
        json!({ "type": "seat", "team": "blue", "role": "spymaster" }),
        &at,
    );
    act(
        &mut game,
        DAVE,
        json!({ "type": "seat", "team": "blue", "role": "agent" }),
        &at,
    );
    act(&mut game, ALICE, json!({ "type": "start" }), &at);
    let mut left = at.clone();
    left.members.retain(|member| member.user_id != ALICE);
    left.host_id = BOB;
    game.roster(&left);
    let successor = game.spymaster(Team::Red).expect("a new spymaster");
    assert!(successor == BOB || successor == ERIN);
    assert_eq!(game.state_for(successor, 0, &left)["board"]["key"], true);
    assert_eq!(game.phase(), ActivityPhase::Playing);
}

#[test]
fn picks_are_shared_pips_toggled_by_the_guessing_team() {
    let at = table(Instant::now(), &[ALICE, BOB, CAROL, DAVE, ERIN]);
    let mut game = Codenames::seeded(&json!({}), 43);
    game.roster(&at);
    act(
        &mut game,
        ALICE,
        json!({ "type": "seat", "team": "red", "role": "spymaster" }),
        &at,
    );
    act(
        &mut game,
        BOB,
        json!({ "type": "seat", "team": "red", "role": "agent" }),
        &at,
    );
    act(
        &mut game,
        ERIN,
        json!({ "type": "seat", "team": "red", "role": "agent" }),
        &at,
    );
    act(
        &mut game,
        CAROL,
        json!({ "type": "seat", "team": "blue", "role": "spymaster" }),
        &at,
    );
    act(
        &mut game,
        DAVE,
        json!({ "type": "seat", "team": "blue", "role": "agent" }),
        &at,
    );
    act(&mut game, ALICE, json!({ "type": "start" }), &at);
    if round(&game).turn == Team::Blue {
        give(&mut game, json!(1), &at);
        let neutral = cards_of(&game, Color::Neutral)[0];
        act(
            &mut game,
            DAVE,
            json!({ "type": "reveal", "card": neutral }),
            &at,
        );
    }
    give(&mut game, json!(2), &at);
    let card = cards_of(&game, Color::Red)[0];
    act(&mut game, BOB, json!({ "type": "pick", "card": card }), &at);
    act(
        &mut game,
        ERIN,
        json!({ "type": "pick", "card": card }),
        &at,
    );
    let view = game.state_for(WATCHER, 0, &at);
    assert_eq!(view["board"]["picks"][0]["users"], json!([BOB, ERIN]));
    act(&mut game, BOB, json!({ "type": "pick", "card": card }), &at);
    assert_eq!(round(&game).picks.get(&card), Some(&vec![ERIN]));
    assert_eq!(
        game.apply(DAVE, &json!({ "type": "pick", "card": card }), &at),
        Err(GameError::NotYourTeam)
    );
    assert_eq!(
        game.apply(WATCHER, &json!({ "type": "pick", "card": card }), &at),
        Err(GameError::NotAPlayer)
    );
    assert_eq!(
        game.apply(BOB, &json!({ "type": "pick", "card": 25 }), &at),
        Err(GameError::Malformed)
    );
    act(
        &mut game,
        ERIN,
        json!({ "type": "reveal", "card": card }),
        &at,
    );
    assert!(!round(&game).picks.contains_key(&card));
}
