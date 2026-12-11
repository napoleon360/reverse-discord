use super::begin_immediate;
use rcord_proto::identity::{stored_tag, GuildTag, WearableTag};
use rcord_proto::ids::{GuildId, UserId};
use sqlx::SqlitePool;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TagStanding {
    pub tag: GuildTag,
    pub name: String,
    pub icon_url: Option<String>,
    pub discoverable: bool,
    pub member_count: i64,
    pub member: bool,
    pub banned: bool,
}

type TagRow = (Option<String>, Option<String>, Option<i64>);

pub async fn get(pool: &SqlitePool, guild_id: GuildId) -> sqlx::Result<Option<GuildTag>> {
    let row = sqlx::query_as::<_, TagRow>(
        "SELECT tag_text, tag_badge, tag_color FROM guilds WHERE id = ?",
    )
    .bind(guild_id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.and_then(|(text, badge, color)| stored_tag(text, badge, color)))
}

pub async fn set(pool: &SqlitePool, guild_id: GuildId, tag: &GuildTag) -> sqlx::Result<bool> {
    let updated =
        sqlx::query("UPDATE guilds SET tag_text = ?, tag_badge = ?, tag_color = ? WHERE id = ?")
            .bind(&tag.text)
            .bind(&tag.badge)
            .bind(i64::from(tag.color))
            .bind(guild_id.as_u64() as i64)
            .execute(pool)
            .await?
            .rows_affected();
    Ok(updated > 0)
}

pub async fn wearers(pool: &SqlitePool, guild_id: GuildId) -> sqlx::Result<Vec<UserId>> {
    let rows = sqlx::query_as::<_, (i64,)>(
        "SELECT id FROM users WHERE active_tag_guild_id = ? AND deleted_at IS NULL ORDER BY id",
    )
    .bind(guild_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id,)| UserId::from_u64(id as u64))
        .collect())
}

pub async fn clear(pool: &SqlitePool, guild_id: GuildId) -> sqlx::Result<Option<Vec<UserId>>> {
    let mut tx = begin_immediate(pool).await?;
    let cleared = sqlx::query(
        "UPDATE guilds SET tag_text = NULL, tag_badge = NULL, tag_color = NULL
         WHERE id = ? AND tag_text IS NOT NULL",
    )
    .bind(guild_id.as_u64() as i64)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if cleared == 0 {
        tx.rollback().await?;
        return Ok(None);
    }
    let rows = sqlx::query_as::<_, (i64,)>(
        "UPDATE users SET active_tag_guild_id = NULL WHERE active_tag_guild_id = ? RETURNING id",
    )
    .bind(guild_id.as_u64() as i64)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    let mut ids: Vec<UserId> = rows
        .into_iter()
        .map(|(id,)| UserId::from_u64(id as u64))
        .collect();
    ids.sort_unstable();
    Ok(Some(ids))
}

pub async fn drop_worn(
    pool: &SqlitePool,
    guild_id: GuildId,
    user_id: UserId,
) -> sqlx::Result<bool> {
    let cleared = sqlx::query(
        "UPDATE users SET active_tag_guild_id = NULL
         WHERE id = ? AND active_tag_guild_id = ?
           AND NOT EXISTS (SELECT 1 FROM guild_members WHERE guild_id = ? AND user_id = ?)",
    )
    .bind(user_id.as_u64() as i64)
    .bind(guild_id.as_u64() as i64)
    .bind(guild_id.as_u64() as i64)
    .bind(user_id.as_u64() as i64)
    .execute(pool)
    .await?
    .rows_affected();
    Ok(cleared > 0)
}

pub async fn wearable(pool: &SqlitePool, user_id: UserId) -> sqlx::Result<Vec<WearableTag>> {
    let rows = sqlx::query_as::<_, (i64, String, Option<String>, Option<String>, Option<i64>)>(
        "SELECT g.id, g.name, g.tag_text, g.tag_badge, g.tag_color
         FROM guild_members m JOIN guilds g ON g.id = m.guild_id
         WHERE m.user_id = ? AND g.tag_text IS NOT NULL
         ORDER BY lower(g.name), g.id",
    )
    .bind(user_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .filter_map(|(id, name, text, badge, color)| {
            stored_tag(text, badge, color).map(|tag| WearableTag {
                guild_id: GuildId::from_u64(id as u64),
                guild_name: name,
                tag,
            })
        })
        .collect())
}

pub async fn can_wear(pool: &SqlitePool, user_id: UserId, guild_id: GuildId) -> sqlx::Result<bool> {
    let (found,) = sqlx::query_as::<_, (i64,)>(
        "SELECT EXISTS (
             SELECT 1 FROM guild_members m JOIN guilds g ON g.id = m.guild_id
             WHERE m.user_id = ? AND m.guild_id = ? AND g.tag_text IS NOT NULL)",
    )
    .bind(user_id.as_u64() as i64)
    .bind(guild_id.as_u64() as i64)
    .fetch_one(pool)
    .await?;
    Ok(found != 0)
}

pub async fn set_worn(
    pool: &SqlitePool,
    user_id: UserId,
    guild_id: Option<GuildId>,
) -> sqlx::Result<bool> {
    let updated = sqlx::query(
        "UPDATE users SET active_tag_guild_id = ?1 WHERE id = ?2 AND deleted_at IS NULL
           AND (?1 IS NULL OR EXISTS (
               SELECT 1 FROM guild_members m JOIN guilds g ON g.id = m.guild_id
               WHERE m.user_id = ?2 AND m.guild_id = ?1 AND g.tag_text IS NOT NULL))",
    )
    .bind(guild_id.map(|id| id.as_u64() as i64))
    .bind(user_id.as_u64() as i64)
    .execute(pool)
    .await?
    .rows_affected();
    Ok(updated > 0)
}

type StandingRow = (
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<i64>,
    i64,
    i64,
    i64,
    i64,
);

pub async fn standing(
    pool: &SqlitePool,
    guild_id: GuildId,
    viewer: UserId,
) -> sqlx::Result<Option<TagStanding>> {
    let row = sqlx::query_as::<_, StandingRow>(
        "SELECT g.name, g.icon_path, g.tag_text, g.tag_badge, g.tag_color, g.is_discoverable,
                (SELECT COUNT(*) FROM guild_members WHERE guild_id = g.id),
                EXISTS (SELECT 1 FROM guild_members WHERE guild_id = g.id AND user_id = ?2),
                EXISTS (SELECT 1 FROM guild_bans WHERE guild_id = g.id AND user_id = ?2)
         FROM guilds g WHERE g.id = ?1",
    )
    .bind(guild_id.as_u64() as i64)
    .bind(viewer.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.and_then(
        |(name, icon_url, text, badge, color, discoverable, members, member, banned)| {
            stored_tag(text, badge, color).map(|tag| TagStanding {
                tag,
                name,
                icon_url,
                discoverable: discoverable != 0,
                member_count: members,
                member: member != 0,
                banned: banned != 0,
            })
        },
    ))
}
