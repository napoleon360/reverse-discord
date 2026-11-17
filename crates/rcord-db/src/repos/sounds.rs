use rcord_proto::ids::{GuildId, Snowflake, UserId};
use sqlx::SqlitePool;
use std::collections::HashSet;

#[derive(Clone, Debug, PartialEq)]
pub struct StoredSound {
    pub id: Snowflake,
    pub guild_id: GuildId,
    pub name: String,
    pub emoji: Option<String>,
    pub uploader_id: UserId,
    pub stored_name: String,
    pub duration_ms: u32,
    pub volume: f64,
    pub created_at: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct NewSound<'a> {
    pub id: Snowflake,
    pub guild_id: GuildId,
    pub name: &'a str,
    pub emoji: Option<&'a str>,
    pub uploader_id: UserId,
    pub stored_name: &'a str,
    pub duration_ms: u32,
    pub volume: f64,
}

type SoundRow = (i64, i64, String, Option<String>, i64, String, i64, f64, i64);

const COLUMNS: &str =
    "id, guild_id, name, emoji, uploader_id, stored_name, duration_ms, volume, created_at";

fn map_sound(row: SoundRow) -> StoredSound {
    let (id, guild_id, name, emoji, uploader_id, stored_name, duration_ms, volume, created_at) =
        row;
    StoredSound {
        id: Snowflake::from_u64(id as u64),
        guild_id: Snowflake::from_u64(guild_id as u64),
        name,
        emoji,
        uploader_id: Snowflake::from_u64(uploader_id as u64),
        stored_name,
        duration_ms: u32::try_from(duration_ms).unwrap_or(0),
        volume,
        created_at,
    }
}

pub async fn list(pool: &SqlitePool, guild_id: GuildId) -> sqlx::Result<Vec<StoredSound>> {
    let rows = sqlx::query_as::<_, SoundRow>(&format!(
        "SELECT {COLUMNS} FROM guild_sounds WHERE guild_id = ? ORDER BY id"
    ))
    .bind(guild_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(map_sound).collect())
}

pub async fn find(
    pool: &SqlitePool,
    guild_id: GuildId,
    sound_id: Snowflake,
) -> sqlx::Result<Option<StoredSound>> {
    let row = sqlx::query_as::<_, SoundRow>(&format!(
        "SELECT {COLUMNS} FROM guild_sounds WHERE guild_id = ? AND id = ?"
    ))
    .bind(guild_id.as_u64() as i64)
    .bind(sound_id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(map_sound))
}

pub async fn insert(
    pool: &SqlitePool,
    sound: &NewSound<'_>,
    limit: usize,
) -> sqlx::Result<Option<StoredSound>> {
    let inserted = sqlx::query(
        "INSERT INTO guild_sounds
             (id, guild_id, name, emoji, uploader_id, stored_name, duration_ms, volume)
         SELECT ?, ?, ?, ?, ?, ?, ?, ?
         WHERE (SELECT COUNT(*) FROM guild_sounds WHERE guild_id = ?) < ?",
    )
    .bind(sound.id.as_u64() as i64)
    .bind(sound.guild_id.as_u64() as i64)
    .bind(sound.name)
    .bind(sound.emoji)
    .bind(sound.uploader_id.as_u64() as i64)
    .bind(sound.stored_name)
    .bind(i64::from(sound.duration_ms))
    .bind(sound.volume)
    .bind(sound.guild_id.as_u64() as i64)
    .bind(i64::try_from(limit).unwrap_or(i64::MAX))
    .execute(pool)
    .await?
    .rows_affected();
    if inserted == 0 {
        return Ok(None);
    }
    find(pool, sound.guild_id, sound.id).await
}

pub async fn delete(
    pool: &SqlitePool,
    guild_id: GuildId,
    sound_id: Snowflake,
) -> sqlx::Result<Option<StoredSound>> {
    let row = sqlx::query_as::<_, SoundRow>(&format!(
        "DELETE FROM guild_sounds WHERE guild_id = ? AND id = ? RETURNING {COLUMNS}"
    ))
    .bind(guild_id.as_u64() as i64)
    .bind(sound_id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(map_sound))
}

pub async fn count(pool: &SqlitePool, guild_id: GuildId) -> sqlx::Result<i64> {
    sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM guild_sounds WHERE guild_id = ?")
        .bind(guild_id.as_u64() as i64)
        .fetch_one(pool)
        .await
}

pub async fn stored_names(pool: &SqlitePool) -> sqlx::Result<HashSet<String>> {
    let rows = sqlx::query_scalar::<_, String>("SELECT stored_name FROM guild_sounds")
        .fetch_all(pool)
        .await?;
    Ok(rows.into_iter().collect())
}

pub async fn stored_names_in_guild(
    pool: &SqlitePool,
    guild_id: GuildId,
) -> sqlx::Result<Vec<String>> {
    sqlx::query_scalar::<_, String>(
        "SELECT stored_name FROM guild_sounds WHERE guild_id = ? ORDER BY id",
    )
    .bind(guild_id.as_u64() as i64)
    .fetch_all(pool)
    .await
}
