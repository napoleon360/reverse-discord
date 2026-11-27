use super::begin_immediate;
use super::channels::insert_with;
use rcord_proto::ids::{ChannelId, GuildId, UserId};
use rcord_proto::rest::Channel;
use rcord_proto::social::OverwriteTarget;
use rcord_proto::Permissions;
use sqlx::SqlitePool;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TempVoice {
    pub channel_id: ChannelId,
    pub guild_id: GuildId,
    pub generator_id: Option<ChannelId>,
    pub owner_id: UserId,
    pub created_at: i64,
}

type TempRow = (i64, i64, Option<i64>, i64, i64);

fn map_temp(row: TempRow) -> TempVoice {
    let (channel_id, guild_id, generator_id, owner_id, created_at) = row;
    TempVoice {
        channel_id: ChannelId::from_u64(channel_id as u64),
        guild_id: GuildId::from_u64(guild_id as u64),
        generator_id: generator_id.map(|id| ChannelId::from_u64(id as u64)),
        owner_id: UserId::from_u64(owner_id as u64),
        created_at,
    }
}

pub async fn create(
    pool: &SqlitePool,
    channel: &Channel,
    generator_id: ChannelId,
    owner_id: UserId,
    owner_allow: Permissions,
    now: i64,
) -> sqlx::Result<()> {
    let mut tx = begin_immediate(pool).await?;
    insert_with(&mut *tx, channel).await?;
    sqlx::query(
        "INSERT INTO temp_voice_channels (channel_id, guild_id, generator_id, owner_id, created_at)
         VALUES (?, ?, ?, ?, ?)",
    )
    .bind(channel.id.as_u64() as i64)
    .bind(channel.guild_id.as_u64() as i64)
    .bind(generator_id.as_u64() as i64)
    .bind(owner_id.as_u64() as i64)
    .bind(now)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO channel_overwrites (channel_id, target_id, target_kind, allow_bits, deny_bits)
         SELECT ?, target_id, target_kind, allow_bits, deny_bits
         FROM channel_overwrites WHERE channel_id = ? AND target_id <> ?",
    )
    .bind(channel.id.as_u64() as i64)
    .bind(generator_id.as_u64() as i64)
    .bind(owner_id.as_u64() as i64)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO channel_overwrites (channel_id, target_id, target_kind, allow_bits, deny_bits)
         VALUES (?, ?, ?, ?, 0)",
    )
    .bind(channel.id.as_u64() as i64)
    .bind(owner_id.as_u64() as i64)
    .bind(OverwriteTarget::Member.as_str())
    .bind(owner_allow.bits() as i64)
    .execute(&mut *tx)
    .await?;
    tx.commit().await
}

pub async fn get(pool: &SqlitePool, channel_id: ChannelId) -> sqlx::Result<Option<TempVoice>> {
    let row = sqlx::query_as::<_, TempRow>(
        "SELECT channel_id, guild_id, generator_id, owner_id, created_at
         FROM temp_voice_channels WHERE channel_id = ?",
    )
    .bind(channel_id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(map_temp))
}

pub async fn owned_by(
    pool: &SqlitePool,
    guild_id: GuildId,
    owner_id: UserId,
) -> sqlx::Result<Option<TempVoice>> {
    let row = sqlx::query_as::<_, TempRow>(
        "SELECT channel_id, guild_id, generator_id, owner_id, created_at
         FROM temp_voice_channels WHERE guild_id = ? AND owner_id = ?
         ORDER BY created_at DESC, channel_id DESC LIMIT 1",
    )
    .bind(guild_id.as_u64() as i64)
    .bind(owner_id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(map_temp))
}

pub async fn created_before(pool: &SqlitePool, cutoff: i64) -> sqlx::Result<Vec<TempVoice>> {
    let rows = sqlx::query_as::<_, TempRow>(
        "SELECT channel_id, guild_id, generator_id, owner_id, created_at
         FROM temp_voice_channels WHERE created_at <= ? ORDER BY created_at, channel_id",
    )
    .bind(cutoff)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(map_temp).collect())
}
