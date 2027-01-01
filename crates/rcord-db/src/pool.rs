use anyhow::Context;
use sqlx::migrate::Migrator;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};
use sqlx::SqlitePool;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const BACKUP_DIR: &str = "backups";
pub const MMAP_VAR: &str = "RCORD_DB_MMAP_MB";
pub const DEFAULT_MMAP_MB: u64 = 128;
pub const RIGHTS_CONNECTIONS: u32 = 4;
const RIGHTS_ACQUIRE_TIMEOUT: Duration = Duration::from_secs(2);
const MMAP_MAX_MB: u64 = 16_384;
const MEBIBYTE: u64 = 1_048_576;

pub fn parse_mmap_mb(raw: &str) -> anyhow::Result<u64> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(DEFAULT_MMAP_MB);
    }
    let megabytes: u64 = trimmed
        .parse()
        .with_context(|| format!("{MMAP_VAR} must be a whole number of MiB, got {trimmed:?}"))?;
    anyhow::ensure!(
        megabytes <= MMAP_MAX_MB,
        "{MMAP_VAR} must be between 0 and {MMAP_MAX_MB} MiB, got {megabytes}"
    );
    Ok(megabytes)
}

pub fn mmap_bytes_from_env() -> anyhow::Result<u64> {
    let raw = std::env::var(MMAP_VAR).unwrap_or_default();
    Ok(parse_mmap_mb(&raw)? * MEBIBYTE)
}

static MIGRATOR: Migrator = sqlx::migrate!("./migrations");

#[derive(Clone)]
pub struct Db {
    pub pool: SqlitePool,
    pub rights: SqlitePool,
}

pub fn latest_migration() -> i64 {
    MIGRATOR
        .iter()
        .map(|migration| migration.version)
        .max()
        .unwrap_or_default()
}

fn in_memory(url: &str, filename: &Path) -> bool {
    filename.as_os_str().is_empty()
        || filename == Path::new(":memory:")
        || url.contains(":memory:")
        || url.contains("mode=memory")
}

async fn applied_migration(pool: &SqlitePool) -> anyhow::Result<Option<i64>> {
    let table = sqlx::query_as::<_, (String,)>(
        "SELECT name FROM sqlite_master WHERE type = 'table' AND name = '_sqlx_migrations'",
    )
    .fetch_optional(pool)
    .await?;
    if table.is_none() {
        return Ok(None);
    }
    let (applied,) = sqlx::query_as::<_, (Option<i64>,)>(
        "SELECT MAX(version) FROM _sqlx_migrations WHERE success = 1",
    )
    .fetch_one(pool)
    .await?;
    Ok(applied)
}

async fn backup_before_migrating(
    pool: &SqlitePool,
    database: &Path,
) -> anyhow::Result<Option<PathBuf>> {
    let latest = latest_migration();
    let Some(applied) = applied_migration(pool).await? else {
        return Ok(None);
    };
    if applied >= latest {
        return Ok(None);
    }
    let directory = database
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
        .join(BACKUP_DIR);
    tokio::fs::create_dir_all(&directory)
        .await
        .with_context(|| format!("cannot create {}", directory.display()))?;
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis())
        .unwrap_or_default();
    let target = directory.join(format!(
        "pre-migration-{applied:04}-to-{latest:04}-{stamp}.db"
    ));
    sqlx::query("VACUUM INTO ?")
        .bind(target.to_string_lossy().into_owned())
        .execute(pool)
        .await
        .context("pre-migration backup")?;
    tracing::info!(
        backup = %target.display(),
        from = applied,
        to = latest,
        "database saved before applying migrations"
    );
    Ok(Some(target))
}

impl Db {
    pub async fn connect(url: &str) -> anyhow::Result<Self> {
        Self::connect_with_mmap(url, mmap_bytes_from_env()?).await
    }

    pub async fn connect_with_mmap(url: &str, mmap_bytes: u64) -> anyhow::Result<Self> {
        let mut options = SqliteConnectOptions::from_str(url)
            .with_context(|| format!("invalid DATABASE_URL: {url}"))?
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal)
            .synchronous(SqliteSynchronous::Normal)
            .busy_timeout(Duration::from_secs(5))
            .foreign_keys(true)
            .pragma("wal_autocheckpoint", "1000")
            .pragma("mmap_size", mmap_bytes.to_string());
        let database = options.get_filename().to_path_buf();
        let persistent = !in_memory(url, &database);
        if !persistent {
            options = options.pragma("read_uncommitted", "1");
        }
        let reader = options
            .clone()
            .create_if_missing(false)
            .pragma("query_only", "ON");

        let pool = SqlitePoolOptions::new()
            .max_connections(8)
            .connect_with(options)
            .await
            .context("sqlite connect")?;

        if persistent {
            backup_before_migrating(&pool, &database).await?;
        }
        MIGRATOR.run(&pool).await?;
        let backfill = crate::repos::users::backfill_canonical_usernames(&pool).await?;
        if !backfill.collisions.is_empty() {
            tracing::warn!(
                accounts = ?backfill.collisions,
                "accounts whose canonical username collides with another one were left without a canonical form; rename them so the twin check covers them"
            );
        }
        let rights = SqlitePoolOptions::new()
            .max_connections(RIGHTS_CONNECTIONS)
            .acquire_timeout(RIGHTS_ACQUIRE_TIMEOUT)
            .idle_timeout(None)
            .max_lifetime(None)
            .connect_lazy_with(reader);
        Ok(Self { pool, rights })
    }

    pub async fn read_only(url: &str) -> anyhow::Result<SqlitePool> {
        let options = SqliteConnectOptions::from_str(url)
            .with_context(|| format!("invalid DATABASE_URL: {url}"))?
            .create_if_missing(false)
            .read_only(true)
            .busy_timeout(Duration::from_secs(5));
        let database = options.get_filename().to_path_buf();
        let mut journal = database.clone().into_os_string();
        journal.push("-wal");
        let at_rest = !Path::new(&journal).exists();
        SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(options.immutable(at_rest))
            .await
            .with_context(|| format!("impossible de lire la base {}", database.display()))
    }

    pub fn database_path(url: &str) -> anyhow::Result<Option<PathBuf>> {
        let options = SqliteConnectOptions::from_str(url)
            .with_context(|| format!("invalid DATABASE_URL: {url}"))?;
        let database = options.get_filename().to_path_buf();
        Ok((!in_memory(url, &database)).then_some(database))
    }

    pub async fn shrink_memory(&self) -> sqlx::Result<usize> {
        let mut idle = Vec::new();
        while let Some(connection) = self.pool.try_acquire() {
            idle.push(connection);
        }
        for connection in &mut idle {
            sqlx::query("PRAGMA shrink_memory")
                .execute(&mut **connection)
                .await?;
        }
        Ok(idle.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_memory_map_size_is_read_in_mebibytes() {
        assert_eq!(parse_mmap_mb("").expect("default"), DEFAULT_MMAP_MB);
        assert_eq!(parse_mmap_mb("  ").expect("blank"), DEFAULT_MMAP_MB);
        assert_eq!(parse_mmap_mb("0").expect("disabled"), 0);
        assert_eq!(parse_mmap_mb(" 64 ").expect("trimmed"), 64);
        assert_eq!(parse_mmap_mb("16384").expect("largest"), MMAP_MAX_MB);
        for invalid in ["16385", "-1", "1.5", "128M", "beaucoup"] {
            assert!(parse_mmap_mb(invalid).is_err(), "{invalid}");
        }
    }

    async fn settle_idle(db: &Db, wanted: usize) {
        for _ in 0..200 {
            if db.pool.num_idle() >= wanted {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!(
            "{wanted} idle connections expected, {} found",
            db.pool.num_idle()
        );
    }

    #[tokio::test]
    async fn only_a_database_held_in_memory_is_read_without_waiting_for_a_write() {
        let directory =
            std::env::temp_dir().join(format!("rcord-pool-{}-reading", std::process::id()));
        std::fs::create_dir_all(&directory).expect("directory");
        let file = directory
            .join("base.db")
            .to_string_lossy()
            .replace('\\', "/");
        for (url, wanted) in [
            ("sqlite::memory:".to_string(), 1),
            (format!("sqlite://{file}"), 0),
        ] {
            let db = Db::connect(&url).await.expect("database");
            for pool in [&db.pool, &db.rights] {
                let held: i64 = sqlx::query_scalar("PRAGMA read_uncommitted")
                    .fetch_one(pool)
                    .await
                    .expect("setting");
                assert_eq!(held, wanted, "{url}");
            }
            db.rights.close().await;
            db.pool.close().await;
        }
        std::fs::remove_dir_all(&directory).expect("cleanup");
    }

    #[tokio::test]
    async fn the_connections_kept_for_the_rights_see_the_same_memory_and_never_write() {
        let db = Db::connect("sqlite::memory:").await.expect("database");
        sqlx::query("CREATE TABLE witness (id INTEGER PRIMARY KEY)")
            .execute(&db.pool)
            .await
            .expect("witness");
        sqlx::query("INSERT INTO witness (id) VALUES (7)")
            .execute(&db.pool)
            .await
            .expect("a row");
        let mut held = Vec::new();
        for _ in 0..8 {
            held.push(db.pool.acquire().await.expect("a busy pool"));
        }
        let (found,) = sqlx::query_as::<_, (i64,)>("SELECT id FROM witness")
            .fetch_one(&db.rights)
            .await
            .expect("a reading while every other connection is taken");
        assert_eq!(found, 7);
        assert!(sqlx::query("DELETE FROM witness")
            .execute(&db.rights)
            .await
            .is_err());
    }

    #[tokio::test]
    async fn the_mapping_applies_to_every_connection_and_idle_ones_shrink() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|elapsed| elapsed.as_nanos())
            .unwrap_or_default();
        let directory =
            std::env::temp_dir().join(format!("rcord-pool-{}-{stamp}", std::process::id()));
        std::fs::create_dir_all(&directory).expect("scratch directory");
        let url = format!(
            "sqlite://{}?mode=rwc",
            directory
                .join("rcord.db")
                .to_string_lossy()
                .replace('\\', "/")
        );
        let db = Db::connect_with_mmap(&url, 64 * MEBIBYTE)
            .await
            .expect("database");
        let mut busy = Vec::new();
        for _ in 0..3 {
            busy.push(db.pool.acquire().await.expect("connection"));
        }
        for connection in &mut busy {
            let (mapped,) = sqlx::query_as::<_, (i64,)>("PRAGMA mmap_size")
                .fetch_one(&mut **connection)
                .await
                .expect("mmap_size");
            assert_eq!(mapped, (64 * MEBIBYTE) as i64);
        }
        let held = busy.pop().expect("held connection");
        drop(busy);
        settle_idle(&db, 2).await;
        let shrunk = db.shrink_memory().await.expect("shrink");
        assert!(shrunk >= 2, "{shrunk}");
        drop(held);
        settle_idle(&db, 3).await;
        assert!(db.shrink_memory().await.expect("shrink again") >= 3);
        let (users,) = sqlx::query_as::<_, (i64,)>("SELECT COUNT(*) FROM users")
            .fetch_one(&db.pool)
            .await
            .expect("still usable");
        assert_eq!(users, 0);
        let (counted,) = sqlx::query_as::<_, (i64,)>("SELECT COUNT(*) FROM users")
            .fetch_one(&db.rights)
            .await
            .expect("the same database");
        assert_eq!(counted, 0);
        assert!(sqlx::query("DELETE FROM users")
            .execute(&db.rights)
            .await
            .is_err());
        assert!((1..=RIGHTS_CONNECTIONS).contains(&db.rights.size()));
        db.rights.close().await;
        db.pool.close().await;
        for _ in 0..50 {
            if std::fs::remove_dir_all(&directory).is_ok() || !directory.exists() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert!(!directory.exists());
    }
}
