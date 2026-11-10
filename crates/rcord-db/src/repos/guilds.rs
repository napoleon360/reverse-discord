use rcord_proto::ids::{GuildId, UserId};
use rcord_proto::rest::Guild;
use sqlx::SqlitePool;

pub async fn insert(pool: &SqlitePool, guild: &Guild) -> sqlx::Result<()> {
    sqlx::query("INSERT INTO guilds (id, name, owner_id) VALUES (?, ?, ?)")
        .bind(guild.id.as_u64() as i64)
        .bind(&guild.name)
        .bind(guild.owner_id.as_u64() as i64)
        .execute(pool)
        .await?;
    sqlx::query("INSERT INTO guild_members (guild_id, user_id) VALUES (?, ?)")
        .bind(guild.id.as_u64() as i64)
        .bind(guild.owner_id.as_u64() as i64)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn add_member(pool: &SqlitePool, guild_id: GuildId, user_id: UserId) -> sqlx::Result<()> {
    sqlx::query("INSERT OR IGNORE INTO guild_members (guild_id, user_id) VALUES (?, ?)")
        .bind(guild_id.as_u64() as i64)
        .bind(user_id.as_u64() as i64)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn get(pool: &SqlitePool, id: GuildId) -> sqlx::Result<Option<Guild>> {
    let row = sqlx::query_as::<_, (i64, String, i64)>(
        "SELECT id, name, owner_id FROM guilds WHERE id = ?",
    )
    .bind(id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|(id, name, owner_id)| Guild {
        id: GuildId::from_u64(id as u64),
        name,
        owner_id: UserId::from_u64(owner_id as u64),
    }))
}

pub async fn list_for_user(pool: &SqlitePool, user_id: UserId) -> sqlx::Result<Vec<Guild>> {
    let rows = sqlx::query_as::<_, (i64, String, i64)>(
        "SELECT g.id, g.name, g.owner_id
         FROM guilds g
         JOIN guild_members m ON m.guild_id = g.id
         WHERE m.user_id = ?",
    )
    .bind(user_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id, name, owner_id)| Guild {
            id: GuildId::from_u64(id as u64),
            name,
            owner_id: UserId::from_u64(owner_id as u64),
        })
        .collect())
}
