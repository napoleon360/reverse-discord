use rcord_proto::chat::{GifTag, GIF_LIBRARY_TAGS_SHOWN};
use rcord_proto::ids::{Snowflake, UserId};
use sqlx::SqlitePool;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LibraryGif {
    pub id: Snowflake,
    pub uploader_id: Option<UserId>,
    pub title: String,
    pub tags: Vec<String>,
    pub stored_name: String,
    pub content_type: String,
    pub width: u32,
    pub height: u32,
    pub size_bytes: i64,
    pub uses: i64,
    pub created_at: i64,
}

type LibraryRow = (
    i64,
    Option<i64>,
    String,
    String,
    String,
    String,
    i64,
    i64,
    i64,
    i64,
    i64,
);

const COLUMNS: &str = "id, uploader_id, title, tags_json, stored_name, content_type, width, height, size_bytes, uses, created_at";

fn map_row(row: LibraryRow) -> LibraryGif {
    let (
        id,
        uploader_id,
        title,
        tags,
        stored_name,
        content_type,
        width,
        height,
        size_bytes,
        uses,
        created_at,
    ) = row;
    LibraryGif {
        id: Snowflake::from_u64(id as u64),
        uploader_id: uploader_id.map(|id| UserId::from_u64(id as u64)),
        title,
        tags: serde_json::from_str(&tags).unwrap_or_default(),
        stored_name,
        content_type,
        width: u32::try_from(width).unwrap_or_default(),
        height: u32::try_from(height).unwrap_or_default(),
        size_bytes,
        uses,
        created_at,
    }
}

fn like_pattern(raw: &str) -> String {
    format!(
        "%{}%",
        raw.replace('\\', "\\\\")
            .replace('%', "\\%")
            .replace('_', "\\_")
    )
}

pub async fn insert(
    pool: &SqlitePool,
    gif: &LibraryGif,
    title_key: &str,
    per_user: i64,
) -> sqlx::Result<bool> {
    let uploader = gif.uploader_id.map(|id| id.as_u64() as i64);
    let inserted = sqlx::query(
        "INSERT INTO instance_gifs
             (id, uploader_id, title, title_key, tags_json, stored_name, content_type, width, height, size_bytes, uses, created_at)
         SELECT ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 0, ?
         WHERE (SELECT COUNT(*) FROM instance_gifs WHERE uploader_id = ?) < ?",
    )
    .bind(gif.id.as_u64() as i64)
    .bind(uploader)
    .bind(&gif.title)
    .bind(title_key)
    .bind(serde_json::to_string(&gif.tags).unwrap_or_else(|_| "[]".into()))
    .bind(&gif.stored_name)
    .bind(&gif.content_type)
    .bind(i64::from(gif.width))
    .bind(i64::from(gif.height))
    .bind(gif.size_bytes)
    .bind(gif.created_at)
    .bind(uploader)
    .bind(per_user)
    .execute(pool)
    .await?;
    Ok(inserted.rows_affected() == 1)
}

pub async fn get(pool: &SqlitePool, id: Snowflake) -> sqlx::Result<Option<LibraryGif>> {
    let row = sqlx::query_as::<_, LibraryRow>(&format!(
        "SELECT {COLUMNS} FROM instance_gifs WHERE id = ?"
    ))
    .bind(id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(map_row))
}

pub async fn search(
    pool: &SqlitePool,
    query: &str,
    tag: Option<&str>,
    limit: i64,
) -> sqlx::Result<Vec<LibraryGif>> {
    let pattern = like_pattern(query);
    let rows = sqlx::query_as::<_, LibraryRow>(&format!(
        "SELECT {COLUMNS} FROM instance_gifs g
         WHERE (?1 = '' OR g.title_key LIKE ?2 ESCAPE '\\'
                OR EXISTS (SELECT 1 FROM json_each(g.tags_json) t WHERE t.value LIKE ?2 ESCAPE '\\'))
           AND (?3 IS NULL OR EXISTS (SELECT 1 FROM json_each(g.tags_json) t WHERE t.value = ?3))
         ORDER BY g.uses DESC, g.id DESC
         LIMIT ?4"
    ))
    .bind(query)
    .bind(pattern)
    .bind(tag)
    .bind(limit)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(map_row).collect())
}

pub async fn tags(pool: &SqlitePool) -> sqlx::Result<Vec<GifTag>> {
    let rows = sqlx::query_as::<_, (String, i64)>(
        "SELECT t.value, COUNT(*) FROM instance_gifs g, json_each(g.tags_json) t
         GROUP BY t.value ORDER BY COUNT(*) DESC, t.value LIMIT ?",
    )
    .bind(GIF_LIBRARY_TAGS_SHOWN as i64)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(tag, count)| GifTag {
            tag,
            count: u32::try_from(count).unwrap_or(u32::MAX),
        })
        .collect())
}

pub async fn delete(pool: &SqlitePool, id: Snowflake) -> sqlx::Result<Option<String>> {
    sqlx::query_scalar("DELETE FROM instance_gifs WHERE id = ? RETURNING stored_name")
        .bind(id.as_u64() as i64)
        .fetch_optional(pool)
        .await
}

pub async fn count_use(pool: &SqlitePool, id: Snowflake) -> sqlx::Result<bool> {
    let changed = sqlx::query("UPDATE instance_gifs SET uses = uses + 1 WHERE id = ?")
        .bind(id.as_u64() as i64)
        .execute(pool)
        .await?
        .rows_affected();
    Ok(changed == 1)
}

pub async fn uploader_bytes(pool: &SqlitePool, user_id: UserId) -> sqlx::Result<i64> {
    sqlx::query_scalar(
        "SELECT COALESCE(SUM(size_bytes), 0) FROM instance_gifs WHERE uploader_id = ?",
    )
    .bind(user_id.as_u64() as i64)
    .fetch_one(pool)
    .await
}

pub async fn kept_files(pool: &SqlitePool) -> sqlx::Result<Vec<String>> {
    sqlx::query_scalar("SELECT stored_name FROM instance_gifs")
        .fetch_all(pool)
        .await
}

pub async fn uploaded_by(pool: &SqlitePool, user_id: UserId) -> sqlx::Result<Vec<LibraryGif>> {
    let rows = sqlx::query_as::<_, LibraryRow>(&format!(
        "SELECT {COLUMNS} FROM instance_gifs WHERE uploader_id = ? ORDER BY id"
    ))
    .bind(user_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(map_row).collect())
}

pub async fn recent_gif_attachments(
    pool: &SqlitePool,
    user_id: UserId,
    limit: i64,
) -> sqlx::Result<Vec<i64>> {
    sqlx::query_scalar(
        "SELECT a.id FROM attachments a
         LEFT JOIN messages m ON m.id = a.message_id
         LEFT JOIN channels c ON c.id = m.channel_id
         LEFT JOIN dm_messages d ON d.id = a.dm_message_id
         WHERE a.uploader_id = ? AND a.content_type = 'image/gif' AND a.spoiler = 0
           AND a.encrypted = 0
           AND ((m.deleted = 0 AND c.guild_id <> 0) OR d.deleted = 0)
         ORDER BY a.id DESC LIMIT ?",
    )
    .bind(user_id.as_u64() as i64)
    .bind(limit)
    .fetch_all(pool)
    .await
}
