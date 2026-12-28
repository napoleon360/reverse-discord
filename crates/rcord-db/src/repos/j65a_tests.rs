use super::admission::{self, Entry, NewApplication, Submission, Verdict};
use super::insights::{self, Batch, Cohort, DayCount, RoomCount, Saved};
use super::j61a_tests::{opened, scratch, up_to};
use super::{channels, export, guilds, instance, invites, users};
use crate::Db;
use rcord_proto::admission::{ApplicationSource, UpdateAdmissionRequest};
use rcord_proto::ids::{ChannelId, GuildId, SessionId, Snowflake, UserId};
use rcord_proto::insights::{day_of, UpdateInsightsRequest, DAY_SECS};
use sqlx::SqlitePool;
use std::collections::BTreeMap;

const GUILD: GuildId = GuildId::from_u64(10);
const OTHER: GuildId = GuildId::from_u64(11);
const GENERAL: ChannelId = ChannelId::from_u64(20);
const HIDDEN: ChannelId = ChannelId::from_u64(21);
const BASE: i64 = 20_000;
const START: i64 = BASE * DAY_SECS + 3_600;
const PERSONAL: [&str; 9] = [
    "user",
    "member_id",
    "author_id",
    "inviter",
    "person",
    "account",
    "name",
    "nick",
    "session",
];

async fn run(pool: &SqlitePool, sql: &str) {
    sqlx::raw_sql(sql).execute(pool).await.expect(sql);
}

async fn number(pool: &SqlitePool, sql: &str) -> i64 {
    sqlx::query_scalar(sql).fetch_one(pool).await.expect(sql)
}

async fn seeded() -> Db {
    let db = Db::connect("sqlite::memory:").await.expect("database");
    for id in 1..=9 {
        users::insert(&db.pool, UserId::from_u64(id), &format!("p{id}"), "hash")
            .await
            .expect("user");
    }
    run(
        &db.pool,
        "UPDATE users SET is_bot = 1 WHERE id = 9;
         INSERT INTO guilds (id, name, owner_id) VALUES (10, 'Atelier', 1), (11, 'Autre', 1);
         INSERT INTO roles (id, guild_id, name, permissions) VALUES (10, 10, '@everyone', 3), (11, 11, '@everyone', 3);
         INSERT INTO guild_members (guild_id, user_id, joined_at) VALUES (10, 1, '2020-01-01 00:00:00'), (11, 1, '2020-01-01 00:00:00');
         INSERT INTO channels (id, guild_id, name, kind, position) VALUES (20, 10, 'general', 'text', 0), (21, 10, 'coulisses', 'text', 1), (30, 11, 'ailleurs', 'text', 0);",
    )
    .await;
    db
}

async fn choose(pool: &SqlitePool, enabled: bool, keep_days: i64, now: i64) -> Option<Saved> {
    let updated_at = insights::settings(pool, GUILD)
        .await
        .expect("settings")
        .updated_at;
    let wanted = UpdateInsightsRequest {
        enabled,
        keep_days,
        updated_at,
    };
    insights::save(pool, GUILD, &wanted, now)
        .await
        .expect("save")
}

async fn join_at(pool: &SqlitePool, user: i64, at: i64) {
    sqlx::query("INSERT INTO guild_members (guild_id, user_id, joined_at) VALUES (10, ?, datetime(?, 'unixepoch'))")
        .bind(user)
        .bind(at)
        .execute(pool)
        .await
        .expect("arrival");
}

async fn leave(pool: &SqlitePool, user: u64) {
    assert!(guilds::remove_member(pool, GUILD, UserId::from_u64(user))
        .await
        .expect("departure"));
}

async fn close_account(pool: &SqlitePool, user: u64) {
    let gone = format!("deleted:{user}");
    instance::delete_account(pool, UserId::from_u64(user), &gone, "Compte supprimé", 5)
        .await
        .expect("account deleted");
}

fn counted(messages: i64, hour: i64, authors: i64) -> DayCount {
    DayCount {
        started_at: START,
        rooms: BTreeMap::from([(
            GENERAL,
            RoomCount {
                messages,
                voice_secs: 0,
            },
        )]),
        hours: BTreeMap::from([(hour, messages)]),
        active_authors: authors,
        voice_users: 0,
    }
}

#[tokio::test]
async fn migration_0080_counts_nothing_for_a_server_that_never_asked() {
    let directory = scratch("migration-0080");
    let pool = opened(&directory.join("ancienne.db")).await;
    up_to(79).run(&pool).await.expect("0079");
    run(
        &pool,
        "INSERT INTO users (id, username, username_canonical, password_hash) VALUES (1, 'alice', 'alice', 'h'), (2, 'bob', 'bob', 'h');
         INSERT INTO guilds (id, name, owner_id) VALUES (10, 'Atelier', 1);
         INSERT INTO guild_members (guild_id, user_id) VALUES (10, 1);
         INSERT INTO invites (code, guild_id, inviter_id) VALUES ('porte', 10, 1);",
    )
    .await;
    up_to(80).run(&pool).await.expect("0080");
    let joined = invites::redeem(&pool, "porte", UserId::from_u64(2))
        .await
        .expect("redeem")
        .expect("open");
    assert_eq!(joined.entry, Entry::Joined);
    leave(&pool, 2).await;
    insights::record(&pool, &Batch::from([((GUILD, BASE), counted(3, 4, 1))]))
        .await
        .expect("record");
    insights::settle(&pool, START).await.expect("settle");
    for table in [
        "guild_insights",
        "guild_daily_stats",
        "guild_channel_daily_stats",
        "guild_hourly_activity",
        "guild_invite_stats",
        "guild_invite_waits",
    ] {
        let sql = format!("SELECT COUNT(*) FROM {table}");
        assert_eq!(number(&pool, &sql).await, 0, "{table}");
    }
    let settings = insights::settings(&pool, GUILD).await.expect("settings");
    assert!(!settings.enabled && settings.started_at.is_none());
    assert_eq!((settings.keep_days, settings.updated_at), (180, 0));
    pool.close().await;
    let _ = std::fs::remove_dir_all(&directory);
}

#[tokio::test]
async fn no_counter_has_a_column_for_a_person() {
    let db = seeded().await;
    for table in [
        "guild_insights",
        "guild_daily_stats",
        "guild_channel_daily_stats",
        "guild_hourly_activity",
        "guild_invite_stats",
    ] {
        let columns: Vec<String> =
            sqlx::query_scalar(&format!("SELECT name FROM pragma_table_info('{table}')"))
                .fetch_all(&db.pool)
                .await
                .expect("columns");
        assert!(columns.len() >= 4, "{table}");
        for column in columns {
            let counted = ["active_authors", "voice_users", "members"].contains(&column.as_str());
            assert!(
                counted || !PERSONAL.iter().any(|word| column.contains(word)),
                "{table}.{column}"
            );
        }
        let people = format!(
            "SELECT COUNT(*) FROM pragma_foreign_key_list('{table}') WHERE \"table\" IN ('users', 'guild_members')"
        );
        assert_eq!(number(&db.pool, &people).await, 0, "{table}");
    }
}

#[tokio::test]
async fn people_who_come_and_go_are_counted_and_robots_are_not() {
    let db = seeded().await;
    let pool = &db.pool;
    choose(pool, true, 180, START).await.expect("on");
    join_at(pool, 2, START + 60).await;
    join_at(pool, 3, START + 120).await;
    join_at(pool, 9, START + 180).await;
    join_at(pool, 4, START + DAY_SECS).await;
    let rows: Vec<(i64, i64, i64, i64)> = sqlx::query_as(
        "SELECT day, members, arrivals, departures FROM guild_daily_stats WHERE guild_id = 10 ORDER BY day",
    )
    .fetch_all(pool)
    .await
    .expect("days");
    assert_eq!(rows, [(BASE, 3, 2, 0), (BASE + 1, 4, 1, 0)]);

    leave(pool, 2).await;
    leave(pool, 9).await;
    let left = "SELECT SUM(departures) FROM guild_daily_stats WHERE guild_id = 10";
    assert_eq!(number(pool, left).await, 1);
    let last =
        "SELECT members FROM guild_daily_stats WHERE guild_id = 10 ORDER BY day DESC LIMIT 1";
    assert_eq!(number(pool, last).await, 3);
    close_account(pool, 3).await;
    assert_eq!(number(pool, left).await, 2);
    assert_eq!(number(pool, last).await, 2);
    assert_eq!(
        number(
            pool,
            "SELECT COUNT(*) FROM guild_daily_stats WHERE guild_id = 11"
        )
        .await,
        0
    );

    guilds::delete(pool, GUILD)
        .await
        .expect("delete")
        .expect("files");
    assert_eq!(
        number(pool, "SELECT COUNT(*) FROM guild_daily_stats").await,
        0
    );
    assert_eq!(number(pool, "SELECT COUNT(*) FROM guild_insights").await, 0);
}

#[tokio::test]
async fn retention_is_measured_once_when_the_day_closes() {
    let db = seeded().await;
    let pool = &db.pool;
    join_at(pool, 8, START - 60).await;
    choose(pool, true, 180, START).await.expect("on");
    for user in 2..=6 {
        join_at(pool, user, START + user).await;
    }
    let kept = "SELECT COALESCE(kept_d1, -1) * 100 + COALESCE(kept_d7, -1) FROM guild_daily_stats WHERE day = 20000";
    leave(pool, 2).await;
    insights::settle(pool, (BASE + 2) * DAY_SECS - 1)
        .await
        .expect("early");
    assert_eq!(
        number(pool, kept).await,
        -101,
        "nothing is known before the day after is over"
    );
    insights::settle(pool, (BASE + 2) * DAY_SECS)
        .await
        .expect("first day");
    assert_eq!(
        number(pool, kept).await,
        399,
        "4 of 5; who was there before is not an arrival"
    );
    leave(pool, 3).await;
    join_at(pool, 3, (BASE + 4) * DAY_SECS).await;
    insights::settle(pool, (BASE + 8) * DAY_SECS - 1)
        .await
        .expect("almost");
    assert_eq!(number(pool, kept).await, 399);
    insights::settle(pool, (BASE + 30) * DAY_SECS)
        .await
        .expect("after an outage");
    assert_eq!(
        number(pool, kept).await,
        403,
        "who left and came back is a new arrival"
    );
    leave(pool, 4).await;
    insights::settle(pool, (BASE + 31) * DAY_SECS)
        .await
        .expect("later");
    assert_eq!(
        number(pool, kept).await,
        403,
        "a closed measure does not move"
    );
    let days = "SELECT COUNT(*) FROM guild_daily_stats WHERE day BETWEEN 20009 AND 20029";
    assert_eq!(
        number(pool, days).await,
        0,
        "no zero is made up for days the server slept"
    );

    let report = insights::report(pool, GUILD, BASE + 8, BASE + 8)
        .await
        .expect("report");
    assert_eq!(
        report.week,
        Cohort {
            arrivals: 5,
            kept: 3
        }
    );
    let report = insights::report(pool, GUILD, BASE + 2, BASE + 8)
        .await
        .expect("report");
    assert_eq!(
        report.first_day,
        Cohort {
            arrivals: 6,
            kept: 5
        }
    );
}

#[tokio::test]
async fn an_invitation_is_credited_until_the_seventh_day_and_the_person_is_forgotten() {
    let db = seeded().await;
    let pool = &db.pool;
    run(
        pool,
        "INSERT INTO invites (code, guild_id, inviter_id) VALUES ('Porte', 10, 1), ('robot', 10, 1);
         INSERT INTO guild_vanities (slug, guild_id, active, created_at) VALUES ('atelier', 10, 1, 1);",
    )
    .await;
    choose(pool, true, 180, START).await.expect("on");
    for (user, code) in [
        (2, "Porte"),
        (3, "Porte"),
        (4, "ATELIER"),
        (5, "Porte"),
        (9, "robot"),
    ] {
        let entry = invites::redeem(pool, code, UserId::from_u64(user))
            .await
            .expect("redeem")
            .expect("open");
        assert_eq!(entry.entry, Entry::Joined);
    }
    let rows = |sql: &'static str| async move {
        sqlx::query_as::<_, (i64, String, i64, Option<i64>)>(sql)
            .fetch_all(pool)
            .await
            .expect("rows")
    };
    const TOTALS: &str = "SELECT vanity, code, SUM(arrivals), SUM(kept_d7) FROM guild_invite_stats GROUP BY vanity, code ORDER BY vanity";
    assert_eq!(
        rows(TOTALS).await,
        [(0, "Porte".into(), 3, None), (1, "atelier".into(), 1, None)]
    );
    let waits = "SELECT COUNT(*) FROM guild_invite_waits";
    assert_eq!(number(pool, waits).await, 4);

    let mine = export::collect(pool, UserId::from_u64(2), SessionId::from_u64(1), 1)
        .await
        .expect("export")
        .expect("person");
    assert_eq!(mine.invite_waits.len(), 1);
    assert_eq!(mine.invite_waits[0].code, "Porte");

    leave(pool, 2).await;
    assert_eq!(number(pool, waits).await, 3, "leaving forgets");
    close_account(pool, 3).await;
    assert_eq!(
        number(pool, waits).await,
        2,
        "a deleted account is forgotten"
    );

    let day = number(pool, "SELECT MAX(day) FROM guild_invite_waits").await;
    insights::settle(pool, (day + 8) * DAY_SECS - 1)
        .await
        .expect("seventh day");
    let first = number(pool, "SELECT MIN(day) FROM guild_invite_stats").await;
    if first == day {
        assert_eq!(number(pool, waits).await, 2);
    }
    insights::settle(pool, (day + 8) * DAY_SECS)
        .await
        .expect("closed");
    assert_eq!(
        number(pool, waits).await,
        0,
        "nobody waits after the seventh day"
    );
    assert_eq!(
        rows(TOTALS).await,
        [
            (0, "Porte".into(), 3, Some(1)),
            (1, "atelier".into(), 1, Some(1))
        ]
    );
    let after = export::collect(pool, UserId::from_u64(5), SessionId::from_u64(1), 1)
        .await
        .expect("export")
        .expect("person");
    assert!(after.invite_waits.is_empty());
}

#[tokio::test]
async fn an_applicant_is_no_arrival_until_the_team_says_yes() {
    let db = seeded().await;
    let pool = &db.pool;
    run(
        pool,
        "INSERT INTO invites (code, guild_id, inviter_id) VALUES ('Porte', 10, 1);
         INSERT INTO guild_vanities (slug, guild_id, active, created_at) VALUES ('atelier', 10, 1, 1);",
    )
    .await;
    choose(pool, true, 180, START).await.expect("on");
    let direct = invites::redeem(pool, "Atelier", UserId::from_u64(5))
        .await
        .expect("redeem")
        .expect("open");
    assert_eq!(direct.entry, Entry::Joined);
    let reviewed = UpdateAdmissionRequest {
        applications: true,
        questions: Vec::new(),
    };
    admission::save(pool, GUILD, &reviewed, START)
        .await
        .expect("reviewed");
    for (user, source, code) in [
        (2_u64, ApplicationSource::Invite, "Porte"),
        (3, ApplicationSource::Invite, "Porte"),
        (4, ApplicationSource::Vanity, "ATELIER"),
    ] {
        let sent = admission::submit(
            pool,
            &NewApplication {
                id: Snowflake::from_u64(100 + user),
                guild_id: GUILD,
                user_id: UserId::from_u64(user),
                source,
                code: Some(code),
                answers: &[],
                now: START,
            },
        )
        .await
        .expect("submit");
        assert_eq!(sent, Submission::Sent);
    }
    let arrivals = "SELECT COALESCE(SUM(arrivals), 0) FROM guild_daily_stats";
    let credited = "SELECT COALESCE(SUM(arrivals), 0) FROM guild_invite_stats";
    let held = "SELECT COUNT(*) FROM guild_applications WHERE invite_code IS NOT NULL";
    assert_eq!(
        (number(pool, arrivals).await, number(pool, credited).await),
        (1, 1)
    );
    assert_eq!(number(pool, held).await, 3);
    let team = UserId::from_u64(1);
    let approved = admission::approve(pool, GUILD, Snowflake::from_u64(102), team, START + 5)
        .await
        .expect("approve");
    assert_eq!(approved, Verdict::Approved(UserId::from_u64(2)));
    let approved = admission::approve(pool, GUILD, Snowflake::from_u64(104), team, START + 5)
        .await
        .expect("approve");
    assert_eq!(approved, Verdict::Approved(UserId::from_u64(4)));
    admission::reject(pool, GUILD, Snowflake::from_u64(103), team, "", START + 5)
        .await
        .expect("reject");
    assert_eq!(
        (number(pool, arrivals).await, number(pool, credited).await),
        (3, 3)
    );
    let codes: Vec<(String, i64)> = sqlx::query_as(
        "SELECT code, SUM(arrivals) FROM guild_invite_stats GROUP BY vanity, code ORDER BY code",
    )
    .fetch_all(pool)
    .await
    .expect("codes");
    assert_eq!(
        codes,
        [("Porte".to_string(), 1), ("atelier".to_string(), 2)],
        "an address typed in capitals is the same address"
    );
    assert_eq!(
        number(pool, held).await,
        0,
        "a settled application forgets the code"
    );
}

#[tokio::test]
async fn batches_add_up_and_follow_the_rooms_that_still_exist() {
    let db = seeded().await;
    let pool = &db.pool;
    choose(pool, true, 180, START).await.expect("on");
    let mut first = counted(7, 9, 3);
    first.rooms.insert(
        HIDDEN,
        RoomCount {
            messages: 2,
            voice_secs: 90,
        },
    );
    first.rooms.insert(
        ChannelId::from_u64(30),
        RoomCount {
            messages: 1,
            voice_secs: 0,
        },
    );
    first.voice_users = 6;
    let batch = Batch::from([
        ((GUILD, BASE), first),
        ((GUILD, BASE + 1), counted(1, 0, 1)),
        ((OTHER, BASE), counted(50, 0, 9)),
    ]);
    insights::record(pool, &batch).await.expect("first batch");
    insights::record(pool, &Batch::from([((GUILD, BASE), counted(4, 9, 2))]))
        .await
        .expect("second batch");
    let report = insights::report(pool, GUILD, BASE, BASE + 6)
        .await
        .expect("report");
    let today = report.days[0];
    assert_eq!((today.messages, today.voice_secs), (14, 90));
    assert_eq!((today.active_authors, today.voice_users), (3, 6));
    assert_eq!((report.members, today.members), (1, 1));
    assert_eq!(report.hours, [(BASE, 9, 11), (BASE + 1, 0, 1)]);
    let rooms: Vec<(u64, i64)> = report
        .rooms
        .iter()
        .map(|room| (room.channel_id.as_u64(), room.count.messages))
        .collect();
    assert_eq!(
        rooms,
        [(20, 12), (21, 2)],
        "a room of another server is never named"
    );
    channels::delete(pool, HIDDEN).await.expect("delete");
    let report = insights::report(pool, GUILD, BASE, BASE + 6)
        .await
        .expect("report");
    assert_eq!(report.rooms.len(), 1);
    assert_eq!(report.days[0].messages, 14, "the total does not move");
    assert!(insights::report(pool, OTHER, BASE, BASE + 6)
        .await
        .expect("report")
        .days
        .is_empty());
}

#[tokio::test]
async fn old_days_go_and_a_stop_erases_everything() {
    let db = seeded().await;
    let pool = &db.pool;
    choose(pool, true, 90, START).await.expect("on");
    let stale = UpdateInsightsRequest {
        enabled: false,
        keep_days: 30,
        updated_at: START - 1,
    };
    assert_eq!(
        insights::save(pool, GUILD, &stale, START)
            .await
            .expect("save"),
        None
    );
    let mut batch = Batch::new();
    for day in 0..120 {
        batch.insert((GUILD, BASE + day), counted(1, 1, 1));
    }
    insights::record(pool, &batch).await.expect("record");
    let now = (BASE + 119) * DAY_SECS;
    insights::settle(pool, now).await.expect("settle");
    for table in [
        "guild_daily_stats",
        "guild_channel_daily_stats",
        "guild_hourly_activity",
    ] {
        let days = format!("SELECT COUNT(*) FROM {table}");
        assert_eq!(number(pool, &days).await, 90, "{table}");
        let oldest = format!("SELECT MIN(day) FROM {table}");
        assert_eq!(number(pool, &oldest).await, BASE + 30, "{table}");
    }
    let shorter = choose(pool, true, 30, now).await.expect("shorter");
    assert_eq!(shorter.after.started_at, Some(START));
    assert_eq!(
        number(pool, "SELECT COUNT(*) FROM guild_daily_stats").await,
        30
    );
    let stopped = choose(pool, false, 30, now).await.expect("stop");
    assert!(stopped.after.updated_at > shorter.after.updated_at);
    for table in [
        "guild_daily_stats",
        "guild_channel_daily_stats",
        "guild_hourly_activity",
    ] {
        let left = format!("SELECT COUNT(*) FROM {table}");
        assert_eq!(number(pool, &left).await, 0, "{table}");
    }
    join_at(pool, 2, now).await;
    insights::record(pool, &batch).await.expect("late batch");
    assert_eq!(
        number(pool, "SELECT COUNT(*) FROM guild_daily_stats").await,
        0
    );
    let known = insights::every_setting(pool).await.expect("settings");
    assert_eq!(known, [stopped.after]);
    assert!(!known[0].enabled && known[0].started_at.is_none());
}

#[tokio::test]
async fn a_batch_taken_before_a_stop_never_enters_the_count_that_follows() {
    let db = seeded().await;
    let pool = &db.pool;
    let messages = "SELECT COALESCE(SUM(messages), 0) FROM guild_daily_stats";
    let first = choose(pool, true, 180, START).await.expect("on").after;
    let taken = Batch::from([((GUILD, BASE), counted(6, 1, 2))]);
    choose(pool, false, 180, START).await.expect("off");
    let second = choose(pool, true, 180, START).await.expect("again").after;
    assert_ne!(
        first.started_at, second.started_at,
        "each count has its own start"
    );
    insights::record(pool, &taken).await.expect("late batch");
    assert_eq!(number(pool, messages).await, 0);
    let fresh = DayCount {
        started_at: second.started_at.expect("start"),
        ..counted(2, 1, 1)
    };
    insights::record(pool, &Batch::from([((GUILD, BASE), fresh)]))
        .await
        .expect("fresh batch");
    assert_eq!(number(pool, messages).await, 2);
    let longer = choose(pool, true, 365, START + 9)
        .await
        .expect("longer")
        .after;
    assert_eq!(
        longer.started_at, second.started_at,
        "a new duration is no new count"
    );
}

#[tokio::test]
async fn ninety_days_of_two_hundred_rooms_are_read_by_their_key() {
    let db = seeded().await;
    let pool = &db.pool;
    choose(pool, true, 180, START).await.expect("on");
    run(
        pool,
        "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 200)
         INSERT INTO channels (id, guild_id, name, kind, position) SELECT 1000 + i, 10, 'salon-' || i, 'text', i FROM n;
         WITH RECURSIVE d(day) AS (SELECT 20000 UNION ALL SELECT day + 1 FROM d WHERE day < 20179)
         INSERT OR IGNORE INTO guild_daily_stats (guild_id, day, members, messages) SELECT 10, day, 40, 400 FROM d;
         INSERT INTO guild_channel_daily_stats (guild_id, day, channel_id, messages)
         SELECT 10, s.day, c.id, 2 FROM guild_daily_stats s JOIN channels c ON c.id > 1000 WHERE s.guild_id = 10;
         WITH RECURSIVE h(hour) AS (SELECT 0 UNION ALL SELECT hour + 1 FROM h WHERE hour < 23)
         INSERT INTO guild_hourly_activity (guild_id, day, hour, messages) SELECT 10, s.day, h.hour, 17 FROM guild_daily_stats s, h;
         INSERT INTO guild_invite_stats (guild_id, day, vanity, code, arrivals) SELECT 10, day, 0, 'c' || (day % 20), 1 FROM guild_daily_stats;
         ANALYZE;",
    )
    .await;
    for (query, table) in [
        (insights::ROOMS_QUERY.into(), "guild_channel_daily_stats"),
        (insights::DAYS_QUERY.into(), "guild_daily_stats"),
        (insights::HOURS_QUERY.into(), "guild_hourly_activity"),
        (insights::INVITES_QUERY.into(), "guild_invite_stats"),
        (insights::cohort_query("kept_d1"), "guild_daily_stats"),
        (insights::cohort_query("kept_d7"), "guild_daily_stats"),
    ] {
        let asked = format!("EXPLAIN QUERY PLAN {query}");
        let mut plan = sqlx::query_as::<_, (i64, i64, i64, String)>(&asked);
        for value in [10, 20_090, 20_179, 20_082, 20_171]
            .into_iter()
            .take(if table == "guild_invite_stats" { 5 } else { 3 })
        {
            plan = plan.bind(value);
        }
        let steps = plan.fetch_all(pool).await.expect("plan");
        let read = steps
            .iter()
            .map(|step| step.3.as_str())
            .collect::<Vec<_>>()
            .join(" | ");
        assert!(
            read.contains(&format!(
                "SEARCH {table} USING PRIMARY KEY (guild_id=? AND day>? AND day<?)"
            )),
            "{read}"
        );
        assert!(!read.contains("SCAN"), "{read}");
    }
    let people = format!("EXPLAIN QUERY PLAN {}", insights::members_query());
    let steps = sqlx::query_as::<_, (i64, i64, i64, String)>(&people)
        .bind(10)
        .fetch_all(pool)
        .await
        .expect("plan");
    let read = format!("{steps:?}");
    assert!(read.contains("SEARCH m USING"), "{read}");
    assert!(
        !read.contains("SCAN m") && !read.contains("SCAN u"),
        "{read}"
    );
    let report = insights::report(pool, GUILD, 20_090, 20_179)
        .await
        .expect("report");
    assert_eq!((report.days.len(), report.rooms.len()), (90, 200));
    assert_eq!((report.hours.len(), report.invites.len()), (2_160, 20));
    assert_eq!(day_of(START), BASE);
}
