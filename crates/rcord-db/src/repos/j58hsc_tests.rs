use super::chess_exercises::{self, Attempt, NewExercise};
use super::{export, instance};
use crate::Db;
use rcord_proto::chess_review::{MoveClass, ReviewSide, CHESS_EXERCISES_KEPT};
use rcord_proto::ids::Snowflake;
use sqlx::migrate::Migrator;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::SqlitePool;
use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::str::FromStr;

const NOW: i64 = 1_900_000_000;
const ALICE: Snowflake = Snowflake::from_u64(1);
const BOB: Snowflake = Snowflake::from_u64(2);
const GAME: Snowflake = Snowflake::from_u64(500);
const OTHER: Snowflake = Snowflake::from_u64(501);
const FEN: &str = "r1bqkbnr/pppp1ppp/2n5/4p3/2B1P3/5Q2/PPPP1PPP/RNB1K1NR b KQkq - 3 3";

static BEFORE: Migrator = sqlx::migrate!("./migrations");

const ROWS_AT_0063: &str =
    "INSERT INTO users (id, username, password_hash) VALUES (1, 'alice', 'hash-a');
     INSERT INTO users (id, username, password_hash) VALUES (2, 'bob', 'hash-b');
     INSERT INTO activity_results (id, session_id, activity_id, channel_id, guild_id, summary, created_at)
         VALUES (500, 90, 'rcord:chess', 20, 10,
                 '{\"kind\":\"chess\",\"seats\":[\"1\",\"2\"],\"record\":{\"white\":0}}', 1000);
     INSERT INTO activity_results (id, session_id, activity_id, channel_id, guild_id, summary, created_at)
         VALUES (501, 90, 'rcord:chess', 20, 10,
                 '{\"kind\":\"chess\",\"seats\":[\"2\",\"1\"],\"record\":{\"white\":1},\"bot\":{\"seat\":0,\"label\":\"Bot\"}}', 1001);";

fn scratch(name: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    let directory = std::env::temp_dir().join(format!(
        "rcord-j58hsc-{name}-{}-{stamp}",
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
    sqlx::raw_sql(ROWS_AT_0063)
        .execute(&db.pool)
        .await
        .expect("rows");
    db
}

fn exercise(result_id: Snowflake, ply: u32, class: MoveClass) -> NewExercise {
    NewExercise {
        result_id,
        ply,
        move_number: ply.div_ceil(2),
        side: if ply % 2 == 1 {
            ReviewSide::White
        } else {
            ReviewSide::Black
        },
        fen: FEN.into(),
        played_uci: "g8f6".into(),
        played_san: "Nf6".into(),
        class,
        lines: r#"[{"eval":{"cp":40},"uci":["g7g6"],"san":["g6"]}]"#.into(),
    }
}

#[tokio::test]
async fn migration_0064_adds_chess_exercises_and_the_session_index_and_keeps_rows() {
    let directory = scratch("migration-0064");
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
                .filter(|migration| migration.version <= 63)
                .cloned()
                .collect(),
        ),
        ..Migrator::DEFAULT
    };
    before.run(&old_pool).await.expect("schema 0063");
    sqlx::raw_sql(ROWS_AT_0063)
        .execute(&old_pool)
        .await
        .expect("rows at 0063");
    old_pool.close().await;
    let db = Db::connect(&url_of(&database))
        .await
        .expect("migration 0064 on a 0063 database");
    let pool = &db.pool;
    assert_eq!(crate::pool::latest_migration(), 68);
    assert_eq!(
        count(pool, "SELECT MAX(version) FROM _sqlx_migrations").await,
        68
    );
    assert_eq!(
        count(pool, "SELECT COUNT(*) FROM activity_results").await,
        2
    );
    assert_eq!(
        count(
            pool,
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'index' AND name = 'idx_activity_results_session'"
        )
        .await,
        1
    );
    assert_eq!(
        chess_exercises::ensure(pool, ALICE, &[exercise(GAME, 3, MoveClass::Blunder)], NOW)
            .await
            .expect("exercise on the migrated database"),
        1
    );
    assert!(
        std::fs::read_dir(directory.join("backups"))
            .expect("backup directory")
            .filter_map(Result::ok)
            .any(|entry| entry
                .file_name()
                .to_string_lossy()
                .starts_with("pre-migration-0063-to-0068-")),
        "a backup is taken before migrating"
    );
    db.pool.close().await;
    remove_scratch(&directory).await;
}

#[tokio::test]
async fn exercises_are_added_once_listed_due_first_and_scheduled_by_attempts() {
    let db = seeded().await;
    let pool = &db.pool;
    assert!(!chess_exercises::has_any(pool, ALICE, GAME)
        .await
        .expect("probe"));
    let added = chess_exercises::ensure(
        pool,
        ALICE,
        &[
            exercise(GAME, 3, MoveClass::Blunder),
            exercise(GAME, 7, MoveClass::Mistake),
            exercise(OTHER, 5, MoveClass::Miss),
        ],
        NOW,
    )
    .await
    .expect("added");
    assert_eq!(added, 3);
    assert_eq!(
        chess_exercises::ensure(
            pool,
            ALICE,
            &[exercise(GAME, 3, MoveClass::Blunder)],
            NOW + 5
        )
        .await
        .expect("again"),
        0
    );
    assert!(chess_exercises::has_any(pool, ALICE, GAME)
        .await
        .expect("probe"));
    assert!(!chess_exercises::has_any(pool, BOB, GAME)
        .await
        .expect("probe"));
    let counts = chess_exercises::counts(pool, ALICE, NOW)
        .await
        .expect("counts");
    assert_eq!((counts.total, counts.due, counts.mastered), (3, 3, 0));
    assert!(chess_exercises::record(
        pool,
        ALICE,
        GAME,
        3,
        &Attempt {
            solved: true,
            streak: 1,
            due_at: NOW + 86_400,
            now: NOW + 10,
        },
    )
    .await
    .expect("attempt"));
    let listed = chess_exercises::list(pool, ALICE, 10).await.expect("list");
    assert_eq!(
        listed
            .iter()
            .map(|entry| (entry.result_id, entry.ply))
            .collect::<Vec<_>>(),
        vec![(OTHER, 5), (GAME, 7), (GAME, 3)]
    );
    let first = &listed[2];
    assert_eq!((first.attempts, first.successes, first.streak), (1, 1, 1));
    assert_eq!(first.last_attempt_at, Some(NOW + 10));
    assert_eq!(first.seats.as_deref(), Some(r#"["1","2"]"#));
    assert_eq!(first.white_seat, Some(0));
    let bot_game = &listed[0];
    assert_eq!(bot_game.bot_seat, Some(0));
    assert_eq!(bot_game.bot_label.as_deref(), Some("Bot"));
    let counts = chess_exercises::counts(pool, ALICE, NOW + 20)
        .await
        .expect("counts");
    assert_eq!((counts.total, counts.due, counts.mastered), (3, 2, 0));
    assert!(chess_exercises::record(
        pool,
        ALICE,
        GAME,
        7,
        &Attempt {
            solved: true,
            streak: 9,
            due_at: NOW + 1_814_400,
            now: NOW + 30,
        },
    )
    .await
    .expect("mastered"));
    let counts = chess_exercises::counts(pool, ALICE, NOW + 40)
        .await
        .expect("counts");
    assert_eq!(counts.mastered, 1);
    assert!(!chess_exercises::record(
        pool,
        BOB,
        GAME,
        7,
        &Attempt {
            solved: true,
            streak: 1,
            due_at: NOW,
            now: NOW,
        },
    )
    .await
    .expect("someone else"));
    assert!(chess_exercises::dismiss(pool, ALICE, OTHER, 5)
        .await
        .expect("dismiss"));
    assert!(!chess_exercises::dismiss(pool, ALICE, OTHER, 5)
        .await
        .expect("twice"));
    assert!(chess_exercises::get(pool, ALICE, OTHER, 5)
        .await
        .expect("get")
        .is_none());
    assert_eq!(
        chess_exercises::ensure(
            pool,
            ALICE,
            &[exercise(OTHER, 5, MoveClass::Miss)],
            NOW + 50
        )
        .await
        .expect("not revived"),
        0
    );
    assert_eq!(
        chess_exercises::list(pool, ALICE, 10)
            .await
            .expect("list")
            .len(),
        2
    );
    let exported = chess_exercises::exported(pool, ALICE)
        .await
        .expect("export");
    assert_eq!(exported.len(), 3);
    assert!(exported.iter().any(|entry| entry.dismissed));
}

#[tokio::test]
async fn the_schema_refuses_bad_rows_and_the_store_keeps_the_newest_five_hundred() {
    let db = seeded().await;
    let pool = &db.pool;
    for statement in [
        "INSERT INTO chess_exercises (user_id, result_id, ply, move_number, side, fen, played_uci, played_san, class, lines, due_at, created_at)
         VALUES (1, 999, 3, 2, 'white', 'rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1', 'e2e4', 'e4', 'blunder', '[]', 0, 0)",
        "INSERT INTO chess_exercises (user_id, result_id, ply, move_number, side, fen, played_uci, played_san, class, lines, due_at, created_at)
         VALUES (1, 500, 3, 2, 'white', 'rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1', 'e2e4', 'e4', 'good', '[]', 0, 0)",
        "INSERT INTO chess_exercises (user_id, result_id, ply, move_number, side, fen, played_uci, played_san, class, lines, due_at, created_at)
         VALUES (1, 500, 301, 2, 'white', 'rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1', 'e2e4', 'e4', 'blunder', '[]', 0, 0)",
        "INSERT INTO chess_exercises (user_id, result_id, ply, move_number, side, fen, played_uci, played_san, class, lines, due_at, created_at)
         VALUES (1, 500, 3, 2, 'white', 'rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1', 'e2e4', 'e4', 'blunder', '{}', 0, 0)",
        "INSERT INTO chess_exercises (user_id, result_id, ply, move_number, side, fen, played_uci, played_san, class, lines, streak, due_at, created_at)
         VALUES (1, 500, 3, 2, 'white', 'rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1', 'e2e4', 'e4', 'blunder', '[]', 5, 0, 0)",
    ] {
        assert!(
            sqlx::query(statement).execute(pool).await.is_err(),
            "{statement}"
        );
    }
    let many: Vec<NewExercise> = (1..=300)
        .map(|ply| exercise(GAME, ply, MoveClass::Blunder))
        .collect();
    chess_exercises::ensure(pool, ALICE, &many, NOW)
        .await
        .expect("first batch");
    let more: Vec<NewExercise> = (1..=300)
        .map(|ply| exercise(OTHER, ply, MoveClass::Mistake))
        .collect();
    chess_exercises::ensure(pool, ALICE, &more, NOW + 1)
        .await
        .expect("second batch");
    assert_eq!(
        count(
            pool,
            "SELECT COUNT(*) FROM chess_exercises WHERE user_id = 1"
        )
        .await,
        i64::try_from(CHESS_EXERCISES_KEPT).expect("cap")
    );
    assert_eq!(
        count(
            pool,
            "SELECT COUNT(*) FROM chess_exercises WHERE result_id = 501"
        )
        .await,
        300
    );
    sqlx::query("DELETE FROM activity_results WHERE id = 501")
        .execute(pool)
        .await
        .expect("result removed");
    assert_eq!(
        count(pool, "SELECT COUNT(*) FROM chess_exercises").await,
        200
    );
}

#[tokio::test]
async fn deleting_an_account_erases_its_exercises_only_and_the_export_lists_them() {
    let db = seeded().await;
    let pool = &db.pool;
    chess_exercises::ensure(pool, ALICE, &[exercise(GAME, 3, MoveClass::Blunder)], NOW)
        .await
        .expect("alice");
    chess_exercises::ensure(pool, BOB, &[exercise(GAME, 4, MoveClass::Mistake)], NOW)
        .await
        .expect("bob");
    let head = export::head(pool, ALICE, Snowflake::from_u64(77), NOW)
        .await
        .expect("export")
        .expect("alice exists");
    assert_eq!(head.chess_exercises.len(), 1);
    assert_eq!(head.chess_exercises[0].played_san, "Nf6");
    let deletion = instance::delete_account(pool, BOB, "deleted:2", "Utilisateur supprimé", NOW)
        .await
        .expect("deletion");
    assert!(matches!(deletion, instance::AccountDeletion::Deleted(_)));
    assert_eq!(
        count(
            pool,
            "SELECT COUNT(*) FROM chess_exercises WHERE user_id = 2"
        )
        .await,
        0
    );
    assert_eq!(
        count(
            pool,
            "SELECT COUNT(*) FROM chess_exercises WHERE user_id = 1"
        )
        .await,
        1
    );
}
