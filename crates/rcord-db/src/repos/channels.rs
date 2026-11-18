use super::{attachments, begin_immediate};
use rcord_proto::ids::{ChannelId, GuildId};
use rcord_proto::rest::{Channel, ChannelType};
use sqlx::{Executor, Sqlite, SqlitePool};

type ChannelRow = (i64, i64, String, String, Option<i64>, i32);

pub(crate) async fn insert_with<'e, E>(executor: E, ch: &Channel) -> sqlx::Result<()>
where
    E: Executor<'e, Database = Sqlite>,
{
    sqlx::query(
        "INSERT INTO channels (id, guild_id, name, kind, parent_id, position) VALUES (?, ?, ?, ?, ?, ?)",
    )
    .bind(ch.id.as_u64() as i64)
    .bind(ch.guild_id.as_u64() as i64)
    .bind(&ch.name)
    .bind(ch.kind.as_str())
    .bind(ch.parent_id.map(|id| id.as_u64() as i64))
    .bind(ch.position)
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn insert(pool: &SqlitePool, ch: &Channel) -> sqlx::Result<()> {
    insert_with(pool, ch).await
}

pub async fn guilds_of(
    pool: &SqlitePool,
    channel_ids: &[ChannelId],
) -> sqlx::Result<std::collections::HashMap<ChannelId, GuildId>> {
    let rows = sqlx::query_as::<_, (i64, i64)>(
        "SELECT id, guild_id FROM channels WHERE id IN (SELECT value FROM json_each(?))",
    )
    .bind(super::id_list(channel_ids))
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id, guild_id)| {
            (
                ChannelId::from_u64(id as u64),
                GuildId::from_u64(guild_id as u64),
            )
        })
        .collect())
}

pub async fn list_guild(pool: &SqlitePool, guild_id: GuildId) -> sqlx::Result<Vec<Channel>> {
    let rows = sqlx::query_as::<_, ChannelRow>(
        "SELECT id, guild_id, name, kind, parent_id, position FROM channels
         WHERE guild_id = ? ORDER BY position, id",
    )
    .bind(guild_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().filter_map(map_channel).collect())
}

pub async fn get(pool: &SqlitePool, id: ChannelId) -> sqlx::Result<Option<Channel>> {
    let row = sqlx::query_as::<_, ChannelRow>(
        "SELECT id, guild_id, name, kind, parent_id, position FROM channels WHERE id = ?",
    )
    .bind(id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.and_then(map_channel))
}

pub async fn next_position(pool: &SqlitePool, guild_id: GuildId) -> sqlx::Result<i32> {
    let (next,) = sqlx::query_as::<_, (i32,)>(
        "SELECT COALESCE(MAX(position), -1) + 1 FROM channels WHERE guild_id = ?",
    )
    .bind(guild_id.as_u64() as i64)
    .fetch_one(pool)
    .await?;
    Ok(next)
}

pub async fn update(pool: &SqlitePool, ch: &Channel) -> sqlx::Result<bool> {
    let updated = sqlx::query(
        "UPDATE channels SET name = ?, parent_id = ?, position = ? WHERE id = ? AND guild_id = ?",
    )
    .bind(&ch.name)
    .bind(ch.parent_id.map(|id| id.as_u64() as i64))
    .bind(ch.position)
    .bind(ch.id.as_u64() as i64)
    .bind(ch.guild_id.as_u64() as i64)
    .execute(pool)
    .await?;
    Ok(updated.rows_affected() == 1)
}

pub async fn apply_layout(pool: &SqlitePool, placed: &[Channel]) -> sqlx::Result<()> {
    let mut tx = begin_immediate(pool).await?;
    for ch in placed {
        sqlx::query(
            "UPDATE channels SET parent_id = ?, position = ? WHERE id = ? AND guild_id = ?",
        )
        .bind(ch.parent_id.map(|id| id.as_u64() as i64))
        .bind(ch.position)
        .bind(ch.id.as_u64() as i64)
        .bind(ch.guild_id.as_u64() as i64)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await
}

pub async fn delete(pool: &SqlitePool, id: ChannelId) -> sqlx::Result<Option<Vec<String>>> {
    let mut tx = begin_immediate(pool).await?;
    let stored = sqlx::query_as::<_, (String, Option<String>)>(
        "SELECT a.stored_name, a.thumb_path
         FROM attachments a
         JOIN messages m ON m.id = a.message_id
         WHERE m.channel_id = ?
         ORDER BY a.id",
    )
    .bind(id.as_u64() as i64)
    .fetch_all(&mut *tx)
    .await?;
    sqlx::query("DELETE FROM messages WHERE channel_id = ?")
        .bind(id.as_u64() as i64)
        .execute(&mut *tx)
        .await?;
    let deleted = sqlx::query("DELETE FROM channels WHERE id = ?")
        .bind(id.as_u64() as i64)
        .execute(&mut *tx)
        .await?
        .rows_affected()
        == 1;
    if deleted {
        tx.commit().await?;
        Ok(Some(attachments::flatten_names(stored)))
    } else {
        tx.rollback().await?;
        Ok(None)
    }
}

fn map_channel(row: ChannelRow) -> Option<Channel> {
    let (id, guild_id, name, kind, parent_id, position) = row;
    Some(Channel {
        id: ChannelId::from_u64(id as u64),
        guild_id: GuildId::from_u64(guild_id as u64),
        name,
        kind: ChannelType::parse(&kind)?,
        parent_id: parent_id.map(|p| ChannelId::from_u64(p as u64)),
        position,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(kind: &str, parent_id: Option<i64>) -> ChannelRow {
        (5, 1, "general".to_string(), kind.to_string(), parent_id, 3)
    }

    #[test]
    fn rows_map_to_channels_and_unknown_kinds_are_skipped() {
        let text = map_channel(row("text", Some(4))).expect("text channel");
        assert_eq!(text.id, ChannelId::from_u64(5));
        assert_eq!(text.guild_id, GuildId::from_u64(1));
        assert_eq!(text.kind, ChannelType::Text);
        assert_eq!(text.parent_id, Some(ChannelId::from_u64(4)));
        assert_eq!(text.position, 3);
        assert_eq!(
            map_channel(row("voice", None)).map(|channel| channel.kind),
            Some(ChannelType::Voice)
        );
        assert_eq!(
            map_channel(row("category", None)).map(|channel| channel.kind),
            Some(ChannelType::Category)
        );
        assert!(map_channel(row("stage", None)).is_none());
    }
}
