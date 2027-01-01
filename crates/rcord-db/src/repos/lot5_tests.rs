use super::j61a_tests::{opened, scratch, up_to};
use super::{
    activity_stats, begin_immediate, channels, guild_events, insights, instance, moderation,
    public_web, roles, summaries, users,
};
use crate::Db;
use rcord_proto::ids::{ChannelId, GuildId, UserId};
use rcord_proto::Permissions;
use sqlx::SqlitePool;

const GUILD: GuildId = GuildId::from_u64(10);
const NOW: i64 = 1_800_000_000;

fn person(id: u64) -> UserId {
    UserId::from_u64(id)
}

fn room(id: u64) -> ChannelId {
    ChannelId::from_u64(id)
}

async fn run(pool: &SqlitePool, sql: &str) {
    sqlx::raw_sql(sql).execute(pool).await.expect(sql);
}

async fn count(pool: &SqlitePool, sql: &str) -> i64 {
    sqlx::query_scalar(sql).fetch_one(pool).await.expect(sql)
}

pub(super) async fn undone(pool: &SqlitePool) {
    begin_immediate(pool)
        .await
        .expect("the turn to write")
        .rollback()
        .await
        .expect("nothing written");
}

async fn seeded() -> Db {
    let db = Db::connect("sqlite::memory:").await.expect("database");
    for (id, name) in [(1, "alice"), (2, "bob"), (3, "chloe"), (4, "denis")] {
        users::insert(&db.pool, person(id), name, "hash")
            .await
            .expect("user");
    }
    let view = Permissions::VIEW_CHANNEL.bits() as i64;
    run(
        &db.pool,
        &format!(
            "INSERT INTO guilds (id, name, owner_id) VALUES (10, 'Atelier', 1);
             INSERT INTO roles (id, guild_id, name, permissions, position) VALUES (10, 10, '@everyone', {view}, 0);
             INSERT INTO guild_members (guild_id, user_id) VALUES (10, 1), (10, 2), (10, 3), (10, 4);
             INSERT INTO channels (id, guild_id, name, kind, position) VALUES (30, 10, 'Bureau', 'category', 0);
             INSERT INTO channels (id, guild_id, name, kind, position, parent_id) VALUES (20, 10, 'general', 'text', 1, 30);
             INSERT INTO channels (id, guild_id, name, kind, position, nsfw) VALUES (21, 10, 'adulte', 'text', 2, 1);
             INSERT INTO account_safety (user_id, protected) VALUES (4, 1);"
        ),
    )
    .await;
    db
}

fn newcomer(protected: bool) -> users::NewAccount<'static> {
    users::NewAccount {
        id: person(9),
        username: "nouvelle",
        password_hash: "hash",
        protected,
    }
}

#[tokio::test]
async fn an_account_asked_as_protected_exists_protected_or_not_at_all() {
    let db = seeded().await;
    let pool = &db.pool;
    instance::create_invite(pool, "CODE", None, Some(1), None)
        .await
        .expect("invite");
    run(
        pool,
        "CREATE TRIGGER panne BEFORE INSERT ON account_safety BEGIN SELECT RAISE(ABORT, 'panne'); END;",
    )
    .await;
    assert!(users::register(pool, &newcomer(true)).await.is_err());
    assert!(
        instance::register_with_invite(pool, "CODE", &newcomer(true), NOW)
            .await
            .is_err()
    );
    undone(pool).await;
    let accounts = "SELECT COUNT(*) FROM users WHERE id = 9";
    let spent = "SELECT uses FROM instance_invites WHERE code = 'CODE'";
    assert_eq!(count(pool, accounts).await, 0);
    assert_eq!(count(pool, spent).await, 0);
    run(pool, "DROP TRIGGER panne;").await;
    assert_eq!(
        instance::register_with_invite(pool, "CODE", &newcomer(true), NOW)
            .await
            .expect("registered"),
        instance::InviteRegistration::Registered
    );
    let protected = "SELECT protected FROM account_safety WHERE user_id = 9";
    assert_eq!(count(pool, protected).await, 1);
    assert_eq!(count(pool, spent).await, 1);
}

#[tokio::test]
async fn the_audience_of_a_room_is_the_people_who_see_it_or_a_room_below_it() {
    let db = seeded().await;
    let pool = &db.pool;
    let audience = |id: u64| async move {
        let mut people = roles::room_audience(pool, GUILD, room(id))
            .await
            .expect("audience");
        people.sort();
        people
    };
    let everyone = [person(1), person(2), person(3), person(4)];
    assert_eq!(audience(20).await, everyone);
    assert_eq!(audience(21).await, everyone[..3], "a protected account");
    let view = Permissions::VIEW_CHANNEL.bits() as i64;
    run(
        pool,
        &format!(
            "INSERT INTO channel_overwrites (channel_id, target_id, target_kind, allow_bits, deny_bits)
             VALUES (30, 10, 'role', 0, {view});"
        ),
    )
    .await;
    assert_eq!(audience(30).await, [person(1)]);
    assert_eq!(audience(20).await, [person(1)], "inherited from above");
    run(
        pool,
        &format!(
            "INSERT INTO channel_overwrites (channel_id, target_id, target_kind, allow_bits, deny_bits)
             VALUES (20, 2, 'member', {view}, 0);"
        ),
    )
    .await;
    assert_eq!(audience(20).await, [person(1), person(2)]);
    assert_eq!(audience(30).await, [person(1), person(2)], "seen below");
}

#[tokio::test]
async fn a_game_board_names_a_protected_player_only_to_their_friends() {
    let db = seeded().await;
    let pool = &db.pool;
    run(
        pool,
        "INSERT INTO activity_stats (guild_id, game_id, user_id, games_played, wins, best_score, updated_at)
             VALUES (10, 'rcord:morpion', 4, 9, 9, NULL, 1), (10, 'rcord:morpion', 2, 5, 3, NULL, 1);
         INSERT INTO relationships (user_id, target_id, kind) VALUES (1, 4, 'friend'), (4, 1, 'friend');",
    )
    .await;
    let board = |viewer: u64| async move {
        activity_stats::board(pool, GUILD, "rcord:morpion", person(viewer), 10)
            .await
            .expect("board")
            .into_iter()
            .map(|entry| (entry.rank, entry.user_id))
            .collect::<Vec<_>>()
    };
    assert_eq!(board(2).await, [(1, person(2))]);
    assert_eq!(board(1).await, [(1, person(4)), (2, person(2))]);
    assert_eq!(board(4).await, [(1, person(4)), (2, person(2))]);
}

#[tokio::test]
async fn an_event_of_an_adult_room_is_unknown_to_a_protected_account() {
    let db = seeded().await;
    let pool = &db.pool;
    run(
        pool,
        &format!(
            "INSERT INTO guild_events (id, guild_id, channel_id, creator_id, name, starts_at, created_at)
             VALUES (80, 10, 21, 1, 'Soirée', {0}, 1), (81, 10, 20, 1, 'Réunion', {0}, 1);",
            NOW + 3_600
        ),
    )
    .await;
    let names = |viewer: u64| async move {
        guild_events::list(pool, GUILD, person(viewer), NOW)
            .await
            .expect("events")
            .into_iter()
            .map(|event| event.name)
            .collect::<Vec<_>>()
    };
    assert_eq!(names(2).await, ["Soirée", "Réunion"]);
    assert_eq!(names(4).await, ["Réunion"]);
    let adult = rcord_proto::ids::Snowflake::from_u64(80);
    let read = |viewer: u64| guild_events::get(pool, GUILD, adult, person(viewer), NOW);
    assert!(read(2).await.expect("read").is_some());
    assert!(read(4).await.expect("read").is_none());
}

#[tokio::test]
async fn an_event_keeps_the_mark_of_its_adult_room_until_it_is_given_another_room() {
    let directory = scratch("migration-0083");
    let pool = opened(&directory.join("base.db")).await;
    up_to(82).run(&pool).await.expect("0082");
    run(
        &pool,
        &format!(
            "INSERT INTO users (id, username, username_canonical, password_hash)
                 VALUES (1, 'alice', 'alice', 'h'), (4, 'denis', 'denis', 'h');
             INSERT INTO guilds (id, name, owner_id) VALUES (10, 'Atelier', 1);
             INSERT INTO guild_members (guild_id, user_id) VALUES (10, 1), (10, 4);
             INSERT INTO account_safety (user_id, protected) VALUES (4, 1);
             INSERT INTO channels (id, guild_id, name, kind, position, nsfw)
                 VALUES (20, 10, 'ordinaire', 'voice', 0, 0), (21, 10, 'adulte', 'voice', 1, 1), (22, 10, 'autre', 'voice', 2, 0);
             INSERT INTO guild_events (id, guild_id, channel_id, creator_id, name, starts_at, created_at)
                 VALUES (80, 10, 21, 1, 'adulte', {0}, 1), (81, 10, 20, 1, 'ordinaire', {0}, 1);",
            NOW + 3_600
        ),
    )
    .await;
    up_to(83).run(&pool).await.expect("0083");
    let marks = "SELECT GROUP_CONCAT(id || ':' || adult_room, ' ') FROM (SELECT id, adult_room FROM guild_events ORDER BY id)";
    let marked = |pool: SqlitePool| async move {
        sqlx::query_scalar::<_, String>(marks)
            .fetch_one(&pool)
            .await
            .expect("marks")
    };
    assert_eq!(marked(pool.clone()).await, "80:1 81:0");
    let youth = person(4);
    let seen = |pool: SqlitePool| async move {
        let mut open = Vec::new();
        for event in guild_events::list(&pool, GUILD, youth, NOW)
            .await
            .expect("events")
        {
            assert!(!guild_events::shut_to(&pool, youth, event.id)
                .await
                .expect("open"));
            open.push(event.id.as_u64());
        }
        open
    };
    let mut event = guild_events::list(&pool, GUILD, person(1), NOW)
        .await
        .expect("events")
        .remove(1);
    assert_eq!(event.id.as_u64(), 81);
    event.id = rcord_proto::ids::Snowflake::from_u64(82);
    event.channel_id = Some(room(21));
    assert!(guild_events::insert(&pool, &event, NOW)
        .await
        .expect("created"));
    assert_eq!(marked(pool.clone()).await, "80:1 81:0 82:1");
    assert_eq!(seen(pool.clone()).await, [81]);

    event.channel_id = None;
    assert!(guild_events::update(&pool, &event).await.expect("unlinked"));
    assert_eq!(marked(pool.clone()).await, "80:1 81:0 82:1");
    event.channel_id = Some(room(22));
    assert!(guild_events::update(&pool, &event).await.expect("relinked"));
    assert_eq!(marked(pool.clone()).await, "80:1 81:0 82:0");

    run(&pool, "UPDATE channels SET nsfw = 1 WHERE id = 20;").await;
    assert_eq!(seen(pool.clone()).await, [82], "a room that becomes adult");
    for id in [20, 21, 22] {
        assert!(channels::delete(&pool, room(id))
            .await
            .expect("deleted")
            .is_some());
    }
    assert_eq!(marked(pool.clone()).await, "80:1 81:1 82:0");
    assert_eq!(seen(pool.clone()).await, [82], "the rooms are gone");
    for id in [80, 81, 99] {
        let id = rcord_proto::ids::Snowflake::from_u64(id);
        assert!(guild_events::shut_to(&pool, youth, id).await.expect("shut"));
        assert!(!guild_events::shut_to(&pool, person(1), id)
            .await
            .expect("open"));
    }
    let orphans = guild_events::upcoming_in_adult_rooms(&pool, youth, NOW)
        .await
        .expect("orphans");
    assert_eq!(orphans.len(), 2, "read again when the standing changes");
    pool.close().await;
    std::fs::remove_dir_all(&directory).expect("cleanup");
}

#[tokio::test]
async fn a_report_remembers_that_its_deleted_room_was_adult() {
    let directory = scratch("migration-0082");
    let pool = opened(&directory.join("base.db")).await;
    up_to(81).run(&pool).await.expect("0081");
    run(
        &pool,
        "INSERT INTO users (id, username, username_canonical, password_hash) VALUES (1, 'alice', 'alice', 'h');
         INSERT INTO guilds (id, name, owner_id) VALUES (10, 'Atelier', 1);
         INSERT INTO channels (id, guild_id, name, kind, position, nsfw) VALUES (20, 10, 'general', 'text', 0, 0), (21, 10, 'adulte', 'text', 1, 1);
         INSERT INTO reports (id, guild_id, channel_id, reason) VALUES (50, 10, 20, 'a'), (51, 10, 21, 'b'), (52, 10, NULL, 'c');",
    )
    .await;
    up_to(82).run(&pool).await.expect("0082");
    let marked = |pool: SqlitePool| async move {
        moderation::reports(&pool, None, None)
            .await
            .expect("reports")
            .into_iter()
            .filter(|report| report.adult_room)
            .map(|report| report.id.as_u64())
            .collect::<Vec<_>>()
    };
    assert_eq!(marked(pool.clone()).await, [51]);
    up_to(83).run(&pool).await.expect("0083");
    run(&pool, "UPDATE channels SET nsfw = 1 WHERE id = 20;").await;
    assert!(channels::delete(&pool, room(20))
        .await
        .expect("deleted")
        .is_some());
    assert_eq!(marked(pool.clone()).await, [51, 50]);
    pool.close().await;
    std::fs::remove_dir_all(&directory).expect("cleanup");
}

#[tokio::test]
async fn a_restored_file_opens_no_public_room_whatever_its_age() {
    let directory = scratch("restored-rooms");
    let path = directory.join("base.db");
    let pool = opened(&path).await;
    up_to(77).run(&pool).await.expect("0077");
    assert_eq!(public_web::close_in(&path).await.expect("older"), 0);
    let forgotten = || instance::forget_external_ai_in(&path);
    assert!(!forgotten().await.expect("no agreement"));
    up_to(82).run(&pool).await.expect("0082");
    run(
        &pool,
        "INSERT INTO users (id, username, username_canonical, password_hash) VALUES (1, 'alice', 'alice', 'h');
         INSERT INTO guilds (id, name, owner_id) VALUES (10, 'Atelier', 1);
         INSERT INTO channels (id, guild_id, name, kind, position) VALUES (20, 10, 'general', 'text', 0);
         INSERT INTO public_web_guilds (guild_id, enabled, updated_at) VALUES (10, 1, 1);
         INSERT INTO public_web_channels (channel_id, guild_id, opened_id, public_since) VALUES (20, 10, 1, 1);",
    )
    .await;
    run(
        &pool,
        "INSERT INTO instance_settings (key, value) VALUES ('instance_ai_external_confirmed', 'true'), ('instance_ai_external_epoch', '2');",
    )
    .await;
    pool.close().await;
    assert!(forgotten().await.expect("an agreement"));
    assert!(!forgotten().await.expect("none left"));
    assert_eq!(public_web::close_in(&path).await.expect("closed"), 1);
    assert_eq!(public_web::close_in(&path).await.expect("again"), 0);
    let read = opened(&path).await;
    let left = "SELECT (SELECT COUNT(*) FROM public_web_channels) + (SELECT COUNT(*) FROM public_web_closed)";
    assert_eq!(count(&read, left).await, 0);
    read.close().await;
    std::fs::remove_dir_all(&directory).expect("cleanup");
}

#[tokio::test]
async fn a_change_of_the_instance_ai_reaches_the_rooms_without_a_topic_too() {
    let db = seeded().await;
    let pool = &db.pool;
    assert!(summaries::summarized_channels(pool)
        .await
        .expect("off")
        .is_empty());
    summaries::set_guild_enabled(pool, GUILD, true, 0, NOW)
        .await
        .expect("on");
    let told = summaries::summarized_channels(pool).await.expect("on");
    assert_eq!(told, [(GUILD, room(20)), (GUILD, room(21))]);
    run(
        pool,
        "UPDATE channels SET summaries_disabled = 1 WHERE id = 21;",
    )
    .await;
    let told = summaries::summarized_channels(pool).await.expect("cut");
    assert_eq!(told, [(GUILD, room(20))]);
}

#[tokio::test]
async fn a_server_whose_statistics_cannot_be_settled_does_not_hold_the_others() {
    let db = seeded().await;
    let pool = &db.pool;
    run(
        pool,
        "INSERT INTO guilds (id, name, owner_id) VALUES (11, 'Voisin', 1), (12, 'Dernier', 1);
         INSERT INTO guild_insights (guild_id, enabled, keep_days, started_at, updated_at)
         VALUES (10, 1, 30, 1, 1), (11, 1, 30, 1, 1), (12, 1, 30, 1, 1);
         INSERT INTO guild_daily_stats (guild_id, day, arrivals) VALUES (10, 1, 1), (11, 1, 1), (12, 1, 1);
         CREATE TRIGGER trg_stuck BEFORE DELETE ON guild_daily_stats WHEN OLD.guild_id = 11
         BEGIN SELECT RAISE(ABORT, 'stuck'); END;",
    )
    .await;
    let old = "SELECT COUNT(*) FROM guild_daily_stats WHERE day = 1";
    assert!(insights::settle(pool, NOW).await.is_err());
    undone(pool).await;
    assert_eq!(count(pool, old).await, 1, "only the stuck server is left");
    run(pool, "DROP TRIGGER trg_stuck;").await;
    assert_eq!(insights::settle(pool, NOW).await.expect("settled"), 1);
    assert_eq!(count(pool, old).await, 0);
}
