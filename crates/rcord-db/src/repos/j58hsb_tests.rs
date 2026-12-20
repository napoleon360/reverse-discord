use super::chess_reviews::{self, Finished, Queued};
use super::instance;
use crate::Db;
use rcord_proto::chess_review::{
    ChessReviewProfile, ChessReviewStatus, CHESS_REVIEW_ALGORITHM, CHESS_REVIEW_INTERRUPTED,
};
use rcord_proto::ids::Snowflake;
use sqlx::migrate::Migrator;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::SqlitePool;
use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::str::FromStr;

const NOW: i64 = 1_900_000_000;
const GAME: Snowflake = Snowflake::from_u64(500);
const OTHER: Snowflake = Snowflake::from_u64(501);
const PGN: &str =
    "[Event \"Partie amicale rcord\"]\n\n1. e4 e5 2. Bc4 Nc6 3. Qh5 Nf6 4. Qxf7# 1-0\n";

static BEFORE: Migrator = sqlx::migrate!("./migrations");

const ROWS_AT_0062: &str =
    "INSERT INTO users (id, username, password_hash) VALUES (1, 'alice', 'hash-a');
     INSERT INTO users (id, username, password_hash) VALUES (2, 'bob', 'hash-b');
     INSERT INTO activity_results (id, session_id, activity_id, channel_id, guild_id, summary, created_at)
         VALUES (500, 90, 'rcord:chess', 20, 10, '{\"kind\":\"chess\"}', 1000);
     INSERT INTO activity_results (id, session_id, activity_id, channel_id, guild_id, summary, created_at)
         VALUES (501, 91, 'rcord:chess', 20, 10, '{\"kind\":\"chess\"}', 1001);";

fn scratch(name: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    let directory = std::env::temp_dir().join(format!(
        "rcord-j58hsb-{name}-{}-{stamp}",
        std::process::id()
    ));
    std::fs::create_dir_all(&directory).expect("scratch directory");
    directory
}

fn url_of(path: &Path) -> String {
    format!(
        "sqlite://{}?mode=rwc",
        path.to_string_lossy().replace('\\', "/")
    )
}

async fn remove_scratch(directory: &Path) {
    for _ in 0..50 {
        if std::fs::remove_dir_all(directory).is_ok() || !directory.exists() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
}

async fn count(pool: &SqlitePool, sql: &str) -> i64 {
    sqlx::query_scalar::<_, i64>(sql)
        .fetch_one(pool)
        .await
        .expect(sql)
}

async fn seeded() -> Db {
    let db = Db::connect("sqlite::memory:").await.expect("database");
    sqlx::raw_sql(ROWS_AT_0062)
        .execute(&db.pool)
        .await
        .expect("rows");
    db
}

fn queued(
    result_id: Snowflake,
    profile: ChessReviewProfile,
    depth: u32,
    now: i64,
) -> Queued<'static> {
    Queued {
        result_id,
        algorithm: CHESS_REVIEW_ALGORITHM,
        profile,
        depth,
        movetime_ms: 120,
        pgn: PGN,
        total_plies: 7,
        now,
    }
}

fn finished<'a>(report: &'a str, evals: Option<&'a str>, now: i64) -> Finished<'a> {
    Finished {
        result_id: GAME,
        status: ChessReviewStatus::Ready,
        engine: Some("Stockfish 17"),
        eco: Some("C23"),
        opening: Some("Ouverture du fou"),
        white_accuracy: Some(97.4),
        black_accuracy: Some(41.2),
        white_acpl: Some(3.0),
        black_acpl: Some(245.0),
        analyzed_plies: 7,
        evals,
        report,
        now,
    }
}

#[tokio::test]
async fn migration_0063_adds_chess_reviews_and_keeps_rows() {
    let directory = scratch("migration-0063");
    let database = directory.join("rcord.db");
    let options = SqliteConnectOptions::from_str(&url_of(&database))
        .expect("connection options")
        .foreign_keys(true);
    let old_pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await
        .expect("file database");
    let before = Migrator {
        migrations: Cow::Owned(
            BEFORE
                .iter()
                .filter(|migration| migration.version <= 62)
                .cloned()
                .collect(),
        ),
        ..Migrator::DEFAULT
    };
    before.run(&old_pool).await.expect("schema 0062");
    sqlx::raw_sql(ROWS_AT_0062)
        .execute(&old_pool)
        .await
        .expect("rows at 0062");
    old_pool.close().await;
    let db = Db::connect(&url_of(&database))
        .await
        .expect("migration 0063 on a 0062 database");
    let pool = &db.pool;
    assert_eq!(crate::pool::latest_migration(), 69);
    assert_eq!(
        count(pool, "SELECT MAX(version) FROM _sqlx_migrations").await,
        69
    );
    assert_eq!(
        count(pool, "SELECT COUNT(*) FROM activity_results").await,
        2
    );
    assert_eq!(
        count(pool, "SELECT COUNT(*) FROM chess_game_reviews").await,
        0
    );
    chess_reviews::queue(pool, &queued(GAME, ChessReviewProfile::Quick, 14, NOW), &[])
        .await
        .expect("queue on the migrated database");
    assert!(
        std::fs::read_dir(directory.join("backups"))
            .expect("backup directory")
            .filter_map(Result::ok)
            .any(|entry| entry
                .file_name()
                .to_string_lossy()
                .starts_with("pre-migration-0062-to-0069-")),
        "a backup is taken before migrating"
    );
    db.pool.close().await;
    remove_scratch(&directory).await;
}

#[tokio::test]
async fn a_review_goes_from_queued_to_running_to_ready_and_is_read_back() {
    let db = seeded().await;
    let pool = &db.pool;
    assert!(chess_reviews::stored(pool, GAME)
        .await
        .expect("read")
        .is_none());
    chess_reviews::queue(pool, &queued(GAME, ChessReviewProfile::Quick, 14, NOW), &[])
        .await
        .expect("queue");
    let stored = chess_reviews::stored(pool, GAME)
        .await
        .expect("read")
        .expect("row");
    assert_eq!(stored.progress.status, ChessReviewStatus::Queued);
    assert_eq!(stored.progress.depth, 14);
    assert_eq!(stored.progress.total_plies, 7);
    assert_eq!(stored.progress.analyzed_plies, 0);
    assert_eq!(stored.progress.algorithm, CHESS_REVIEW_ALGORITHM);
    assert_eq!(stored.movetime_ms, 120);
    assert!(!stored.has_report);
    assert!(chess_reviews::start(pool, GAME, NOW + 1)
        .await
        .expect("start"));
    assert!(!chess_reviews::start(pool, GAME, NOW + 1)
        .await
        .expect("second start"));
    let report = r#"{"algorithm":1,"plies":[]}"#;
    let evals = r#"[[{"cp":30,"pv":["e2e4"]}]]"#;
    assert!(
        chess_reviews::finish(pool, &finished(report, Some(evals), NOW + 9))
            .await
            .expect("finish")
    );
    let stored = chess_reviews::stored(pool, GAME)
        .await
        .expect("read")
        .expect("row");
    assert_eq!(stored.progress.status, ChessReviewStatus::Ready);
    assert_eq!(stored.progress.analyzed_plies, 7);
    assert_eq!(stored.progress.updated_at, NOW + 9);
    assert!(stored.has_report);
    assert_eq!(
        chess_reviews::report(pool, GAME)
            .await
            .expect("report")
            .as_deref(),
        Some(report)
    );
    assert_eq!(
        count(pool, "SELECT COUNT(*) FROM chess_game_reviews WHERE eco = 'C23' AND white_accuracy > 97 AND started_at = 1900000001 AND completed_at = 1900000009").await,
        1
    );
    assert!(
        !chess_reviews::finish(pool, &finished(report, None, NOW + 10))
            .await
            .expect("a finished review is not finished twice")
    );
}

#[tokio::test]
async fn a_deeper_rerun_keeps_the_previous_report_until_it_is_replaced_and_a_failure_keeps_it_too()
{
    let db = seeded().await;
    let pool = &db.pool;
    chess_reviews::queue(pool, &queued(GAME, ChessReviewProfile::Quick, 14, NOW), &[])
        .await
        .expect("queue");
    let report = r#"{"algorithm":1,"depth":14}"#;
    chess_reviews::finish(pool, &finished(report, None, NOW + 5))
        .await
        .expect("finish");
    chess_reviews::queue(
        pool,
        &queued(GAME, ChessReviewProfile::Deep, 20, NOW + 20),
        &[],
    )
    .await
    .expect("requeue");
    let stored = chess_reviews::stored(pool, GAME)
        .await
        .expect("read")
        .expect("row");
    assert_eq!(stored.progress.status, ChessReviewStatus::Queued);
    assert_eq!(stored.progress.profile, ChessReviewProfile::Deep);
    assert_eq!(stored.progress.depth, 20);
    assert_eq!(stored.progress.analyzed_plies, 0);
    assert!(stored.has_report);
    assert!(chess_reviews::fail(pool, GAME, "engine_failed", NOW + 30)
        .await
        .expect("fail"));
    let stored = chess_reviews::stored(pool, GAME)
        .await
        .expect("read")
        .expect("row");
    assert_eq!(stored.progress.status, ChessReviewStatus::Failed);
    assert_eq!(stored.progress.error.as_deref(), Some("engine_failed"));
    assert_eq!(
        chess_reviews::report(pool, GAME)
            .await
            .expect("report")
            .as_deref(),
        Some(report)
    );
    assert!(!chess_reviews::fail(pool, GAME, "engine_failed", NOW + 31)
        .await
        .expect("a failed review is not failed twice"));
}

#[tokio::test]
async fn reviews_left_pending_by_a_stop_are_settled_as_interrupted() {
    let db = seeded().await;
    let pool = &db.pool;
    chess_reviews::queue(pool, &queued(GAME, ChessReviewProfile::Quick, 14, NOW), &[])
        .await
        .expect("queue");
    chess_reviews::start(pool, GAME, NOW + 1)
        .await
        .expect("start");
    chess_reviews::queue(
        pool,
        &queued(OTHER, ChessReviewProfile::Quick, 14, NOW),
        &[],
    )
    .await
    .expect("queue other");
    assert_eq!(
        chess_reviews::settle_interrupted(pool, CHESS_REVIEW_INTERRUPTED, NOW + 2)
            .await
            .expect("settle"),
        2
    );
    for result_id in [GAME, OTHER] {
        let stored = chess_reviews::stored(pool, result_id)
            .await
            .expect("read")
            .expect("row");
        assert_eq!(stored.progress.status, ChessReviewStatus::Failed);
        assert_eq!(
            stored.progress.error.as_deref(),
            Some(CHESS_REVIEW_INTERRUPTED)
        );
    }
    assert_eq!(
        chess_reviews::settle_interrupted(pool, CHESS_REVIEW_INTERRUPTED, NOW + 3)
            .await
            .expect("settle again"),
        0
    );
}

#[tokio::test]
async fn the_schema_refuses_orphans_bad_statuses_and_oversized_payloads() {
    let db = seeded().await;
    let pool = &db.pool;
    assert!(chess_reviews::queue(
        pool,
        &queued(Snowflake::from_u64(999), ChessReviewProfile::Quick, 14, NOW),
        &[]
    )
    .await
    .is_err());
    chess_reviews::queue(pool, &queued(GAME, ChessReviewProfile::Quick, 14, NOW), &[])
        .await
        .expect("queue");
    for statement in [
        "UPDATE chess_game_reviews SET status = 'done' WHERE result_id = 500",
        "UPDATE chess_game_reviews SET profile = 'max' WHERE result_id = 500",
        "UPDATE chess_game_reviews SET analyzed_plies = 301, total_plies = 400 WHERE result_id = 500",
        "UPDATE chess_game_reviews SET analyzed_plies = 8 WHERE result_id = 500",
        "UPDATE chess_game_reviews SET report = '[1]' WHERE result_id = 500",
        "UPDATE chess_game_reviews SET evals = 'not json' WHERE result_id = 500",
        "UPDATE chess_game_reviews SET white_accuracy = 101 WHERE result_id = 500",
        "UPDATE chess_game_reviews SET eco = 'C230' WHERE result_id = 500",
        "UPDATE chess_game_reviews SET report = json_object('pad', printf('%.*c', 1048577, 'x')) WHERE result_id = 500",
    ] {
        assert!(
            sqlx::query(statement).execute(pool).await.is_err(),
            "{statement} should be refused"
        );
    }
    sqlx::query("DELETE FROM activity_results WHERE id = 500")
        .execute(pool)
        .await
        .expect("result deleted");
    assert_eq!(
        count(pool, "SELECT COUNT(*) FROM chess_game_reviews").await,
        0
    );
}

#[tokio::test]
async fn deleting_a_seated_player_erases_the_reviews_that_name_them_and_only_those() {
    let db = seeded().await;
    let pool = &db.pool;
    sqlx::raw_sql(
        "UPDATE activity_results SET summary = '{\"kind\":\"chess\",\"seats\":[\"1\",\"2\"]}' WHERE id = 500;
         UPDATE activity_results SET summary = '{\"kind\":\"chess\",\"seats\":[\"1\",\"3\"]}' WHERE id = 501;
         INSERT INTO activity_results (id, session_id, activity_id, channel_id, guild_id, summary, created_at)
             VALUES (502, 92, 'rcord:chess', 20, 10, '{\"kind\":\"chess\",\"seats\":\"2\"}', 1002);",
    )
    .execute(pool)
    .await
    .expect("seats");
    let odd = Snowflake::from_u64(502);
    for result_id in [GAME, OTHER, odd] {
        chess_reviews::queue(
            pool,
            &queued(result_id, ChessReviewProfile::Quick, 14, NOW),
            &[],
        )
        .await
        .expect("queued");
    }
    let deletion = instance::delete_account(
        pool,
        Snowflake::from_u64(2),
        "deleted:2",
        "Utilisateur supprimé",
        NOW,
    )
    .await
    .expect("deletion");
    assert!(matches!(deletion, instance::AccountDeletion::Deleted(_)));
    assert!(chess_reviews::stored(pool, GAME)
        .await
        .expect("read")
        .is_none());
    assert!(chess_reviews::stored(pool, OTHER)
        .await
        .expect("read")
        .is_some());
    assert!(chess_reviews::stored(pool, odd)
        .await
        .expect("read")
        .is_some());
    assert_eq!(
        count(pool, "SELECT COUNT(*) FROM activity_results").await,
        3
    );
}
