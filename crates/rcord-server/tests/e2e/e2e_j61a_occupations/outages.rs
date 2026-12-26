use super::confirmations::Brake;
use super::*;
use rcord_proto::stage::StageRole;
use rcord_proto::{VOICE_RIGHTS_UNREADABLE, VOICE_RIGHTS_UNREADABLE_CODE};
use rcord_server::gateway::dispatcher::GatewayEvent;
use std::future::Future;

const OP_VOICE_STATE_UPDATE: u64 = 4;

impl Scene {
    async fn answers_unreadable(&self, what: &str, method: Method, path: &str, body: Value) {
        self.unreadable_for(what, method, path, &self.guest, body)
            .await;
    }

    async fn unreadable_for(
        &self,
        what: &str,
        method: Method,
        path: &str,
        account: &Account,
        body: Value,
    ) {
        let (status, answer) = self.api.call(method, path, account, body).await;
        assert_eq!(
            (status, answer["code"].as_i64()),
            (
                StatusCode::SERVICE_UNAVAILABLE,
                Some(i64::from(VOICE_RIGHTS_UNREADABLE_CODE))
            ),
            "{what}: {answer}"
        );
    }
}

#[tokio::test]
async fn every_door_says_it_cannot_read_when_only_the_rights_are_out_of_reach() {
    let scene = Scene::open().await;
    let guild_id = scene.room.guild_id;
    let stage = scene.stage().await;
    let elsewhere = scene
        .api
        .voice_channel(&scene.owner, guild_id, "Ailleurs")
        .await;
    let generator = scene
        .api
        .voice_channel(&scene.owner, guild_id, "Créer un salon")
        .await;
    scene
        .api
        .done(
            Method::PATCH,
            &format!("/channels/{}", generator.channel_id),
            &scene.owner,
            json!({ "is_temp_voice_generator": true }),
        )
        .await;
    let carol = scene.api.authenticate("register", "carol_guest").await;
    guilds::add_member(&scene.state.db.pool, guild_id, carol.id)
        .await
        .expect("a member");
    scene.befriend(&scene.guest).await;
    let direct = scene.conversation(&[&scene.guest]).await;
    let bot = scene.bot().await;
    let mut played = scene.api.gateway(&bot.account).await;
    bot_voice::update(&scene.state, bot.account.id, Some(scene.room.target())).await;
    let update = played
        .dispatch("VOICE_SERVER_UPDATE", PATIENCE)
        .await
        .expect("a voice ticket");
    let mut gateway = scene.api.gateway(&scene.guest).await;
    let mut peer = scene.api.enter(&scene.guest, scene.room, &[]).await;
    scene.api.join(&carol, stage).await;
    scene.call(&scene.owner, &direct).await;
    let accounts = [&scene.owner, &scene.guest, &carol, &bot.account];
    let seats = || accounts.map(|account| scene.occupation_of(account));
    let before = seats();
    assert!(before.iter().all(Option::is_some));

    let listing = format!("/guilds/{guild_id}/channels");
    let rooms = async || {
        let account = &scene.owner;
        scene
            .api
            .done(Method::GET, &listing, account, json!({}))
            .await
    };
    let listed = rooms().await;

    scene.state.db.rights.close().await;

    let join = "/voice/join";
    scene
        .answers_unreadable("entry again", Method::POST, join, scene.room.target())
        .await;
    scene
        .answers_unreadable("other room", Method::POST, join, elsewhere.target())
        .await;
    scene
        .answers_unreadable("stage", Method::POST, join, stage.target())
        .await;
    scene
        .answers_unreadable("own room", Method::POST, join, generator.target())
        .await;
    scene
        .answers_unreadable("call", Method::POST, join, direct.clone())
        .await;
    for shown in ["self_stream", "self_video", "priority_speaking"] {
        scene
            .answers_unreadable(shown, Method::PATCH, "/voice/state", json!({ shown: true }))
            .await;
    }
    let dm_id = direct["dm_id"].snowflake().expect("a conversation");
    scene
        .unreadable_for(
            "ring",
            Method::POST,
            &format!("/dms/{dm_id}/call/ring"),
            &scene.owner,
            json!({}),
        )
        .await;
    let moderated = format!("/guilds/{guild_id}/voice-states/{}", scene.guest.id);
    for change in [
        json!({ "channel_id": elsewhere.channel_id }),
        json!({ "channel_id": elsewhere.channel_id, "server_mute": true }),
    ] {
        scene
            .unreadable_for("move", Method::PATCH, &moderated, &scene.owner, change)
            .await;
    }
    assert!(
        !voice::moderation(&scene.state.db.pool, guild_id, scene.guest.id)
            .await
            .expect("sanctions")
            .expect("a member")
            .server_mute
    );
    let speaker = format!("/channels/{}/stage/speakers/{}", stage.channel_id, carol.id);
    scene
        .unreadable_for("promotion", Method::POST, &speaker, &scene.owner, json!({}))
        .await;
    assert_eq!(scene.stage_role(&carol), Some(StageRole::Listener));

    let mut link = scene.api.link(&scene.guest).await;
    let refused = link.first().await;
    assert_eq!(refused["op"], "error");
    assert_eq!(refused["message"], VOICE_RIGHTS_UNREADABLE);
    let (mut socket, _) = tokio_tungstenite::connect_async(scene.api.ws("/api/v1/voice/bot"))
        .await
        .expect("bot voice upgrade");
    let hello = json!({ "op": "hello", "token": bot.account.token, "ticket": update["ticket"] });
    socket
        .send(Message::Text(hello.to_string().into()))
        .await
        .expect("hello");
    let refused = Link { socket }.first().await;
    assert_eq!(refused["op"], "error");
    assert_eq!(refused["message"], VOICE_RIGHTS_UNREADABLE);
    bot_voice::update(&scene.state, bot.account.id, Some(elsewhere.target())).await;
    let refused = played
        .dispatch("VOICE_STATE_REFUSED", PATIENCE)
        .await
        .expect("a refusal");
    assert_eq!(refused["code"], VOICE_RIGHTS_UNREADABLE_CODE, "{refused}");

    let shows = json!({ "guild_id": guild_id, "channel_id": scene.room.channel_id,
        "self_mute": true, "self_deaf": false, "self_video": true });
    gateway.send(OP_VOICE_STATE_UPDATE, shows).await;
    let guest = || scene.state.voice.get(scene.guest.id).expect("a seat");
    assert!(within(PROMPT, async || guest().self_mute).await);
    let event = GatewayEvent::user(scene.guest.id, "SESSIONS_REVOKED", json!({}));
    scene.state.events.send(event).expect("a listener");
    change_followed(&scene.state, guild_id).await;
    scene.one_sweep().await;
    assert!(!guest().self_video);
    assert_eq!(seats(), before);
    let key = peer.key().to_string();
    assert_eq!(
        scene.session_of(&scene.guest).await.as_deref(),
        Some(key.as_str())
    );
    peer.service();
    let (status, answer) = scene.api.subscribe(&scene.guest, &key).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    assert_eq!(rooms().await, listed);

    let device = scene.device(&scene.guest);
    scene
        .api
        .done(Method::POST, "/auth/logout", &scene.guest, json!({}))
        .await;
    assert_eq!(scene.occupation_of(&scene.guest), None, "{device}");
    assert!(gateway.closes_within(PROMPT).await);
    assert!(scene.loses(&scene.guest, &key).await);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_change_begun_when_the_rights_go_out_of_reach_leaves_everyone_where_they_were() {
    let scene = Scene::open().await;
    let stage = scene.stage().await;
    let phone = scene.phone().await;
    scene.befriend(&scene.guest).await;
    let direct = scene.conversation(&[&scene.guest]).await;
    let _peer = scene.api.enter(&scene.guest, scene.room, &[]).await;
    let desktop = scene.state.voice.get(scene.guest.id).expect("a seat");
    let away = "channel_overwrites_away";

    let brake = Brake::on(&scene.state).await;
    let taken = scene.send(Method::POST, "/voice/join", &phone, scene.room.target());
    tokio::time::sleep(Duration::from_millis(20)).await;
    sqlx::query(&format!("ALTER TABLE channel_overwrites RENAME TO {away}"))
        .execute(&scene.state.db.pool)
        .await
        .expect("a hidden table");
    drop(brake);
    let (status, answer) = taken.await.expect("an answer");
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{answer}");
    let seat = scene.state.voice.get(scene.guest.id).expect("a seat");
    assert_eq!(
        (seat.occupation, seat.session),
        (desktop.occupation, desktop.session)
    );
    scene.show("channel_overwrites").await;
    assert_eq!(
        scene.enters(&phone, &scene.room.target()).await,
        StatusCode::OK
    );
    assert_ne!(
        scene.device(&scene.guest),
        desktop.session.expect("a device")
    );

    scene.call(&scene.owner, &direct).await;
    let dm_id = direct["dm_id"].snowflake().expect("a conversation");
    let rung = || {
        let calls = scene.state.voice.calls_for(scene.guest.id);
        calls
            .iter()
            .any(|call| call.dm_id == dm_id && call.ringing.contains(&scene.guest.id))
    };
    assert!(rung());
    let seat = scene.occupation_of(&scene.guest);
    scene.hide("dm_recipients").await;
    assert_eq!(
        scene.enters(&phone, &direct).await,
        StatusCode::SERVICE_UNAVAILABLE
    );
    assert!(rung(), "the call rings on");
    assert_eq!(scene.occupation_of(&scene.guest), seat);
    scene.show("dm_recipients").await;
    assert_eq!(scene.enters(&phone, &direct).await, StatusCode::OK);
    assert!(!rung());
    scene.leave(&phone).await;
    scene.leave(&scene.owner).await;

    scene.api.join(&scene.owner, stage).await;
    scene.api.join(&phone, stage).await;
    let speaker = format!(
        "/channels/{}/stage/speakers/{}",
        stage.channel_id, scene.guest.id
    );
    scene
        .api
        .done(Method::POST, &speaker, &scene.owner, json!({}))
        .await;
    assert_eq!(scene.stage_role(&scene.guest), Some(StageRole::Speaker));
    let seat = scene.occupation_of(&scene.guest);
    let brake = Brake::on(&scene.state).await;
    let demoted = scene.send(Method::DELETE, &speaker, &scene.owner, json!({}));
    let heard = within(PROMPT, async || {
        scene.stage_role(&scene.guest) == Some(StageRole::Listener)
    })
    .await;
    drop(brake);
    assert!(heard, "a demotion never waits for a reading");
    assert_eq!(demoted.await.expect("an answer").0, StatusCode::OK);
    assert_eq!(scene.occupation_of(&scene.guest), seat);

    let brake = Brake::on(&scene.state).await;
    let revoked = scene.send(Method::POST, "/auth/logout", &phone, json!({}));
    let left = within(PROMPT, async || scene.occupation_of(&scene.guest).is_none()).await;
    drop(brake);
    assert!(left, "a revoked device never waits for a reading");
    assert_eq!(revoked.await.expect("an answer").0, StatusCode::OK);
}

impl Scene {
    async fn despite_one_failure<T>(&self, asked: impl Future<Output = T>) -> T {
        self.hide("channel_overwrites").await;
        let (answer, ()) = tokio::join!(asked, async {
            tokio::time::sleep(Duration::from_millis(60)).await;
            self.show("channel_overwrites").await;
        });
        answer
    }
}

#[tokio::test]
async fn a_reading_that_fails_once_is_made_again_before_any_answer() {
    let scene = Scene::open().await;
    let guild_id = scene.room.guild_id;
    let stage = scene.stage().await;
    let guest = &scene.guest;
    let nothing = Permissions::empty();
    scene
        .set_quietly(scene.room, guest.id, Permissions::STREAM, nothing)
        .await;
    let bot = scene.bot().await;
    let mut played = scene.api.gateway(&bot.account).await;
    let room = scene.room.target();
    let entered = scene.despite_one_failure(scene.enters(guest, &room)).await;
    assert_eq!(entered, StatusCode::OK, "entry");
    let seat = scene.occupation_of(guest);
    let entered = scene.despite_one_failure(scene.enters(guest, &room)).await;
    assert_eq!(entered, StatusCode::OK, "entry again");
    assert_eq!(scene.occupation_of(guest), seat);
    let mut link = scene.despite_one_failure(scene.api.link(guest)).await;
    link.ready().await;
    let shows = json!({ "self_video": true, "self_stream": true });
    let shown = scene.api.call(Method::PATCH, "/voice/state", guest, shows);
    let (status, answer) = scene.despite_one_failure(shown).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    scene
        .despite_one_failure(change_followed(&scene.state, guild_id))
        .await;
    assert!(scene
        .state
        .voice
        .get(guest.id)
        .is_some_and(|seat| seat.self_stream));
    let link = scene
        .despite_one_failure(scene.seat_bot(&bot, &mut played))
        .await;
    drop(link);
    scene.api.join(&scene.owner, stage).await;
    let entered = scene
        .despite_one_failure(scene.enters(guest, &stage.target()))
        .await;
    assert_eq!(entered, StatusCode::OK, "stage");
}

pub(super) fn only_for_tests(code: &[(String, String)]) -> Vec<String> {
    let declared = code.iter().flat_map(|(_, code)| {
        code.split("#[cfg(test)]mod")
            .skip(1)
            .filter_map(|rest| rest.split_once(';'))
            .map(|(name, _)| format!("{name}.rs"))
            .filter(|name| {
                name.chars()
                    .all(|letter| letter.is_alphanumeric() || "._".contains(letter))
            })
    });
    declared.collect()
}

pub(super) fn sources(directory: &Path, found: &mut Vec<(String, String)>) {
    for entry in std::fs::read_dir(directory).expect("the sources") {
        let path = entry.expect("a source").path();
        if path.is_dir() {
            sources(&path, found);
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            let text = std::fs::read_to_string(&path).expect("a source");
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            found.push((name.into_owned(), text.split_whitespace().collect()));
        }
    }
}

#[test]
fn one_place_reads_the_rights_and_gives_or_ends_a_seat_after_reading() {
    let mut code = Vec::new();
    sources(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut code,
    );
    let tests = only_for_tests(&code);
    assert!(tests.contains(&"chance.rs".to_owned()));
    code.retain(|(name, _)| !tests.contains(name));
    for (_, code) in &mut code {
        let served = code.find("#[cfg(test)]").unwrap_or(code.len());
        code.truncate(served);
    }
    for (only_there, place) in [
        ("db.rights", "voice_round.rs"),
        ("load(&pool", "voice_round.rs"),
        ("voice.ask(", "voice_round.rs"),
        ("voice.open_line(", "voice_round.rs"),
        ("voice.begin_round(", "voice_round.rs"),
        ("voice.begin_slice(", "voice_round.rs"),
        (".conclude_round(", "voice_round.rs"),
        ("voice.claim(", "voice_rights.rs"),
        ("voice.settle(", "voice_rights.rs"),
        ("voice.settle_move(", "voice_rights.rs"),
    ] {
        let users: Vec<&str> = code
            .iter()
            .filter(|(_, code)| code.contains(only_there))
            .map(|(name, _)| name.as_str())
            .collect();
        assert_eq!(users, [place], "{only_there}");
    }
    let doors = [
        ("voice_state.rs", 0),
        ("voice_rights.rs", 0),
        ("voice_round.rs", 0),
        ("bot_voice.rs", 1),
        ("relay.rs", 1),
        ("calls.rs", 0),
        ("connection.rs", 2),
    ];
    for (door, greetings) in doors {
        let (_, door_code) = code
            .iter()
            .find(|(name, _)| name == door)
            .expect("a door of the voice");
        for reading in [
            "channel_permissions(",
            "require_channel_permission(",
            "restriction(",
            "sessions::alive(",
            "guilds::is_member(",
            "blocked_between(",
            "stage::role(",
        ] {
            assert!(!door_code.contains(reading), "{door}: {reading}");
        }
        let identities = ["::authenticate(", "::authenticate_bot("]
            .iter()
            .map(|reading| door_code.matches(reading).count())
            .sum::<usize>();
        assert_eq!(identities, greetings, "{door}: who they are, read twice");
    }
}
