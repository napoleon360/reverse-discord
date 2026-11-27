use rcord_proto::discovery::{DiscoverCategory, GuildDiscovery};
use rcord_proto::ids::{GuildId, UserId};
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

pub async fn settings(
    pool: &SqlitePool,
    guild_id: GuildId,
) -> sqlx::Result<Option<GuildDiscovery>> {
    let row = sqlx::query_as::<_, (i64, Option<String>, String)>(
        "SELECT is_discoverable, discover_category, discover_description FROM guilds WHERE id = ?",
    )
    .bind(guild_id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|(listed, category, description)| GuildDiscovery {
        is_discoverable: listed != 0,
        category: category.as_deref().and_then(DiscoverCategory::parse),
        description,
    }))
}

pub async fn save(
    pool: &SqlitePool,
    guild_id: GuildId,
    discovery: &GuildDiscovery,
) -> sqlx::Result<bool> {
    let saved = sqlx::query(
        "UPDATE guilds SET is_discoverable = ?, discover_category = ?, discover_description = ?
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
        "SELECT g.id, g.name, g.discover_description, g.discover_category, g.icon_path, g.banner_path,
                (SELECT COUNT(*) FROM guild_members m WHERE m.guild_id = g.id) AS members,
                EXISTS (SELECT 1 FROM guild_members m WHERE m.guild_id = g.id AND m.user_id = ?1) AS joined
         FROM guilds g
         WHERE g.is_discoverable = 1
           AND (?2 IS NULL OR g.discover_category = ?2)
           AND (?3 IS NULL OR lower(g.name) LIKE ?3 ESCAPE '\\' OR lower(g.discover_description) LIKE ?3 ESCAPE '\\')
           AND NOT EXISTS (SELECT 1 FROM guild_bans b WHERE b.guild_id = g.id AND b.user_id = ?1)
         ORDER BY members DESC, g.id ASC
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
            |(id, name, description, category, icon_url, banner_url, member_count, joined)| {
                Listed {
                    id: GuildId::from_u64(id as u64),
                    name,
                    description,
                    category: category.as_deref().and_then(DiscoverCategory::parse),
                    icon_url,
                    banner_url,
                    member_count,
                    joined: joined != 0,
                }
            },
        )
        .collect())
}
