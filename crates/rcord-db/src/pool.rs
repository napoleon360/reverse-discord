use anyhow::Context;
use sqlx::migrate::Migrator;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};
use sqlx::SqlitePool;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const BACKUP_DIR: &str = "backups";

static MIGRATOR: Migrator = sqlx::migrate!("./migrations");

#[derive(Clone)]
pub struct Db {
    pub pool: SqlitePool,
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
        let options = SqliteConnectOptions::from_str(url)
            .with_context(|| format!("invalid DATABASE_URL: {url}"))?
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal)
            .synchronous(SqliteSynchronous::Normal)
            .busy_timeout(Duration::from_secs(5))
            .foreign_keys(true);
        let database = options.get_filename().to_path_buf();
        let persistent = !in_memory(url, &database);

        let pool = SqlitePoolOptions::new()
            .max_connections(8)
            .connect_with(options)
            .await
            .context("sqlite connect")?;

        sqlx::query("PRAGMA wal_autocheckpoint = 1000")
            .execute(&pool)
            .await?;
        sqlx::query("PRAGMA temp_store = MEMORY")
            .execute(&pool)
            .await?;

        if persistent {
            backup_before_migrating(&pool, &database).await?;
        }
        MIGRATOR.run(&pool).await?;
        Ok(Self { pool })
    }

    pub fn database_path(url: &str) -> anyhow::Result<Option<PathBuf>> {
        let options = SqliteConnectOptions::from_str(url)
            .with_context(|| format!("invalid DATABASE_URL: {url}"))?;
        let database = options.get_filename().to_path_buf();
        Ok((!in_memory(url, &database)).then_some(database))
    }
}
