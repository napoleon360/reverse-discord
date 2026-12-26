use super::confirmations::Brake;
use super::*;
use crate::e2e_security::capture_logs;
use rcord_proto::stage::StageRole;
use rcord_server::gateway::dispatcher::GatewayEvent;
use rcord_server::gateway::voice_rights;

const SHORT: Duration = Duration::from_secs(2);
const UNHURRIED: Duration = Duration::from_secs(6);
const ONE_ROUND: Duration = Duration::from_millis(400);
const OUTAGE: Duration = Duration::from_secs(8);
const UNANSWERED: Duration = Duration::from_secs(32);
const NEXT_INVITATION: Duration = Duration::from_secs(20);
const RIGHTS: &str = "VOICE_RIGHTS_UPDATE";
const PEOPLE_AT_THE_DOOR: usize = 24;
const CROWD_IN_THE_LOG: u64 = 13;
const SEATS_ELSEWHERE: u64 = 3;

async fn hurried(relayed: bool) -> Scene {
    Scene::with_patience(relayed, None, Some(SHORT)).await
}

impl Scene {
    async fn doubts(&self) {
        read_again(&self.state).await;
    }

    async fn suspends(&self, account: &Account) -> bool {
        self.doubts().await;
        within(OUTAGE, async || self.state.voice.get(account.id).is_none()).await
            && self.keeps(account)
    }

    fn keeps(&self, account: &Account) -> bool {
        self.state
            .voice
            .held()
            .iter()
            .any(|(user_id, _)| *user_id == account.id)
    }

    async fn answers(&self, account: &Account, target: &Value) -> (StatusCode, Value) {
        self.api
            .call(Method::POST, "/voice/join", account, target.clone())
            .await
    }

    async fn stage_call(&self, method: Method, path: &str, account: &Account, body: Value) {
        self.api.done(method, path, account, body).await;
    }
}

impl Gateway {
    async fn told(&mut self, status: &str) -> Value {
        loop {
            let told = self
                .dispatch(RIGHTS, OUTAGE)
                .await
                .unwrap_or_else(|| panic!("never told {status}"));
            if told["status"] == status {
                return told;
            }
        }
    }

    async fn sees(&mut self, account: &Account) -> Option<Snowflake> {
        loop {
            let update = self
                .dispatch("VOICE_STATE_UPDATE", OUTAGE)
                .await
                .expect("a change of place");
            if update["user_id"].snowflake() == Some(account.id) {
                return update["channel_id"].snowflake();
            }
        }
    }
}

fn unreadable(answer: &(StatusCode, Value)) {
    assert_eq!(answer.0, StatusCode::SERVICE_UNAVAILABLE, "{}", answer.1);
    assert_eq!(answer.1["code"], 50005, "{}", answer.1);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn every_path_closes_at_the_suspension_and_opens_again_at_the_return() {
    let scene = hurried(true).await;
    let bot = scene.bot().await;
    scene
        .set_quietly(
            scene.room,
            scene.guest.id,
            Permissions::STREAM,
            Permissions::empty(),
        )
        .await;
    let mut played = scene.api.gateway(&bot.account).await;
    let mut organ = scene.seat_bot(&bot, &mut played).await;
    let mut watching = scene.api.gateway(&scene.owner).await;
    let mut concerned = scene.api.gateway(&scene.guest).await;
    let _peer = scene.api.enter(&scene.guest, scene.room, &[]).await;
    let shares = json!({ "self_stream": true });
    scene
        .api
        .done(Method::PATCH, "/voice/state", &scene.guest, shares)
        .await;
    let picture = [&[0xFF, 0xD8, 0xFF, 0xE0][..], &[0; 64][..]].concat();
    let published = scene
        .api
        .client
        .post(format!("{}/api/v1/voice/stream-preview", scene.api.http))
        .bearer_auth(&scene.guest.token)
        .body(picture)
        .send()
        .await
        .expect("a preview");
    assert_eq!(published.status(), StatusCode::OK);
    let preview = format!(
        "/channels/{}/stream-previews/{}",
        scene.room.channel_id, scene.guest.id
    );
    let mut link = scene.api.link(&scene.guest).await;
    link.ready().await;
    let key = scene.session_of(&scene.guest).await.expect("a session");
    assert_eq!(
        watching.sees(&scene.guest).await,
        Some(scene.room.channel_id)
    );

    scene.hide("channel_overwrites").await;
    assert!(scene.suspends(&scene.guest).await);
    assert!(within(OUTAGE, async || scene.keeps(&bot.account)).await);
    assert!(scene.loses(&scene.guest, &key).await, "relay session");
    assert!(link.closes_within(PROMPT).await, "relay link");
    assert!(organ.closes_within(PROMPT).await, "bot link");
    while watching.sees(&scene.guest).await.is_some() {}
    let told = concerned.told("suspended").await;
    assert_eq!(told["channel_id"].snowflake(), Some(scene.room.channel_id));
    assert!(concerned
        .dispatch("VOICE_STATE_UPDATE", Duration::from_millis(400))
        .await
        .is_none_or(|update| update["user_id"].snowflake() != Some(scene.guest.id)));
    unreadable(&scene.answers(&scene.guest, &scene.room.target()).await);
    assert!(scene.state.voice.get(scene.guest.id).is_none());
    assert!(scene.keeps(&scene.guest));

    scene.show("channel_overwrites").await;
    let (hidden, _) = scene
        .api
        .call(Method::GET, &preview, &scene.owner, json!(null))
        .await;
    assert_eq!(hidden, StatusCode::NOT_FOUND, "preview");
    concerned.told("ready").await;
    let _back = scene.api.enter(&scene.guest, scene.room, &[]).await;
    assert_eq!(
        watching.sees(&scene.guest).await,
        Some(scene.room.channel_id)
    );
    assert_ne!(scene.session_of(&scene.guest).await, Some(key));
    scene.api.link(&scene.guest).await.ready().await;
    let renewed = played
        .dispatch("VOICE_SERVER_UPDATE", OUTAGE)
        .await
        .expect("a ticket for the way back");
    scene.organ_with(&bot, &renewed).await.ready().await;
    assert!(played
        .dispatch(RIGHTS, Duration::from_millis(300))
        .await
        .is_none());
}

impl Scene {
    async fn organ_with(&self, bot: &Bot, update: &Value) -> Link {
        let (mut socket, _) = tokio_tungstenite::connect_async(self.api.ws("/api/v1/voice/bot"))
            .await
            .expect("bot voice upgrade");
        let hello =
            json!({ "op": "hello", "token": bot.account.token, "ticket": update["ticket"] });
        socket
            .send(Message::Text(hello.to_string().into()))
            .await
            .expect("hello");
        Link { socket }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_private_call_a_group_and_a_direct_link_are_announced_and_carried_on() {
    let scene = hurried(false).await;
    let carol = scene.api.authenticate("register", "carol_guest").await;
    for friend in [&scene.guest, &carol] {
        scene.befriend(friend).await;
    }
    let direct = scene.conversation(&[&scene.guest]).await;
    let group = scene.conversation(&[&scene.guest, &carol]).await;
    for conversation in [direct, group, scene.room.target()] {
        let place = conversation["dm_id"]
            .snowflake()
            .or(conversation["channel_id"].snowflake());
        let mut heard = scene.api.gateway(&scene.owner).await;
        let mut other = scene.api.gateway(&scene.guest).await;
        scene.call(&scene.owner, &conversation).await;
        scene.call(&scene.guest, &conversation).await;
        assert_eq!(heard.sees(&scene.guest).await, place);
        scene.hide("sessions").await;
        assert!(scene.suspends(&scene.guest).await, "{conversation}");
        assert!(within(OUTAGE, async || scene.keeps(&scene.owner)).await);
        other.told("suspended").await;
        scene.show("sessions").await;
        other.told("ready").await;
        heard.told("ready").await;
        scene.call(&scene.owner, &conversation).await;
        scene.call(&scene.guest, &conversation).await;
        let events = heard.overheard(Duration::from_millis(500)).await;
        assert!(
            events.iter().all(|(name, _)| name != "CALL_ENDED"),
            "{conversation}: {events:?}"
        );
        let last = events
            .iter()
            .filter(|(name, _)| name == "VOICE_STATE_UPDATE")
            .rfind(|(_, data)| data["user_id"].snowflake() == Some(scene.guest.id))
            .map(|(_, data)| data["channel_id"].snowflake());
        assert_eq!(last, Some(place), "{conversation}");
        assert!(!scene.state.voice.holds_any());
        scene.leave(&scene.guest).await;
        scene.leave(&scene.owner).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_conference_finds_its_speaker_and_its_raised_hands_again() {
    let scene = hurried(false).await;
    let stage = scene.stage().await;
    let carol = scene.api.authenticate("register", "carol_guest").await;
    guilds::add_member(&scene.state.db.pool, stage.guild_id, carol.id)
        .await
        .expect("a member");
    for account in [&scene.owner, &scene.guest, &carol] {
        scene.api.join(account, stage).await;
    }
    let at = |path: &str| format!("/channels/{}/stage{path}", stage.channel_id);
    scene
        .stage_call(
            Method::POST,
            &at(&format!("/speakers/{}", scene.guest.id)),
            &scene.owner,
            json!({}),
        )
        .await;
    scene
        .stage_call(Method::POST, &at("/request-speak"), &carol, json!({}))
        .await;
    let hand = |id| {
        scene
            .state
            .voice
            .get(id)
            .and_then(|seat| seat.request_to_speak_at)
    };
    let raised = hand(carol.id);
    assert!(raised.is_some());
    assert_eq!(scene.stage_role(&scene.guest), Some(StageRole::Speaker));
    scene.hide("channel_overwrites").await;
    assert!(scene.suspends(&scene.guest).await);
    for account in [&scene.owner, &carol] {
        assert!(within(OUTAGE, async || scene.keeps(account)).await);
    }
    scene.show("channel_overwrites").await;
    for account in [&carol, &scene.guest, &scene.owner] {
        scene.api.join(account, stage).await;
    }
    assert_eq!(scene.stage_role(&scene.guest), Some(StageRole::Speaker));
    assert_eq!(scene.stage_role(&carol), Some(StageRole::Listener));
    assert_eq!(hand(carol.id), raised);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn whoever_left_or_lost_the_right_during_the_suspension_does_not_come_back() {
    let scene = hurried(false).await;
    let carol = scene.api.authenticate("register", "carol_guest").await;
    let dave = scene.api.authenticate("register", "dave_guest").await;
    for member in [&carol, &dave] {
        guilds::add_member(&scene.state.db.pool, scene.room.guild_id, member.id)
            .await
            .expect("a member");
    }
    let mut gateways = Vec::new();
    for account in [&scene.guest, &carol, &dave] {
        gateways.push(scene.api.gateway(account).await);
        scene.api.join(account, scene.room).await;
    }
    scene.hide("channel_overwrites").await;
    assert!(scene.suspends(&scene.guest).await);
    for account in [&carol, &dave] {
        assert!(within(OUTAGE, async || scene.keeps(account)).await);
    }
    scene.leave(&scene.guest).await;
    assert!(!scene.keeps(&scene.guest));
    let everywhere = json!({ "password": PASSWORD });
    let (closed, answer) = scene
        .api
        .call(Method::POST, "/auth/logout", &dave, everywhere)
        .await;
    assert!(closed.is_success(), "{answer}");
    assert!(!scene.keeps(&dave));
    sqlx::query(
        "INSERT INTO channel_overwrites_away
         (channel_id, target_id, target_kind, allow_bits, deny_bits)
         VALUES (?, ?, 'member', 0, ?)",
    )
    .bind(scene.room.channel_id.as_u64() as i64)
    .bind(carol.id.as_u64() as i64)
    .bind(Permissions::CONNECT.bits() as i64)
    .execute(&scene.state.db.pool)
    .await
    .expect("a right taken during the outage");
    scene.show("channel_overwrites").await;
    let ended = gateways[1].told("ended").await;
    assert_eq!(ended["lost"], json!(["connect"]));
    assert!(within(OUTAGE, async || !scene.state.voice.holds_any()).await);
    assert_eq!(
        scene.enters(&carol, &scene.room.target()).await,
        StatusCode::FORBIDDEN
    );
    let told: Vec<_> = gateways[0]
        .overheard(Duration::from_millis(600))
        .await
        .into_iter()
        .filter(|(name, data)| name == RIGHTS && data["status"] == "ready")
        .collect();
    assert!(told.is_empty(), "{told:?}");
    assert_eq!(scene.state.voice.session_count(), 0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_kept_place_stays_taken_and_nobody_enters_while_nothing_can_be_read() {
    let scene = hurried(false).await;
    let carol = scene.api.authenticate("register", "carol_guest").await;
    guilds::add_member(&scene.state.db.pool, scene.room.guild_id, carol.id)
        .await
        .expect("a member");
    let limit = json!({ "user_limit": 1 });
    let path = format!("/channels/{}", scene.room.channel_id);
    scene
        .api
        .done(Method::PATCH, &path, &scene.owner, limit)
        .await;
    let mut gateway = scene.api.gateway(&scene.guest).await;
    scene.api.join(&scene.guest, scene.room).await;
    scene.hide("channel_overwrites").await;
    unreadable(&scene.answers(&carol, &scene.room.target()).await);
    assert!(scene.suspends(&scene.guest).await);
    unreadable(&scene.answers(&carol, &scene.room.target()).await);
    unreadable(&scene.answers(&scene.guest, &scene.room.target()).await);
    assert_eq!(scene.state.voice.session_count(), 0);
    scene.show("channel_overwrites").await;
    gateway.told("ready").await;
    let (full, answer) = scene.answers(&carol, &scene.room.target()).await;
    assert!(full.is_client_error(), "{answer}");
    assert!(scene.state.voice.get(carol.id).is_none());
    scene.api.join(&scene.guest, scene.room).await;
    assert!(scene.state.voice.get(scene.guest.id).is_some());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_gateway_closed_for_want_of_a_reading_keeps_the_place_until_the_return() {
    let scene = hurried(false).await;
    let mut watching = scene.api.gateway(&scene.owner).await;
    let mut gateway = scene.api.gateway(&scene.guest).await;
    scene.api.join(&scene.guest, scene.room).await;
    assert!(watching.sees(&scene.guest).await.is_some());
    tokio::time::sleep(SHORT).await;
    scene.hide("users").await;
    let signal = GatewayEvent::user(scene.guest.id, "SESSIONS_REVOKED", json!({}));
    scene.state.events.send(signal).expect("a listener");
    assert_eq!(
        gateway.told("suspended").await["channel_id"].snowflake(),
        Some(scene.room.channel_id)
    );
    assert!(gateway.closes_within(OUTAGE).await);
    assert!(within(PROMPT, async || scene.keeps(&scene.guest)).await);
    assert!(scene.state.voice.get(scene.guest.id).is_none());
    assert_eq!(watching.sees(&scene.guest).await, None);
    tokio::time::sleep(PROMPT / 2).await;
    assert!(
        scene.keeps(&scene.guest),
        "the closed gateway gave the place back"
    );
    scene.show("users").await;
    let _again = scene.api.gateway(&scene.guest).await;
    scene.api.join(&scene.guest, scene.room).await;
    assert_eq!(
        watching.sees(&scene.guest).await,
        Some(scene.room.channel_id)
    );
    assert!(within(OUTAGE, async || !scene.state.voice.holds_any()).await);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_person_learns_of_the_suspension_before_their_gateway_closes() {
    let scene = hurried(false).await;
    let mut gateway = scene.api.gateway(&scene.guest).await;
    for lasts in [false, true] {
        scene.api.join(&scene.guest, scene.room).await;
        scene.doubts().await;
        scene.hide("users").await;
        scene.doubts().await;
        gateway.told("suspended").await;
        if lasts {
            assert!(gateway.closes_within(PROMPT).await);
        } else {
            scene.show("users").await;
            gateway.told("ready").await;
            assert!(!gateway.closes_within(SHORT).await, "it can be read again");
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_bot_whose_gateway_closes_for_want_of_a_reading_comes_back_to_its_place() {
    let scene = hurried(false).await;
    let bot = scene.bot().await;
    let mut played = scene.api.gateway(&bot.account).await;
    let mut organ = scene.seat_bot(&bot, &mut played).await;
    tokio::time::sleep(SHORT).await;
    scene.hide("users").await;
    let signal = GatewayEvent::user(bot.account.id, "SESSIONS_REVOKED", json!({}));
    scene.state.events.send(signal).expect("a listener");
    assert!(played.closes_within(OUTAGE).await);
    assert!(organ.closes_within(PROMPT).await);
    tokio::time::sleep(PROMPT / 2).await;
    assert!(scene.keeps(&bot.account));
    assert!(scene.state.voice.get(bot.account.id).is_none());
    scene.show("users").await;
    assert!(within(OUTAGE, async || scene.state.voice.held().is_empty()).await);
    assert!(scene.state.voice.holds_any());
    let mut again = scene.api.gateway(&bot.account).await;
    let _organ = scene.seat_bot(&bot, &mut again).await;
    let seat = scene.state.voice.get(bot.account.id).expect("a seat");
    assert_eq!(seat.channel_id, scene.room.channel_id);
    assert!(!scene.state.voice.holds_any());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_database_lost_again_before_anybody_came_back_invites_everybody_again() {
    let scene = hurried(false).await;
    let bot = scene.bot().await;
    let mut played = scene.api.gateway(&bot.account).await;
    let _organ = scene.seat_bot(&bot, &mut played).await;
    let mut gateway = scene.api.gateway(&scene.guest).await;
    scene.api.join(&scene.guest, scene.room).await;
    scene.hide("channel_overwrites").await;
    assert!(scene.suspends(&scene.guest).await);
    assert!(within(OUTAGE, async || scene.keeps(&bot.account)).await);
    let mut brake = Brake::on(&scene.state).await;
    scene.show("channel_overwrites").await;
    let started = Instant::now();
    while !scene.state.voice.held().is_empty() {
        assert!(started.elapsed() < NEXT_INVITATION, "nobody was invited");
        brake.step().await;
    }
    scene.hide("channel_overwrites").await;
    drop(brake);
    gateway.told("ready").await;
    unreadable(&scene.answers(&scene.guest, &scene.room.target()).await);
    let told = gateway.dispatch(RIGHTS, UNANSWERED).await;
    assert!(told.is_none(), "{told:?}");
    scene.show("channel_overwrites").await;
    let invited = gateway.dispatch(RIGHTS, NEXT_INVITATION).await;
    assert_eq!(invited.expect("another invitation")["status"], "ready");
    scene.api.join(&scene.guest, scene.room).await;
    let seated = async || scene.state.voice.get(bot.account.id).is_some();
    assert!(within(NEXT_INVITATION, seated).await, "the bot");
    assert!(!scene.state.voice.holds_any());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_outage_is_written_once_at_the_suspension_and_once_at_the_return() {
    let scene = hurried(false).await;
    let mut crowd = Vec::new();
    for number in 0..CROWD_IN_THE_LOG {
        if number == CROWD_IN_THE_LOG / 2 {
            tokio::time::sleep(SHORT / 3).await;
        }
        crowd.push(scene.sits(number).await);
    }
    let seats: Vec<_> = scene.state.voice.seats();
    let (capture, guard) = capture_logs().await;
    scene.hide("channel_overwrites").await;
    scene.doubts().await;
    assert!(within(OUTAGE, async || scene.state.voice.seats().is_empty()).await);
    tokio::time::sleep(SHORT).await;
    scene.show("channel_overwrites").await;
    assert!(within(OUTAGE, async || scene.state.voice.held().is_empty()).await);
    tokio::time::sleep(PROMPT).await;
    drop(guard);
    let written = capture.text();
    let lines = |text: &str| {
        written
            .lines()
            .filter(|line| line.contains(text))
            .collect::<Vec<_>>()
    };
    let number = |line: &str, name: &str| {
        line.split_whitespace()
            .find_map(|field| field.strip_prefix(name)?.parse::<u64>().ok())
            .unwrap_or_default()
    };
    let suspended: Vec<_> = lines("voice suspended")
        .into_iter()
        .filter(|line| number(line, "seats=") + number(line, "late=") > SEATS_ELSEWHERE)
        .collect();
    assert_eq!(suspended.len(), 1, "{suspended:?}");
    let seats_at_once = number(suspended[0], "seats=");
    assert!(
        (1..CROWD_IN_THE_LOG).contains(&seats_at_once),
        "{suspended:?}"
    );
    let told = seats_at_once + number(suspended[0], "late=");
    assert_eq!(told, CROWD_IN_THE_LOG);
    let returned: Vec<_> = lines("may come back")
        .into_iter()
        .filter(|line| number(line, "suspended=") > SEATS_ELSEWHERE)
        .collect();
    assert_eq!(returned.len(), 1, "{returned:?}");
    assert_eq!(number(returned[0], "suspended="), CROWD_IN_THE_LOG);
    assert_eq!(number(returned[0], "invited="), CROWD_IN_THE_LOG);
    assert!(number(returned[0], "seconds=") >= SHORT.as_secs());
    assert!(!written.contains("Occupation("));
    for id in crowd {
        rcord_server::gateway::presence::disconnect(id, id);
    }
    for (_, seat) in seats {
        let session = seat.session.expect("a device").to_string();
        assert!(!suspended[0].contains(&session));
        assert!(!returned[0].contains(&session));
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_relay_restarted_during_the_suspension_takes_the_members_back() {
    let mut scene = hurried(true).await;
    let mut gateway = scene.api.gateway(&scene.guest).await;
    let _peer = scene.api.enter(&scene.guest, scene.room, &[]).await;
    scene.hide("channel_overwrites").await;
    assert!(scene.suspends(&scene.guest).await);
    scene.relay.task.abort();
    let control = scene.relay.control.to_string();
    assert!(
        within(PATIENCE, async || {
            TcpListener::bind(&control).await.is_ok()
        })
        .await
    );
    scene.relay = relay_on(&control).await;
    scene.show("channel_overwrites").await;
    gateway.told("ready").await;
    let _back = scene.api.enter(&scene.guest, scene.room, &[]).await;
    assert!(scene.session_of(&scene.guest).await.is_some());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_server_restarted_during_the_outage_lets_in_only_who_can_be_read() {
    let root = std::env::temp_dir().join(format!("rcord-j61a-restart-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("scratch directory");
    let file = root.join("rcord.db").to_string_lossy().replace('\\', "/");
    let database = format!("sqlite://{file}?mode=rwc");
    let scene = Scene::stored_in(false, Some(database.clone())).await;
    scene.api.join(&scene.guest, scene.room).await;
    scene.hide("channel_overwrites").await;
    let mut config = config_for(None);
    config.database_url = database;
    let (api, state) = serve(config, None).await;
    let again = Scene {
        api,
        state,
        relay: relay_on("127.0.0.1:0").await,
        wire: wire_to(scene.relay.control).await,
        owner: Account {
            token: scene.owner.token.clone(),
            id: scene.owner.id,
        },
        guest: Account {
            token: scene.guest.token.clone(),
            id: scene.guest.id,
        },
        room: scene.room,
    };
    unreadable(&again.answers(&again.guest, &again.room.target()).await);
    assert_eq!(again.state.voice.session_count(), 0);
    again.show("channel_overwrites").await;
    again.api.join(&again.guest, again.room).await;
    assert!(again.state.voice.get(again.guest.id).is_some());
    for state in [&scene.state, &again.state] {
        state.db.rights.close().await;
        state.db.pool.close().await;
    }
    drop((scene, again));
    let _ = std::fs::remove_dir_all(&root);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_crowd_at_the_door_and_slow_readings_never_make_an_outage() {
    let scene = hurried(false).await;
    let mut crowd = Vec::new();
    for number in 0..PEOPLE_AT_THE_DOOR {
        let id = scene.sits(number as u64).await;
        crowd.push(id);
    }
    let mut waiting = Vec::new();
    for number in 0..PEOPLE_AT_THE_DOOR {
        let id = scene.sits((PEOPLE_AT_THE_DOOR + number) as u64).await;
        voice_state::leave(&scene.state, id);
        waiting.push(id);
    }
    scene.api.join(&scene.guest, scene.room).await;
    let mut load = Vec::new();
    for person in waiting.clone() {
        let state = scene.state.clone();
        let target = rcord_proto::voice::VoiceTarget::Guild {
            guild_id: scene.room.guild_id,
            channel_id: scene.room.channel_id,
        };
        load.push(tokio::spawn(async move {
            loop {
                let _ = voice_rights::enter(&state, person, target, (None, false), VoiceMode::P2p)
                    .await;
            }
        }));
    }
    for _ in 0..4 {
        let rights = scene.state.db.rights.clone();
        load.push(tokio::spawn(busy_database::slowed(rights)));
        let state = scene.state.clone();
        load.push(tokio::spawn(async move {
            loop {
                read_again(&state).await;
            }
        }));
    }
    let until = Instant::now() + SHORT * 3;
    while Instant::now() < until {
        scene.doubts().await;
        assert!(!scene.state.voice.holds_any());
    }
    for task in load {
        task.abort();
    }
    for id in waiting {
        rcord_server::gateway::presence::disconnect(id, id);
    }
    for id in crowd {
        assert!(scene.state.voice.get(id).is_some());
        rcord_server::gateway::presence::disconnect(id, id);
    }
    assert!(scene.state.voice.get(scene.guest.id).is_some());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_reading_missed_once_suspends_nobody_however_old_the_last_one() {
    let scene = Scene::with_patience(false, None, Some(UNHURRIED)).await;
    let mut watching = scene.api.gateway(&scene.owner).await;
    scene.api.join(&scene.guest, scene.room).await;
    let seat = scene.occupation_of(&scene.guest);
    for age in [Duration::ZERO, Duration::ZERO, UNHURRIED] {
        tokio::time::sleep(age).await;
        scene.hide("channel_overwrites").await;
        scene.doubts().await;
        tokio::time::sleep(ONE_ROUND).await;
        scene.show("channel_overwrites").await;
        assert!(within(OUTAGE, async || scene.state.voice.due().is_empty()).await);
    }
    assert!(!scene.state.voice.holds_any());
    assert_eq!(scene.occupation_of(&scene.guest), seat);
    let departures = watching
        .overheard(Duration::from_millis(300))
        .await
        .into_iter()
        .filter(|(name, data)| name == "VOICE_STATE_UPDATE" && data["channel_id"].is_null())
        .count();
    assert_eq!(departures, 0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_right_lost_is_explained_to_its_person_and_to_nobody_else() {
    let scene = hurried(false).await;
    let stage = scene.stage().await;
    let (none, stream) = (Permissions::empty(), Permissions::STREAM);
    scene
        .set_quietly(scene.room, scene.guest.id, stream, none)
        .await;
    let mut watching = scene.api.gateway(&scene.owner).await;
    let mut concerned = scene.api.gateway(&scene.guest).await;
    scene.api.join(&scene.guest, scene.room).await;
    let shares = json!({ "self_stream": true });
    scene
        .api
        .done(Method::PATCH, "/voice/state", &scene.guest, shares)
        .await;
    for (allow, deny, status, lost) in [
        (none, stream, "reduced", "stream"),
        (none, stream | Permissions::SPEAK, "reduced", "speak"),
        (none, Permissions::CONNECT, "ended", "connect"),
    ] {
        scene
            .set_quietly(scene.room, scene.guest.id, allow, deny)
            .await;
        scene.doubts().await;
        let told = concerned.told(status).await;
        assert_eq!(told["lost"], json!([lost]));
        assert_eq!(told["channel_id"].snowflake(), Some(scene.room.channel_id));
    }
    scene.api.join(&scene.guest, stage).await;
    let speaker = format!(
        "/channels/{}/stage/speakers/{}",
        stage.channel_id, scene.guest.id
    );
    scene
        .stage_call(Method::POST, &speaker, &scene.owner, json!({}))
        .await;
    scene
        .stage_call(Method::DELETE, &speaker, &scene.owner, json!(null))
        .await;
    assert_eq!(concerned.told("reduced").await["lost"], json!(["stage"]));
    let leaked = watching
        .overheard(Duration::from_millis(300))
        .await
        .into_iter()
        .filter(|(name, _)| name == RIGHTS)
        .count();
    assert_eq!(leaked, 0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn whoever_loses_the_right_between_the_invitation_and_the_return_stays_out() {
    let scene = hurried(false).await;
    let deny = json!({
        "target_kind": "member",
        "allow": 0,
        "deny": Permissions::CONNECT.bits(),
    });
    for lost in ["the room", "the guild", "the device"] {
        let name = format!("invited_{}", lost.replace(' ', "_"));
        let invited = scene.api.authenticate("register", &name).await;
        guilds::add_member(&scene.state.db.pool, scene.room.guild_id, invited.id)
            .await
            .expect("a member");
        let mut gateway = scene.api.gateway(&invited).await;
        scene.api.join(&invited, scene.room).await;
        voice_rights::suspend_person(&scene.state, invited.id);
        gateway.told("ready").await;
        assert!(
            scene.state.voice.holds_any() && !scene.keeps(&invited),
            "{lost}"
        );
        let (method, path, account, body) = match lost {
            "the room" => (
                Method::PUT,
                format!(
                    "/channels/{}/overwrites/{}",
                    scene.room.channel_id, invited.id
                ),
                &scene.owner,
                deny.clone(),
            ),
            "the guild" => (
                Method::DELETE,
                format!("/guilds/{}/members/{}", scene.room.guild_id, invited.id),
                &scene.owner,
                json!({}),
            ),
            _ => (Method::POST, "/auth/logout".into(), &invited, json!({})),
        };
        scene.stage_call(method, &path, account, body).await;
        let refused = scene.enters(&invited, &scene.room.target()).await;
        assert!(refused.is_client_error(), "{lost}: {refused}");
        assert!(scene.state.voice.get(invited.id).is_none(), "{lost}");
        voice_state::leave(&scene.state, invited.id);
    }
}
