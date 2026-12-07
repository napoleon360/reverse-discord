use super::*;
use crate::activities::games::poker::cards::ordered_deck;
use crate::activities::games::poker::hand::Act;
use crate::activities::games::Member;
use rand::seq::IteratorRandom;

const ALICE: UserId = UserId::from_u64(1);
const BOB: UserId = UserId::from_u64(2);
const CAROL: UserId = UserId::from_u64(3);
const DAVE: UserId = UserId::from_u64(4);
const WATCHER: UserId = UserId::from_u64(99);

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
        host_id: players.first().copied().unwrap_or(ALICE),
        members,
        now,
        wall_ms: 1_000_000,
        coin: false,
    }
}

fn act(kind: &str) -> Value {
    json!({ "type": "act", "kind": kind })
}

fn act_to(kind: &str, to: u64) -> Value {
    json!({ "type": "act", "kind": kind, "to": to })
}

fn settle(poker: &mut Poker, effects: Vec<GameEffect>, table: &Table) -> Vec<GameEffect> {
    let mut pending = effects;
    let mut seen = Vec::new();
    while !pending.is_empty() {
        let effect = pending.remove(0);
        if let GameEffect::Think(request) = &effect {
            if let BotJob::Poker { view, level, .. } = &request.job {
                if let (Some((_, index)), Some(hand)) = (poker.think, poker.hand.as_ref()) {
                    let mut allowed = hand.players[index].hole.to_vec();
                    allowed.extend_from_slice(&hand.board);
                    assert!(view.cards().iter().all(|card| allowed.contains(card)));
                }
                let intent = ai::decide(view, *level, request.seed);
                pending.extend(poker.bot_answer(request.token, BotAnswer::Poker(intent), table));
            }
        }
        seen.push(effect);
    }
    seen
}

struct Run {
    poker: Poker,
    players: Vec<UserId>,
    clock: Instant,
}

impl Run {
    fn start(players: &[UserId], options: Value, seed: u64) -> (Self, Vec<GameEffect>) {
        let clock = Instant::now();
        let mut poker = Poker::seeded(&options, seed);
        let at = table(clock, players);
        let effects = poker
            .apply(players[0], &json!({ "type": "start" }), &at)
            .expect("start");
        let effects = settle(&mut poker, effects, &at);
        (
            Self {
                poker,
                players: players.to_vec(),
                clock,
            },
            effects,
        )
    }

    fn at(&self) -> Table {
        table(self.clock, &self.players)
    }

    fn send(&mut self, user: UserId, action: &Value) -> Result<Vec<GameEffect>, GameError> {
        self.clock += Duration::from_millis(10);
        let at = self.at();
        let effects = self.poker.apply(user, action, &at)?;
        Ok(settle(&mut self.poker, effects, &at))
    }

    fn wait(&mut self) -> Vec<GameEffect> {
        let until = self.poker.until().expect("a pending deadline");
        self.clock = self.clock.max(until);
        let at = self.at();
        let effects = self.poker.tick(&at);
        settle(&mut self.poker, effects, &at)
    }

    fn leave(&mut self, user: UserId) -> Vec<GameEffect> {
        self.players.retain(|player| *player != user);
        let at = self.at();
        let effects = self.poker.roster(&at);
        settle(&mut self.poker, effects, &at)
    }

    fn view(&self, viewer: UserId) -> Value {
        self.poker.state_for(viewer, 0, &self.at())
    }

    fn fold_round(&mut self) {
        let number = self.poker.hands_played();
        while self.poker.hands_played() == number && self.poker.phase == Phase::Playing {
            match self.poker.to_act() {
                Some(user) => {
                    self.send(user, &act("fold")).expect("fold");
                }
                None => {
                    self.wait();
                }
            }
        }
    }

    fn passive(&mut self, user: UserId) {
        let legal = self.poker.legal_for(user).expect("legal");
        let kind = if legal.check { "check" } else { "call" };
        self.send(user, &act(kind)).expect("act");
    }
}

#[test]
fn the_host_configures_the_table_within_the_offered_choices() {
    let at = table(Instant::now(), &[ALICE, BOB]);
    let mut poker = Poker::new(&json!({}));
    let options = json!({
        "stack": 2000, "small_blind": 25, "progression": "hands", "every": 10,
        "turn_s": 15, "bots": ["expert", "beginner"], "announce": true
    });
    let configure = json!({ "type": "configure", "options": options });
    assert_eq!(poker.apply(BOB, &configure, &at), Err(GameError::NotHost));
    let effects = poker.apply(ALICE, &configure, &at).expect("configure");
    assert!(effects
        .iter()
        .any(|effect| matches!(effect, GameEffect::Settings(_))));
    assert_eq!(poker.apply(ALICE, &configure, &at), Ok(Vec::new()));
    for wrong in [
        json!({ "stack": 1234 }),
        json!({ "small_blind": 15 }),
        json!({ "turn_s": 60 }),
        json!({ "progression": "hands", "every": 7 }),
        json!({ "progression": "minutes", "every": 20 }),
        json!({ "progression": "off", "every": 5 }),
        json!({ "bots": vec!["expert"; 8] }),
        json!({ "bots": ["grandmaster"] }),
        json!({ "money": true }),
    ] {
        assert_eq!(
            poker.apply(
                ALICE,
                &json!({ "type": "configure", "options": wrong }),
                &at
            ),
            Err(GameError::InvalidOptions)
        );
    }
    let crowded = json!({ "type": "configure", "options": { "bots": vec!["beginner"; 7] } });
    assert_eq!(poker.apply(ALICE, &crowded, &at), Err(GameError::TableFull));
    let state = poker.state_for(ALICE, 0, &at);
    assert_eq!(state["kind"], "poker");
    assert_eq!(state["phase"], "lobby");
    assert_eq!(state["board"]["lobby"]["seats"], 4);
    assert_eq!(state["options"]["bots"], json!(["expert", "beginner"]));
}

#[test]
fn a_table_needs_two_seats_and_a_human_to_start() {
    let now = Instant::now();
    let mut poker = Poker::new(&json!({}));
    let solo = table(now, &[ALICE]);
    assert_eq!(
        poker.apply(ALICE, &json!({ "type": "start" }), &solo),
        Err(GameError::NeedTwoPlayers)
    );
    let empty = Table {
        members: Vec::new(),
        ..solo.clone()
    };
    assert_eq!(
        poker.apply(ALICE, &json!({ "type": "start" }), &empty),
        Err(GameError::NotAPlayer)
    );
    assert_eq!(
        poker.apply(BOB, &json!({ "type": "start" }), &table(now, &[ALICE, BOB])),
        Err(GameError::NotHost)
    );
    let (run, effects) = Run::start(&[ALICE], json!({ "bots": ["intermediate"] }), 3);
    assert!(effects.contains(&GameEffect::Phase(ActivityPhase::Playing)));
    assert_eq!(run.poker.seats.len(), 2);
    assert_eq!(run.poker.total(), 2_000);
    assert_eq!(run.poker.chips(), 2_000);
    let state = run.view(ALICE);
    assert_eq!(state["phase"], "playing");
    assert_eq!(state["board"]["hand"]["small_blind"], 10);
    assert_eq!(state["board"]["hand"]["big_blind"], 20);
    assert!(state["board"]["seats"]
        .as_array()
        .expect("seats")
        .iter()
        .any(|seat| seat["bot"]["label"] == "Robot 1 · Intermédiaire"));
}

#[test]
fn heads_up_the_button_is_the_small_blind_and_the_big_blind_alternates() {
    let (mut run, _) = Run::start(&[ALICE, BOB], json!({}), 11);
    let mut previous_bb = Value::Null;
    for _ in 0..6 {
        let hand = run.view(ALICE)["board"]["hand"].clone();
        assert_eq!(hand["sb"], hand["button"]);
        assert_ne!(hand["bb"], hand["button"]);
        assert_ne!(hand["bb"], previous_bb);
        assert_eq!(hand["to_act"], hand["button"]);
        previous_bb = hand["bb"].clone();
        run.fold_round();
        assert_eq!(run.poker.chips(), 2_000);
    }
}

#[test]
fn the_dead_button_rule_moves_the_big_blind_one_seat_at_a_time() {
    let mut poker = Poker::seeded(&json!({}), 1);
    poker.seats = (1..=4)
        .map(|id| Seat {
            who: Who::Human(UserId::from_u64(id)),
            stack: 1_000,
            rank: None,
            left: false,
            away: false,
            timeouts: 0,
            muck: true,
        })
        .collect();
    poker.spots = Some((0, 1, 2));
    assert_eq!(poker.next_spots(&[0, 1, 2, 3]), (1, 2, 3));
    assert_eq!(poker.next_spots(&[0, 1, 3]), (1, 2, 3));
    assert_eq!(poker.next_spots(&[0, 2, 3]), (1, 2, 3));
    poker.spots = Some((3, 0, 1));
    assert_eq!(poker.next_spots(&[0, 2, 3]), (0, 1, 2));
    poker.spots = Some((0, 1, 2));
    assert_eq!(poker.next_spots(&[0, 3]), (0, 0, 3));
    poker.spots = Some((0, 0, 3));
    assert_eq!(poker.next_spots(&[0, 3]), (3, 3, 0));
}

#[test]
fn a_dead_small_blind_is_not_posted_and_the_button_may_sit_on_an_empty_seat() {
    let (mut run, _) = Run::start(&[ALICE, BOB, CAROL, DAVE], json!({}), 5);
    run.fold_round();
    let (_, small, big) = run.poker.spots.expect("spots");
    run.poker.abandon();
    let heir = (1..4).map(|step| (big + step) % 4).next().expect("seat");
    let chips = run.poker.seats[big].stack;
    run.poker.seats[heir].stack += chips;
    run.poker.seats[big].stack = 0;
    run.poker.seats[big].rank = Some(4);
    let at = run.at();
    let effects = run.poker.deal_next(&at);
    settle(&mut run.poker, effects, &at);
    let hand = run.poker.hand.as_ref().expect("hand");
    assert_eq!(hand.positions.button, small);
    assert_eq!(hand.positions.sb, None);
    assert_eq!(hand.positions.bb, heir);
    assert_eq!(hand.pot(), 20);
    assert_eq!(hand.players.len(), 3);
    assert_eq!(run.poker.chips(), 4_000);
    let state = run.view(ALICE);
    assert_eq!(state["board"]["hand"]["sb"], Value::Null);
}

#[test]
fn blinds_climb_after_the_chosen_number_of_hands_with_the_next_level_announced() {
    let options = json!({ "progression": "hands", "every": 10 });
    let (mut run, _) = Run::start(&[ALICE, BOB], options, 2);
    let blinds = run.view(ALICE)["board"]["blinds"].clone();
    assert_eq!(blinds["level"], 1);
    assert_eq!(blinds["next"], json!({ "small": 20, "big": 40 }));
    assert_eq!(blinds["in_hands"], 9);
    for _ in 0..10 {
        run.fold_round();
    }
    let state = run.view(ALICE);
    assert_eq!(state["board"]["hand"]["number"], 11);
    assert_eq!(state["board"]["blinds"]["level"], 2);
    assert_eq!(state["board"]["hand"]["small_blind"], 20);
    assert_eq!(state["board"]["hand"]["big_blind"], 40);
    let timed = json!({ "progression": "minutes", "every": 5 });
    let (mut clock, _) = Run::start(&[ALICE, BOB], timed, 4);
    assert_eq!(
        clock.view(ALICE)["board"]["blinds"]["at"],
        json!(1_000_000 + 300_000)
    );
    let flat = json!({ "progression": "off" });
    let (still, _) = Run::start(&[ALICE, BOB], flat, 4);
    assert_eq!(still.view(ALICE)["board"]["blinds"]["next"], Value::Null);
    clock.clock += Duration::from_secs(301);
    clock.fold_round();
    assert_eq!(clock.poker.hand.as_ref().expect("hand").big_blind, 40);
}

#[test]
fn a_silent_player_is_folded_or_checked_then_marked_away_until_back() {
    let (mut run, _) = Run::start(&[ALICE, BOB], json!({ "turn_s": 15 }), 8);
    let first = run.poker.to_act().expect("button acts");
    let seat = run.poker.seat_of(first).expect("seat");
    let before = run.clock;
    assert_eq!(
        run.poker.until(),
        Some(before + Duration::from_secs(15) + DEAL_DELAY)
    );
    run.wait();
    assert_eq!(run.poker.seats[seat].timeouts, 1);
    assert!(!run.poker.seats[seat].away);
    assert_eq!(run.poker.stage, Stage::Payout);
    run.wait();
    let other = run.poker.to_act().expect("new button acts");
    assert_ne!(other, first);
    run.passive(other);
    assert_eq!(run.poker.to_act(), Some(first));
    run.wait();
    assert!(run.poker.seats[seat].away);
    let log = run.poker.hand.as_ref().expect("hand").log.clone();
    let last = log.last().expect("entry");
    assert_eq!((last.seat, last.act, last.auto), (seat, Act::Check, true));
    assert_eq!(run.poker.to_act(), Some(first));
    assert_eq!(run.poker.until(), Some(run.clock + AWAY_GRACE));
    assert_eq!(run.view(BOB)["board"]["seats"][seat]["away"], true);
    assert_eq!(
        run.send(first, &json!({ "type": "back" })),
        Ok(vec![GameEffect::Public])
    );
    assert!(!run.poker.seats[seat].away);
    assert_eq!(run.poker.seats[seat].timeouts, 0);
}

#[test]
fn an_uncontested_winner_may_show_and_a_folded_player_never_can() {
    let (mut run, _) = Run::start(&[ALICE, BOB, CAROL], json!({}), 21);
    assert_eq!(
        run.send(ALICE, &json!({ "type": "show" })),
        Err(GameError::WrongPhase)
    );
    let mut folded = Vec::new();
    while run.poker.stage == Stage::Betting {
        let user = run.poker.to_act().expect("turn");
        run.send(user, &act("fold")).expect("fold");
        folded.push(user);
    }
    assert_eq!(run.poker.stage, Stage::Payout);
    let winner = [ALICE, BOB, CAROL]
        .into_iter()
        .find(|user| !folded.contains(user))
        .expect("winner");
    let seat = run.poker.seat_of(winner).expect("seat");
    let loser = folded[0];
    let loser_seat = run.poker.seat_of(loser).expect("seat");
    let hidden = run.view(loser);
    assert_eq!(hidden["board"]["seats"][seat]["cards"], Value::Null);
    assert_eq!(hidden["board"]["hand"]["result"]["uncontested"], true);
    assert_eq!(
        run.send(loser, &json!({ "type": "show" })),
        Err(GameError::IllegalMove)
    );
    assert_eq!(
        run.send(winner, &json!({ "type": "show" })),
        Ok(vec![GameEffect::Public])
    );
    assert_eq!(
        run.send(winner, &json!({ "type": "show" })),
        Err(GameError::IllegalMove)
    );
    let shown = run.view(loser);
    assert_eq!(
        shown["board"]["seats"][seat]["cards"]
            .as_array()
            .map(Vec::len),
        Some(2)
    );
    let watcher = run.view(WATCHER);
    assert_eq!(
        watcher["board"]["seats"][seat]["cards"],
        shown["board"]["seats"][seat]["cards"]
    );
    assert_eq!(watcher["board"]["seats"][loser_seat]["cards"], Value::Null);
    assert_eq!(
        run.send(ALICE, &json!({ "type": "muck", "value": false })),
        Ok(vec![GameEffect::Private(ALICE)])
    );
    assert_eq!(run.view(ALICE)["board"]["muck"], false);
    run.wait();
    let entry = run.view(loser)["journal"]["entries"][0].clone();
    for row in entry["players"].as_array().expect("players") {
        let cards = row["cards"].as_array().map(Vec::len);
        if row["seat"] == seat || row["seat"] == loser_seat {
            assert_eq!(cards, Some(2));
        } else {
            assert_eq!(cards, None);
        }
    }
    assert_eq!(entry["uncontested"], true);
}

#[test]
fn busted_players_become_spectators_and_the_last_one_standing_wins() {
    let (mut run, _) = Run::start(&[ALICE, BOB, CAROL], json!({ "stack": 500 }), 13);
    let mut guard = 0;
    let mut concluded = None;
    while run.poker.phase == Phase::Playing && guard < 2_000 {
        guard += 1;
        let effects = match run.poker.to_act() {
            Some(user) => run.send(user, &act("all_in")).expect("shove"),
            None => run.wait(),
        };
        for effect in effects {
            if let GameEffect::Concluded(ending) = effect {
                concluded = Some(ending.summary);
            }
        }
        assert_eq!(run.poker.chips(), 1_500);
        for user in [ALICE, BOB, CAROL] {
            let seat = run.poker.seat_of(user).expect("seat");
            if run.poker.seats[seat].rank.is_some() && run.poker.phase == Phase::Playing {
                assert!(!run.poker.holds(user));
                let state = run.view(user);
                assert_eq!(state["board"]["seats"][seat]["in_hand"], false);
                assert!(state["board"]["seats"][seat]["out"].is_number());
                assert_eq!(state["board"]["hand"]["legal"], Value::Null);
            }
        }
    }
    assert_eq!(run.poker.phase, Phase::Over);
    let mut ranks: Vec<usize> = run
        .poker
        .seats
        .iter()
        .filter_map(|seat| seat.rank)
        .collect();
    ranks.sort_unstable();
    assert_eq!(ranks, vec![1, 2, 3]);
    let winner = run
        .poker
        .seats
        .iter()
        .find(|seat| seat.rank == Some(1))
        .expect("winner");
    assert_eq!(winner.stack, 1_500);
    let summary = concluded.expect("result card");
    assert_eq!(summary["kind"], "poker");
    assert_eq!(summary["ranking"].as_array().map(Vec::len), Some(3));
    assert_eq!(summary["ranking"][0]["rank"], 1);
    let text = summary.to_string();
    for card in ordered_deck() {
        assert!(!text.contains(&format!("\"{}\"", card.code())));
    }
    let state = run.view(WATCHER);
    assert_eq!(state["phase"], "match_over");
    assert_eq!(state["board"]["ranking"].as_array().map(Vec::len), Some(3));
    let key = run.poker.journal_key();
    assert_eq!(
        run.send(BOB, &json!({ "type": "rematch" })),
        Err(GameError::NotHost)
    );
    let effects = run
        .send(ALICE, &json!({ "type": "rematch" }))
        .expect("rematch");
    assert!(effects.contains(&GameEffect::Phase(ActivityPhase::Playing)));
    assert_ne!(run.poker.journal_key(), key);
    assert_eq!(run.poker.journal_len(), 0);
    assert_eq!(run.poker.chips(), 1_500);
    assert!(run.poker.seats.iter().all(|seat| seat.rank.is_none()));
}

#[test]
fn a_player_who_leaves_forfeits_and_the_table_ends_without_humans() {
    let (mut run, _) = Run::start(&[ALICE, BOB, CAROL], json!({}), 17);
    let seat = run.poker.seat_of(CAROL).expect("seat");
    run.leave(CAROL);
    assert_eq!(run.poker.seats[seat].rank, Some(3));
    assert!(run.poker.seats[seat].left);
    assert_eq!(run.poker.chips(), 3_000);
    assert!(!run.poker.holds(CAROL));
    let hand = run.poker.hand.as_ref().expect("hand");
    let index = hand.index_of(seat).expect("dealt in");
    assert!(hand.players[index].folded);
    run.leave(BOB);
    while run.poker.phase == Phase::Playing {
        run.wait();
    }
    assert_eq!(run.poker.chips(), 3_000);
    let alice = run.poker.seat_of(ALICE).expect("seat");
    assert_eq!(run.poker.seats[alice].rank, Some(1));
    let (mut solo, _) = Run::start(&[DAVE], json!({ "bots": ["expert", "beginner"] }), 19);
    let effects = solo.leave(DAVE);
    assert!(effects.contains(&GameEffect::Phase(ActivityPhase::Finished)));
    assert_eq!(solo.poker.phase, Phase::Over);
    assert_eq!(solo.poker.chips(), 3_000);
    assert!(solo.poker.hand.is_none());
}

#[test]
fn bots_answer_their_turns_without_ever_seeing_another_hand() {
    let options =
        json!({ "bots": ["beginner", "intermediate", "confirmed", "expert"], "stack": 2000 });
    let (mut run, _) = Run::start(&[ALICE], options, 23);
    let mut guard = 0;
    while run.poker.phase == Phase::Playing && run.poker.hands_played() < 4 && guard < 500 {
        guard += 1;
        assert!(run.poker.thinking().is_none());
        match run.poker.to_act() {
            Some(user) => run.passive(user),
            None => {
                run.wait();
            }
        }
        assert_eq!(run.poker.chips(), 10_000);
    }
    assert!(run.poker.hands_played() >= 4 || run.poker.phase == Phase::Over);
    let labels: Vec<String> = run
        .poker
        .seats
        .iter()
        .filter_map(|seat| match seat.who {
            Who::Bot(level, number) => Some(format!("{number}:{}", level.key())),
            Who::Human(_) => None,
        })
        .collect();
    assert_eq!(labels.len(), 4);
    assert!(labels.contains(&"4:expert".to_string()));
}

#[test]
fn bet_sizes_are_checked_by_the_server() {
    let (mut run, _) = Run::start(&[ALICE, BOB, CAROL], json!({}), 29);
    let user = run.poker.to_act().expect("turn");
    let other = [ALICE, BOB, CAROL]
        .into_iter()
        .find(|candidate| *candidate != user)
        .expect("other");
    assert_eq!(run.send(other, &act("fold")), Err(GameError::NotYourTurn));
    assert_eq!(run.send(user, &act("dance")), Err(GameError::Malformed));
    assert_eq!(
        run.send(user, &act_to("raise", 25)),
        Err(GameError::InvalidBet)
    );
    assert_eq!(
        run.send(user, &act_to("raise", 1_001)),
        Err(GameError::InvalidBet)
    );
    assert_eq!(run.send(user, &act("check")), Err(GameError::IllegalMove));
    assert_eq!(
        run.send(user, &act_to("bet", 100)),
        Err(GameError::IllegalMove)
    );
    assert_eq!(run.send(WATCHER, &act("fold")), Err(GameError::NotAPlayer));
    let effects = run.send(user, &act_to("raise", 60)).expect("raise");
    assert!(effects.contains(&GameEffect::Public));
    let log = run.view(user)["board"]["hand"]["log"]
        .as_array()
        .expect("log")
        .clone();
    let last = log.last().expect("entry");
    assert_eq!(last["act"], "raise");
    assert_eq!(last["to"], 60);
}

fn hidden_leaks(poker: &Poker, viewer: UserId, at: &Table) {
    let state = poker.state_for(viewer, poker.journal_len().saturating_sub(2), at);
    let live = format!("{}{}", state["board"]["seats"], state["board"]["hand"]);
    for code in poker.hidden_from(Some(viewer)) {
        assert!(
            !live.contains(&format!("\"{code}\"")),
            "{code} leaked to {viewer:?}"
        );
    }
    let you = state["you"].as_u64();
    let betting = state["board"]["hand"]["stage"] == "betting";
    for seat in state["board"]["seats"].as_array().into_iter().flatten() {
        if seat["seat"].as_u64() == you || seat["cards"].is_null() {
            continue;
        }
        assert!(
            !betting,
            "cards of seat {} shown while betting",
            seat["seat"]
        );
        assert_eq!(seat["folded"], false, "folded cards shown");
    }
    let seat = poker.seat_of(viewer);
    let from = usize::try_from(state["journal"]["from"].as_u64().unwrap_or(0)).unwrap_or(0);
    let entries = state["journal"]["entries"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    for (entry, record) in entries.iter().zip(poker.history.iter().skip(from)) {
        assert_eq!(entry["number"], record.number);
        for (row, played) in entry["players"]
            .as_array()
            .expect("players")
            .iter()
            .zip(record.players.iter())
        {
            if row["cards"].is_null() || row["seat"].as_u64() == you {
                continue;
            }
            assert!(played.shown || seat == Some(played.seat));
            let folded = entry["actions"]
                .as_array()
                .into_iter()
                .flatten()
                .any(|action| action["seat"] == row["seat"] && action["act"] == "fold");
            assert!(!folded, "a folded hand was revealed in the history");
        }
    }
}

#[test]
fn a_long_match_trims_its_history_and_a_fresh_viewer_still_gets_it_from_the_start() {
    let (mut run, _) = Run::start(&[ALICE, BOB], json!({}), 31);
    let key = run.poker.journal_key();
    for _ in 0..HISTORY_MAX {
        run.fold_round();
    }
    assert_eq!(run.poker.journal_len(), HISTORY_MAX);
    assert_eq!(run.poker.journal_key(), key);
    run.fold_round();
    assert_eq!(run.poker.journal_len(), HISTORY_KEEP);
    assert_ne!(run.poker.journal_key(), key);
    let fresh = run.poker.state_for(WATCHER, 0, &run.at());
    assert_eq!(fresh["journal"]["from"], 0);
    assert_eq!(fresh["journal"]["round"], run.poker.journal_key());
    let entries = fresh["journal"]["entries"].as_array().expect("entries");
    assert_eq!(entries.len(), HISTORY_KEEP);
    assert_eq!(entries[0]["number"], HISTORY_MAX + 1 - HISTORY_KEEP + 1);
    assert_eq!(entries[HISTORY_KEEP - 1]["number"], HISTORY_MAX + 1);
}

#[test]
fn ten_thousand_random_hands_keep_every_chip_and_every_hidden_card() {
    let mut rng = StdRng::seed_from_u64(53);
    let mut hands = 0u32;
    let mut matches = 0u64;
    let mut showdowns = 0u32;
    let mut side_pots = 0u32;
    while hands < 10_000 {
        matches += 1;
        let humans = rng.gen_range(1..=8usize);
        let bots_max = if humans == 1 { 7 } else { (8 - humans).min(2) };
        let bots_min = usize::from(humans == 1);
        let bots: Vec<Level> = (0..rng.gen_range(bots_min..=bots_max))
            .map(|_| {
                if rng.gen_ratio(1, 6) {
                    Level::Intermediate
                } else {
                    Level::Beginner
                }
            })
            .collect();
        let hands_pace = rng.gen_bool(0.5);
        let options = json!({
            "stack": *STACKS.iter().choose(&mut rng).expect("stack"),
            "small_blind": *SMALL_BLINDS.iter().choose(&mut rng).expect("blind"),
            "progression": if hands_pace { "hands" } else { "off" },
            "every": if hands_pace { 10 } else { 0 },
            "bots": bots,
        });
        let players: Vec<UserId> = (0..humans)
            .map(|index| UserId::from_u64(1_000 * matches + index as u64 + 1))
            .collect();
        let (mut run, _) = Run::start(&players, options, matches);
        let total = run.poker.total();
        assert_eq!(run.poker.chips(), total);
        let mut steps = 0usize;
        while run.poker.phase == Phase::Playing
            && steps < 4_000
            && hands + run.poker.hands_played() < 10_050
        {
            steps += 1;
            run.clock += Duration::from_millis(50);
            let roll = rng.gen_range(0..1_000);
            let effects = if roll < 2 && run.players.len() > 1 {
                let gone = run.players[rng.gen_range(0..run.players.len())];
                run.leave(gone)
            } else if let Some(user) = run.poker.to_act().filter(|_| roll >= 20) {
                let legal = run.poker.legal_for(user).expect("legal");
                let range = legal.raise.or(legal.bet);
                let action = match rng.gen_range(0..100) {
                    0..=14 => act("fold"),
                    15..=39 => act("check"),
                    40..=64 => act("call"),
                    65..=79 => match range {
                        Some(range) => act_to(
                            if legal.bet.is_some() { "bet" } else { "raise" },
                            rng.gen_range(range.min..=range.max),
                        ),
                        None => act("call"),
                    },
                    80..=87 => act("all_in"),
                    _ => act_to("raise", rng.gen_range(0..6_000)),
                };
                run.send(user, &action).unwrap_or_default()
            } else if roll < 26 && run.poker.stage == Stage::Payout {
                let user = run.players[rng.gen_range(0..run.players.len())];
                run.send(user, &json!({ "type": "show" }))
                    .unwrap_or_default()
            } else if run.poker.until().is_some() {
                if run.poker.stage == Stage::Payout {
                    let outcome = run.poker.outcome.as_ref().expect("outcome");
                    showdowns += u32::from(!outcome.uncontested);
                    side_pots += u32::from(outcome.awards.len() > 1);
                }
                run.wait()
            } else {
                Vec::new()
            };
            for effect in &effects {
                if let GameEffect::Concluded(ending) = effect {
                    assert_eq!(ending.summary["kind"], "poker");
                }
            }
            assert_eq!(run.poker.chips(), total, "match {matches} step {steps}");
            let at = run.at();
            if let Some(viewer) = run.players.get(steps % run.players.len().max(1)) {
                hidden_leaks(&run.poker, *viewer, &at);
            }
            hidden_leaks(&run.poker, WATCHER, &at);
        }
        hands += run.poker.hands_played();
    }
    assert!(hands >= 10_000);
    assert!(showdowns > 500, "{showdowns}");
    assert!(side_pots > 50, "{side_pots}");
}
