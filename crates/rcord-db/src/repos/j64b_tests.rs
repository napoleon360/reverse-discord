use super::boosts::{self, Placement};
use super::j61a_tests::{opened, scratch, up_to};
use super::public_web::{self, Cursor, Opening, Switch};
use super::{channels, instance, moderation, roles, users};
use crate::Db;
use rcord_proto::boosts::{BoostPolicy, BOOST_REST_SECS};
use rcord_proto::ids::{AttachmentId, ChannelId, GuildId, MessageId, RoleId, UserId};
use rcord_proto::role_style::RoleStyle;
use sqlx::SqlitePool;

const GUILD: GuildId = GuildId::from_u64(10);
const OTHER: GuildId = GuildId::from_u64(11);
const ROOM: ChannelId = ChannelId::from_u64(20);
const OWNER: UserId = UserId::from_u64(1);
const BOB: UserId = UserId::from_u64(2);
const CAROL: UserId = UserId::from_u64(3);

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs() as i64)
        .unwrap_or_default()
}

async fn run(pool: &SqlitePool, sql: &str) {
    sqlx::raw_sql(sql).execute(pool).await.expect(sql);
}

async fn number(pool: &SqlitePool, sql: &str) -> i64 {
    sqlx::query_scalar(sql).fetch_one(pool).await.expect(sql)
}

async fn seeded() -> Db {
    let db = Db::connect("sqlite::memory:").await.expect("database");
    for (id, name) in [(OWNER, "alice"), (BOB, "bob"), (CAROL, "carol")] {
        users::insert(&db.pool, id, name, "hash")
            .await
            .expect("user");
    }
    run(
        &db.pool,
        "UPDATE users SET created_at = '2026-01-01 00:00:00';
         INSERT INTO guilds (id, name, owner_id) VALUES (10, 'Atelier', 1), (11, 'Autre', 1);
         INSERT INTO roles (id, guild_id, name, permissions) VALUES (10, 10, '@everyone', 3), (11, 11, '@everyone', 3);
         INSERT INTO guild_members (guild_id, user_id) VALUES (10, 1), (10, 2), (10, 3), (11, 1), (11, 2);
         INSERT INTO channels (id, guild_id, name, kind, position) VALUES (19, 10, 'Accueil', 'category', 0);
         INSERT INTO channels (id, guild_id, name, kind, position, parent_id) VALUES (20, 10, 'general', 'text', 0, 19), (21, 10, 'coulisses', 'text', 1, NULL), (22, 10, 'Vocal', 'voice', 2, NULL);",
    )
    .await;
    db
}

fn ask(channel_id: ChannelId, open: bool, read: Option<i64>) -> Switch {
    Switch {
        guild_id: GUILD,
        channel_id,
        open,
        opened_id: MessageId::from_u64(100),
        read,
        version: read.unwrap_or(0) + 1,
        now: 5,
    }
}

async fn opened_room() -> Db {
    let db = seeded().await;
    let pool = &db.pool;
    assert!(public_web::set_enabled(pool, GUILD, true, None, 1)
        .await
        .expect("server"));
    let outcome = public_web::switch(pool, ask(ROOM, true, Some(1))).await;
    assert_eq!(outcome.expect("room"), Opening::Done);
    db
}

async fn write(pool: &SqlitePool, id: u64, author: UserId, content: &str) -> bool {
    sqlx::query("INSERT INTO messages (id, channel_id, author_id, content) VALUES (?, 20, ?, ?)")
        .bind(id as i64)
        .bind(author.as_u64() as i64)
        .bind(content)
        .execute(pool)
        .await
        .expect("message");
    public_web::mark(pool, MessageId::from_u64(id))
        .await
        .expect("mark")
}

async fn shown(pool: &SqlitePool) -> Vec<u64> {
    public_web::page(pool, ROOM, Cursor::Latest, 50)
        .await
        .expect("page")
        .into_iter()
        .map(|message| message.id.as_u64())
        .collect()
}

async fn is_open(pool: &SqlitePool) -> bool {
    public_web::is_open(pool, ROOM).await.expect("state")
}

#[tokio::test]
async fn migration_0078_changes_nothing_for_what_already_exists() {
    let directory = scratch("migration-0078");
    let pool = opened(&directory.join("ancienne.db")).await;
    up_to(77).run(&pool).await.expect("0077");
    run(
        &pool,
        "INSERT INTO users (id, username, username_canonical, password_hash) VALUES (1, 'alice', 'alice', 'h');
         INSERT INTO guilds (id, name, owner_id) VALUES (10, 'Atelier', 1);
         INSERT INTO guild_members (guild_id, user_id) VALUES (10, 1);
         INSERT INTO roles (id, guild_id, name, permissions, color) VALUES (10, 10, '@everyone', 1, 0), (12, 10, 'Bleu', 1, 255);
         INSERT INTO channels (id, guild_id, name, kind) VALUES (20, 10, 'general', 'text');
         INSERT INTO messages (id, channel_id, author_id, content) VALUES (90, 20, 1, 'avant');",
    )
    .await;
    up_to(78).run(&pool).await.expect("0078");
    let blue = roles::get(&pool, GUILD, RoleId::from_u64(12))
        .await
        .expect("role")
        .expect("blue");
    assert_eq!(
        (blue.color, blue.color_secondary, blue.style),
        (255, None, RoleStyle::Solid)
    );
    assert!(!is_open(&pool).await);
    assert_eq!(number(&pool, "SELECT public_web FROM messages").await, 0);
    for table in [
        "guild_boosts",
        "public_web_guilds",
        "public_web_channels",
        "guild_public_names",
    ] {
        assert_eq!(
            number(&pool, &format!("SELECT COUNT(*) FROM {table}")).await,
            0
        );
    }
    let settings = public_web::state_of(&pool, GUILD).await.expect("settings");
    assert!(!settings.enabled);
    pool.close().await;
    let _ = std::fs::remove_dir_all(&directory);
}

#[tokio::test]
async fn role_styles_are_kept_and_checked_by_the_database() {
    let db = seeded().await;
    let pool = &db.pool;
    let role = rcord_proto::rest::Role {
        id: RoleId::from_u64(12),
        name: "Aurore".into(),
        color: 1,
        color_secondary: Some(2),
        style: RoleStyle::Gradient,
        ..rcord_proto::rest::Role::everyone(GUILD)
    };
    roles::insert(pool, &role).await.expect("role");
    let stored = roles::get(pool, GUILD, role.id).await.expect("read");
    assert_eq!(stored, Some(role.clone()));
    let shiny = rcord_proto::rest::Role {
        color_secondary: None,
        style: RoleStyle::Holographic,
        ..role
    };
    assert!(roles::update(pool, &shiny).await.expect("update"));
    assert!(roles::list(pool, GUILD)
        .await
        .expect("list")
        .contains(&shiny));
    for wrong in [
        "UPDATE roles SET style = 'rainbow' WHERE id = 12",
        "UPDATE roles SET color_secondary = 16777216 WHERE id = 12",
    ] {
        assert!(sqlx::query(wrong).execute(pool).await.is_err(), "{wrong}");
    }
}

#[tokio::test]
async fn a_room_opens_only_with_both_yes_and_only_when_everyone_may_see_it() {
    let db = seeded().await;
    let pool = &db.pool;
    let open =
        |room: u64, read| public_web::switch(pool, ask(ChannelId::from_u64(room), true, read));
    assert_eq!(open(20, None).await.expect("off"), Opening::Off);
    assert!(public_web::set_enabled(pool, GUILD, true, None, 1)
        .await
        .expect("server"));
    assert!(!public_web::set_enabled(pool, GUILD, true, None, 2)
        .await
        .expect("stale"));
    assert_eq!(open(20, None).await.expect("stale"), Opening::Stale);
    run(
        pool,
        "INSERT INTO channel_overwrites (channel_id, target_id, target_kind, allow_bits, deny_bits) VALUES (21, 10, 'role', 0, 1);",
    )
    .await;
    for hidden in [21, 22, 19, 99] {
        assert_eq!(open(hidden, Some(1)).await.expect("no"), Opening::Private);
    }
    assert_eq!(open(20, Some(1)).await.expect("open"), Opening::Done);
    assert!(is_open(pool).await);
    let listed = channels::list_guild(pool, GUILD).await.expect("channels");
    let flagged: Vec<u64> = listed
        .iter()
        .filter(|channel| channel.public_web)
        .map(|channel| channel.id.as_u64())
        .collect();
    assert_eq!(flagged, [20]);
}

#[tokio::test]
async fn whatever_hides_a_room_closes_it_for_good() {
    for (hide, undo) in [
        ("UPDATE channels SET nsfw = 1 WHERE id = 20", "UPDATE channels SET nsfw = 0 WHERE id = 20"),
        ("UPDATE roles SET permissions = 2 WHERE id = 10", "UPDATE roles SET permissions = 3 WHERE id = 10"),
        (
            "INSERT INTO channel_overwrites (channel_id, target_id, target_kind, allow_bits, deny_bits) VALUES (20, 10, 'role', 0, 1)",
            "DELETE FROM channel_overwrites",
        ),
        (
            "INSERT INTO channel_overwrites (channel_id, target_id, target_kind, allow_bits, deny_bits) VALUES (19, 10, 'role', 0, 1)",
            "DELETE FROM channel_overwrites",
        ),
        (
            "INSERT INTO channel_overwrites (channel_id, target_id, target_kind, allow_bits, deny_bits) VALUES (21, 10, 'role', 0, 1);
             UPDATE channels SET kind = 'category' WHERE id = 21; UPDATE channels SET parent_id = 21 WHERE id = 20",
            "UPDATE channels SET parent_id = 19 WHERE id = 20",
        ),
        ("UPDATE public_web_guilds SET enabled = 0", "UPDATE public_web_guilds SET enabled = 1"),
    ] {
        let db = opened_room().await;
        let pool = &db.pool;
        assert!(write(pool, 101, BOB, "bonjour").await);
        assert_eq!(shown(pool).await, [101], "{hide}");
        run(pool, hide).await;
        assert!(!is_open(pool).await, "{hide}");
        assert!(shown(pool).await.is_empty(), "{hide}");
        assert_eq!(
            public_web::take_closed(pool, GUILD).await.expect("closed"),
            [ROOM],
            "{hide}"
        );
        assert!(public_web::take_closed(pool, GUILD)
            .await
            .expect("told once")
            .is_empty());
        run(pool, undo).await;
        assert!(!is_open(pool).await, "{undo}");
    }
}

#[tokio::test]
async fn only_what_is_written_after_the_opening_is_ever_shown() {
    let db = seeded().await;
    let pool = &db.pool;
    assert!(!write(pool, 90, BOB, "avant").await);
    assert!(public_web::set_enabled(pool, GUILD, true, None, 1)
        .await
        .expect("server"));
    let outcome = public_web::switch(pool, ask(ROOM, true, Some(1))).await;
    assert_eq!(outcome.expect("open"), Opening::Done);
    assert!(!public_web::mark(pool, MessageId::from_u64(90))
        .await
        .expect("old"));
    run(
        pool,
        "UPDATE messages SET content = 'avant, corrigé', edited = 1, public_web = 1 WHERE id = 90",
    )
    .await;
    assert!(write(pool, 101, BOB, "pendant").await);
    assert_eq!(shown(pool).await, [101]);
    let closed = public_web::switch(pool, ask(ROOM, false, None)).await;
    assert_eq!(closed.expect("close"), Opening::Done);
    assert!(!write(pool, 102, BOB, "fermé").await);
    let again = public_web::switch(
        pool,
        Switch {
            opened_id: MessageId::from_u64(50),
            ..ask(ROOM, true, Some(1))
        },
    )
    .await;
    assert_eq!(again.expect("again"), Opening::Done);
    assert!(shown(pool).await.is_empty());
    assert!(write(pool, 103, BOB, "rouvert").await);
    assert_eq!(shown(pool).await, [103]);
}

#[tokio::test]
async fn messages_that_must_stay_inside_never_reach_the_page() {
    for (reason, sql) in [
        ("deleted", "UPDATE messages SET deleted = 1 WHERE id = 101"),
        (
            "timed",
            "UPDATE messages SET expires_at = 9999999999 WHERE id = 101",
        ),
        (
            "disabled author",
            "UPDATE users SET is_disabled = 1 WHERE id = 2",
        ),
        (
            "deleted author",
            "UPDATE users SET deleted_at = 5 WHERE id = 2",
        ),
        ("robot", "UPDATE users SET is_bot = 1 WHERE id = 2"),
        ("system", "UPDATE users SET is_system = 1 WHERE id = 2"),
        (
            "banned author",
            "INSERT INTO guild_bans (guild_id, user_id) VALUES (10, 2)",
        ),
        (
            "departed author",
            "DELETE FROM guild_members WHERE guild_id = 10 AND user_id = 2",
        ),
        (
            "moderation alert",
            "INSERT INTO automod_alerts (message_id, rule_id, rule_name, trigger_type, channel_id)
             VALUES (101, 1, 'Mot retenu', 'keyword', 20)",
        ),
        (
            "unmarked",
            "UPDATE messages SET public_web = 0 WHERE id = 101",
        ),
    ] {
        let db = opened_room().await;
        let pool = &db.pool;
        assert!(write(pool, 101, BOB, "bonjour").await);
        assert!(write(pool, 102, CAROL, "salut").await);
        run(pool, sql).await;
        assert_eq!(shown(pool).await, [102], "{reason}");
        let quoted = public_web::shown_among(pool, ROOM, &[MessageId::from_u64(101)]).await;
        assert!(quoted.expect("quoted").is_empty(), "{reason}");
    }
}

#[tokio::test]
async fn a_page_shows_a_room_only_when_a_member_without_a_role_would_see_it() {
    const WAYS: [Option<(i64, i64)>; 3] = [None, Some((1, 0)), Some((0, 1))];
    let db = seeded().await;
    let pool = &db.pool;
    let mut seen = 0;
    for everyone in [0, 1, 2, 3, 2048] {
        for shared in WAYS {
            for own in WAYS {
                run(
                    pool,
                    &format!("DELETE FROM channel_overwrites; UPDATE roles SET permissions = {everyone} WHERE id = 10"),
                )
                .await;
                for (channel, way) in [(19, shared), (20, own)] {
                    if let Some((allow, deny)) = way {
                        run(
                            pool,
                            &format!("INSERT INTO channel_overwrites (channel_id, target_id, target_kind, allow_bits, deny_bits) VALUES ({channel}, 10, 'role', {allow}, {deny})"),
                        )
                        .await;
                    }
                }
                let granted = roles::channel_permissions(pool, GUILD, ROOM, CAROL)
                    .await
                    .expect("rights")
                    .expect("member");
                let visible = granted.grants(rcord_proto::Permissions::VIEW_CHANNEL);
                let listed = public_web::eligible_ids(pool, GUILD)
                    .await
                    .expect("eligible")
                    .contains(&ROOM);
                assert_eq!(listed, visible, "{everyone} {shared:?} {own:?}");
                seen += usize::from(visible);
            }
        }
    }
    assert!((9..45).contains(&seen), "{seen}");
}

#[tokio::test]
async fn migration_0079_takes_back_what_a_newcomer_would_not_see() {
    let directory = scratch("migration-0079");
    let pool = opened(&directory.join("ancienne.db")).await;
    up_to(78).run(&pool).await.expect("0078");
    run(
        &pool,
        "INSERT INTO users (id, username, username_canonical, password_hash) VALUES (1, 'alice', 'alice', 'h'), (2, 'bob', 'bob', 'h');
         INSERT INTO guilds (id, name, owner_id) VALUES (10, 'Atelier', 1), (11, 'Autre', 1);
         INSERT INTO guild_members (guild_id, user_id) VALUES (10, 1);
         INSERT INTO roles (id, guild_id, name, permissions) VALUES (10, 10, '@everyone', 1), (11, 11, '@everyone', 0);
         INSERT INTO channels (id, guild_id, name, kind) VALUES (20, 10, 'general', 'text'), (30, 11, 'ferme', 'text');
         INSERT INTO channel_overwrites (channel_id, target_id, target_kind, allow_bits, deny_bits) VALUES (30, 11, 'role', 1, 0);
         INSERT INTO public_web_guilds (guild_id, enabled, updated_at) VALUES (10, 1, 1), (11, 1, 1);
         INSERT INTO public_web_channels (channel_id, guild_id, opened_id, public_since) VALUES (20, 10, 100, 5), (30, 11, 100, 5);
         INSERT INTO messages (id, channel_id, author_id, content, public_web) VALUES (101, 20, 1, 'reste', 1), (102, 20, 2, 'parti', 1);",
    )
    .await;
    assert_eq!(shown(&pool).await, [101, 102]);
    up_to(79).run(&pool).await.expect("0079");
    assert_eq!(shown(&pool).await, [101]);
    assert!(is_open(&pool).await);
    assert_eq!(
        public_web::take_closed(&pool, OTHER).await.expect("closed"),
        [ChannelId::from_u64(30)]
    );
    run(
        &pool,
        "INSERT INTO guild_members (guild_id, user_id) VALUES (10, 2)",
    )
    .await;
    assert_eq!(shown(&pool).await, [101, 102]);
}

#[tokio::test]
async fn pages_follow_each_other_without_a_hole() {
    let db = opened_room().await;
    let pool = &db.pool;
    for id in 101..=105 {
        assert!(write(pool, id, BOB, "x").await);
    }
    let read = |cursor| async move {
        public_web::page(pool, ROOM, cursor, 2)
            .await
            .expect("page")
            .into_iter()
            .map(|message| message.id.as_u64())
            .collect::<Vec<_>>()
    };
    assert_eq!(read(Cursor::Latest).await, [104, 105]);
    assert_eq!(
        read(Cursor::Before(MessageId::from_u64(104))).await,
        [102, 103]
    );
    assert_eq!(
        read(Cursor::After(MessageId::from_u64(101))).await,
        [102, 103]
    );
}

#[tokio::test]
async fn pictures_need_a_shown_message_and_a_rewritten_format() {
    let db = opened_room().await;
    let pool = &db.pool;
    assert!(write(pool, 101, BOB, "").await);
    run(
        pool,
        "INSERT INTO attachments (id, message_id, filename, stored_name, content_type, size_bytes, width, height) VALUES
             (1, 101, 'IMG_paul.jpg', '1', 'image/jpeg', 9, 40, 20),
             (2, 101, 'dessin.svg', '2', 'image/svg+xml', 9, 40, 20),
             (3, 101, 'page.html', '3', 'text/html', 9, NULL, NULL),
             (4, 101, 'brute.png', '4', 'image/png', 9, NULL, NULL);",
    )
    .await;
    let picture = |id| public_web::picture(pool, AttachmentId::from_u64(id));
    assert!(picture(1).await.expect("jpeg").is_some());
    for hidden in [2, 3, 4, 5] {
        assert!(picture(hidden).await.expect("other").is_none(), "{hidden}");
    }
    let files = public_web::files(pool, &[MessageId::from_u64(101)])
        .await
        .expect("files");
    let pictures: Vec<bool> = files.iter().map(|file| file.picture).collect();
    assert_eq!(pictures, [true, false, false, false]);
    for veil in [
        "UPDATE attachments SET spoiler = 1 WHERE id = 1",
        "UPDATE attachments SET spoiler = 0, sensitive = 1 WHERE id = 1",
        "UPDATE attachments SET sensitive = 0, encrypted = 1 WHERE id = 1",
        "UPDATE attachments SET encrypted = 0; UPDATE messages SET spoiler = 1 WHERE id = 101",
        "UPDATE messages SET spoiler = 0, deleted = 1 WHERE id = 101",
    ] {
        run(pool, veil).await;
        assert!(picture(1).await.expect("veiled").is_none(), "{veil}");
    }
}

#[tokio::test]
async fn a_name_shows_only_by_choice_and_never_for_a_protected_account() {
    let db = opened_room().await;
    let pool = &db.pool;
    let names = || async {
        public_web::names(pool, GUILD, &[BOB, CAROL])
            .await
            .expect("names")
    };
    assert!(names().await.is_empty());
    assert!(public_web::set_name_shown(pool, GUILD, BOB, true, 5)
        .await
        .expect("choice"));
    assert_eq!(names().await.get(&BOB).map(String::as_str), Some("bob"));
    run(
        pool,
        "UPDATE guild_members SET nickname = 'Bobby' WHERE user_id = 2",
    )
    .await;
    assert_eq!(names().await.get(&BOB).map(String::as_str), Some("Bobby"));
    assert_eq!(
        public_web::exported_names(pool, BOB).await.expect("export"),
        [GUILD]
    );
    run(
        pool,
        "INSERT INTO account_safety (user_id, protected) VALUES (2, 1)",
    )
    .await;
    assert!(names().await.is_empty());
    assert!(!public_web::set_name_shown(pool, GUILD, BOB, true, 6)
        .await
        .expect("sheltered"));
    run(pool, "UPDATE account_safety SET protected = 0").await;
    assert!(names().await.is_empty(), "the choice does not come back");
    assert!(public_web::set_name_shown(pool, GUILD, CAROL, true, 7)
        .await
        .expect("choice"));
    run(pool, "DELETE FROM guild_members WHERE user_id = 3").await;
    assert!(names().await.is_empty());
}

#[tokio::test]
async fn addresses_name_the_server_by_its_vanity_or_its_identifier() {
    let db = opened_room().await;
    let pool = &db.pool;
    let room = |slug: &'static str| public_web::room(pool, slug, ROOM);
    assert!(room("10").await.expect("id").is_some());
    for wrong in ["11", "010", "atelier", ""] {
        assert!(room(wrong).await.expect("wrong").is_none(), "{wrong}");
    }
    assert_eq!(
        public_web::sitemap(pool, 10).await.expect("sitemap"),
        [("10".to_string(), ROOM)]
    );
    assert_eq!(public_web::close_everything(pool).await.expect("closed"), 1);
    assert!(room("10").await.expect("closed").is_none());
    assert!(public_web::sitemap(pool, 10)
        .await
        .expect("empty")
        .is_empty());
}

#[tokio::test]
async fn boosts_are_counted_moved_and_rested() {
    let db = seeded().await;
    let pool = &db.pool;
    let policy = BoostPolicy::default();
    let at = now();
    let place = |guild, user, slots, at| boosts::place(pool, guild, user, slots, &policy, at);
    assert_eq!(
        place(GUILD, BOB, 2, at).await.expect("two"),
        Placement::Placed { before: 0 }
    );
    assert_eq!(
        place(GUILD, BOB, 2, at).await.expect("same"),
        Placement::Kept
    );
    assert_eq!(
        place(GUILD, BOB, 3, at).await.expect("three"),
        Placement::NoneLeft(None)
    );
    assert_eq!(boosts::count(pool, GUILD).await.expect("count"), 2);
    assert!(boosts::supports(pool, GUILD, BOB).await.expect("supports"));
    assert_eq!(
        boosts::supported_by(pool, BOB).await.expect("list"),
        [GUILD]
    );
    assert_eq!(
        place(GUILD, BOB, 0, at).await.expect("withdrawn"),
        Placement::Placed { before: 2 }
    );
    assert_eq!(
        place(OTHER, BOB, 1, at).await.expect("too soon"),
        Placement::NoneLeft(Some(at + BOOST_REST_SECS))
    );
    let own = boosts::own(pool, OTHER, BOB, &policy, at)
        .await
        .expect("own");
    assert_eq!((own.placed, own.available), (0, 0));
    assert_eq!(own.next_at, Some(at + BOOST_REST_SECS));
    let own = boosts::own(pool, GUILD, BOB, &policy, at)
        .await
        .expect("own");
    assert_eq!((own.placed, own.available), (0, 2));
    assert_eq!(
        place(GUILD, BOB, 1, at).await.expect("back"),
        Placement::Placed { before: 0 }
    );
    assert!(matches!(
        place(OTHER, BOB, 1, at).await.expect("still resting"),
        Placement::NoneLeft(_)
    ));
    let later = at + BOOST_REST_SECS + 1;
    assert_eq!(
        place(OTHER, BOB, 1, later).await.expect("rested"),
        Placement::Placed { before: 0 }
    );
}

#[tokio::test]
async fn an_erased_account_leaves_no_boost_nor_boost_at_rest() {
    let db = seeded().await;
    let pool = &db.pool;
    let policy = BoostPolicy::default();
    for guild in [GUILD, OTHER] {
        assert_eq!(
            boosts::place(pool, guild, BOB, 1, &policy, now())
                .await
                .expect("one"),
            Placement::Placed { before: 0 }
        );
    }
    super::guilds::remove_member(pool, GUILD, BOB)
        .await
        .expect("gone");
    instance::delete_account(pool, BOB, "deleted:2", "Utilisateur supprimé", 9)
        .await
        .expect("erased");
    for table in ["guild_boosts", "guild_boost_rests"] {
        let left = format!("SELECT COUNT(*) FROM {table} WHERE user_id = 2");
        assert_eq!(number(pool, &left).await, 0, "{table}");
    }
}

#[tokio::test]
async fn boosts_leave_with_the_member_and_need_a_grown_account() {
    let db = seeded().await;
    let pool = &db.pool;
    let policy = BoostPolicy::default();
    let at = now();
    for user in [BOB, CAROL] {
        assert_eq!(
            boosts::place(pool, GUILD, user, 1, &policy, at)
                .await
                .expect("one"),
            Placement::Placed { before: 0 }
        );
    }
    assert_eq!(boosts::count(pool, GUILD).await.expect("two"), 2);
    super::guilds::remove_member(pool, GUILD, BOB)
        .await
        .expect("gone");
    assert_eq!(boosts::count(pool, GUILD).await.expect("one"), 1);
    assert_eq!(
        number(
            pool,
            "SELECT slots FROM guild_boost_rests WHERE user_id = 2"
        )
        .await,
        1
    );
    run(pool, "UPDATE users SET is_disabled = 1 WHERE id = 3").await;
    assert_eq!(boosts::count(pool, GUILD).await.expect("none"), 0);
    assert_eq!(
        boosts::place(pool, GUILD, CAROL, 1, &policy, at)
            .await
            .expect("disabled"),
        Placement::Unknown
    );
    run(
        pool,
        "UPDATE users SET created_at = datetime('now') WHERE id = 1",
    )
    .await;
    assert!(matches!(
        boosts::place(pool, GUILD, OWNER, 1, &policy, at)
            .await
            .expect("young"),
        Placement::TooYoung(ready) if ready > at
    ));
    assert!(!moderation::is_banned(pool, GUILD, OWNER)
        .await
        .expect("free"));
}
