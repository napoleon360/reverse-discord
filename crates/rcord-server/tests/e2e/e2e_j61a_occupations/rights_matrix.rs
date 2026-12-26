use super::confirmations::Turns;
use super::*;
use rcord_db::repos::stage;
use rcord_proto::ids::UserId;
use rcord_proto::stage::StageRole;
use rcord_proto::voice::VoiceTarget;
use rcord_server::gateway::calls;
use rcord_server::gateway::voice_rights::{self, Entry};
use rcord_server::gateway::voice_state::VoiceState;

const STEPS: [usize; 6] = [0, 1, 2, 4, 7, 11];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Right {
    Session,
    Sight,
    Entry,
    Membership,
    Participation,
    Speech,
    Showing,
    Priority,
    Moderation,
    Invitation,
    Group,
    Friendship,
    BotSpeech,
}

const RIGHTS: [Right; 13] = [
    Right::Session,
    Right::Sight,
    Right::Entry,
    Right::Membership,
    Right::Participation,
    Right::Speech,
    Right::Showing,
    Right::Priority,
    Right::Moderation,
    Right::Invitation,
    Right::Group,
    Right::Friendship,
    Right::BotSpeech,
];

struct Board {
    scene: Scene,
    stage: Room,
    group: Snowflake,
    direct: Snowflake,
    carol: Account,
    bot: Account,
    device: SessionId,
}

impl Board {
    async fn open() -> Self {
        let scene = Scene::open().await;
        let stage = scene.stage().await;
        let carol = scene.api.authenticate("register", "carol_guest").await;
        for friend in [&scene.guest, &carol] {
            scene.befriend(friend).await;
        }
        let group = scene.conversation(&[&scene.guest, &carol]).await["dm_id"]
            .snowflake()
            .expect("a group");
        let direct = scene.conversation(&[&scene.guest]).await["dm_id"]
            .snowflake()
            .expect("a conversation");
        let bot = scene.bot().await.account;
        scene.api.enter(&scene.guest, scene.room, &[]).await;
        let device = scene.device(&scene.guest);
        scene.api.join(&scene.owner, stage).await;
        Self {
            scene,
            stage,
            group,
            direct,
            carol,
            bot,
            device,
        }
    }

    fn who(&self, right: Right) -> UserId {
        match right {
            Right::BotSpeech => self.bot.id,
            _ => self.scene.guest.id,
        }
    }

    fn room(&self, right: Right) -> Room {
        match right {
            Right::Moderation | Right::Invitation => self.stage,
            _ => self.scene.room,
        }
    }

    fn target(&self, right: Right) -> VoiceTarget {
        let room = self.room(right);
        match right {
            Right::Group => VoiceTarget::Dm(self.group),
            Right::Friendship => VoiceTarget::Dm(self.direct),
            _ => VoiceTarget::Guild {
                guild_id: room.guild_id,
                channel_id: room.channel_id,
            },
        }
    }

    fn seat(&self, right: Right) -> Option<VoiceState> {
        self.scene.state.voice.get(self.who(right))
    }

    async fn enters(&self, right: Right) -> bool {
        let holder = match right {
            Right::BotSpeech => (None, true),
            _ => (Some(self.device), false),
        };
        let state = &self.scene.state;
        let entry = voice_rights::enter(
            state,
            self.who(right),
            self.target(right),
            holder,
            VoiceMode::Sfu,
        );
        matches!(entry.await, Ok(Entry::Seated(_)))
    }

    async fn turn_session(&self, revoked: bool) {
        sqlx::query("UPDATE sessions SET revoked = ? WHERE id = ?")
            .bind(revoked)
            .bind(self.device.as_u64() as i64)
            .execute(&self.scene.state.db.pool)
            .await
            .expect("a session");
    }

    async fn give(&self, right: Right) {
        let scene = &self.scene;
        let pool = &scene.state.db.pool;
        let guild_id = scene.room.guild_id;
        let guest = scene.guest.id;
        let shown = Permissions::STREAM | Permissions::PRIORITY_SPEAKER;
        let nothing = Permissions::empty();
        match right {
            Right::Session => self.turn_session(false).await,
            Right::Membership => {
                guilds::add_member(pool, guild_id, guest)
                    .await
                    .expect("a member");
            }
            Right::Participation => {
                moderation::set_timeout(pool, guild_id, guest, None)
                    .await
                    .expect("a lifted timeout");
            }
            Right::Moderation => {
                let moderating = Permissions::MUTE_MEMBERS;
                scene
                    .set_quietly(self.stage, guest, moderating, nothing)
                    .await;
            }
            Right::Invitation => {
                scene.set_quietly(self.stage, guest, nothing, nothing).await;
                stage::grant_speaker(pool, self.stage.channel_id, guest, None, 1)
                    .await
                    .expect("a speaker");
            }
            Right::Group => {
                dms::add_recipient(pool, self.group, guest, 10)
                    .await
                    .expect("a recipient");
            }
            Right::Friendship => {
                sqlx::query("DELETE FROM relationships WHERE user_id = ? OR target_id = ?")
                    .bind(guest.as_u64() as i64)
                    .bind(guest.as_u64() as i64)
                    .execute(pool)
                    .await
                    .expect("no block");
            }
            Right::BotSpeech => {
                scene
                    .set_quietly(scene.room, self.bot.id, nothing, nothing)
                    .await;
            }
            _ => scene.set_quietly(scene.room, guest, shown, nothing).await,
        }
    }

    async fn take(&self, right: Right) {
        let scene = &self.scene;
        let pool = &scene.state.db.pool;
        let guild_id = scene.room.guild_id;
        let guest = scene.guest.id;
        let nothing = Permissions::empty();
        let denied = match right {
            Right::Sight => Permissions::VIEW_CHANNEL,
            Right::Entry => Permissions::CONNECT,
            Right::Speech | Right::BotSpeech => Permissions::SPEAK,
            Right::Showing => Permissions::STREAM,
            Right::Priority => Permissions::PRIORITY_SPEAKER,
            _ => nothing,
        };
        match right {
            Right::Session => self.turn_session(true).await,
            Right::Membership => {
                assert!(guilds::remove_member(pool, guild_id, guest)
                    .await
                    .expect("a departure"));
            }
            Right::Participation => {
                let until = i64::try_from(now_secs()).expect("a date") + 600;
                assert!(moderation::set_timeout(pool, guild_id, guest, Some(until))
                    .await
                    .expect("a timeout"));
            }
            Right::Moderation => scene.set_quietly(self.stage, guest, nothing, nothing).await,
            Right::Invitation => {
                stage::revoke_speaker(pool, self.stage.channel_id, guest)
                    .await
                    .expect("no speaker");
            }
            Right::Group => {
                dms::remove_recipient(pool, self.group, guest)
                    .await
                    .expect("a removal")
                    .expect("a recipient");
            }
            Right::Friendship => {
                friends::block(pool, scene.owner.id, guest)
                    .await
                    .expect("a block");
            }
            _ => {
                scene
                    .set_quietly(scene.room, self.who(right), nothing, denied)
                    .await;
            }
        }
    }

    fn enjoyed(&self, right: Right) -> bool {
        self.seat(right).is_some_and(|seat| match right {
            Right::Speech => !seat.speak_denied,
            Right::Showing => seat.may_stream,
            Right::Priority => seat.may_prioritize,
            Right::Moderation | Right::Invitation => seat.stage_role == Some(StageRole::Speaker),
            _ => true,
        })
    }

    async fn announce(&self, right: Right) {
        let scene = &self.scene;
        match right {
            Right::Group => calls::resync(
                &scene.state,
                self.group,
                &[scene.owner.id, self.carol.id],
                Some(scene.guest.id),
            ),
            Right::Friendship => calls::sever(&scene.state, scene.owner.id, scene.guest.id),
            _ => {
                change_followed(&scene.state, scene.room.guild_id).await;
            }
        }
    }

    async fn begin(&self, right: Right, moment: &str) {
        self.give(right).await;
        voice_state::leave(&self.scene.state, self.who(right));
        assert!(self.enters(right).await, "{right:?}, {moment}");
        assert!(self.enjoyed(right), "{right:?}, {moment}");
    }

    async fn is_over(&self, right: Right) -> bool {
        within(PROMPT, async || !self.enjoyed(right)).await
    }
}

#[tokio::test]
async fn every_right_ends_as_soon_as_its_loss_is_announced() {
    let board = Board::open().await;
    for right in RIGHTS {
        board.begin(right, "announced").await;
        board.take(right).await;
        assert!(board.enjoyed(right), "{right:?}");
        board.announce(right).await;
        assert!(!board.enjoyed(right), "{right:?}");
        board.give(right).await;
    }
}

#[tokio::test]
async fn every_right_lost_without_a_word_ends_at_the_next_sweep() {
    let board = Board::open().await;
    for right in RIGHTS {
        board.begin(right, "swept").await;
        board.take(right).await;
        board.scene.one_sweep().await;
        assert!(board.is_over(right).await, "{right:?}");
        board.give(right).await;
    }
}

#[tokio::test]
async fn every_right_lost_while_nothing_can_be_read_ends_once_the_reading_is_back() {
    let board = Board::open().await;
    let scene = &board.scene;
    let announced_in_memory = [Right::Group, Right::Friendship];
    for right in RIGHTS {
        board.begin(right, "unreadable").await;
        let seat = board.seat(right).map(|seat| seat.occupation);
        board.take(right).await;
        scene.hide("sessions").await;
        scene.hide("channels").await;
        if announced_in_memory.contains(&right) {
            scene.one_sweep().await;
        } else {
            board.announce(right).await;
        }
        assert!(board.enjoyed(right), "{right:?}");
        assert_eq!(
            board.seat(right).map(|seat| seat.occupation),
            seat,
            "{right:?}"
        );
        scene.show("channels").await;
        scene.show("sessions").await;
        assert!(board.is_over(right).await, "{right:?}");
        board.give(right).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn every_right_lost_during_an_entry_is_missing_when_the_entry_ends() {
    let board = Arc::new(Board::open().await);
    for right in RIGHTS {
        for steps in STEPS {
            board.begin(right, "entering").await;
            let brake = Turns::on(&board.scene.state);
            let entering = {
                let board = Arc::clone(&board);
                tokio::spawn(async move { board.enters(right).await })
            };
            for _ in 0..steps {
                brake.step().await;
            }
            board.take(right).await;
            let announcing = {
                let board = Arc::clone(&board);
                tokio::spawn(async move { board.announce(right).await })
            };
            tokio::time::sleep(Duration::from_millis(10)).await;
            for _ in 0..120 {
                if entering.is_finished() && announcing.is_finished() {
                    break;
                }
                brake.step().await;
            }
            drop(brake);
            entering.await.expect("an entry");
            announcing.await.expect("an announcement");
            assert!(!board.enjoyed(right), "{right:?}, {steps} steps");
        }
        board.give(right).await;
    }
}
