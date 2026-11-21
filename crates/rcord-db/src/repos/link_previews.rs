use super::begin_immediate;
use rcord_proto::embed::{EmbedKind, EmbedProvider};
use sha2::{Digest, Sha256};
use sqlx::SqlitePool;
use std::collections::{HashMap, HashSet};

const COLUMNS: &str = "url_hash, url, site_name, author_name, title, description, theme_color,
     embed_kind, provider, video_id, thumb_stored_name, thumb_width, thumb_height,
     fetched_at, expires_at";

type PreviewRow = (
    String,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    String,
    String,
    Option<String>,
    Option<String>,
    Option<i64>,
    Option<i64>,
    i64,
    i64,
);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredThumb {
    pub name: String,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredPreview {
    pub url_hash: String,
    pub url: String,
    pub site_name: Option<String>,
    pub author_name: Option<String>,
    pub title: Option<String>,
    pub description: Option<String>,
    pub theme_color: Option<String>,
    pub kind: EmbedKind,
    pub provider: EmbedProvider,
    pub video_id: Option<String>,
    pub thumb: Option<StoredThumb>,
    pub fetched_at: i64,
    pub expires_at: i64,
}

impl StoredPreview {
    pub fn blank(url: &str, fetched_at: i64, expires_at: i64) -> Self {
        Self {
            url_hash: url_hash(url),
            url: url.to_string(),
            site_name: None,
            author_name: None,
            title: None,
            description: None,
            theme_color: None,
            kind: EmbedKind::Link,
            provider: EmbedProvider::Generic,
            video_id: None,
            thumb: None,
            fetched_at,
            expires_at,
        }
    }

    pub fn is_blank(&self) -> bool {
        self.title.is_none()
            && self.description.is_none()
            && self.thumb.is_none()
            && self.video_id.is_none()
    }

    pub fn is_fresh(&self, now: i64) -> bool {
        self.expires_at > now
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Replaced {
    pub stale_thumb: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Expired {
    pub removed: u64,
    pub thumbs: Vec<String>,
}

pub fn url_hash(url: &str) -> String {
    hex::encode(Sha256::digest(url.as_bytes()))
}

fn dimension(value: Option<i64>) -> Option<u32> {
    value.and_then(|value| u32::try_from(value).ok())
}

fn map_preview(row: PreviewRow) -> StoredPreview {
    let (
        url_hash,
        url,
        site_name,
        author_name,
        title,
        description,
        theme_color,
        kind,
        provider,
        video_id,
        thumb_name,
        thumb_width,
        thumb_height,
        fetched_at,
        expires_at,
    ) = row;
    let thumb = match (thumb_name, dimension(thumb_width), dimension(thumb_height)) {
        (Some(name), Some(width), Some(height)) => Some(StoredThumb {
            name,
            width,
            height,
        }),
        _ => None,
    };
    StoredPreview {
        url_hash,
        url,
        site_name,
        author_name,
        title,
        description,
        theme_color,
        kind: EmbedKind::parse(&kind).unwrap_or_default(),
        provider: EmbedProvider::parse(&provider).unwrap_or_default(),
        video_id,
        thumb,
        fetched_at,
        expires_at,
    }
}

fn hash_list(hashes: &[String]) -> String {
    let quoted: Vec<String> = hashes
        .iter()
        .filter(|hash| hash.bytes().all(|byte| byte.is_ascii_hexdigit()))
        .map(|hash| format!("\"{hash}\""))
        .collect();
    format!("[{}]", quoted.join(","))
}

pub async fn get(pool: &SqlitePool, url_hash: &str) -> sqlx::Result<Option<StoredPreview>> {
    let row = sqlx::query_as::<_, PreviewRow>(&format!(
        "SELECT {COLUMNS} FROM link_previews WHERE url_hash = ?"
    ))
    .bind(url_hash)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(map_preview))
}

pub async fn by_hashes(
    pool: &SqlitePool,
    hashes: &[String],
) -> sqlx::Result<HashMap<String, StoredPreview>> {
    if hashes.is_empty() {
        return Ok(HashMap::new());
    }
    let rows = sqlx::query_as::<_, PreviewRow>(&format!(
        "SELECT {COLUMNS} FROM link_previews
         WHERE url_hash IN (SELECT value FROM json_each(?))"
    ))
    .bind(hash_list(hashes))
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(map_preview)
        .map(|preview| (preview.url_hash.clone(), preview))
        .collect())
}

pub async fn upsert(pool: &SqlitePool, preview: &StoredPreview) -> sqlx::Result<Replaced> {
    let mut tx = begin_immediate(pool).await?;
    let previous = sqlx::query_as::<_, (Option<String>,)>(
        "SELECT thumb_stored_name FROM link_previews WHERE url_hash = ?",
    )
    .bind(&preview.url_hash)
    .fetch_optional(&mut *tx)
    .await?
    .and_then(|(name,)| name);
    let thumb = preview.thumb.as_ref();
    sqlx::query(
        "INSERT INTO link_previews
             (url_hash, url, site_name, author_name, title, description, theme_color,
              embed_kind, provider, video_id, thumb_stored_name, thumb_width, thumb_height,
              fetched_at, expires_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT (url_hash) DO UPDATE SET
             url = excluded.url,
             site_name = excluded.site_name,
             author_name = excluded.author_name,
             title = excluded.title,
             description = excluded.description,
             theme_color = excluded.theme_color,
             embed_kind = excluded.embed_kind,
             provider = excluded.provider,
             video_id = excluded.video_id,
             thumb_stored_name = excluded.thumb_stored_name,
             thumb_width = excluded.thumb_width,
             thumb_height = excluded.thumb_height,
             fetched_at = excluded.fetched_at,
             expires_at = excluded.expires_at",
    )
    .bind(&preview.url_hash)
    .bind(&preview.url)
    .bind(&preview.site_name)
    .bind(&preview.author_name)
    .bind(&preview.title)
    .bind(&preview.description)
    .bind(&preview.theme_color)
    .bind(preview.kind.as_str())
    .bind(preview.provider.as_str())
    .bind(&preview.video_id)
    .bind(thumb.map(|thumb| thumb.name.as_str()))
    .bind(thumb.map(|thumb| i64::from(thumb.width)))
    .bind(thumb.map(|thumb| i64::from(thumb.height)))
    .bind(preview.fetched_at)
    .bind(preview.expires_at)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    let kept = thumb.map(|thumb| thumb.name.as_str());
    Ok(Replaced {
        stale_thumb: previous.filter(|name| Some(name.as_str()) != kept),
    })
}

pub async fn take_fetched_before(pool: &SqlitePool, cutoff: i64) -> sqlx::Result<Expired> {
    let mut tx = begin_immediate(pool).await?;
    let rows = sqlx::query_as::<_, (Option<String>,)>(
        "DELETE FROM link_previews WHERE fetched_at < ? RETURNING thumb_stored_name",
    )
    .bind(cutoff)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Expired {
        removed: rows.len() as u64,
        thumbs: rows.into_iter().filter_map(|(name,)| name).collect(),
    })
}

pub async fn thumb_names(pool: &SqlitePool) -> sqlx::Result<HashSet<String>> {
    let rows = sqlx::query_as::<_, (String,)>(
        "SELECT thumb_stored_name FROM link_previews WHERE thumb_stored_name IS NOT NULL",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(|(name,)| name).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes_are_stable_lowercase_sha256_digests() {
        let hash = url_hash("https://example.org/");
        assert_eq!(hash.len(), 64);
        assert_eq!(hash, url_hash("https://example.org/"));
        assert_ne!(hash, url_hash("https://example.org/a"));
        assert!(hash
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)));
        assert_eq!(
            hash_list(&["ab12".into(), "x\"; DROP".into(), "ff".into()]),
            "[\"ab12\",\"ff\"]"
        );
        assert_eq!(hash_list(&[]), "[]");
    }

    #[test]
    fn previews_without_any_content_are_blank() {
        let mut preview = StoredPreview::blank("https://example.org/", 100, 700);
        assert!(preview.is_blank());
        assert!(preview.is_fresh(699));
        assert!(!preview.is_fresh(700));
        preview.title = Some("Un titre".into());
        assert!(!preview.is_blank());
        let row: PreviewRow = (
            "00".repeat(32),
            "https://example.org/".into(),
            None,
            None,
            None,
            None,
            None,
            "unknown".into(),
            "elsewhere".into(),
            None,
            Some("abcd_jpg".into()),
            Some(480),
            None,
            1,
            2,
        );
        let mapped = map_preview(row);
        assert_eq!(mapped.kind, EmbedKind::Link);
        assert_eq!(mapped.provider, EmbedProvider::Generic);
        assert_eq!(mapped.thumb, None);
    }
}
