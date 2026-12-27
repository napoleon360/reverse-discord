use crate::Db;
use anyhow::{ensure, Context};
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqliteSynchronous};
use sqlx::{ConnectOptions, Connection, Executor, SqliteConnection};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub const SECRET_REMINDER_NOTES: &str = "secret-reminder-notes";

const SECRET_NOTES: &str = "note IS NOT NULL
     AND dm_id IN (SELECT id FROM dm_channels WHERE is_encrypted = 1)";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Clear,
    Rewrite,
    Empty,
    Note,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Erased {
    pub notes: u64,
    pub took: Duration,
}

#[derive(Debug)]
pub enum Erasure {
    Settled,
    Finished(Erased),
    Unfinished(anyhow::Error),
}

pub fn write_ahead_log(database: &Path) -> PathBuf {
    let mut name = OsString::from(database);
    name.push("-wal");
    PathBuf::from(name)
}

async fn pending(db: &Db) -> sqlx::Result<bool> {
    let (pending,) = sqlx::query_as::<_, (bool,)>(&format!(
        "SELECT NOT EXISTS (SELECT 1 FROM erasures WHERE name = ?)
             OR EXISTS (SELECT 1 FROM message_reminders WHERE {SECRET_NOTES})"
    ))
    .bind(SECRET_REMINDER_NOTES)
    .fetch_one(&db.pool)
    .await?;
    Ok(pending)
}

async fn empty_the_log(connection: &mut SqliteConnection, database: &Path) -> anyhow::Result<()> {
    let (busy, _, _) = sqlx::query_as::<_, (i64, i64, i64)>("PRAGMA wal_checkpoint(TRUNCATE)")
        .fetch_one(connection)
        .await
        .context("the write-ahead log could not be written back")?;
    ensure!(busy == 0, "another program is reading the database");
    let left = match tokio::fs::metadata(write_ahead_log(database)).await {
        Ok(file) => file.len(),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => 0,
        Err(error) => return Err(error).context("the write-ahead log cannot be measured"),
    };
    ensure!(left == 0, "{left} bytes are left in the write-ahead log");
    Ok(())
}

async fn take(
    connection: &mut SqliteConnection,
    database: &Path,
    step: Step,
) -> anyhow::Result<u64> {
    match step {
        Step::Clear => {
            connection.execute("PRAGMA secure_delete = ON").await?;
            let cleared = connection
                .execute(
                    format!("UPDATE message_reminders SET note = NULL WHERE {SECRET_NOTES}")
                        .as_str(),
                )
                .await
                .context("the notes could not be cleared")?;
            return Ok(cleared.rows_affected());
        }
        Step::Rewrite => {
            connection
                .execute("VACUUM")
                .await
                .context("the database file could not be rewritten")?;
        }
        Step::Empty => empty_the_log(connection, database).await?,
        Step::Note => {
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |elapsed| elapsed.as_secs());
            sqlx::query(
                "INSERT INTO erasures (name, finished_at) VALUES (?, ?)
                 ON CONFLICT (name) DO UPDATE SET finished_at = excluded.finished_at",
            )
            .bind(SECRET_REMINDER_NOTES)
            .bind(i64::try_from(now).unwrap_or(i64::MAX))
            .execute(connection)
            .await
            .context("the end of the erasure could not be noted")?;
        }
    }
    Ok(0)
}

async fn alone(database: &Path) -> sqlx::Result<SqliteConnection> {
    SqliteConnectOptions::new()
        .filename(database)
        .create_if_missing(false)
        .journal_mode(SqliteJournalMode::Wal)
        .synchronous(SqliteSynchronous::Full)
        .busy_timeout(Duration::from_secs(5))
        .foreign_keys(true)
        .pragma("mmap_size", "0")
        .connect()
        .await
}

pub async fn erase_until(
    connection: &mut SqliteConnection,
    database: &Path,
    last: Step,
) -> anyhow::Result<u64> {
    let mut notes = 0;
    for step in [Step::Clear, Step::Rewrite, Step::Empty, Step::Note] {
        notes += take(connection, database, step).await?;
        if step == last {
            break;
        }
    }
    Ok(notes)
}

async fn erase(database: &Path) -> anyhow::Result<Erased> {
    let began = Instant::now();
    let mut connection = alone(database).await?;
    let outcome = erase_until(&mut connection, database, Step::Note).await;
    if let Err(error) = empty_the_log(&mut connection, database).await {
        tracing::debug!(%error, "the write-ahead log keeps its last pages");
    }
    connection.close().await?;
    Ok(Erased {
        notes: outcome?,
        took: began.elapsed(),
    })
}

pub async fn connect_and_erase(url: &str) -> anyhow::Result<(Db, Erasure)> {
    let db = Db::connect(url).await?;
    let Some(database) = Db::database_path(url)? else {
        return Ok((db, Erasure::Settled));
    };
    if !pending(&db).await? {
        return Ok((db, Erasure::Settled));
    }
    tracing::info!(
        database = %database.display(),
        "erasing for good the notes of the reminders set on secret messages: the server answers once this is over"
    );
    db.pool.close().await;
    db.rights.close().await;
    let outcome = match erase(&database).await {
        Ok(erased) => Erasure::Finished(erased),
        Err(error) => Erasure::Unfinished(error),
    };
    let db = Db::connect(url).await.with_context(|| match &outcome {
        Erasure::Finished(_) => "the notes of the reminders set on secret messages are gone from the database file, which cannot be opened again",
        _ => "the database cannot be opened again after an unfinished erasure",
    })?;
    Ok((db, outcome))
}
