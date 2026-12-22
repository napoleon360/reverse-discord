use rcord_proto::e2ee_devices::E2EE_PREKEY_ID_MAX;
use rcord_proto::ids::UserId;
use sqlx::SqlitePool;
use std::collections::HashSet;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredDeviceList {
    pub version: u64,
    pub payload: String,
    pub signature: String,
    pub updated_at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredDevice {
    pub device_id: String,
    pub public_key_jwk: String,
    pub added_at: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListOutcome {
    Stored,
    Unchanged,
    Stale,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewSignedPrekey<'a> {
    pub prekey_id: u32,
    pub public_key_jwk: &'a str,
    pub signature: &'a str,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewOneTimePrekey<'a> {
    pub prekey_id: u32,
    pub public_key_jwk: &'a str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stock {
    pub signed_prekey_id: Option<u32>,
    pub signed_prekey_created_at: Option<i64>,
    pub one_time_prekeys: u32,
    pub one_time_high: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrekeyRefusal {
    NotListed,
    StockFull,
    IdTaken,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClaimedPrekey {
    pub prekey_id: u32,
    pub public_key_jwk: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClaimedBundle {
    pub device_id: String,
    pub device_key_jwk: String,
    pub signed_prekey_id: u32,
    pub signed_prekey_jwk: String,
    pub signed_prekey_signature: String,
    pub one_time: Option<ClaimedPrekey>,
    pub remaining: u32,
}

pub const ONE_TIME_STOCK_MAX: u32 = 100;

fn raw(user_id: UserId) -> i64 {
    user_id.as_u64() as i64
}

pub async fn device_list(
    pool: &SqlitePool,
    user_id: UserId,
) -> sqlx::Result<Option<StoredDeviceList>> {
    let row = sqlx::query_as::<_, (i64, String, String, i64)>(
        "SELECT version, payload, signature, updated_at FROM e2ee_device_lists WHERE user_id = ?",
    )
    .bind(raw(user_id))
    .fetch_optional(pool)
    .await?;
    Ok(row.map(
        |(version, payload, signature, updated_at)| StoredDeviceList {
            version: version as u64,
            payload,
            signature,
            updated_at,
        },
    ))
}

pub async fn devices(pool: &SqlitePool, user_id: UserId) -> sqlx::Result<Vec<StoredDevice>> {
    let rows = sqlx::query_as::<_, (String, String, i64)>(
        "SELECT device_id, public_key_jwk, added_at FROM e2ee_devices WHERE user_id = ? ORDER BY added_at, device_id",
    )
    .bind(raw(user_id))
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(device_id, public_key_jwk, added_at)| StoredDevice {
            device_id,
            public_key_jwk,
            added_at,
        })
        .collect())
}

pub async fn has_device(pool: &SqlitePool, user_id: UserId, device_id: &str) -> sqlx::Result<bool> {
    let found = sqlx::query_as::<_, (i64,)>(
        "SELECT 1 FROM e2ee_devices WHERE user_id = ? AND device_id = ?",
    )
    .bind(raw(user_id))
    .bind(device_id)
    .fetch_optional(pool)
    .await?;
    Ok(found.is_some())
}

pub async fn publish_list(
    pool: &SqlitePool,
    user_id: UserId,
    list: &StoredDeviceList,
    listed: &[StoredDevice],
) -> sqlx::Result<ListOutcome> {
    let mut tx = super::begin_immediate(pool).await?;
    let current = sqlx::query_as::<_, (i64, String, String)>(
        "SELECT version, payload, signature FROM e2ee_device_lists WHERE user_id = ?",
    )
    .bind(raw(user_id))
    .fetch_optional(&mut *tx)
    .await?;
    if let Some((version, payload, signature)) = current {
        if payload == list.payload && signature == list.signature {
            tx.rollback().await?;
            return Ok(ListOutcome::Unchanged);
        }
        if list.version <= version as u64 {
            tx.rollback().await?;
            return Ok(ListOutcome::Stale);
        }
    }
    sqlx::query(
        "INSERT INTO e2ee_device_lists (user_id, version, payload, signature, updated_at) VALUES (?, ?, ?, ?, ?)
         ON CONFLICT (user_id) DO UPDATE SET version = excluded.version, payload = excluded.payload,
                                             signature = excluded.signature, updated_at = excluded.updated_at",
    )
    .bind(raw(user_id))
    .bind(list.version as i64)
    .bind(&list.payload)
    .bind(&list.signature)
    .bind(list.updated_at)
    .execute(&mut *tx)
    .await?;
    let kept: Vec<&str> = listed
        .iter()
        .map(|device| device.device_id.as_str())
        .collect();
    let stored =
        sqlx::query_as::<_, (String,)>("SELECT device_id FROM e2ee_devices WHERE user_id = ?")
            .bind(raw(user_id))
            .fetch_all(&mut *tx)
            .await?;
    for (device_id,) in stored {
        if !kept.contains(&device_id.as_str()) {
            sqlx::query("DELETE FROM e2ee_devices WHERE user_id = ? AND device_id = ?")
                .bind(raw(user_id))
                .bind(&device_id)
                .execute(&mut *tx)
                .await?;
        }
    }
    for device in listed {
        sqlx::query(
            "INSERT INTO e2ee_devices (user_id, device_id, public_key_jwk, added_at) VALUES (?, ?, ?, ?)
             ON CONFLICT (user_id, device_id) DO NOTHING",
        )
        .bind(raw(user_id))
        .bind(&device.device_id)
        .bind(&device.public_key_jwk)
        .bind(device.added_at)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(ListOutcome::Stored)
}

async fn stock_in(
    tx: &mut sqlx::Transaction<'static, sqlx::Sqlite>,
    user_id: UserId,
    device_id: &str,
) -> sqlx::Result<Option<Stock>> {
    let device = sqlx::query_as::<_, (i64,)>(
        "SELECT one_time_high FROM e2ee_devices WHERE user_id = ? AND device_id = ?",
    )
    .bind(raw(user_id))
    .bind(device_id)
    .fetch_optional(&mut **tx)
    .await?;
    let Some((high,)) = device else {
        return Ok(None);
    };
    let signed = sqlx::query_as::<_, (i64, i64)>(
        "SELECT prekey_id, created_at FROM e2ee_signed_prekeys WHERE user_id = ? AND device_id = ?",
    )
    .bind(raw(user_id))
    .bind(device_id)
    .fetch_optional(&mut **tx)
    .await?;
    let (count,) = sqlx::query_as::<_, (i64,)>(
        "SELECT COUNT(*) FROM e2ee_one_time_prekeys WHERE user_id = ? AND device_id = ?",
    )
    .bind(raw(user_id))
    .bind(device_id)
    .fetch_one(&mut **tx)
    .await?;
    Ok(Some(Stock {
        signed_prekey_id: signed.map(|(id, _)| id as u32),
        signed_prekey_created_at: signed.map(|(_, created_at)| created_at),
        one_time_prekeys: count as u32,
        one_time_high: high as u32,
    }))
}

pub async fn stock(
    pool: &SqlitePool,
    user_id: UserId,
    device_id: &str,
) -> sqlx::Result<Option<Stock>> {
    let mut tx = pool.begin().await?;
    let stock = stock_in(&mut tx, user_id, device_id).await?;
    tx.rollback().await?;
    Ok(stock)
}

async fn stocked_ids(
    tx: &mut sqlx::Transaction<'static, sqlx::Sqlite>,
    user_id: UserId,
    device_id: &str,
) -> sqlx::Result<HashSet<u32>> {
    let rows = sqlx::query_as::<_, (i64,)>(
        "SELECT prekey_id FROM e2ee_one_time_prekeys WHERE user_id = ? AND device_id = ?",
    )
    .bind(raw(user_id))
    .bind(device_id)
    .fetch_all(&mut **tx)
    .await?;
    Ok(rows.into_iter().map(|(id,)| id as u32).collect())
}

fn high_after_ordered(high: u32, one_time: &[NewOneTimePrekey<'_>]) -> Option<u32> {
    one_time.iter().try_fold(high, |last, prekey| {
        (prekey.prekey_id > last).then_some(prekey.prekey_id)
    })
}

fn high_after_unordered(
    high: u32,
    known: u32,
    mut stocked: HashSet<u32>,
    one_time: &[NewOneTimePrekey<'_>],
) -> Option<u32> {
    if known != high || high >= E2EE_PREKEY_ID_MAX {
        return None;
    }
    one_time.iter().try_fold(high + 1, |top, prekey| {
        stocked
            .insert(prekey.prekey_id)
            .then_some(top.max(prekey.prekey_id))
    })
}

pub async fn publish_prekeys(
    pool: &SqlitePool,
    user_id: UserId,
    device_id: &str,
    signed: Option<&NewSignedPrekey<'_>>,
    one_time: &[NewOneTimePrekey<'_>],
    after: Option<u32>,
    now: i64,
) -> sqlx::Result<Result<Stock, PrekeyRefusal>> {
    let mut tx = super::begin_immediate(pool).await?;
    let Some(before) = stock_in(&mut tx, user_id, device_id).await? else {
        tx.rollback().await?;
        return Ok(Err(PrekeyRefusal::NotListed));
    };
    if before.one_time_prekeys as usize + one_time.len() > ONE_TIME_STOCK_MAX as usize {
        tx.rollback().await?;
        return Ok(Err(PrekeyRefusal::StockFull));
    }
    let accepted = match after {
        Some(known) if !one_time.is_empty() => {
            let stocked = stocked_ids(&mut tx, user_id, device_id).await?;
            high_after_unordered(before.one_time_high, known, stocked, one_time)
        }
        _ => high_after_ordered(before.one_time_high, one_time),
    };
    let Some(high) = accepted else {
        tx.rollback().await?;
        return Ok(Err(PrekeyRefusal::IdTaken));
    };
    if let Some(prekey) = signed {
        sqlx::query(
            "INSERT INTO e2ee_signed_prekeys (user_id, device_id, prekey_id, public_key_jwk, signature, created_at)
             VALUES (?, ?, ?, ?, ?, ?)
             ON CONFLICT (user_id, device_id) DO UPDATE SET prekey_id = excluded.prekey_id,
                 public_key_jwk = excluded.public_key_jwk, signature = excluded.signature,
                 created_at = excluded.created_at",
        )
        .bind(raw(user_id))
        .bind(device_id)
        .bind(i64::from(prekey.prekey_id))
        .bind(prekey.public_key_jwk)
        .bind(prekey.signature)
        .bind(now)
        .execute(&mut *tx)
        .await?;
    }
    for prekey in one_time {
        sqlx::query(
            "INSERT INTO e2ee_one_time_prekeys (user_id, device_id, prekey_id, public_key_jwk) VALUES (?, ?, ?, ?)",
        )
        .bind(raw(user_id))
        .bind(device_id)
        .bind(i64::from(prekey.prekey_id))
        .bind(prekey.public_key_jwk)
        .execute(&mut *tx)
        .await?;
    }
    sqlx::query("UPDATE e2ee_devices SET one_time_high = ? WHERE user_id = ? AND device_id = ?")
        .bind(i64::from(high))
        .bind(raw(user_id))
        .bind(device_id)
        .execute(&mut *tx)
        .await?;
    let after = stock_in(&mut tx, user_id, device_id).await?;
    tx.commit().await?;
    Ok(after.ok_or(PrekeyRefusal::NotListed))
}

pub async fn claim_bundles(
    pool: &SqlitePool,
    user_id: UserId,
    device_ids: &[String],
) -> sqlx::Result<(Vec<ClaimedBundle>, Vec<String>)> {
    let mut tx = super::begin_immediate(pool).await?;
    let mut bundles = Vec::new();
    let mut missing = Vec::new();
    for device_id in device_ids {
        let found = sqlx::query_as::<_, (String, i64, String, String)>(
            "SELECT d.public_key_jwk, s.prekey_id, s.public_key_jwk, s.signature
             FROM e2ee_devices d
             JOIN e2ee_signed_prekeys s ON s.user_id = d.user_id AND s.device_id = d.device_id
             WHERE d.user_id = ? AND d.device_id = ?",
        )
        .bind(raw(user_id))
        .bind(device_id)
        .fetch_optional(&mut *tx)
        .await?;
        let Some((device_key_jwk, signed_prekey_id, signed_prekey_jwk, signed_prekey_signature)) =
            found
        else {
            missing.push(device_id.clone());
            continue;
        };
        let taken = sqlx::query_as::<_, (i64, String)>(
            "SELECT prekey_id, public_key_jwk FROM e2ee_one_time_prekeys
             WHERE user_id = ? AND device_id = ? ORDER BY RANDOM() LIMIT 1",
        )
        .bind(raw(user_id))
        .bind(device_id)
        .fetch_optional(&mut *tx)
        .await?;
        if let Some((prekey_id, _)) = &taken {
            sqlx::query(
                "DELETE FROM e2ee_one_time_prekeys WHERE user_id = ? AND device_id = ? AND prekey_id = ?",
            )
            .bind(raw(user_id))
            .bind(device_id)
            .bind(prekey_id)
            .execute(&mut *tx)
            .await?;
        }
        let (remaining,) = sqlx::query_as::<_, (i64,)>(
            "SELECT COUNT(*) FROM e2ee_one_time_prekeys WHERE user_id = ? AND device_id = ?",
        )
        .bind(raw(user_id))
        .bind(device_id)
        .fetch_one(&mut *tx)
        .await?;
        bundles.push(ClaimedBundle {
            device_id: device_id.clone(),
            device_key_jwk,
            signed_prekey_id: signed_prekey_id as u32,
            signed_prekey_jwk,
            signed_prekey_signature,
            one_time: taken.map(|(prekey_id, public_key_jwk)| ClaimedPrekey {
                prekey_id: prekey_id as u32,
                public_key_jwk,
            }),
            remaining: remaining as u32,
        });
    }
    tx.commit().await?;
    Ok((bundles, missing))
}
