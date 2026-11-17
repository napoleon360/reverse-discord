use super::{begin_immediate, id_list};
use rcord_proto::emoji::{CustomEmoji, EmojiId};
use rcord_proto::ids::{GuildId, UserId};
use sqlx::SqlitePool;
use std::collections::HashSet;

const COLUMNS: &str = "e.id, e.guild_id, e.name, e.creator_id, e.animated, e.created_at";

type EmojiRow = (i64, i64, String, i64, i64, i64);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InsertOutcome {
    Created,
    NameTaken,
    GuildFull,
}

fn map_emoji(row: EmojiRow) -> CustomEmoji {
    let (id, guild_id, name, creator_id, animated, created_at) = row;
    CustomEmoji {
        id: EmojiId::from_u64(id as u64),
        guild_id: GuildId::from_u64(guild_id as u64),
        name,
        creator_id: UserId::from_u64(creator_id as u64),
        animated: animated != 0,
        created_at,
    }
}

pub fn static_file(id: EmojiId) -> String {
    format!("{id}_png")
}

pub fn animated_file(id: EmojiId) -> String {
    format!("{id}_gif")
}

pub fn stored_name(id: EmojiId, animated: bool) -> String {
    if animated {
        animated_file(id)
    } else {
        static_file(id)
    }
}

pub fn files_of(id: EmojiId, animated: bool) -> Vec<String> {
    if animated {
        vec![animated_file(id), static_file(id)]
    } else {
        vec![static_file(id)]
    }
}

pub async fn insert(
    pool: &SqlitePool,
    emoji: &CustomEmoji,
    limit: usize,
) -> sqlx::Result<InsertOutcome> {
    let mut tx = begin_immediate(pool).await?;
    let guild_id = emoji.guild_id.as_u64() as i64;
    let (count, taken) = sqlx::query_as::<_, (i64, i64)>(
        "SELECT COUNT(*), COALESCE(SUM(name = ?), 0) FROM custom_emojis WHERE guild_id = ?",
    )
    .bind(&emoji.name)
    .bind(guild_id)
    .fetch_one(&mut *tx)
    .await?;
    let outcome = if taken > 0 {
        InsertOutcome::NameTaken
    } else if usize::try_from(count).unwrap_or(usize::MAX) >= limit {
        InsertOutcome::GuildFull
    } else {
        sqlx::query(
            "INSERT INTO custom_emojis (id, guild_id, name, creator_id, animated, stored_name, created_at)
             VALUES (?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(emoji.id.as_u64() as i64)
        .bind(guild_id)
        .bind(&emoji.name)
        .bind(emoji.creator_id.as_u64() as i64)
        .bind(i64::from(emoji.animated))
        .bind(stored_name(emoji.id, emoji.animated))
        .bind(emoji.created_at)
        .execute(&mut *tx)
        .await?;
        InsertOutcome::Created
    };
    tx.commit().await?;
    Ok(outcome)
}

pub async fn get(pool: &SqlitePool, id: EmojiId) -> sqlx::Result<Option<CustomEmoji>> {
    let row = sqlx::query_as::<_, EmojiRow>(&format!(
        "SELECT {COLUMNS} FROM custom_emojis e WHERE e.id = ?"
    ))
    .bind(id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(map_emoji))
}

pub async fn list_for_guild(
    pool: &SqlitePool,
    guild_id: GuildId,
) -> sqlx::Result<Vec<CustomEmoji>> {
    let rows = sqlx::query_as::<_, EmojiRow>(&format!(
        "SELECT {COLUMNS} FROM custom_emojis e WHERE e.guild_id = ? ORDER BY e.id"
    ))
    .bind(guild_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(map_emoji).collect())
}

pub async fn list_for_user(pool: &SqlitePool, user_id: UserId) -> sqlx::Result<Vec<CustomEmoji>> {
    let rows = sqlx::query_as::<_, EmojiRow>(&format!(
        "SELECT {COLUMNS} FROM custom_emojis e
         JOIN guild_members m ON m.guild_id = e.guild_id AND m.user_id = ?
         ORDER BY e.guild_id, e.id"
    ))
    .bind(user_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(map_emoji).collect())
}

pub async fn usable(
    pool: &SqlitePool,
    user_id: UserId,
    ids: &[EmojiId],
) -> sqlx::Result<Vec<CustomEmoji>> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let rows = sqlx::query_as::<_, EmojiRow>(&format!(
        "SELECT {COLUMNS} FROM custom_emojis e
         JOIN guild_members m ON m.guild_id = e.guild_id AND m.user_id = ?
         WHERE e.id IN (SELECT value FROM json_each(?))"
    ))
    .bind(user_id.as_u64() as i64)
    .bind(id_list(ids))
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(map_emoji).collect())
}

pub async fn delete(
    pool: &SqlitePool,
    guild_id: GuildId,
    id: EmojiId,
) -> sqlx::Result<Option<CustomEmoji>> {
    let row = sqlx::query_as::<_, EmojiRow>(
        "DELETE FROM custom_emojis WHERE id = ? AND guild_id = ?
         RETURNING id, guild_id, name, creator_id, animated, created_at",
    )
    .bind(id.as_u64() as i64)
    .bind(guild_id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(map_emoji))
}

pub async fn guild_files(pool: &SqlitePool, guild_id: GuildId) -> sqlx::Result<Vec<String>> {
    Ok(list_for_guild(pool, guild_id)
        .await?
        .into_iter()
        .flat_map(|emoji| files_of(emoji.id, emoji.animated))
        .collect())
}

pub async fn kept_files(pool: &SqlitePool) -> sqlx::Result<HashSet<String>> {
    let rows = sqlx::query_as::<_, (i64, i64)>("SELECT id, animated FROM custom_emojis")
        .fetch_all(pool)
        .await?;
    Ok(rows
        .into_iter()
        .flat_map(|(id, animated)| files_of(EmojiId::from_u64(id as u64), animated != 0))
        .collect())
}
