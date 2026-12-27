use super::begin_immediate;
use rcord_proto::ids::{MessageId, Snowflake, UserId};
use rcord_proto::reminder::{Reminder, ReminderId, REMINDERS_ACTIVE_MAX};
use rcord_proto::security::ExportedReminder;
use sqlx::{Sqlite, SqlitePool, Transaction};

type ReminderRow = (
    i64,
    Option<i64>,
    Option<i64>,
    Option<i64>,
    i64,
    Option<String>,
    i64,
    i32,
    i64,
);

const COLUMNS: &str =
    "id, guild_id, channel_id, dm_id, message_id, note, remind_at, fired, created_at";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InsertOutcome {
    Created(Reminder),
    Full,
    NoteOnASecret,
}

fn snowflake(value: Option<i64>) -> Option<Snowflake> {
    value.map(|raw| Snowflake::from_u64(raw as u64))
}

fn map_reminder(row: ReminderRow) -> Reminder {
    let (id, guild_id, channel_id, dm_id, message_id, note, remind_at, fired, created_at) = row;
    Reminder {
        id: ReminderId::from_u64(id as u64),
        guild_id: snowflake(guild_id),
        channel_id: snowflake(channel_id),
        dm_id: snowflake(dm_id),
        message_id: MessageId::from_u64(message_id as u64),
        note,
        remind_at,
        fired: fired != 0,
        created_at,
        preview: None,
    }
}

fn raw(id: Option<Snowflake>) -> Option<i64> {
    id.map(|value| value.as_u64() as i64)
}

pub async fn insert(
    pool: &SqlitePool,
    user_id: UserId,
    reminder: &Reminder,
) -> sqlx::Result<InsertOutcome> {
    let mut tx = begin_immediate(pool).await?;
    let (active,) = sqlx::query_as::<_, (i64,)>(
        "SELECT COUNT(*) FROM message_reminders WHERE user_id = ? AND fired = 0",
    )
    .bind(user_id.as_u64() as i64)
    .fetch_one(&mut *tx)
    .await?;
    if active >= REMINDERS_ACTIVE_MAX as i64 {
        tx.rollback().await?;
        return Ok(InsertOutcome::Full);
    }
    if reminder.note.is_some() {
        let secret = sqlx::query_as::<_, (i64,)>(
            "SELECT 1 FROM dm_channels WHERE id = ? AND is_encrypted = 1",
        )
        .bind(raw(reminder.dm_id))
        .fetch_optional(&mut *tx)
        .await?;
        if secret.is_some() {
            tx.rollback().await?;
            return Ok(InsertOutcome::NoteOnASecret);
        }
    }
    sqlx::query(
        "INSERT INTO message_reminders
             (id, user_id, guild_id, channel_id, dm_id, message_id, note, remind_at, fired, created_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, 0, ?)",
    )
    .bind(reminder.id.as_u64() as i64)
    .bind(user_id.as_u64() as i64)
    .bind(raw(reminder.guild_id))
    .bind(raw(reminder.channel_id))
    .bind(raw(reminder.dm_id))
    .bind(reminder.message_id.as_u64() as i64)
    .bind(&reminder.note)
    .bind(reminder.remind_at)
    .bind(reminder.created_at)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(InsertOutcome::Created(Reminder {
        fired: false,
        preview: None,
        ..reminder.clone()
    }))
}

pub async fn list(pool: &SqlitePool, user_id: UserId) -> sqlx::Result<Vec<Reminder>> {
    let rows = sqlx::query_as::<_, ReminderRow>(&format!(
        "SELECT {COLUMNS} FROM message_reminders WHERE user_id = ? ORDER BY remind_at, id"
    ))
    .bind(user_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(map_reminder).collect())
}

pub async fn delete(
    pool: &SqlitePool,
    user_id: UserId,
    id: ReminderId,
) -> sqlx::Result<Option<Reminder>> {
    let row = sqlx::query_as::<_, ReminderRow>(&format!(
        "DELETE FROM message_reminders WHERE id = ? AND user_id = ? RETURNING {COLUMNS}"
    ))
    .bind(id.as_u64() as i64)
    .bind(user_id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(map_reminder))
}

pub async fn fire_due(
    pool: &SqlitePool,
    now_secs: i64,
    limit: i64,
) -> sqlx::Result<Vec<(UserId, Reminder)>> {
    let mut tx = begin_immediate(pool).await?;
    let rows = sqlx::query_as::<
        _,
        (
            i64,
            i64,
            Option<i64>,
            Option<i64>,
            Option<i64>,
            i64,
            Option<String>,
            i64,
            i32,
            i64,
        ),
    >(&format!(
        "UPDATE message_reminders SET fired = 1
             WHERE id IN (
                 SELECT id FROM message_reminders
                 WHERE fired = 0 AND remind_at <= ?
                 ORDER BY remind_at, id LIMIT ?)
             RETURNING user_id, {COLUMNS}"
    ))
    .bind(now_secs)
    .bind(limit.max(1))
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    let mut fired: Vec<(UserId, Reminder)> = rows
        .into_iter()
        .map(
            |(user, id, guild, channel, dm, message, note, remind_at, flag, created_at)| {
                (
                    UserId::from_u64(user as u64),
                    map_reminder((
                        id, guild, channel, dm, message, note, remind_at, flag, created_at,
                    )),
                )
            },
        )
        .collect();
    fired.sort_by_key(|(_, reminder)| (reminder.remind_at, reminder.id));
    Ok(fired)
}

pub(crate) async fn discard(
    tx: &mut Transaction<'static, Sqlite>,
    message_id: MessageId,
) -> sqlx::Result<()> {
    sqlx::query("DELETE FROM message_reminders WHERE message_id = ?")
        .bind(message_id.as_u64() as i64)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

pub async fn purge_fired(pool: &SqlitePool, before_secs: i64) -> sqlx::Result<u64> {
    Ok(
        sqlx::query("DELETE FROM message_reminders WHERE fired = 1 AND remind_at < ?")
            .bind(before_secs)
            .execute(pool)
            .await?
            .rows_affected(),
    )
}

pub async fn exported(pool: &SqlitePool, user_id: UserId) -> sqlx::Result<Vec<ExportedReminder>> {
    Ok(list(pool, user_id)
        .await?
        .into_iter()
        .map(|reminder| ExportedReminder {
            id: reminder.id,
            guild_id: reminder.guild_id,
            channel_id: reminder.channel_id,
            dm_id: reminder.dm_id,
            message_id: reminder.message_id,
            note: reminder.note,
            remind_at: reminder.remind_at,
            fired: reminder.fired,
            created_at: reminder.created_at,
        })
        .collect())
}
