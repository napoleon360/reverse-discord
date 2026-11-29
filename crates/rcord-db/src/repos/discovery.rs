use super::id_list;
use rcord_proto::discovery::{
    AppDiscoverCategory, ApplicationDiscovery, DiscoverCategory, GuildDiscovery,
};
use rcord_proto::ids::{ApplicationId, GuildId, UserId};
use sqlx::SqlitePool;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listed {
    pub id: GuildId,
    pub name: String,
    pub description: String,
    pub category: Option<DiscoverCategory>,
    pub icon_url: Option<String>,
    pub banner_url: Option<String>,
    pub member_count: i64,
    pub joined: bool,
    pub verified: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListedApplication {
    pub id: ApplicationId,
    pub bot_id: UserId,
    pub name: String,
    pub description: String,
    pub category: Option<AppDiscoverCategory>,
    pub tags: Vec<String>,
    pub icon_url: Option<String>,
    pub banner_url: Option<String>,
    pub guild_count: i64,
    pub command_count: i64,
    pub verified: bool,
}

type ListedRow = (
    i64,
    String,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    i64,
    i64,
    i64,
);

type ListedApplicationRow = (
    i64,
    i64,
    String,
    String,
    Option<String>,
    String,
    Option<String>,
    Option<String>,
    i64,
    i64,
    i64,
);

fn escaped(search: &str) -> String {
    let mut pattern = String::with_capacity(search.len() + 2);
    pattern.push('%');
    for c in search.chars() {
        if matches!(c, '%' | '_' | '\\') {
            pattern.push('\\');
        }
        pattern.push(c);
    }
    pattern.push('%');
    pattern
}

fn tags_of(raw: &str) -> Vec<String> {
    serde_json::from_str::<Vec<String>>(raw).unwrap_or_default()
}

pub async fn settings(
    pool: &SqlitePool,
    guild_id: GuildId,
) -> sqlx::Result<Option<GuildDiscovery>> {
    let row = sqlx::query_as::<_, (i64, Option<String>, String, i64)>(
        "SELECT is_discoverable, discover_topic, discover_description, discover_verified
         FROM guilds WHERE id = ?",
    )
    .bind(guild_id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(
        row.map(|(listed, category, description, verified)| GuildDiscovery {
            is_discoverable: listed != 0,
            category: category.as_deref().and_then(DiscoverCategory::parse),
            description,
            verified: verified != 0,
        }),
    )
}

pub async fn save(
    pool: &SqlitePool,
    guild_id: GuildId,
    discovery: &GuildDiscovery,
) -> sqlx::Result<bool> {
    let saved = sqlx::query(
        "UPDATE guilds SET is_discoverable = ?, discover_topic = ?, discover_description = ?
         WHERE id = ?",
    )
    .bind(discovery.is_discoverable)
    .bind(discovery.category.map(DiscoverCategory::as_str))
    .bind(&discovery.description)
    .bind(guild_id.as_u64() as i64)
    .execute(pool)
    .await?;
    Ok(saved.rows_affected() > 0)
}

pub async fn set_guild_verified(
    pool: &SqlitePool,
    guild_id: GuildId,
    verified: bool,
) -> sqlx::Result<bool> {
    let saved = sqlx::query("UPDATE guilds SET discover_verified = ? WHERE id = ?")
        .bind(verified)
        .bind(guild_id.as_u64() as i64)
        .execute(pool)
        .await?;
    Ok(saved.rows_affected() > 0)
}

pub async fn is_listed(pool: &SqlitePool, guild_id: GuildId) -> sqlx::Result<bool> {
    Ok(sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM guilds WHERE id = ? AND is_discoverable = 1",
    )
    .bind(guild_id.as_u64() as i64)
    .fetch_one(pool)
    .await?
        > 0)
}

pub async fn listed(
    pool: &SqlitePool,
    viewer: UserId,
    category: Option<DiscoverCategory>,
    search: Option<&str>,
    limit: i64,
) -> sqlx::Result<Vec<Listed>> {
    let rows = sqlx::query_as::<_, ListedRow>(
        "SELECT g.id, g.name, g.discover_description, g.discover_topic, g.icon_path, g.banner_path,
                (SELECT COUNT(*) FROM guild_members m WHERE m.guild_id = g.id) AS members,
                EXISTS (SELECT 1 FROM guild_members m WHERE m.guild_id = g.id AND m.user_id = ?1) AS joined,
                g.discover_verified
         FROM guilds g
         WHERE g.is_discoverable = 1
           AND (?2 IS NULL OR g.discover_topic = ?2)
           AND (?3 IS NULL OR lower(g.name) LIKE ?3 ESCAPE '\\' OR lower(g.discover_description) LIKE ?3 ESCAPE '\\')
           AND NOT EXISTS (SELECT 1 FROM guild_bans b WHERE b.guild_id = g.id AND b.user_id = ?1)
         ORDER BY g.discover_verified DESC, members DESC, g.id ASC
         LIMIT ?4",
    )
    .bind(viewer.as_u64() as i64)
    .bind(category.map(DiscoverCategory::as_str))
    .bind(search.map(escaped))
    .bind(limit.clamp(1, 200))
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(
            |(
                id,
                name,
                description,
                category,
                icon_url,
                banner_url,
                member_count,
                joined,
                verified,
            )| {
                Listed {
                    id: GuildId::from_u64(id as u64),
                    name,
                    description,
                    category: category.as_deref().and_then(DiscoverCategory::parse),
                    icon_url,
                    banner_url,
                    member_count,
                    joined: joined != 0,
                    verified: verified != 0,
                }
            },
        )
        .collect())
}

pub async fn application_settings(
    pool: &SqlitePool,
    application_id: ApplicationId,
) -> sqlx::Result<ApplicationDiscovery> {
    let row = sqlx::query_as::<_, (i64, Option<String>, String, i64)>(
        "SELECT is_discoverable, category, tags_json, verified
         FROM application_discovery WHERE application_id = ?",
    )
    .bind(application_id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row
        .map(|(listed, category, tags, verified)| ApplicationDiscovery {
            is_discoverable: listed != 0,
            category: category.as_deref().and_then(AppDiscoverCategory::parse),
            tags: tags_of(&tags),
            verified: verified != 0,
        })
        .unwrap_or_default())
}

pub async fn save_application(
    pool: &SqlitePool,
    application_id: ApplicationId,
    discovery: &ApplicationDiscovery,
    now: i64,
) -> sqlx::Result<()> {
    let tags = serde_json::to_string(&discovery.tags).unwrap_or_else(|_| "[]".into());
    sqlx::query(
        "INSERT INTO application_discovery (application_id, is_discoverable, category, tags_json, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT (application_id) DO UPDATE SET
             is_discoverable = excluded.is_discoverable,
             category = excluded.category,
             tags_json = excluded.tags_json,
             updated_at = excluded.updated_at",
    )
    .bind(application_id.as_u64() as i64)
    .bind(discovery.is_discoverable)
    .bind(discovery.category.map(AppDiscoverCategory::as_str))
    .bind(tags)
    .bind(now)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn set_application_verified(
    pool: &SqlitePool,
    application_id: ApplicationId,
    verified: bool,
    now: i64,
) -> sqlx::Result<bool> {
    let saved = sqlx::query(
        "INSERT INTO application_discovery (application_id, verified, updated_at)
         SELECT id, ?2, ?3 FROM applications WHERE id = ?1
         ON CONFLICT (application_id) DO UPDATE SET
             verified = excluded.verified,
             updated_at = excluded.updated_at",
    )
    .bind(application_id.as_u64() as i64)
    .bind(verified)
    .bind(now)
    .execute(pool)
    .await?;
    Ok(saved.rows_affected() > 0)
}

pub async fn listed_applications(
    pool: &SqlitePool,
    category: Option<AppDiscoverCategory>,
    search: Option<&str>,
    limit: i64,
) -> sqlx::Result<Vec<ListedApplication>> {
    let rows = sqlx::query_as::<_, ListedApplicationRow>(
        "SELECT a.id, a.bot_user_id, a.name, a.description, d.category, d.tags_json,
                b.avatar_path, b.banner_path,
                (SELECT COUNT(*) FROM guild_members m WHERE m.user_id = a.bot_user_id) AS guilds,
                (SELECT COUNT(*) FROM application_commands c WHERE c.application_id = a.id) AS commands,
                d.verified
         FROM application_discovery d
         JOIN applications a ON a.id = d.application_id
         JOIN users b ON b.id = a.bot_user_id
         JOIN users o ON o.id = a.owner_id
         WHERE d.is_discoverable = 1
           AND d.category IS NOT NULL
           AND b.deleted_at IS NULL
           AND o.deleted_at IS NULL
           AND (?1 IS NULL OR d.category = ?1)
           AND (?2 IS NULL OR lower(a.name) LIKE ?2 ESCAPE '\\'
                OR lower(a.description) LIKE ?2 ESCAPE '\\'
                OR lower(d.tags_json) LIKE ?2 ESCAPE '\\')
         ORDER BY d.verified DESC, guilds DESC, a.id ASC
         LIMIT ?3",
    )
    .bind(category.map(AppDiscoverCategory::as_str))
    .bind(search.map(escaped))
    .bind(limit.clamp(1, 200))
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(
            |(
                id,
                bot_id,
                name,
                description,
                category,
                tags,
                icon_url,
                banner_url,
                guild_count,
                command_count,
                verified,
            )| ListedApplication {
                id: ApplicationId::from_u64(id as u64),
                bot_id: UserId::from_u64(bot_id as u64),
                name,
                description,
                category: category.as_deref().and_then(AppDiscoverCategory::parse),
                tags: tags_of(&tags),
                icon_url,
                banner_url,
                guild_count,
                command_count,
                verified: verified != 0,
            },
        )
        .collect())
}

pub async fn missing_from_any(
    pool: &SqlitePool,
    bot_user_id: UserId,
    guild_ids: &[GuildId],
) -> sqlx::Result<bool> {
    if guild_ids.is_empty() {
        return Ok(false);
    }
    let missing: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM json_each(?1) j
         WHERE NOT EXISTS (SELECT 1 FROM guild_members m WHERE m.guild_id = j.value AND m.user_id = ?2)",
    )
    .bind(id_list(guild_ids))
    .bind(bot_user_id.as_u64() as i64)
    .fetch_one(pool)
    .await?;
    Ok(missing > 0)
}
