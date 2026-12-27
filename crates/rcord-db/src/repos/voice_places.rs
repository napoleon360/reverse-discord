use rcord_proto::ids::{ChannelId, GuildId, SessionId, UserId};
use rcord_proto::voice::VoiceTarget;
use sqlx::sqlite::SqliteConnectOptions;
use sqlx::{ConnectOptions, Connection, SqlitePool};
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeptPlace {
    pub session_id: SessionId,
    pub target: VoiceTarget,
    pub answered: bool,
}

type PlaceRow = (i64, i64, Option<i64>, Option<i64>, Option<i64>, i32);

fn place(
    (user_id, session_id, guild_id, channel_id, dm_id, answered): PlaceRow,
) -> Option<(UserId, KeptPlace)> {
    let target = match (guild_id, channel_id, dm_id) {
        (Some(guild_id), Some(channel_id), None) => VoiceTarget::Guild {
            guild_id: GuildId::from_u64(guild_id as u64),
            channel_id: ChannelId::from_u64(channel_id as u64),
        },
        (None, None, Some(dm_id)) => VoiceTarget::Dm(ChannelId::from_u64(dm_id as u64)),
        _ => return None,
    };
    let kept = KeptPlace {
        session_id: SessionId::from_u64(session_id as u64),
        target,
        answered: answered != 0,
    };
    Some((UserId::from_u64(user_id as u64), kept))
}

pub async fn all(pool: &SqlitePool) -> sqlx::Result<Vec<(UserId, KeptPlace)>> {
    let rows = sqlx::query_as::<_, PlaceRow>(
        "SELECT p.user_id, p.session_id, c.guild_id, p.channel_id, p.dm_id, p.answered
         FROM voice_places p LEFT JOIN channels c ON c.id = p.channel_id
         ORDER BY p.user_id",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().filter_map(place).collect())
}

pub async fn store(pool: &SqlitePool, changes: &[(UserId, Option<KeptPlace>)]) -> sqlx::Result<()> {
    let mut tx = super::begin_immediate(pool).await?;
    for (user_id, kept) in changes {
        let user_id = user_id.as_u64() as i64;
        sqlx::query("DELETE FROM voice_places WHERE user_id = ?1")
            .bind(user_id)
            .execute(&mut *tx)
            .await?;
        let Some(kept) = kept else {
            continue;
        };
        let place = kept.target.channel_id().as_u64() as i64;
        let (channel_id, dm_id) = match kept.target {
            VoiceTarget::Guild { .. } => (Some(place), None),
            VoiceTarget::Dm(_) => (None, Some(place)),
        };
        sqlx::query(
            "INSERT INTO voice_places (user_id, session_id, channel_id, dm_id, answered)
             SELECT s.user_id, s.id, ?3, ?4, ?5 FROM sessions s
             JOIN users u ON u.id = s.user_id AND u.deleted_at IS NULL
             WHERE s.id = ?2 AND s.user_id = ?1 AND s.revoked = 0
               AND (EXISTS (SELECT 1 FROM channels WHERE id = ?3)
                 OR EXISTS (SELECT 1 FROM dm_channels WHERE id = ?4))",
        )
        .bind(user_id)
        .bind(kept.session_id.as_u64() as i64)
        .bind(channel_id)
        .bind(dm_id)
        .bind(i32::from(kept.answered))
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await
}

pub async fn forget_in(database: &Path) -> sqlx::Result<u64> {
    let mut connection = SqliteConnectOptions::new()
        .filename(database)
        .create_if_missing(false)
        .connect()
        .await?;
    let (kept,) = sqlx::query_as::<_, (bool,)>(
        "SELECT EXISTS (SELECT 1 FROM sqlite_schema WHERE type = 'table' AND name = 'voice_places')",
    )
    .fetch_one(&mut connection)
    .await?;
    let mut forgotten = 0;
    if kept {
        forgotten = sqlx::query("DELETE FROM voice_places")
            .execute(&mut connection)
            .await?
            .rows_affected();
    }
    connection.close().await?;
    Ok(forgotten)
}
