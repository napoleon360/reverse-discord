use rcord_proto::activity::GameResult;
use rcord_proto::ids::{ChannelId, GuildId, Snowflake};
use serde_json::Value;
use sqlx::SqlitePool;

type ResultRow = (i64, i64, String, i64, Option<i64>, String, i64);

fn id_of(raw: i64) -> Snowflake {
    Snowflake::from_u64(u64::try_from(raw).unwrap_or_default())
}

fn map_result(row: ResultRow) -> GameResult {
    let (id, session_id, activity_id, channel_id, guild_id, summary, created_at) = row;
    GameResult {
        result_id: id_of(id),
        session_id: id_of(session_id),
        activity_id,
        channel_id: ChannelId::from_u64(u64::try_from(channel_id).unwrap_or_default()),
        guild_id: guild_id.map(|raw| GuildId::from_u64(u64::try_from(raw).unwrap_or_default())),
        summary: serde_json::from_str(&summary).unwrap_or(Value::Null),
        created_at,
    }
}

fn raw(id: Snowflake) -> i64 {
    i64::try_from(id.as_u64()).unwrap_or(i64::MAX)
}

pub async fn insert(pool: &SqlitePool, result: &GameResult) -> sqlx::Result<()> {
    let summary = serde_json::to_string(&result.summary)
        .map_err(|error| sqlx::Error::Encode(Box::new(error)))?;
    sqlx::query(
        "INSERT INTO activity_results (id, session_id, activity_id, channel_id, guild_id, summary, created_at)
         VALUES (?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(raw(result.result_id))
    .bind(raw(result.session_id))
    .bind(&result.activity_id)
    .bind(raw(result.channel_id))
    .bind(result.guild_id.map(raw))
    .bind(summary)
    .bind(result.created_at)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn get(pool: &SqlitePool, result_id: Snowflake) -> sqlx::Result<Option<GameResult>> {
    let row = sqlx::query_as::<_, ResultRow>(
        "SELECT id, session_id, activity_id, channel_id, guild_id, summary, created_at
         FROM activity_results WHERE id = ?",
    )
    .bind(raw(result_id))
    .fetch_optional(pool)
    .await?;
    Ok(row.map(map_result))
}

pub async fn latest_for_session(
    pool: &SqlitePool,
    session_id: Snowflake,
    activity_id: &str,
    match_no: Option<u32>,
) -> sqlx::Result<Option<GameResult>> {
    let row = sqlx::query_as::<_, ResultRow>(
        "SELECT id, session_id, activity_id, channel_id, guild_id, summary, created_at
         FROM activity_results WHERE session_id = ?1 AND activity_id = ?2
           AND (?3 IS NULL OR json_extract(summary, '$.match') = ?3)
         ORDER BY id DESC LIMIT 1",
    )
    .bind(raw(session_id))
    .bind(activity_id)
    .bind(match_no.map(i64::from))
    .fetch_optional(pool)
    .await?;
    Ok(row.map(map_result))
}
