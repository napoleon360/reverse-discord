use super::admission::Entry;
use super::j61a_tests::{opened, scratch, up_to};
use super::summaries::{self, AdultSwitch, Generated, SourceMessage, StoreOutcome};
use super::{channels, guilds, moderation};
use crate::Db;
use rcord_proto::ids::{ChannelId, GuildId, MessageId, Snowflake, UserId};
use sqlx::SqlitePool;

const GUILD: GuildId = GuildId::from_u64(10);
const ORDINARY: ChannelId = ChannelId::from_u64(20);
const ADULT: ChannelId = ChannelId::from_u64(21);
const NOW: i64 = 1_800_000_000;
const CLOSED: i64 = i64::MAX;

const ROWS: &str = "
    INSERT INTO users (id, username, username_canonical, password_hash)
        VALUES (1, 'alice', 'alice', 'h'), (2, 'bob', 'bob', 'h');
    INSERT INTO guilds (id, name, owner_id, summaries_enabled) VALUES (10, 'Atelier', 1, 1);
    INSERT INTO channels (id, guild_id, name, kind, position, nsfw)
        VALUES (20, 10, 'ordinaire', 'text', 0, 0), (21, 10, 'adulte', 'text', 1, 1), (22, 10, 'vocal', 'voice', 2, 1);
    INSERT INTO messages (id, channel_id, author_id, content)
        VALUES (100, 20, 1, 'un'), (101, 20, 2, 'deux'), (200, 21, 1, 'trois'), (201, 21, 2, 'quatre');
    INSERT INTO channel_summary_cursors (channel_id, last_message_id) VALUES (20, 99), (21, 199);
    INSERT INTO channel_summaries
        (id, guild_id, channel_id, topic, summary, first_message_id, last_message_id, message_count, participant_count, model, created_at)
        VALUES (500, 10, 20, 'Sortie', 'Samedi.', 100, 101, 2, 2, 'm', 1), (501, 10, 21, 'Soirée', 'Entre adultes.', 200, 201, 2, 2, 'm', 1);
    INSERT INTO channel_summary_reports (summary_id, user_id, created_at) VALUES (500, 2, 1), (501, 2, 1);";

async fn run(pool: &SqlitePool, sql: &str) {
    sqlx::raw_sql(sql).execute(pool).await.expect(sql);
}

async fn list(pool: &SqlitePool, sql: &str) -> Vec<i64> {
    sqlx::query_scalar(sql).fetch_all(pool).await.expect(sql)
}

async fn cursor(pool: &SqlitePool, channel: ChannelId) -> i64 {
    sqlx::query_scalar("SELECT last_message_id FROM channel_summary_cursors WHERE channel_id = ?")
        .bind(channel.as_u64() as i64)
        .fetch_one(pool)
        .await
        .expect("cursor")
}

async fn seeded() -> Db {
    let db = Db::connect("sqlite::memory:").await.expect("database");
    run(&db.pool, ROWS).await;
    db
}

async fn read(pool: &SqlitePool) -> Vec<u64> {
    summaries::candidates(pool, 10)
        .await
        .expect("candidates")
        .iter()
        .map(|candidate| candidate.channel_id.as_u64())
        .collect()
}

async fn switched(pool: &SqlitePool, wanted: bool, read_at: i64, floor: i64) -> AdultSwitch {
    summaries::set_adult_rooms(pool, GUILD, wanted, read_at, floor, NOW)
        .await
        .expect("switch")
}

async fn version(pool: &SqlitePool) -> i64 {
    summaries::settings(pool, GUILD)
        .await
        .expect("settings")
        .updated_at
}

async fn covered(pool: &SqlitePool, channel: ChannelId, first: u64) -> Vec<SourceMessage> {
    let ends = [first, first + 1].map(MessageId::from_u64);
    summaries::covered(pool, channel, ends[0], ends[1], 10)
        .await
        .expect("covered")
}

fn generated(id: u64, channel_id: ChannelId, covered: &[SourceMessage]) -> Generated<'_> {
    Generated {
        id: Snowflake::from_u64(id),
        guild_id: GUILD,
        channel_id,
        topic: "Sujet",
        summary: "Résumé.",
        covered,
        model: "m",
        now: NOW,
    }
}

#[tokio::test]
async fn the_migration_erases_only_the_summaries_of_adult_rooms_and_leaves_the_box_off() {
    let directory = scratch("adult-summaries");
    let path = directory.join("base.db");
    let pool = opened(&path).await;
    up_to(83).run(&pool).await.expect("0083");
    run(&pool, ROWS).await;
    assert!(!summaries::close_adult_rooms_in(&path)
        .await
        .expect("older base"));
    up_to(85).run(&pool).await.expect("0085");
    assert_eq!(list(&pool, "SELECT id FROM channel_summaries").await, [500]);
    assert_eq!(
        list(&pool, "SELECT summary_id FROM channel_summary_reports").await,
        [500]
    );
    assert_eq!(cursor(&pool, ORDINARY).await, 99);
    assert_eq!(cursor(&pool, ADULT).await, CLOSED);
    let settings = summaries::settings(&pool, GUILD).await.expect("settings");
    assert!(settings.enabled && !settings.adult_rooms);
    assert_eq!(settings.updated_at, 0);
    assert_eq!(read(&pool).await, [20]);
    pool.close().await;
    std::fs::remove_dir_all(&directory).expect("cleanup");
}

#[tokio::test]
async fn an_adult_room_is_read_only_while_the_box_is_on_and_never_from_before() {
    let db = seeded().await;
    let pool = &db.pool;
    assert_eq!(read(pool).await, [20]);
    assert!(!summaries::open(pool, ADULT).await.expect("closed"));
    let AdultSwitch::Changed { settings, cleared } = switched(pool, true, 0, 200).await else {
        panic!("the box is turned on");
    };
    assert!(settings.adult_rooms);
    assert_eq!(cleared, [ADULT], "what was left is never shown again");
    assert_eq!(cursor(pool, ADULT).await, 200);
    assert_eq!(read(pool).await, [20, 21]);
    assert!(summaries::open(pool, ADULT).await.expect("open"));
    let told = covered(pool, ADULT, 200).await;
    let print = summaries::fingerprint(&told);
    assert_eq!(
        summaries::store(pool, &generated(502, ADULT, &told), print)
            .await
            .expect("stored"),
        StoreOutcome::Stored
    );
    assert_eq!(
        switched(pool, true, settings.updated_at, 0).await,
        AdultSwitch::Unchanged(settings)
    );
    assert_eq!(
        switched(pool, false, 0, 0).await,
        AdultSwitch::ChangedMeanwhile
    );
    let AdultSwitch::Changed { settings, cleared } =
        switched(pool, false, settings.updated_at, 0).await
    else {
        panic!("the box is turned off");
    };
    assert!(!settings.adult_rooms);
    assert_eq!(cleared, [ADULT]);
    assert_eq!(list(pool, "SELECT id FROM channel_summaries").await, [500]);
    assert_eq!(cursor(pool, ADULT).await, CLOSED);
    assert_eq!(read(pool).await, [20]);
    assert_eq!(
        summaries::store(pool, &generated(503, ADULT, &told), print)
            .await
            .expect("too late"),
        StoreOutcome::Gone
    );
    assert_eq!(list(pool, "SELECT id FROM channel_summaries").await, [500]);
}

#[tokio::test]
async fn a_summary_under_way_is_never_written_once_its_room_is_closed() {
    for closing in [
        "UPDATE channels SET nsfw = 1 WHERE id = 20",
        "UPDATE channels SET default_spoiler = 1 WHERE id = 20",
        "UPDATE channels SET summaries_disabled = 1 WHERE id = 20",
        "UPDATE guilds SET summaries_enabled = 0 WHERE id = 10",
    ] {
        let db = seeded().await;
        let pool = &db.pool;
        let told = covered(pool, ORDINARY, 100).await;
        let print = summaries::fingerprint(&told);
        run(pool, closing).await;
        for outcome in [
            summaries::store(pool, &generated(504, ORDINARY, &told), print).await,
            summaries::replace(pool, &generated(500, ORDINARY, &told), print).await,
        ] {
            assert_eq!(outcome.expect(closing), StoreOutcome::Gone, "{closing}");
        }
        let kept = "SELECT COUNT(*) FROM channel_summaries WHERE topic = 'Sujet'";
        assert_eq!(list(pool, kept).await, [0], "{closing}");
    }
}

async fn settled(pool: &SqlitePool, channel: ChannelId, floor: i64) -> bool {
    summaries::channel_settled(pool, channel, floor)
        .await
        .expect("settled")
}

#[tokio::test]
async fn a_room_that_was_closed_never_gives_its_past_to_a_pass_that_runs_too_early() {
    let db = seeded().await;
    let pool = &db.pool;
    assert!(!settled(pool, ADULT, 0).await);
    run(pool, "UPDATE channels SET nsfw = 0 WHERE id = 21").await;
    assert_eq!(read(pool).await, [20]);
    summaries::advance_cursor(pool, ADULT, 5)
        .await
        .expect("advance");
    assert_eq!(cursor(pool, ADULT).await, CLOSED);
    assert!(settled(pool, ADULT, 200).await);
    assert_eq!(read(pool).await, [20, 21]);
}

#[tokio::test]
async fn two_changes_of_one_room_settle_on_its_last_state_in_any_order() {
    let db = seeded().await;
    let pool = &db.pool;
    run(pool, "UPDATE channels SET nsfw = 1 WHERE id = 20").await;
    run(pool, "UPDATE channels SET nsfw = 0 WHERE id = 20").await;
    assert!(settled(pool, ORDINARY, 150).await, "the room is open again");
    assert!(settled(pool, ORDINARY, 150).await);
    assert_eq!(cursor(pool, ORDINARY).await, 99, "it was never closed");
    run(pool, "UPDATE channels SET nsfw = 1 WHERE id = 20").await;
    assert!(!settled(pool, ORDINARY, 150).await);
    assert!(!settled(pool, ORDINARY, 150).await);
    assert_eq!(cursor(pool, ORDINARY).await, CLOSED);
    assert_eq!(list(pool, "SELECT id FROM channel_summaries").await, [501]);
}

#[derive(Clone, Copy, Debug)]
enum Gesture {
    Adult(bool),
    Quiet(bool),
    Spoiler(bool),
    Guild(bool),
}

async fn done(pool: &SqlitePool, gesture: Gesture) {
    let mut room = channels::get(pool, ADULT)
        .await
        .expect("room")
        .expect("known");
    match gesture {
        Gesture::Adult(on) => room.nsfw = on,
        Gesture::Quiet(on) => room.summaries_disabled = on,
        Gesture::Spoiler(on) => room.default_spoiler = on,
        Gesture::Guild(on) => {
            summaries::set_guild_enabled(pool, GUILD, on, 0, NOW)
                .await
                .expect("guild switch");
            return;
        }
    }
    assert!(channels::update(pool, &room).await.expect("updated"));
    let from_now = matches!(gesture, Gesture::Adult(_));
    settled(pool, ADULT, if from_now { 201 } else { 0 }).await;
}

#[tokio::test]
async fn a_room_that_is_no_longer_adult_never_gives_its_past_in_any_order_of_gestures() {
    use Gesture::{Adult, Guild, Quiet, Spoiler};
    let orders: [&[Gesture]; 9] = [
        &[Adult(false)],
        &[Quiet(true), Adult(false), Quiet(false)],
        &[Spoiler(true), Adult(false), Spoiler(false)],
        &[Guild(false), Adult(false), Guild(true)],
        &[Adult(false), Guild(false), Guild(true)],
        &[Adult(false), Quiet(true), Quiet(false)],
        &[Adult(false), Adult(true), Adult(false)],
        &[
            Guild(false),
            Adult(false),
            Adult(true),
            Adult(false),
            Guild(true),
        ],
        &[
            Quiet(true),
            Guild(false),
            Adult(false),
            Quiet(false),
            Guild(true),
        ],
    ];
    for order in orders {
        let db = seeded().await;
        let pool = &db.pool;
        assert!(!settled(pool, ADULT, 0).await);
        for gesture in order {
            done(pool, *gesture).await;
        }
        let asked = |found: Vec<summaries::Candidate>| {
            found
                .into_iter()
                .find(|candidate| candidate.channel_id == ADULT)
        };
        let found = summaries::candidates(pool, 10).await.expect("candidates");
        assert_eq!(asked(found), None, "{order:?}");
        let until = channels::adult_until(pool, ADULT).await.expect("mark");
        assert_eq!(until, Some(MessageId::from_u64(201)), "{order:?}");
        run(
            pool,
            "INSERT INTO messages (id, channel_id, author_id, content) VALUES (300, 21, 1, 'cinq')",
        )
        .await;
        let found = summaries::candidates(pool, 10).await.expect("candidates");
        let candidate = asked(found).unwrap_or_else(|| panic!("{order:?}"));
        let told = summaries::pending(pool, ADULT, candidate.cursor, 10)
            .await
            .expect("pending");
        let told: Vec<u64> = told.iter().map(|message| message.id.as_u64()).collect();
        assert_eq!(told, [300], "{order:?}");
    }
}

#[tokio::test]
async fn closing_the_box_also_erases_what_was_written_before_a_room_stopped_being_adult() {
    let db = seeded().await;
    let pool = &db.pool;
    let AdultSwitch::Changed { settings, .. } = switched(pool, true, 0, 199).await else {
        panic!("the box is turned on");
    };
    let told = covered(pool, ADULT, 200).await;
    let print = summaries::fingerprint(&told);
    summaries::store(pool, &generated(502, ADULT, &told), print)
        .await
        .expect("stored");
    done(pool, Gesture::Adult(false)).await;
    assert_eq!(
        list(pool, "SELECT id FROM channel_summaries ORDER BY id").await,
        [500, 502]
    );
    let AdultSwitch::Changed { cleared, .. } = switched(pool, false, settings.updated_at, 0).await
    else {
        panic!("the box is turned off");
    };
    assert_eq!(cleared, [ADULT]);
    assert_eq!(list(pool, "SELECT id FROM channel_summaries").await, [500]);
}

#[tokio::test]
async fn turning_the_summaries_off_forgets_the_box_and_the_version_moves() {
    let db = seeded().await;
    let pool = &db.pool;
    assert!(matches!(
        switched(pool, true, 0, 200).await,
        AdultSwitch::Changed { .. }
    ));
    let seen = version(pool).await;
    summaries::set_guild_enabled(pool, GUILD, false, 0, NOW)
        .await
        .expect("off");
    assert_eq!(
        switched(pool, true, seen, 0).await,
        AdultSwitch::ChangedMeanwhile
    );
    let seen = version(pool).await;
    assert_eq!(
        switched(pool, true, seen, 0).await,
        AdultSwitch::SummariesOff
    );
    summaries::set_guild_enabled(pool, GUILD, true, 99, NOW)
        .await
        .expect("on again");
    let settings = summaries::settings(pool, GUILD).await.expect("settings");
    assert!(settings.enabled && !settings.adult_rooms);
    assert_eq!(cursor(pool, ORDINARY).await, 99);
    assert_eq!(cursor(pool, ADULT).await, CLOSED);
}

#[tokio::test]
async fn a_restored_backup_never_brings_the_box_back() {
    let directory = scratch("restored-summaries");
    let path = directory.join("base.db");
    let pool = opened(&path).await;
    up_to(84).run(&pool).await.expect("0084");
    run(&pool, ROWS).await;
    assert!(!summaries::close_adult_rooms_in(&path)
        .await
        .expect("already off"));
    assert_eq!(
        list(&pool, "SELECT id FROM channel_summaries").await.len(),
        2
    );
    assert!(matches!(
        switched(&pool, true, 0, 200).await,
        AdultSwitch::Changed { .. }
    ));
    let told = covered(&pool, ADULT, 200).await;
    let print = summaries::fingerprint(&told);
    summaries::store(&pool, &generated(502, ADULT, &told), print)
        .await
        .expect("stored");
    assert!(summaries::close_adult_rooms_in(&path)
        .await
        .expect("closed"));
    let settings = summaries::settings(&pool, GUILD).await.expect("settings");
    assert!(settings.enabled && !settings.adult_rooms);
    assert_eq!(list(&pool, "SELECT id FROM channel_summaries").await, [500]);
    pool.close().await;
    std::fs::remove_dir_all(&directory).expect("cleanup");
}

#[tokio::test]
async fn a_ban_closes_every_door_and_never_meets_the_owner() {
    let db = seeded().await;
    let pool = &db.pool;
    let (alice, bob) = (UserId::from_u64(1), UserId::from_u64(2));
    assert_eq!(
        guilds::add_member(pool, GUILD, bob).await.expect("entry"),
        Entry::Joined
    );
    assert_eq!(
        guilds::add_member(pool, GUILD, bob).await.expect("again"),
        Entry::Already
    );
    let banned = moderation::ban(pool, GUILD, bob, alice, None).await;
    assert!(banned.expect("ban").is_some());
    let transferred = guilds::transfer_ownership(pool, GUILD, alice, bob).await;
    assert!(
        transferred.expect("transfer").is_none(),
        "a banned person never becomes the owner"
    );
    assert!(guilds::remove_member(pool, GUILD, bob)
        .await
        .expect("removal"));
    assert_eq!(
        guilds::add_member(pool, GUILD, bob).await.expect("return"),
        Entry::Banned
    );
    assert!(!guilds::is_member(pool, GUILD, bob).await.expect("member"));

    assert!(moderation::unban(pool, GUILD, bob).await.expect("unban"));
    guilds::add_member(pool, GUILD, bob).await.expect("entry");
    let transferred = guilds::transfer_ownership(pool, GUILD, alice, bob).await;
    assert!(transferred.expect("transfer").is_some());
    let refused = moderation::ban(pool, GUILD, bob, alice, None).await;
    assert!(refused.expect("ban").is_none(), "the owner is never banned");
    assert!(!moderation::is_banned(pool, GUILD, bob).await.expect("bans"));
}
