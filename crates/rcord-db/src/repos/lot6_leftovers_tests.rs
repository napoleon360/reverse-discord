use super::applications::{self, InstallRecord, Seating};
use super::j61a_tests::{opened, scratch, up_to, url_of};
use super::{
    attachments, bookmarks, channels, erasing, export, gif_library, guilds, ignores, inbox,
    instance, messages, official_bot, polls, public_web, reminders, roles, search, system, threads,
    users,
};
use crate::Db;
use rcord_proto::ids::{
    ApplicationId, AttachmentId, ChannelId, GuildId, MessageId, RoleId, ThreadId, UserId,
};
use rcord_proto::oauth::ShownApplication;
use rcord_proto::rest::Role;
use rcord_proto::role_style::RoleStyle;
use rcord_proto::social::SearchSort;
use rcord_proto::Permissions;
use sqlx::SqlitePool;

const ALICE: UserId = UserId::from_u64(1);
const BOB: UserId = UserId::from_u64(2);
const SYSTEM: UserId = UserId::from_u64(3);
const GUILD: GuildId = GuildId::from_u64(10);
const OTHER: GuildId = GuildId::from_u64(11);
const QUIET: ChannelId = ChannelId::from_u64(20);
const BUSY: ChannelId = ChannelId::from_u64(21);
const ELSEWHERE: ChannelId = ChannelId::from_u64(22);
const LINES: i64 = 1_250;

async fn run(pool: &SqlitePool, sql: &str) {
    sqlx::raw_sql(sql).execute(pool).await.expect(sql);
}

async fn count(pool: &SqlitePool, sql: &str) -> i64 {
    sqlx::query_scalar(sql).fetch_one(pool).await.expect(sql)
}

#[tokio::test]
async fn the_last_time_a_room_stopped_being_adult_is_read_back_from_the_audit_log() {
    let directory = scratch("adult-past");
    let path = directory.join("base.db");
    let pool = opened(&path).await;
    up_to(88).run(&pool).await.expect("0088");
    run(
        &pool,
        "INSERT INTO users (id, username, username_canonical, password_hash) VALUES (1, 'alice', 'alice', 'h');
         INSERT INTO guilds (id, name, owner_id) VALUES (10, 'Atelier', 1), (11, 'Autre', 1);
         INSERT INTO channels (id, guild_id, name, kind, position, nsfw, adult_until) VALUES
            (20, 10, 'jamais', 'text', 0, 0, 0),
            (21, 10, 'une-fois', 'text', 1, 0, 0),
            (22, 10, 'remarque', 'text', 2, 1, 0),
            (23, 10, 'deux-fois', 'text', 3, 0, 0),
            (24, 10, 'deja-date', 'text', 4, 0, 777),
            (25, 10, 'illisible', 'text', 5, 0, 0),
            (26, 10, 'autres-formes', 'text', 6, 0, 0),
            (27, 11, 'autre-serveur', 'text', 0, 0, 0);
         INSERT INTO audit_logs (id, guild_id, actor_id, target_id, action_type, changes_json) VALUES
            (100, 10, 1, 20, 'channel_update', '{\"old\":{\"nsfw\":false},\"new\":{\"nsfw\":false,\"name\":\"jamais\"}}'),
            (101, 10, 1, 20, 'channel_update', '{\"old\":{\"nsfw\":false},\"new\":{\"nsfw\":true}}'),
            (110, 10, 1, 21, 'channel_update', '{\"old\":{\"nsfw\":false},\"new\":{\"nsfw\":true}}'),
            (111, 10, 1, 21, 'channel_update', '{\"old\":{\"nsfw\":true},\"new\":{\"nsfw\":false}}'),
            (112, 10, 1, 21, 'channel_update', '{\"old\":{\"nsfw\":false},\"new\":{\"nsfw\":false,\"topic\":\"x\"}}'),
            (120, 10, 1, 22, 'channel_update', '{\"old\":{\"nsfw\":true},\"new\":{\"nsfw\":false}}'),
            (121, 10, 1, 22, 'channel_update', '{\"old\":{\"nsfw\":false},\"new\":{\"nsfw\":true}}'),
            (130, 10, 1, 23, 'channel_update', '{\"old\":{\"nsfw\":true},\"new\":{\"nsfw\":false}}'),
            (131, 10, 1, 23, 'channel_update', '{\"old\":{\"nsfw\":false},\"new\":{\"nsfw\":true}}'),
            (132, 10, NULL, 23, 'channel_update', '{\"old\":{\"nsfw\":true},\"new\":{\"nsfw\":false}}'),
            (140, 10, 1, 24, 'channel_update', '{\"old\":{\"nsfw\":true},\"new\":{\"nsfw\":false}}'),
            (150, 10, 1, 25, 'channel_update', '{\"old\":{\"nsfw\":true},\"new\":{\"nsf'),
            (151, 10, 1, 25, 'channel_update', NULL),
            (152, 10, 1, 25, 'channel_update', ''),
            (160, 10, 1, 26, 'channel_update', '{\"require_tag\":{\"old\":true,\"new\":false}}'),
            (161, 10, 1, 26, 'channel_update', '{\"summary_withdrawn\":{\"id\":\"5\",\"reports\":2}}'),
            (162, 10, 1, 26, 'channel_delete', '{\"old\":{\"nsfw\":true},\"new\":null}'),
            (163, 10, 1, 26, 'channel_update', '[1,2]'),
            (170, 10, 1, 27, 'channel_update', '{\"old\":{\"nsfw\":true},\"new\":{\"nsfw\":false}}'),
            (180, 10, 1, 99, 'channel_update', '{\"old\":{\"nsfw\":true},\"new\":{\"nsfw\":false}}');",
    )
    .await;
    up_to(89).run(&pool).await.expect("0089");
    let marks: Vec<(i64, i64)> = sqlx::query_as("SELECT id, adult_until FROM channels ORDER BY id")
        .fetch_all(&pool)
        .await
        .expect("marks");
    assert_eq!(
        marks,
        [
            (20, 0),
            (21, 111),
            (22, 0),
            (23, 132),
            (24, 777),
            (25, 0),
            (26, 0),
            (27, 0)
        ]
    );
    pool.close().await;
    std::fs::remove_dir_all(&directory).expect("cleanup");
}

async fn furnish(pool: &SqlitePool) {
    for (id, name) in [(ALICE, "alice"), (BOB, "bob")] {
        users::insert(pool, id, name, "hash").await.expect("user");
    }
    system::ensure_account(pool, SYSTEM).await.expect("system");
    let seen = Permissions::VIEW_CHANNEL.bits() as i64;
    run(
        pool,
        &format!(
            "INSERT INTO guilds (id, name, owner_id) VALUES (10, 'Atelier', 1), (11, 'Autre', 1);
             INSERT INTO roles (id, guild_id, name, permissions, position)
                VALUES (10, 10, '@everyone', {seen}, 0), (11, 11, '@everyone', {seen}, 0);
             INSERT INTO guild_members (guild_id, user_id) VALUES (10, 1), (10, 2), (11, 1), (11, 2);
             INSERT INTO channels (id, guild_id, name, kind, position)
                VALUES (19, 10, 'Bureau', 'category', 0), (22, 11, 'ailleurs', 'text', 0);
             INSERT INTO channels (id, guild_id, name, kind, position, parent_id, nsfw)
                VALUES (20, 10, 'calme', 'text', 1, 19, 0), (21, 10, 'plein', 'text', 2, 19, 1);
             INSERT INTO messages (id, channel_id, author_id, content) VALUES (900, 20, 2, 'gardez-moi'), (901, 22, 2, 'ailleurs');
             WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < {LINES})
                INSERT INTO messages (id, channel_id, author_id, content, reply_to)
                SELECT 10000 + i, 21, 2, 'poterie ' || i, CASE WHEN i > 600 THEN 10000 + i - 600 END FROM n;
             INSERT INTO threads (id, guild_id, parent_channel_id, starter_message_id, creator_id, name, created_at)
                VALUES (700, 10, 21, 10002, 2, 'Discussion', 1);
             INSERT INTO messages (id, channel_id, author_id, content, thread_id) VALUES (20001, 21, 2, 'poterie du fil', 700);
             INSERT INTO attachments (id, uploader_id, filename, stored_name, content_type, size_bytes, message_id, thumb_path)
                VALUES (600, 2, 'a.png', 'premier', 'image/png', 10, 10003, 'premier-petit'),
                       (601, 2, 'b.gif', 'dernier', 'image/gif', 20, 11250, NULL);
             INSERT INTO webhooks (id, guild_id, channel_id, name, token_hash, created_by, created_at)
                VALUES (2, 10, 21, 'Alerte', 'empreinte', 1, 1);
             INSERT INTO channel_overwrites (channel_id, target_id, target_kind, allow_bits, deny_bits)
                VALUES (21, 10, 'role', 0, 1);
             INSERT INTO reports (id, guild_id, reporter_id, channel_id, message_content, reason)
                VALUES (810, 10, 2, 21, 'extrait', 'motif');
             INSERT INTO message_mentions (message_id, user_id) VALUES (10004, 1), (901, 1);
             INSERT INTO message_reactions (message_id, user_id, emoji) VALUES (10004, 1, '👍');
             INSERT INTO bookmarks (id, user_id, message_id, attachment_id, created_at)
                VALUES (820, 1, 10003, 600, 1), (821, 1, 901, NULL, 2);
             INSERT INTO message_reminders (id, user_id, guild_id, channel_id, message_id, remind_at, created_at)
                VALUES (830, 1, 10, 21, 10004, 1, 1);
             INSERT INTO polls (id, message_id, question, answers) VALUES (10005, 10005, 'Quel four ?', '[\"Bois\",\"Gaz\"]');
             INSERT INTO poll_votes (poll_id, user_id, answer_id) VALUES (10005, 1, 1);"
        ),
    )
    .await;
}

async fn nothing_shows(pool: &SqlitePool) {
    assert_eq!(channels::get(pool, BUSY).await.expect("room"), None);
    for guild in [GUILD, OTHER] {
        assert!(channels::list_guild(pool, guild)
            .await
            .expect("rooms")
            .iter()
            .all(|room| room.id != BUSY));
        for person in [ALICE, BOB] {
            let seen = roles::visible_channel_ids(pool, guild, person)
                .await
                .expect("sight")
                .unwrap_or_default();
            assert!(!seen.contains(&BUSY));
        }
    }
    assert!(channels::guilds_of(pool, &[BUSY])
        .await
        .expect("guilds")
        .is_empty());
    for id in [10_001, 11_250, 20_001] {
        let found = messages::get(pool, MessageId::from_u64(id)).await;
        assert!(found.expect("message").is_none(), "{id}");
    }
    assert!(threads::get(pool, ThreadId::from_u64(700))
        .await
        .expect("thread")
        .is_none());
    for id in [600, 601] {
        let scope = attachments::scope(pool, AttachmentId::from_u64(id))
            .await
            .expect("scope");
        assert!(
            matches!(scope, None | Some(attachments::AttachmentScope::Removed(_))),
            "{id}: {scope:?}"
        );
    }
    let told = export::messages_page(pool, BOB, 0, 50)
        .await
        .expect("export");
    assert!(told.iter().all(|message| message.channel_id != BUSY));
    assert!(told
        .iter()
        .any(|message| message.id == MessageId::from_u64(901)));
    assert!(public_web::open_rooms(pool, GUILD)
        .await
        .expect("public")
        .is_empty());
    let known: Vec<GuildId> = instance::admin_guilds(pool)
        .await
        .expect("servers")
        .iter()
        .map(|listed| listed.guild.id)
        .collect();
    assert!(!known.contains(&GuildId::from_u64(0)));
    assert!(!official_bot::guilds_to_join(pool, BOB)
        .await
        .expect("servers to join")
        .contains(&GuildId::from_u64(0)));
    assert_eq!(
        guilds::get(pool, GuildId::from_u64(0))
            .await
            .expect("nowhere"),
        None
    );
    assert!(guilds::delete(pool, GuildId::from_u64(0))
        .await
        .expect("nowhere stays")
        .is_none());
    nothing_is_kept_by_a_person(pool).await;
    for table in ["webhooks", "channel_overwrites", "channel_read_states"] {
        let sql = format!("SELECT COUNT(*) FROM {table} WHERE channel_id = 21");
        assert_eq!(count(pool, &sql).await, 0, "{table}");
    }
}

async fn nothing_is_kept_by_a_person(pool: &SqlitePool) {
    let erased = [10_001, 10_003, 10_004, 10_005].map(MessageId::from_u64);
    assert!(messages::by_ids(pool, &erased)
        .await
        .expect("by ids")
        .is_empty());
    for id in [600, 601] {
        let file = attachments::get(pool, AttachmentId::from_u64(id)).await;
        assert!(file.expect("file").is_none(), "{id}");
    }
    assert!(export::attachments_page(pool, BOB, 0, 50)
        .await
        .expect("files")
        .is_empty());
    assert!(gif_library::recent_gif_attachments(pool, BOB, 10)
        .await
        .expect("gifs")
        .is_empty());
    let kept = bookmarks::keys(pool, ALICE).await.expect("keys");
    assert_eq!(
        kept.iter().map(|key| key.message_id).collect::<Vec<_>>(),
        [MessageId::from_u64(901)]
    );
    assert_eq!(
        bookmarks::exported(pool, ALICE).await.expect("saved").len(),
        1
    );
    assert!(polls::votes_of(pool, ALICE)
        .await
        .expect("votes")
        .is_empty());
    assert!(reminders::list(pool, ALICE)
        .await
        .expect("reminders")
        .is_empty());
    assert!(reminders::fire_due(pool, 10, 10)
        .await
        .expect("due")
        .is_empty());
    let named = inbox::channel_mentions(pool, ALICE, None, 50)
        .await
        .expect("inbox");
    assert_eq!(named.len(), 1);
    for viewer in [ALICE, BOB] {
        let rooms = users::authored_channels(pool, viewer, BOB, 50)
            .await
            .expect("authored");
        assert!(rooms.iter().all(|(_, room)| *room != BUSY));
    }
    let server = guilds::get(pool, GUILD).await.expect("server");
    assert_eq!(
        instance::counts(pool).await.expect("counts").messages,
        1 + i64::from(server.is_some())
    );
    assert_eq!(
        instance::admin_user(pool, SYSTEM)
            .await
            .expect("system account")
            .expect("row")
            .guilds_owned,
        0
    );
    ignores::add(pool, ALICE, BOB, 1).await.expect("ignored");
    assert_eq!(
        count(
            pool,
            "SELECT COUNT(*) FROM channel_read_states WHERE channel_id = 21"
        )
        .await,
        0
    );
    ignores::remove(pool, ALICE, BOB)
        .await
        .expect("heard again");
}

async fn finished(pool: &SqlitePool) -> (usize, Vec<String>) {
    let mut steps = 0;
    let mut files = Vec::new();
    while let Some(names) = erasing::step(pool).await.expect("a step") {
        steps += 1;
        files.extend(names);
        assert!(steps < 50, "the erasure never ends");
    }
    (steps, files)
}

async fn only_the_rest_is_left(pool: &SqlitePool, messages: i64) {
    for (table, left) in [
        ("messages", messages),
        ("messages_fts", messages),
        ("attachments", 0),
        ("threads", 0),
        ("webhooks", 0),
    ] {
        let found = count(pool, &format!("SELECT COUNT(*) FROM {table}")).await;
        assert_eq!(found, left, "{table}");
    }
    assert_eq!(
        count(pool, "SELECT COUNT(*) FROM channels WHERE guild_id = 0").await,
        0
    );
    let broken: Vec<(String,)> = sqlx::query_as("SELECT \"table\" FROM pragma_foreign_key_check")
        .fetch_all(pool)
        .await
        .expect("links");
    assert!(broken.is_empty(), "{broken:?}");
}

#[tokio::test]
async fn a_large_room_vanishes_at_once_and_its_messages_leave_in_batches_even_after_a_stop() {
    let directory = scratch("large-room");
    let path = directory.join("base.db");
    let db = Db::connect(&url_of(&path)).await.expect("database");
    furnish(&db.pool).await;
    let deleted = channels::delete(&db.pool, BUSY).await.expect("deletion");
    assert_eq!(deleted, Some(Vec::new()));
    let left = "SELECT COUNT(*) FROM messages WHERE channel_id = 21";
    assert_eq!(count(&db.pool, left).await, LINES + 1);
    nothing_shows(&db.pool).await;
    assert!(channels::delete(&db.pool, BUSY)
        .await
        .expect("repeated deletion")
        .is_none());
    let late = sqlx::query(
        "INSERT INTO messages (id, channel_id, author_id, content) VALUES (30000, 21, 2, 'trop tard')",
    )
    .execute(&db.pool)
    .await;
    assert!(late.is_err(), "a message entered a room being erased");
    let first = erasing::step(&db.pool).await.expect("a step");
    assert_eq!(first, Some(vec!["premier".into(), "premier-petit".into()]));
    assert_eq!(count(&db.pool, left).await, LINES + 1 - 500);
    nothing_shows(&db.pool).await;
    db.pool.close().await;
    db.rights.close().await;

    let db = Db::connect(&url_of(&path)).await.expect("after a stop");
    nothing_shows(&db.pool).await;
    let (steps, files) = finished(&db.pool).await;
    assert_eq!(files, ["dernier"]);
    assert_eq!(steps, 4);
    only_the_rest_is_left(&db.pool, 2).await;
    assert_eq!(
        count(&db.pool, "SELECT COUNT(*) FROM guilds WHERE id <> 0").await,
        2
    );
    let report: (Option<i64>, i64) =
        sqlx::query_as("SELECT channel_id, adult_room FROM reports WHERE id = 810")
            .fetch_one(&db.pool)
            .await
            .expect("report");
    assert_eq!(report, (None, 1));
    assert!(channels::get(&db.pool, QUIET)
        .await
        .expect("room")
        .is_some());
    db.pool.close().await;
    db.rights.close().await;
    std::fs::remove_dir_all(&directory).expect("cleanup");
}

#[tokio::test]
async fn a_large_server_vanishes_at_once_and_its_messages_leave_in_batches() {
    let db = Db::connect("sqlite::memory:").await.expect("database");
    let pool = &db.pool;
    furnish(pool).await;
    assert_eq!(
        guilds::delete(pool, GUILD).await.expect("deletion"),
        Some(Vec::new())
    );
    assert_eq!(
        count(pool, "SELECT COUNT(*) FROM guilds WHERE id = 10").await,
        0
    );
    assert_eq!(
        count(pool, "SELECT COUNT(*) FROM messages").await,
        LINES + 3
    );
    assert_eq!(
        count(pool, "SELECT COUNT(*) FROM threads WHERE guild_id = 0").await,
        1
    );
    nothing_shows(pool).await;
    assert_eq!(channels::get(pool, QUIET).await.expect("room"), None);
    assert!(channels::get(pool, ELSEWHERE)
        .await
        .expect("room")
        .is_some());
    let (_, files) = finished(pool).await;
    assert_eq!(files, ["premier", "premier-petit", "dernier"]);
    only_the_rest_is_left(pool, 1).await;
}

#[tokio::test]
async fn a_small_room_still_leaves_in_one_write() {
    let db = Db::connect("sqlite::memory:").await.expect("database");
    let pool = &db.pool;
    furnish(pool).await;
    assert_eq!(
        channels::delete(pool, QUIET).await.expect("deletion"),
        Some(Vec::new())
    );
    assert_eq!(
        count(pool, "SELECT COUNT(*) FROM messages WHERE channel_id = 20").await,
        0
    );
    assert_eq!(erasing::step(pool).await.expect("nothing to erase"), None);
    assert_eq!(
        count(pool, "SELECT COUNT(*) FROM guilds WHERE id = 0").await,
        0
    );
}

#[tokio::test]
async fn what_hangs_from_a_room_only_follows_it_or_forgets_it() {
    let db = Db::connect("sqlite::memory:").await.expect("database");
    let rules: Vec<(String,)> = sqlx::query_as(
        "SELECT DISTINCT f.on_delete FROM sqlite_master t JOIN pragma_foreign_key_list(t.name) f
         WHERE t.type = 'table' AND f.\"table\" = 'channels' ORDER BY 1",
    )
    .fetch_all(&db.pool)
    .await
    .expect("rules");
    let rules: Vec<&str> = rules.iter().map(|(rule,)| rule.as_str()).collect();
    assert_eq!(rules, ["CASCADE", "SET NULL"]);
}

#[tokio::test]
async fn the_search_never_reaches_a_room_being_erased() {
    let db = Db::connect("sqlite::memory:").await.expect("database");
    let pool = &db.pool;
    furnish(pool).await;
    channels::delete(pool, BUSY).await.expect("deletion");
    let seen = roles::visible_channel_ids(pool, GUILD, ALICE)
        .await
        .expect("sight")
        .expect("a member");
    let page = search::messages(pool, "poterie", &seen, SearchSort::Date, 10, 0)
        .await
        .expect("search");
    assert_eq!(page.total, 0);
}

#[tokio::test]
async fn a_robot_refused_at_the_door_leaves_nothing_behind_it() {
    const ROBOT: UserId = UserId::from_u64(40);
    const READER: ApplicationId = ApplicationId::from_u64(41);
    let db = Db::connect("sqlite::memory:").await.expect("database");
    let pool = &db.pool;
    users::insert(pool, ALICE, "alice", "hash")
        .await
        .expect("user");
    users::insert(pool, ROBOT, "lecteur", "hash")
        .await
        .expect("robot");
    run(
        pool,
        "INSERT INTO guilds (id, name, owner_id) VALUES (10, 'Atelier', 1);
         INSERT INTO roles (id, guild_id, name, permissions, position) VALUES (10, 10, '@everyone', 0, 0);
         INSERT INTO guild_members (guild_id, user_id) VALUES (10, 1);
         INSERT INTO applications (id, owner_id, name, bot_user_id, bot_token_hash, created_at)
            VALUES (41, 1, 'Lecteur', 40, 'empreinte', 1);
         INSERT INTO guild_bans (guild_id, user_id) VALUES (10, 40);",
    )
    .await;
    let seated = |id: u64, name: &'static str| async move {
        let role = Role {
            id: RoleId::from_u64(id),
            guild_id: GUILD,
            name: "Lecteur".into(),
            permissions: Permissions::VIEW_CHANNEL,
            position: 1,
            color: 0,
            color_secondary: None,
            style: RoleStyle::Solid,
            hoist: false,
            mentionable: false,
        };
        let shown = ShownApplication {
            name: name.into(),
            icon_url: None,
            verified: false,
        };
        let install = InstallRecord {
            guild_id: GUILD,
            application_id: READER,
            role_id: Some(role.id),
            installed_at: 5,
        };
        applications::seat(
            pool,
            applications::Seat {
                bot_user_id: ROBOT,
                role: &role,
                install: &install,
                installed_by: ALICE,
                shown: Some(&shown),
            },
        )
        .await
        .expect("an answer")
    };
    let left = || async {
        (
            count(pool, "SELECT COUNT(*) FROM roles").await,
            count(pool, "SELECT COUNT(*) FROM guild_members").await,
            count(pool, "SELECT COUNT(*) FROM member_roles").await,
            count(pool, "SELECT COUNT(*) FROM application_installs").await,
        )
    };
    assert_eq!(seated(50, "Lecteur").await, Seating::Banned);
    assert_eq!(left().await, (1, 1, 0, 0));
    run(pool, "DELETE FROM guild_bans").await;
    assert_eq!(seated(51, "Banque").await, Seating::ReadAgain);
    assert_eq!(left().await, (1, 1, 0, 0));
    let (first, second) = tokio::join!(seated(52, "Lecteur"), seated(53, "Lecteur"));
    let mut both = [first, second];
    both.sort_by_key(|seating| *seating == Seating::Already);
    assert_eq!(both, [Seating::Seated, Seating::Already]);
    assert_eq!(left().await, (2, 2, 1, 1));
    assert_eq!(
        count(
            pool,
            "SELECT COUNT(*) FROM application_installs i JOIN roles r ON r.id = i.role_id
             JOIN member_roles m ON m.role_id = r.id AND m.user_id = 40"
        )
        .await,
        1
    );
}

#[tokio::test]
async fn the_rights_of_a_person_are_the_same_read_at_once_or_server_by_server() {
    let db = Db::connect("sqlite::memory:").await.expect("database");
    furnish(&db.pool).await;
    let (moderate, speak) = (
        Permissions::MANAGE_MESSAGES.bits() as i64,
        Permissions::SEND_MESSAGES.bits() as i64,
    );
    run(
        &db.pool,
        &format!(
            "INSERT INTO roles (id, guild_id, name, permissions, position)
                VALUES (70, 10, 'Un', {moderate}, 1), (71, 10, 'Deux', {speak}, 2), (72, 11, 'Trois', {speak}, 1);
             INSERT INTO member_roles (guild_id, user_id, role_id) VALUES (10, 2, 70), (10, 2, 71);"
        ),
    )
    .await;
    for person in [ALICE, BOB, SYSTEM] {
        let whole = guilds::permissions_everywhere(&db.pool, person)
            .await
            .expect("every server");
        let listed = guilds::list_for_user(&db.pool, person)
            .await
            .expect("servers");
        assert_eq!(whole.len(), listed.len());
        for guild in listed {
            let one = guilds::member_permissions(&db.pool, guild.id, person)
                .await
                .expect("one server");
            assert_eq!(whole.get(&guild.id), Some(&one), "{person} in {}", guild.id);
        }
    }
    let bob = guilds::permissions_everywhere(&db.pool, BOB)
        .await
        .expect("every server");
    assert!(bob[&GUILD].contains(Permissions::MANAGE_MESSAGES | Permissions::SEND_MESSAGES));
    assert!(!bob[&OTHER].contains(Permissions::SEND_MESSAGES));
}
