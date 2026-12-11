use super::begin_immediate;
use rcord_proto::identity::DecorationAsset;
use rcord_proto::ids::{Snowflake, UserId};
use sqlx::SqlitePool;
use std::collections::HashSet;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredDecoration {
    pub id: Snowflake,
    pub name: String,
    pub stored_name: String,
    pub still_name: String,
    pub animated: bool,
    pub width: u32,
    pub height: u32,
    pub created_at: i64,
}

#[derive(Clone, Copy, Debug)]
pub struct NewDecoration<'a> {
    pub id: Snowflake,
    pub name: &'a str,
    pub stored_name: &'a str,
    pub still_name: &'a str,
    pub animated: bool,
    pub width: u32,
    pub height: u32,
    pub uploader_id: UserId,
}

type DecorationRow = (i64, String, String, String, i64, i64, i64, i64);

const COLUMNS: &str = "id, name, stored_name, still_name, animated, width, height, created_at";

fn map(row: DecorationRow) -> StoredDecoration {
    let (id, name, stored_name, still_name, animated, width, height, created_at) = row;
    StoredDecoration {
        id: Snowflake::from_u64(id as u64),
        name,
        stored_name,
        still_name,
        animated: animated != 0,
        width: u32::try_from(width).unwrap_or(0),
        height: u32::try_from(height).unwrap_or(0),
        created_at,
    }
}

impl StoredDecoration {
    pub fn presented(&self) -> DecorationAsset {
        let served = super::users::served_decoration(self.id.as_u64() as i64, self.animated);
        DecorationAsset {
            id: self.id,
            name: self.name.clone(),
            url: served.url,
            still_url: served.still_url,
            animated: self.animated,
            width: self.width,
            height: self.height,
            created_at: self.created_at,
        }
    }
}

pub async fn list(pool: &SqlitePool) -> sqlx::Result<Vec<StoredDecoration>> {
    let rows = sqlx::query_as::<_, DecorationRow>(&format!(
        "SELECT {COLUMNS} FROM decoration_assets ORDER BY created_at, id"
    ))
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(map).collect())
}

pub async fn find(pool: &SqlitePool, id: Snowflake) -> sqlx::Result<Option<StoredDecoration>> {
    let row = sqlx::query_as::<_, DecorationRow>(&format!(
        "SELECT {COLUMNS} FROM decoration_assets WHERE id = ?"
    ))
    .bind(id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(map))
}

pub async fn count(pool: &SqlitePool) -> sqlx::Result<i64> {
    let (count,) = sqlx::query_as::<_, (i64,)>("SELECT COUNT(*) FROM decoration_assets")
        .fetch_one(pool)
        .await?;
    Ok(count)
}

pub async fn insert(
    pool: &SqlitePool,
    decoration: NewDecoration<'_>,
) -> sqlx::Result<StoredDecoration> {
    let row = sqlx::query_as::<_, DecorationRow>(&format!(
        "INSERT INTO decoration_assets
             (id, name, stored_name, still_name, animated, width, height, uploader_id)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?)
         RETURNING {COLUMNS}"
    ))
    .bind(decoration.id.as_u64() as i64)
    .bind(decoration.name)
    .bind(decoration.stored_name)
    .bind(decoration.still_name)
    .bind(i64::from(decoration.animated))
    .bind(i64::from(decoration.width))
    .bind(i64::from(decoration.height))
    .bind(decoration.uploader_id.as_u64() as i64)
    .fetch_one(pool)
    .await?;
    Ok(map(row))
}

pub async fn delete(
    pool: &SqlitePool,
    id: Snowflake,
) -> sqlx::Result<Option<(StoredDecoration, Vec<UserId>)>> {
    let mut tx = begin_immediate(pool).await?;
    let row = sqlx::query_as::<_, DecorationRow>(&format!(
        "SELECT {COLUMNS} FROM decoration_assets WHERE id = ?"
    ))
    .bind(id.as_u64() as i64)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(row) = row else {
        tx.rollback().await?;
        return Ok(None);
    };
    let wearers = sqlx::query_as::<_, (i64,)>(
        "SELECT id FROM users WHERE custom_decoration_id = ? ORDER BY id",
    )
    .bind(id.as_u64() as i64)
    .fetch_all(&mut *tx)
    .await?;
    sqlx::query("DELETE FROM decoration_assets WHERE id = ?")
        .bind(id.as_u64() as i64)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(Some((
        map(row),
        wearers
            .into_iter()
            .map(|(id,)| UserId::from_u64(id as u64))
            .collect(),
    )))
}

pub async fn exists(pool: &SqlitePool, id: Snowflake) -> sqlx::Result<bool> {
    let (found,) =
        sqlx::query_as::<_, (i64,)>("SELECT EXISTS (SELECT 1 FROM decoration_assets WHERE id = ?)")
            .bind(id.as_u64() as i64)
            .fetch_one(pool)
            .await?;
    Ok(found != 0)
}

pub async fn kept_files(pool: &SqlitePool) -> sqlx::Result<HashSet<String>> {
    let rows = sqlx::query_as::<_, (String, String)>(
        "SELECT stored_name, still_name FROM decoration_assets",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .flat_map(|(stored, still)| [stored, still])
        .collect())
}
