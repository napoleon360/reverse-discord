use super::*;
use rcord_db::repos::stage;
use rcord_db::repos::voice_rights::Pace;
use rcord_proto::stage::StageRole;
use rcord_server::gateway::dispatcher::GatewayEvent;
use sqlx::pool::PoolConnection;
use sqlx::{Sqlite, SqlitePool};
use tokio::sync::Semaphore;

const OP_VOICE_STATE_UPDATE: u64 = 4;
const STEP: Duration = Duration::from_millis(5);
const STEPS_OF_A_READING: usize = 16;
const ROUNDS_ON_STAGE: usize = 14;
const EVERY_TURN: usize = usize::MAX >> 4;

fn reading_pool(state: &AppState) -> (&SqlitePool, usize) {
    (&state.db.rights, 4)
}

pub(super) struct Brake {
    pool: SqlitePool,
    held: Vec<PoolConnection<Sqlite>>,
}

impl Brake {
    pub(super) async fn on(state: &AppState) -> Self {
        let (pool, size) = reading_pool(state);
        let mut held = Vec::new();
        for _ in 0..size {
            held.push(pool.acquire().await.expect("a connection to hold"));
        }
        Self {
            pool: pool.clone(),
            held,
        }
    }

    pub(super) async fn step(&mut self) {
        let pool = self.pool.clone();
        let next = tokio::spawn(async move { pool.acquire().await.expect("a turn") });
        tokio::time::sleep(STEP).await;
        drop(self.held.pop());
        self.held.push(next.await.expect("a finished turn"));
        tokio::time::sleep(STEP).await;
    }
}

pub(super) struct Turns {
    state: AppState,
    gate: Arc<Semaphore>,
}

impl Turns {
    pub(super) fn on(state: &AppState) -> Self {
        let gate = Arc::new(Semaphore::new(0));
        let turns = gate.clone();
        let pace: Pace = Arc::new(move |_| {
            let turns = turns.clone();
            Box::pin(async move {
                let turn = turns.acquire().await;
                turn.map(tokio::sync::SemaphorePermit::forget)
                    .map_err(|_| sqlx::Error::PoolClosed)
            })
        });
        state.rights.rounds.keep_pace(Some(pace));
        Self {
            state: state.clone(),
            gate,
        }
    }

    pub(super) async fn step(&self) {
        self.gate.add_permits(1);
        tokio::time::sleep(STEP).await;
    }
}

impl Drop for Turns {
    fn drop(&mut self) {
        self.state.rights.rounds.keep_pace(None);
        self.gate.add_permits(EVERY_TURN);
    }
}

impl Scene {
    async fn rename(&self, from: &str, to: &str) {
        sqlx::query(&format!("ALTER TABLE {from} RENAME TO {to}"))
            .execute(&self.state.db.pool)
            .await
            .expect("a renamed table");
    }

    pub(super) async fn hide(&self, table: &str) {
        self.rename(table, &format!("{table}_away")).await;
    }

    pub(super) async fn show(&self, table: &str) {
        self.rename(&format!("{table}_away"), table).await;
    }

    pub(super) async fn set_quietly(
        &self,
        room: Room,
        id: Snowflake,
        allow: Permissions,
        deny: Permissions,
    ) {
        roles::upsert_overwrite(
            &self.state.db.pool,
            &ChannelOverwrite {
                channel_id: room.channel_id,
                target_id: id,
                target_kind: OverwriteTarget::Member,
                allow,
                deny,
            },
        )
        .await
        .expect("overwrite");
    }

    pub(super) fn send(
        &self,
        method: Method,
        path: &str,
        account: &Account,
        body: Value,
    ) -> tokio::task::JoinHandle<(StatusCode, Value)> {
        let request = self
            .api
            .client
            .request(method, format!("{}/api/v1{path}", self.api.http))
            .bearer_auth(&account.token)
            .json(&body);
        tokio::spawn(async move {
            let response = request.send().await.expect("an answer");
            let status = response.status();
            (status, response.json().await.unwrap_or(Value::Null))
        })
    }

    async fn asks(&self, account: &Account, change: Value) -> StatusCode {
        self.api
            .call(Method::PATCH, "/voice/state", account, change)
            .await
            .0
    }

    pub(super) async fn stage(&self) -> Room {
        let created = self
            .api
            .done(
                Method::POST,
                &format!("/guilds/{}/channels", self.room.guild_id),
                &self.owner,
                json!({ "name": "Conférence", "kind": "stage" }),
            )
            .await;
        Room {
            guild_id: self.room.guild_id,
            channel_id: created["id"].snowflake().expect("a stage"),
        }
    }

    pub(super) fn stage_role(&self, account: &Account) -> Option<StageRole> {
        self.state
            .voice
            .get(account.id)
            .and_then(|seat| seat.stage_role)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shown {
    Screen,
    Camera,
    Priority,
}

const SHOWN: [Shown; 3] = [Shown::Screen, Shown::Camera, Shown::Priority];

impl Shown {
    fn right(self) -> Permissions {
        match self {
            Self::Screen | Self::Camera => Permissions::STREAM,
            Self::Priority => Permissions::PRIORITY_SPEAKER,
        }
    }

    fn request(self, on: bool) -> Value {
        match self {
            Self::Screen => json!({ "self_stream": on }),
            Self::Camera => json!({ "self_video": on }),
            Self::Priority => json!({ "priority_speaking": on }),
        }
    }

    fn active(self, scene: &Scene) -> bool {
        scene
            .state
            .voice
            .get(scene.guest.id)
            .is_some_and(|seat| match self {
                Self::Screen => seat.self_stream,
                Self::Camera => seat.self_video,
                Self::Priority => seat.priority_speaking,
            })
    }
}

#[tokio::test]
async fn what_a_member_shows_stops_at_the_next_sweep_once_the_right_is_gone() {
    let scene = Scene::open().await;
    let _peer = scene.api.enter(&scene.guest, scene.room, &[]).await;
    let seat = scene.occupation_of(&scene.guest);
    for shown in SHOWN {
        scene
            .set_quietly(
                scene.room,
                scene.guest.id,
                shown.right(),
                Permissions::empty(),
            )
            .await;
        assert_eq!(
            scene.asks(&scene.guest, shown.request(true)).await,
            StatusCode::OK
        );
        assert!(shown.active(&scene), "{shown:?}");
        scene
            .set_quietly(
                scene.room,
                scene.guest.id,
                Permissions::empty(),
                shown.right(),
            )
            .await;
        assert!(
            scene.swept(async || !shown.active(&scene)).await,
            "{shown:?}"
        );
        assert_eq!(scene.occupation_of(&scene.guest), seat, "{shown:?}");
    }
}

#[tokio::test]
async fn a_right_withdrawn_while_it_cannot_be_read_is_applied_without_waiting_for_a_sweep() {
    let scene = Scene::open().await;
    let _peer = scene.api.enter(&scene.guest, scene.room, &[]).await;
    for shown in SHOWN {
        scene
            .set_quietly(
                scene.room,
                scene.guest.id,
                shown.right(),
                Permissions::empty(),
            )
            .await;
        assert_eq!(
            scene.asks(&scene.guest, shown.request(true)).await,
            StatusCode::OK
        );
        scene
            .set_quietly(
                scene.room,
                scene.guest.id,
                Permissions::empty(),
                shown.right(),
            )
            .await;
        scene.hide("member_roles").await;
        change_followed(&scene.state, scene.room.guild_id).await;
        assert!(scene.occupation_of(&scene.guest).is_some(), "{shown:?}");
        scene.show("member_roles").await;
        assert!(
            within(PROMPT, async || !shown.active(&scene)).await,
            "{shown:?}"
        );
    }
    scene
        .deny_quietly(scene.room, &scene.guest, Permissions::CONNECT)
        .await;
    scene.hide("member_roles").await;
    change_followed(&scene.state, scene.room.guild_id).await;
    scene.show("member_roles").await;
    assert!(within(PROMPT, async || scene.occupation_of(&scene.guest).is_none()).await);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_speaker_sent_back_to_the_audience_during_an_entry_arrives_as_a_listener() {
    let scene = Scene::open().await;
    let stage_room = scene.stage().await;
    let speakers = format!(
        "/channels/{}/stage/speakers/{}",
        stage_room.channel_id, scene.guest.id
    );
    scene.api.join(&scene.owner, stage_room).await;
    let _peer = scene.api.enter(&scene.guest, stage_room, &[]).await;
    assert_eq!(scene.stage_role(&scene.guest), Some(StageRole::Listener));
    for steps in 0..ROUNDS_ON_STAGE {
        scene
            .api
            .done(Method::POST, &speakers, &scene.owner, json!({}))
            .await;
        assert_eq!(scene.stage_role(&scene.guest), Some(StageRole::Speaker));
        let brake = Turns::on(&scene.state);
        let entry = scene.send(
            Method::POST,
            "/voice/join",
            &scene.guest,
            stage_room.target(),
        );
        tokio::time::sleep(STEP * 3).await;
        for _ in 0..steps {
            brake.step().await;
        }
        let withdrawal = scene.send(Method::DELETE, &speakers, &scene.owner, json!({}));
        tokio::time::sleep(STEP * 3).await;
        for _ in 0..80 {
            if withdrawal.is_finished() && entry.is_finished() {
                break;
            }
            brake.step().await;
        }
        drop(brake);
        assert_eq!(withdrawal.await.expect("withdrawal").0, StatusCode::OK);
        assert_eq!(entry.await.expect("entry").0, StatusCode::OK);
        assert!(
            !stage::is_speaker(&scene.state.db.pool, stage_room.channel_id, scene.guest.id)
                .await
                .expect("speakers"),
            "{steps} steps"
        );
        assert_eq!(
            scene.stage_role(&scene.guest),
            Some(StageRole::Listener),
            "{steps} steps"
        );
    }
}

impl Gateway {
    pub(super) async fn closes_within(&mut self, limit: Duration) -> bool {
        let deadline = Instant::now() + limit;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            match tokio::time::timeout(left, self.socket.next()).await {
                Ok(Some(Ok(Message::Close(_))) | None | Some(Err(_))) => return true,
                Ok(Some(Ok(_))) => {}
                Err(_) => return false,
            }
        }
    }
}

#[tokio::test]
async fn a_session_that_cannot_be_read_once_keeps_its_gateway_and_its_seat() {
    let scene = Scene::open().await;
    let bot = scene.bot().await;
    let mut played = scene.api.gateway(&bot.account).await;
    let _organ = scene.seat_bot(&bot, &mut played).await;
    let mut gateway = scene.api.gateway(&scene.guest).await;
    let _peer = scene.api.enter(&scene.guest, scene.room, &[]).await;
    scene.hide("users").await;
    for id in [scene.guest.id, bot.account.id] {
        let signal = GatewayEvent::user(id, "SESSIONS_REVOKED", json!({}));
        scene.state.events.send(signal).expect("a listener");
    }
    tokio::time::sleep(Duration::from_millis(300)).await;
    scene.show("users").await;
    assert!(!gateway.closes_within(Duration::from_millis(700)).await);
    assert!(!played.closes_within(Duration::from_millis(300)).await);
    assert!(scene.occupation_of(&scene.guest).is_some());
    assert!(scene.occupation_of(&bot.account).is_some());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_member_whose_rights_cannot_be_read_stays_in_the_room_they_sit_in() {
    let scene = Scene::open().await;
    let other = scene
        .api
        .voice_channel(&scene.owner, scene.room.guild_id, "Annexe")
        .await;
    let moved = format!(
        "/guilds/{}/voice-states/{}",
        scene.room.guild_id, scene.guest.id
    );
    for case in ["entry", "move"] {
        let _peer = scene.api.enter(&scene.guest, scene.room, &[]).await;
        let before = scene.state.voice.get(scene.guest.id).expect("a seat");
        for steps in 0..2 * STEPS_OF_A_READING {
            let mut brake = Brake::on(&scene.state).await;
            let answer = if case == "entry" {
                scene.send(
                    Method::POST,
                    "/voice/join",
                    &scene.guest,
                    scene.room.target(),
                )
            } else {
                scene.send(
                    Method::PATCH,
                    &moved,
                    &scene.owner,
                    json!({ "channel_id": other.channel_id }),
                )
            };
            tokio::time::sleep(STEP * 3).await;
            for _ in 0..steps {
                brake.step().await;
            }
            if answer.is_finished() {
                break;
            }
            let held = brake.held.last_mut().expect("a held connection");
            for step in [
                "PRAGMA query_only = OFF",
                "ALTER TABLE channel_overwrites RENAME TO channel_overwrites_away",
                "PRAGMA query_only = ON",
            ] {
                sqlx::query(step)
                    .execute(&mut **held)
                    .await
                    .expect("a hidden table");
            }
            drop(brake);
            let (status, _) = answer.await.expect("answer");
            scene.show("channel_overwrites").await;
            read_again(&scene.state).await;
            let seat = scene.state.voice.get(scene.guest.id);
            assert_eq!(
                seat.map(|seat| seat.guild_id),
                Some(before.guild_id),
                "{case}, {steps} steps, {status}"
            );
            if status.is_success() {
                break;
            }
            assert_eq!(
                seat.map(|seat| (seat.occupation, seat.channel_id)),
                Some((before.occupation, before.channel_id)),
                "{case}, {steps} steps, {status}"
            );
        }
        scene.leave(&scene.guest).await;
    }
}

#[tokio::test]
async fn a_bot_whose_rights_cannot_be_read_keeps_its_seat_and_opens_its_link_afterwards() {
    let scene = Scene::open().await;
    let bot = scene.bot().await;
    let mut gateway = scene.api.gateway(&bot.account).await;
    bot_voice::update(&scene.state, bot.account.id, Some(scene.room.target())).await;
    let update = gateway
        .dispatch("VOICE_SERVER_UPDATE", PATIENCE)
        .await
        .expect("a voice ticket");
    let seat = scene.occupation_of(&bot.account);
    let open = async |ticket: &Value| {
        let (mut socket, _) = tokio_tungstenite::connect_async(scene.api.ws("/api/v1/voice/bot"))
            .await
            .expect("bot voice upgrade");
        let hello = json!({ "op": "hello", "token": bot.account.token, "ticket": ticket });
        socket
            .send(Message::Text(hello.to_string().into()))
            .await
            .expect("hello");
        Link { socket }
    };
    scene.hide("channel_overwrites").await;
    let mut link = open(&update["ticket"]).await;
    assert_eq!(link.first().await["op"], "error");
    assert_eq!(scene.occupation_of(&bot.account), seat);
    scene.show("channel_overwrites").await;
    let renewed = gateway
        .dispatch("VOICE_SERVER_UPDATE", PATIENCE)
        .await
        .expect("another voice ticket");
    let mut link = open(&renewed["ticket"]).await;
    link.ready().await;
    assert_eq!(scene.occupation_of(&bot.account), seat);
}

#[tokio::test]
async fn a_member_of_a_call_is_muted_even_when_nothing_can_be_read() {
    let scene = Scene::open().await;
    scene.befriend(&scene.guest).await;
    let direct = scene.conversation(&[&scene.guest]).await;
    let mut gateway = scene.api.gateway(&scene.guest).await;
    scene.call(&scene.guest, &direct).await;
    let seat = scene.occupation_of(&scene.guest);
    scene.hide("dm_recipients").await;
    gateway
        .send(
            OP_VOICE_STATE_UPDATE,
            json!({ "dm_id": direct["dm_id"], "self_mute": true, "self_deaf": false }),
        )
        .await;
    let muted = within(PROMPT, async || {
        scene
            .state
            .voice
            .get(scene.guest.id)
            .is_some_and(|seat| seat.self_mute)
    })
    .await;
    scene.show("dm_recipients").await;
    assert!(muted);
    assert_eq!(scene.occupation_of(&scene.guest), seat);
}
