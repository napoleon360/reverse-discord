use super::family::{self, Accepted, Joined, Moment, Standing as Family};
use super::j61a_tests::{opened, scratch, up_to};
use super::roles;
use super::safety::{self, Protection};
use super::users;
use crate::Db;
use rcord_proto::ids::{ChannelId, GuildId, Snowflake, UserId};
use rcord_proto::permissions::Permissions;
use rcord_proto::safety::{
    FamilySetting, SensitiveMedia, FAMILY_CODE_TTL_SECS, FAMILY_PARENTS_MAX,
    FAMILY_REQUEST_TTL_SECS, FAMILY_YOUTHS_MAX,
};
use sqlx::SqlitePool;

const NOW: i64 = 1_800_000_000;

fn user(id: u64) -> UserId {
    UserId::from_u64(id)
}

async fn database() -> Db {
    Db::connect("sqlite::memory:").await.expect("database")
}

async fn seed(pool: &SqlitePool, ids: std::ops::RangeInclusive<u64>) {
    for id in ids {
        users::insert(pool, user(id), &format!("membre-{id}"), "hash")
            .await
            .expect("user");
    }
}

async fn asked(pool: &SqlitePool, youth: u64, parent: u64, link: u64, now: i64) -> Joined {
    let hash = format!("hash-{youth}-{parent}-{link}");
    assert_eq!(
        family::issue_code(pool, user(youth), &hash, now, now + FAMILY_CODE_TTL_SECS)
            .await
            .expect("code"),
        Family::Free
    );
    family::join(pool, user(parent), &hash, Snowflake::from_u64(link), now)
        .await
        .expect("join")
}

async fn linked(pool: &SqlitePool, youth: u64, parent: u64, link: u64, now: i64) {
    assert!(matches!(
        asked(pool, youth, parent, link, now).await,
        Joined::Requested { .. }
    ));
    assert_eq!(
        family::accept(pool, user(youth), Snowflake::from_u64(link), now)
            .await
            .expect("accept"),
        Accepted::Linked {
            parent_id: user(parent)
        }
    );
}

#[tokio::test]
async fn migration_0076_changes_nothing_for_what_already_exists() {
    let directory = scratch("migration-0076");
    let pool = opened(&directory.join("ancienne.db")).await;
    up_to(75).run(&pool).await.expect("0075");
    sqlx::raw_sql(
        "INSERT INTO users (id, username, username_canonical, password_hash) VALUES (1, 'alice', 'alice', 'h');
         INSERT INTO guilds (id, name, owner_id) VALUES (10, 'Atelier', 1);
         INSERT INTO guild_members (guild_id, user_id) VALUES (10, 1);
         INSERT INTO channels (id, guild_id, name, kind, position) VALUES (20, 10, 'general', 'text', 0);",
    )
    .execute(&pool)
    .await
    .expect("rows at 0075");
    up_to(76).run(&pool).await.expect("0076");
    let (nsfw, accounts, links) = sqlx::query_as::<_, (i64, i64, i64)>(
        "SELECT (SELECT SUM(nsfw) FROM channels), (SELECT COUNT(*) FROM account_safety),
                (SELECT COUNT(*) FROM family_links)",
    )
    .fetch_one(&pool)
    .await
    .expect("state after 0076");
    assert_eq!((nsfw, accounts, links), (0, 0, 0));
    let settings = safety::settings(&pool, user(1)).await.expect("settings");
    assert!(!settings.protected && !settings.age_confirmed && !settings.locked);
    assert_eq!(settings.sensitive_media, SensitiveMedia::Flagged);
    assert_eq!(settings.linked_parents, 0);
    let seen = roles::channel_permissions(
        &pool,
        GuildId::from_u64(10),
        ChannelId::from_u64(20),
        user(1),
    )
    .await
    .expect("rights")
    .expect("member");
    assert!(seen.contains(Permissions::VIEW_CHANNEL));
    pool.close().await;
    drop(std::fs::remove_dir_all(&directory));
}

#[tokio::test]
async fn an_adults_only_channel_is_listed_then_read_then_gone_for_the_owner_too() {
    let db = database().await;
    let pool = &db.pool;
    seed(pool, 1..=1).await;
    sqlx::raw_sql(
        "INSERT INTO guilds (id, name, owner_id) VALUES (10, 'Atelier', 1);
         INSERT INTO guild_members (guild_id, user_id) VALUES (10, 1);
         INSERT INTO channels (id, guild_id, name, kind, position, nsfw) VALUES (20, 10, 'nuit', 'text', 0, 1);",
    )
    .execute(pool)
    .await
    .expect("guild");
    let guild = GuildId::from_u64(10);
    let room = ChannelId::from_u64(20);
    let rights = || async {
        let read = roles::channel_permissions(pool, guild, room, user(1)).await;
        let listed = roles::listed_permissions(pool, guild, room, user(1)).await;
        let viewers = roles::channel_viewers(pool, guild, room, &[user(1)]).await;
        (
            read.expect("read").expect("member"),
            listed.expect("listed").expect("member"),
            viewers.expect("viewers").len(),
        )
    };
    let (read, listed, viewers) = rights().await;
    assert!(!read.contains(Permissions::VIEW_CHANNEL) && viewers == 0);
    assert!(listed.contains(Permissions::VIEW_CHANNEL));
    assert!(safety::set_age_confirmed(pool, user(1), true, NOW)
        .await
        .expect("answer"));
    let (read, _, viewers) = rights().await;
    assert!(read.contains(Permissions::VIEW_CHANNEL) && viewers == 1);
    assert_eq!(
        safety::set_protected(pool, user(1), true)
            .await
            .expect("protect"),
        Protection::Changed
    );
    let (read, listed, viewers) = rights().await;
    assert!(read.is_empty() && listed.is_empty() && viewers == 0);
    assert!(
        !safety::set_age_confirmed(pool, user(1), true, NOW)
            .await
            .expect("answer refused"),
        "a protected account cannot answer"
    );
}

#[tokio::test]
async fn a_code_serves_once_and_dies_on_time_like_a_request() {
    let db = database().await;
    let pool = &db.pool;
    seed(pool, 1..=3).await;
    family::issue_code(pool, user(1), "a", NOW, NOW + FAMILY_CODE_TTL_SECS)
        .await
        .expect("code");
    let late = family::join(
        pool,
        user(2),
        "a",
        Snowflake::from_u64(50),
        NOW + FAMILY_CODE_TTL_SECS,
    )
    .await
    .expect("late");
    assert_eq!(late, Joined::CodeRefused);
    family::issue_code(pool, user(1), "b", NOW, NOW + FAMILY_CODE_TTL_SECS)
        .await
        .expect("code");
    family::issue_code(pool, user(1), "c", NOW, NOW + FAMILY_CODE_TTL_SECS)
        .await
        .expect("a newer code");
    for (code, link, expected) in [
        ("b", 51, false),
        ("c", 52, true),
        ("c", 53, false),
        ("inconnu", 54, false),
    ] {
        let joined = family::join(pool, user(2), code, Snowflake::from_u64(link), NOW)
            .await
            .expect("join");
        assert_eq!(
            matches!(joined, Joined::Requested { .. }),
            expected,
            "{code}"
        );
    }
    let expired = NOW + FAMILY_REQUEST_TTL_SECS;
    assert_eq!(
        family::accept(pool, user(1), Snowflake::from_u64(52), expired)
            .await
            .expect("accept late"),
        Accepted::Unknown
    );
    assert!(family::links(pool, user(1), expired)
        .await
        .expect("links")
        .is_empty());
    assert_eq!(asked(pool, 3, 3, 55, NOW).await, Joined::CodeRefused);
}

#[tokio::test]
async fn links_are_bounded_and_never_form_a_chain() {
    let db = database().await;
    let pool = &db.pool;
    seed(pool, 1..=30).await;
    for parent in 0..FAMILY_PARENTS_MAX as u64 {
        linked(pool, 1, 2 + parent, 100 + parent, NOW).await;
    }
    assert_eq!(
        family::issue_code(pool, user(1), "z", NOW, NOW + 1)
            .await
            .expect("one parent too many"),
        Family::Refused
    );
    for youth in 0..FAMILY_YOUTHS_MAX as u64 - 1 {
        linked(pool, 10 + youth, 2, 200 + youth, NOW).await;
    }
    assert_eq!(asked(pool, 29, 2, 300, NOW).await, Joined::ParentRefused);
    assert_eq!(
        family::issue_code(pool, user(2), "y", NOW, NOW + 1)
            .await
            .expect("a parent is no youth"),
        Family::Refused
    );
    assert_eq!(asked(pool, 28, 1, 301, NOW).await, Joined::ParentRefused);
    safety::set_protected(pool, user(27), true)
        .await
        .expect("protect");
    assert_eq!(asked(pool, 28, 27, 302, NOW).await, Joined::ParentRefused);
    assert_eq!(
        safety::set_protected(pool, user(2), true)
            .await
            .expect("a parent stays unprotected"),
        Protection::Parent
    );
    let waiting = |created: &'static str| async move {
        sqlx::query("UPDATE family_links SET accepted_at = NULL, created_at = unixepoch() + ?")
            .bind(created.parse::<i64>().expect("delay"))
            .execute(pool)
            .await
            .expect("requests left without an answer");
        safety::set_protected(pool, user(2), true)
            .await
            .expect("protect")
    };
    assert_eq!(waiting("-60").await, Protection::Parent);
    assert_eq!(waiting("-90000").await, Protection::Changed);
}

#[tokio::test]
async fn a_new_link_starts_from_nothing_and_an_old_event_leaves_the_summary() {
    let db = database().await;
    let pool = &db.pool;
    seed(pool, 1..=3).await;
    let setting = Moment::Setting(FamilySetting::Password);
    assert!(!family::record(pool, user(1), setting, NOW)
        .await
        .expect("no link, nothing kept"));
    linked(pool, 1, 2, 60, NOW).await;
    for moment in [setting, Moment::Friend(user(3)), Moment::VoiceCall] {
        assert!(family::record(pool, user(1), moment, NOW + 1)
            .await
            .expect("kept"));
    }
    let first = Snowflake::from_u64(60);
    let seen = family::overview(pool, first, NOW + 2)
        .await
        .expect("view")
        .expect("active");
    assert_eq!(
        (
            seen.setting_changes.len(),
            seen.new_friends.len(),
            seen.voice_calls
        ),
        (1, 1, 1)
    );
    let later = family::overview(pool, first, NOW + 8 * 86_400)
        .await
        .expect("view")
        .expect("active");
    assert_eq!(
        (
            later.setting_changes.len(),
            later.new_friends.len(),
            later.voice_calls
        ),
        (0, 0, 0)
    );
    family::end(pool, user(1), first)
        .await
        .expect("end")
        .expect("ended");
    assert!(family::overview(pool, first, NOW + 2)
        .await
        .expect("view")
        .is_none());
    let left = sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM family_events")
        .fetch_one(pool)
        .await
        .expect("events");
    assert_eq!(left, 0);
    linked(pool, 1, 2, 61, NOW + 3).await;
    let again = family::overview(pool, Snowflake::from_u64(61), NOW + 4)
        .await
        .expect("view")
        .expect("active");
    assert_eq!(
        (
            again.setting_changes.len(),
            again.new_friends.len(),
            again.voice_calls
        ),
        (0, 0, 0)
    );
}
