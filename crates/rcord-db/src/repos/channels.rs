use rcord_proto::ids::{ChannelId, GuildId};
use rcord_proto::rest::{Channel, ChannelType};
use sqlx::SqlitePool;

pub async fn insert(pool: &SqlitePool, ch: &Channel) -> sqlx::Result<()> {
    let kind = match ch.kind {
        ChannelType::Text => "text",
        ChannelType::Voice => "voice",
        ChannelType::Category => "category",
    };
    sqlx::query(
        "INSERT INTO channels (id, guild_id, name, kind, parent_id, position) VALUES (?, ?, ?, ?, ?, ?)",
    )
    .bind(ch.id.as_u64() as i64)
    .bind(ch.guild_id.as_u64() as i64)
    .bind(&ch.name)
    .bind(kind)
    .bind(ch.parent_id.map(|id| id.as_u64() as i64))
    .bind(ch.position)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn list_guild(pool: &SqlitePool, guild_id: GuildId) -> sqlx::Result<Vec<Channel>> {
    let rows = sqlx::query_as::<_, (i64, i64, String, String, Option<i64>, i32)>(
        "SELECT id, guild_id, name, kind, parent_id, position FROM channels WHERE guild_id = ? ORDER BY position",
    )
    .bind(guild_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().filter_map(map_channel).collect())
}

pub async fn get(pool: &SqlitePool, id: ChannelId) -> sqlx::Result<Option<Channel>> {
    let row = sqlx::query_as::<_, (i64, i64, String, String, Option<i64>, i32)>(
        "SELECT id, guild_id, name, kind, parent_id, position FROM channels WHERE id = ?",
    )
    .bind(id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.and_then(map_channel))
}

fn map_channel(row: (i64, i64, String, String, Option<i64>, i32)) -> Option<Channel> {
    let (id, guild_id, name, kind, parent_id, position) = row;
    let kind = match kind.as_str() {
        "text" => ChannelType::Text,
        "voice" => ChannelType::Voice,
        "category" => ChannelType::Category,
        _ => return None,
    };
    Some(Channel {
        id: ChannelId::from_u64(id as u64),
        guild_id: GuildId::from_u64(guild_id as u64),
        name,
        kind,
        parent_id: parent_id.map(|p| ChannelId::from_u64(p as u64)),
        position,
    })
}
