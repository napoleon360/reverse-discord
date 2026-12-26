use super::*;
use futures_util::poll;
use rcord_db::repos::stage;
use rcord_proto::stage::StageRole;
use rcord_server::gateway::presence;
use rcord_server::gateway::voice_round::Change;
use std::pin::pin;
use std::sync::mpsc::channel;
use tokio::sync::mpsc::unbounded_channel;

const NEW_PASSWORD: &str = "une autre phrase secrete 42";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Loss {
    RoleChanged,
    RoleDeleted,
    RoleTakenBack,
    ExceptionWritten,
    ExceptionRemoved,
    ExceptionsDropped,
    ChannelMoved,
    ChannelsSorted,
    ChannelDeleted,
    CategoryDeleted,
    Kicked,
    Banned,
    TimedOut,
    Gone,
    ServerDeleted,
    ServerGivenAway,
    GroupLeft,
    Blocked,
    DeviceRevoked,
    OthersRevoked,
    SignedOut,
    PasswordChanged,
    RevokedByAnAdministrator,
    SuspendedByAnAdministrator,
    AccountDeleted,
    RobotDeleted,
    RobotTokenReset,
    SpeakerSentBack,
    MutedInTheServer,
}

const LOSSES: [Loss; 29] = [
    Loss::RoleChanged,
    Loss::RoleDeleted,
    Loss::RoleTakenBack,
    Loss::ExceptionWritten,
    Loss::ExceptionRemoved,
    Loss::ExceptionsDropped,
    Loss::ChannelMoved,
    Loss::ChannelsSorted,
    Loss::ChannelDeleted,
    Loss::CategoryDeleted,
    Loss::Kicked,
    Loss::Banned,
    Loss::TimedOut,
    Loss::Gone,
    Loss::ServerDeleted,
    Loss::ServerGivenAway,
    Loss::GroupLeft,
    Loss::Blocked,
    Loss::DeviceRevoked,
    Loss::OthersRevoked,
    Loss::SignedOut,
    Loss::PasswordChanged,
    Loss::RevokedByAnAdministrator,
    Loss::SuspendedByAnAdministrator,
    Loss::AccountDeleted,
    Loss::RobotDeleted,
    Loss::RobotTokenReset,
    Loss::SpeakerSentBack,
    Loss::MutedInTheServer,
];

const NOTHING_LEFT_TO_DO: [Loss; 1] = [Loss::RobotTokenReset];

struct Case {
    scene: Scene,
    phone: Account,
    category: Snowflake,
    role: Snowflake,
    robot: Option<(Bot, Gateway)>,
    group: Snowflake,
    direct: Snowflake,
    stage: Room,
}

type Request<'a> = (Method, String, &'a Account, Value);

impl Case {
    async fn of(loss: Loss) -> Self {
        let scene = Scene::with_relay(false).await;
        let given = scene.voice_given_by_a_role().await;
        let role = given.rsplit('/').next().and_then(Snowflake::parse_decimal);
        let guild = format!("/guilds/{}", scene.room.guild_id);
        let category = scene
            .api
            .done(
                Method::POST,
                &format!("{guild}/channels"),
                &scene.owner,
                json!({ "name": "Coulisses", "kind": "category" }),
            )
            .await["id"]
            .snowflake()
            .expect("a category");
        let backstage = Room {
            channel_id: category,
            ..scene.room
        };
        let nothing = Permissions::empty();
        scene
            .set_quietly(
                backstage,
                scene.guest.id,
                nothing,
                Permissions::VIEW_CHANNEL,
            )
            .await;
        let mut case = Self {
            phone: scene.phone().await,
            category,
            role: role.expect("a role"),
            robot: None,
            group: scene.room.guild_id,
            direct: scene.room.guild_id,
            stage: scene.room,
            scene,
        };
        case.seat(loss).await;
        case
    }

    async fn seat(&mut self, loss: Loss) {
        let scene = &self.scene;
        let pool = &scene.state.db.pool;
        let guest = &scene.guest;
        let nothing = Permissions::empty();
        match loss {
            Loss::ExceptionsDropped => {
                let shown = Permissions::VIEW_CHANNEL;
                scene
                    .set_quietly(scene.room, guest.id, shown, nothing)
                    .await;
                sqlx::query("UPDATE channels SET parent_id = ? WHERE id = ?")
                    .bind(self.category.as_u64() as i64)
                    .bind(scene.room.channel_id.as_u64() as i64)
                    .execute(pool)
                    .await
                    .expect("a channel in its category");
            }
            Loss::CategoryDeleted => {
                let category = Room {
                    channel_id: self.category,
                    ..scene.room
                };
                let connect = Permissions::CONNECT;
                scene
                    .set_quietly(category, guest.id, connect, nothing)
                    .await;
                for (statement, what) in [
                    (
                        "DELETE FROM channel_overwrites WHERE channel_id = ?1",
                        scene.room.channel_id,
                    ),
                    (
                        "UPDATE channels SET parent_id = ?2 WHERE id = ?1",
                        scene.room.channel_id,
                    ),
                    (
                        "UPDATE roles SET permissions = permissions & ~?3 WHERE guild_id = ?1",
                        scene.room.guild_id,
                    ),
                ] {
                    sqlx::query(statement)
                        .bind(what.as_u64() as i64)
                        .bind(self.category.as_u64() as i64)
                        .bind(connect.bits() as i64)
                        .execute(pool)
                        .await
                        .expect("a right that comes from the category");
                }
            }
            Loss::GroupLeft | Loss::Blocked => {
                let carol = scene.api.authenticate("register", "carol_guest").await;
                for friend in [guest, &carol] {
                    scene.befriend(friend).await;
                }
                let group = scene.conversation(&[guest, &carol]).await;
                let direct = scene.conversation(&[guest]).await;
                let called = if loss == Loss::Blocked {
                    &direct
                } else {
                    &group
                };
                scene.call(guest, called).await;
                self.group = group["dm_id"].snowflake().expect("a group");
                self.direct = direct["dm_id"].snowflake().expect("a conversation");
                return;
            }
            Loss::ServerGivenAway => {
                scene.api.join(&scene.owner, scene.room).await;
                return;
            }
            Loss::RobotDeleted | Loss::RobotTokenReset => {
                let bot = scene.bot().await;
                let connect = Permissions::CONNECT | Permissions::SPEAK;
                scene
                    .set_quietly(scene.room, bot.account.id, connect, nothing)
                    .await;
                let mut gateway = scene.api.gateway(&bot.account).await;
                drop(scene.seat_bot(&bot, &mut gateway).await);
                self.robot = Some((bot, gateway));
                return;
            }
            Loss::SpeakerSentBack => {
                let stage = scene.stage().await;
                scene.api.join(&scene.owner, stage).await;
                stage::grant_speaker(pool, stage.channel_id, guest.id, None, 1)
                    .await
                    .expect("a speaker");
                scene.api.join(guest, stage).await;
                assert_eq!(scene.stage_role(guest), Some(StageRole::Speaker));
                self.stage = stage;
                return;
            }
            Loss::RevokedByAnAdministrator | Loss::SuspendedByAnAdministrator => {
                scene.owner_runs_the_instance().await;
            }
            _ => {}
        }
        self.scene
            .api
            .join(&self.scene.guest, self.scene.room)
            .await;
    }

    fn request(&self, loss: Loss) -> (&'static str, Request<'_>) {
        let Scene {
            owner, guest, room, ..
        } = &self.scene;
        let Room {
            guild_id,
            channel_id,
        } = *room;
        let guild = format!("/guilds/{guild_id}");
        let channel = format!("/channels/{channel_id}");
        let member = format!("{guild}/members/{}", guest.id);
        let role = format!("{guild}/roles/{guild_id}");
        let robot = || {
            let (bot, _) = self.robot.as_ref().expect("a robot");
            format!("/applications/{}", bot.application_id)
        };
        let denied =
            json!({ "target_kind": "member", "allow": 0, "deny": Permissions::CONNECT.bits() });
        let parent = json!({ "parent_id": self.category });
        let sorted = json!([{ "id": channel_id, "position": 0, "parent_id": self.category }]);
        let changed = json!({ "current_password": PASSWORD, "new_password": NEW_PASSWORD });
        let none = json!({});
        let (delete, patch, post, put) = (Method::DELETE, Method::PATCH, Method::POST, Method::PUT);
        match loss {
            Loss::RoleChanged => (
                "UPDATE OF permissions ON roles",
                (patch, role, owner, json!({ "permissions": 0 })),
            ),
            Loss::RoleDeleted => (
                "DELETE ON roles",
                (delete, format!("{guild}/roles/{}", self.role), owner, none),
            ),
            Loss::RoleTakenBack => (
                "DELETE ON member_roles",
                (delete, format!("{member}/roles/{}", self.role), owner, none),
            ),
            Loss::ExceptionWritten => (
                "INSERT ON channel_overwrites",
                (
                    put,
                    format!("{channel}/overwrites/{}", guest.id),
                    owner,
                    denied,
                ),
            ),
            Loss::ExceptionRemoved => (
                "DELETE ON channel_overwrites",
                (
                    delete,
                    format!("{channel}/overwrites/{}", self.role),
                    owner,
                    none,
                ),
            ),
            Loss::ExceptionsDropped => (
                "DELETE ON channel_overwrites",
                (post, format!("{channel}/sync-permissions"), owner, none),
            ),
            Loss::ChannelMoved => (
                "UPDATE OF parent_id ON channels",
                (patch, channel, owner, parent),
            ),
            Loss::ChannelsSorted => (
                "UPDATE OF parent_id ON channels",
                (patch, format!("{guild}/channels"), owner, sorted),
            ),
            Loss::ChannelDeleted => ("DELETE ON channels", (delete, channel, owner, none)),
            Loss::CategoryDeleted => (
                "DELETE ON channels",
                (delete, format!("/channels/{}", self.category), owner, none),
            ),
            Loss::Kicked => ("DELETE ON guild_members", (delete, member, owner, none)),
            Loss::Banned => (
                "DELETE ON guild_members",
                (put, format!("{guild}/bans/{}", guest.id), owner, none),
            ),
            Loss::TimedOut => (
                "INSERT ON guild_member_sanctions",
                (
                    patch,
                    format!("{member}/timeout"),
                    owner,
                    json!({ "duration_secs": 600 }),
                ),
            ),
            Loss::Gone => (
                "DELETE ON guild_members",
                (delete, format!("{guild}/members/me"), guest, none),
            ),
            Loss::ServerDeleted => ("DELETE ON guilds", (delete, guild, owner, none)),
            Loss::ServerGivenAway => (
                "UPDATE OF owner_id ON guilds",
                (
                    put,
                    format!("{guild}/owner"),
                    owner,
                    json!({ "user_id": guest.id }),
                ),
            ),
            Loss::GroupLeft => (
                "DELETE ON dm_recipients",
                (
                    delete,
                    format!("/dms/{}/recipients/{}", self.group, guest.id),
                    guest,
                    none,
                ),
            ),
            Loss::Blocked => (
                "UPDATE OF kind ON relationships",
                (put, format!("/friends/{}/block", guest.id), owner, none),
            ),
            Loss::DeviceRevoked => (
                "UPDATE OF revoked ON sessions",
                (
                    delete,
                    format!("/auth/sessions/{}", self.scene.device(guest)),
                    &self.phone,
                    none,
                ),
            ),
            Loss::OthersRevoked => (
                "UPDATE OF revoked ON sessions",
                (delete, "/auth/sessions".into(), &self.phone, none),
            ),
            Loss::SignedOut => (
                "UPDATE OF revoked ON sessions",
                (post, "/auth/logout".into(), guest, none),
            ),
            Loss::PasswordChanged => (
                "UPDATE OF revoked ON sessions",
                (post, "/auth/password".into(), &self.phone, changed),
            ),
            Loss::RevokedByAnAdministrator => (
                "UPDATE OF revoked ON sessions",
                (
                    post,
                    format!("/admin/users/{}/revoke-sessions", guest.id),
                    owner,
                    none,
                ),
            ),
            Loss::SuspendedByAnAdministrator => (
                "UPDATE OF is_disabled ON users",
                (
                    patch,
                    format!("/admin/users/{}", guest.id),
                    owner,
                    json!({ "is_disabled": true }),
                ),
            ),
            Loss::AccountDeleted => (
                "DELETE ON sessions",
                (
                    delete,
                    "/users/@me".into(),
                    guest,
                    json!({ "password": PASSWORD }),
                ),
            ),
            Loss::RobotDeleted => ("DELETE ON applications", (delete, robot(), owner, none)),
            Loss::RobotTokenReset => (
                "UPDATE OF bot_token_hash ON applications",
                (post, format!("{}/bot/reset-token", robot()), owner, none),
            ),
            Loss::SpeakerSentBack => (
                "DELETE ON stage_speakers",
                (
                    delete,
                    format!(
                        "/channels/{}/stage/speakers/{}",
                        self.stage.channel_id, guest.id
                    ),
                    owner,
                    none,
                ),
            ),
            Loss::MutedInTheServer => (
                "INSERT ON guild_member_sanctions",
                (
                    patch,
                    format!("{guild}/voice-states/{}", guest.id),
                    owner,
                    json!({ "server_mute": true }),
                ),
            ),
        }
    }

    fn applied(&self, loss: Loss) -> bool {
        let scene = &self.scene;
        let seat = |account: &Account| scene.state.voice.get(account.id);
        match loss {
            Loss::ServerGivenAway => seat(&scene.owner).is_none(),
            Loss::RobotDeleted => self
                .robot
                .as_ref()
                .is_some_and(|(bot, _)| seat(&bot.account).is_none()),
            Loss::RobotTokenReset => self
                .robot
                .as_ref()
                .is_some_and(|(bot, _)| !presence::is_connected(bot.account.id)),
            Loss::SpeakerSentBack => scene.stage_role(&scene.guest) == Some(StageRole::Listener),
            Loss::MutedInTheServer => seat(&scene.guest).is_some_and(|seat| seat.server_mute),
            _ => seat(&scene.guest).is_none(),
        }
    }

    async fn applied_while_the_rest_waits(&self, loss: Loss) -> (StatusCode, bool) {
        let pool = &self.scene.state.db.pool;
        let (writing, (method, path, account, body)) = self.request(loss);
        for statement in [
            "CREATE TABLE written (id INTEGER PRIMARY KEY)".to_owned(),
            format!(
                "CREATE TRIGGER told AFTER {writing} BEGIN INSERT INTO written VALUES (NULL); END"
            ),
        ] {
            sqlx::query(&statement)
                .execute(pool)
                .await
                .expect("a trigger");
        }
        let mut taken = Vec::new();
        for _ in 1..POOLED_CONNECTIONS {
            taken.push(pool.acquire().await.expect("a connection"));
        }
        let mut last = pool.acquire().await.expect("the last connection");
        let (tell, mut told) = unbounded_channel();
        let (go, wait) = channel::<()>();
        last.lock_handle()
            .await
            .expect("the last connection")
            .set_update_hook(move |change| {
                if change.table == "written" {
                    let _ = tell.send(());
                    let _ = wait.recv();
                }
            });
        drop(last);
        let answer = self.scene.send(method, &path, account, body);
        let written = tokio::time::timeout(PATIENCE, told.recv()).await;
        assert!(matches!(written, Ok(Some(()))), "{loss:?} was not written");
        let mut next = pin!(pool.acquire());
        assert!(poll!(&mut next).is_pending(), "{loss:?}");
        assert!(!self.applied(loss), "{loss:?}");
        drop(go);
        let mut last = next.await.expect("the connection of the writing");
        let applied = within(PROMPT, async || self.applied(loss)).await;
        let to_answer = if NOTHING_LEFT_TO_DO.contains(&loss) {
            PATIENCE
        } else {
            PROMPT / 10
        };
        let waited = !within(to_answer, async || answer.is_finished()).await;
        last.lock_handle()
            .await
            .expect("the last connection")
            .remove_update_hook();
        drop(last);
        drop(taken);
        assert!(applied, "{loss:?} waits for the rest of its request");
        (answer.await.expect("an answer").0, waited)
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn every_kind_of_loss_reaches_the_voice_while_the_rest_of_its_request_still_waits() {
    let mut over_with_the_writing = Vec::new();
    for loss in LOSSES {
        let case = Case::of(loss).await;
        assert!(!case.applied(loss), "{loss:?}");
        let (status, waited) = case.applied_while_the_rest_waits(loss).await;
        assert!(status.is_success(), "{loss:?}: {status}");
        if !waited {
            over_with_the_writing.push(loss);
        }
    }
    assert_eq!(over_with_the_writing, NOTHING_LEFT_TO_DO);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_writing_is_marked_whether_it_succeeds_fails_or_is_dropped_before_its_end() {
    let scene = Scene::with_relay(false).await;
    let _gateway = scene.api.gateway(&scene.guest).await;
    let (room, guest, state) = (scene.room, &scene.guest, &scene.state);
    let nothing = Permissions::empty();
    for ending in ["succeeds", "fails", "is dropped"] {
        scene.api.join(guest, room).await;
        read_again(state).await;
        scene
            .set_quietly(room, guest.id, nothing, Permissions::CONNECT)
            .await;
        tokio::time::sleep(PROMPT / 4).await;
        assert!(scene.occupation_of(guest).is_some(), "{ending}: unmarked");
        let change = Change::of(state, Mark::Guild(room.guild_id));
        match ending {
            "succeeds" => assert!(change.write(async { Ok::<_, ()>(()) }).await.is_ok()),
            "fails" => assert!(change.write(async { Err::<(), _>(()) }).await.is_err()),
            _ => {
                let writing = change.write(std::future::pending::<()>());
                let dropped = tokio::time::timeout(Duration::from_millis(10), writing).await;
                assert!(dropped.is_err());
            }
        }
        let out = within(PROMPT, async || scene.occupation_of(guest).is_none()).await;
        assert!(out, "{ending}");
        assert!(change.followed().await, "{ending}: a later reading ended");
        scene.set_quietly(room, guest.id, nothing, nothing).await;
    }
}
