use super::{attachments, begin_immediate, retention};
use sqlx::{Sqlite, SqlitePool, Transaction};
use std::time::Instant;

pub(crate) const NOWHERE: i64 = 0;
pub(crate) const ERASED_ROOMS: &str = "(SELECT id FROM channels WHERE guild_id = 0)";
const BATCH: i64 = 500;

type FileRow = (String, Option<String>);

pub(crate) fn outlives(message_id: &str) -> String {
    format!(
        "NOT EXISTS (SELECT 1 FROM messages gone
                     WHERE gone.id = {message_id} AND gone.channel_id IN {ERASED_ROOMS})"
    )
}

pub(crate) async fn is_heavy(
    tx: &mut Transaction<'static, Sqlite>,
    rooms: &str,
    id: i64,
) -> sqlx::Result<bool> {
    let held: i64 = sqlx::query_scalar(&format!(
        "SELECT COUNT(*) FROM (SELECT 1 FROM messages WHERE channel_id IN ({rooms}) LIMIT ?)"
    ))
    .bind(id)
    .bind(BATCH + 1)
    .fetch_one(&mut **tx)
    .await?;
    Ok(held > BATCH)
}

async fn open_nowhere(tx: &mut Transaction<'static, Sqlite>) -> sqlx::Result<bool> {
    sqlx::query(
        "INSERT INTO guilds (id, name, owner_id)
         SELECT ?, '', id FROM users WHERE is_system = 1
         ON CONFLICT (id) DO NOTHING",
    )
    .bind(NOWHERE)
    .execute(&mut **tx)
    .await?;
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM guilds WHERE id = ?)")
        .bind(NOWHERE)
        .fetch_one(&mut **tx)
        .await
}

async fn ties(tx: &mut Transaction<'static, Sqlite>) -> sqlx::Result<Vec<String>> {
    let found: Vec<(String, String, String)> = sqlx::query_as(
        r#"SELECT t.name, f."from", f.on_delete
           FROM sqlite_master t JOIN pragma_foreign_key_list(t.name) f
           WHERE t.type = 'table' AND f."table" = 'channels'
             AND t.name NOT IN ('messages', 'threads')
           ORDER BY t.name, f."from""#,
    )
    .fetch_all(&mut **tx)
    .await?;
    Ok(found
        .into_iter()
        .map(|(table, column, rule)| {
            if rule == "SET NULL" {
                format!(r#"UPDATE "{table}" SET "{column}" = NULL WHERE "{column}" = ?"#)
            } else {
                format!(r#"DELETE FROM "{table}" WHERE "{column}" = ?"#)
            }
        })
        .collect())
}

pub(crate) async fn set_aside(
    tx: &mut Transaction<'static, Sqlite>,
    rooms: &[i64],
) -> sqlx::Result<bool> {
    if !open_nowhere(tx).await? {
        return Ok(false);
    }
    let ties = ties(tx).await?;
    for room in rooms {
        for tie in &ties {
            sqlx::query(tie).bind(room).execute(&mut **tx).await?;
        }
        sqlx::query(
            "UPDATE channels
             SET guild_id = ?, parent_id = NULL, name = '', topic = '', voice_status = ''
             WHERE id = ?",
        )
        .bind(NOWHERE)
        .bind(room)
        .execute(&mut **tx)
        .await?;
        sqlx::query("UPDATE threads SET guild_id = ? WHERE parent_channel_id = ?")
            .bind(NOWHERE)
            .bind(room)
            .execute(&mut **tx)
            .await?;
    }
    Ok(true)
}

async fn erase_some(tx: &mut Transaction<'static, Sqlite>, room: i64) -> sqlx::Result<Vec<String>> {
    let files: Vec<FileRow> = sqlx::query_as(
        "SELECT stored_name, thumb_path FROM attachments
         WHERE message_id IN (SELECT id FROM messages WHERE channel_id = ? ORDER BY id LIMIT ?)
         ORDER BY id",
    )
    .bind(room)
    .bind(BATCH)
    .fetch_all(&mut **tx)
    .await?;
    let erased = sqlx::query(
        "DELETE FROM messages
         WHERE id IN (SELECT id FROM messages WHERE channel_id = ? ORDER BY id LIMIT ?)",
    )
    .bind(room)
    .bind(BATCH)
    .execute(&mut **tx)
    .await?
    .rows_affected();
    if erased > 0 {
        return Ok(attachments::flatten_names(files));
    }
    let threads = sqlx::query(
        "DELETE FROM threads
         WHERE id IN (SELECT id FROM threads WHERE parent_channel_id = ? ORDER BY id LIMIT ?)",
    )
    .bind(room)
    .bind(BATCH)
    .execute(&mut **tx)
    .await?
    .rows_affected();
    if threads == 0 {
        sqlx::query("DELETE FROM channels WHERE id = ? AND guild_id = ?")
            .bind(room)
            .bind(NOWHERE)
            .execute(&mut **tx)
            .await?;
    }
    Ok(Vec::new())
}

pub async fn step(pool: &SqlitePool) -> sqlx::Result<Option<Vec<String>>> {
    let waiting: Option<i64> =
        sqlx::query_scalar("SELECT id FROM channels WHERE guild_id = ? ORDER BY id LIMIT 1")
            .bind(NOWHERE)
            .fetch_optional(pool)
            .await?;
    let Some(room) = waiting else {
        return Ok(None);
    };
    let mut tx = begin_immediate(pool).await?;
    let held = Instant::now();
    let files = erase_some(&mut tx, room).await?;
    tx.commit().await?;
    retention::let_others_write(held).await;
    Ok(Some(files))
}
