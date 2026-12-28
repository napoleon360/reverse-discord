use super::begin_immediate;
use rcord_proto::ids::{ChannelId, GuildId, RoleId, UserId};
use rcord_proto::onboarding::{GuildOnboarding, OnboardingPrompt};
use rcord_proto::Permissions;
use sqlx::SqlitePool;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StoredOnboarding {
    pub enabled: bool,
    pub prompts: Vec<OnboardingPrompt>,
    pub default_channel_ids: Vec<ChannelId>,
    pub editor_id: Option<UserId>,
    pub updated_at: i64,
}

impl StoredOnboarding {
    pub fn view(&self, guild_id: GuildId) -> GuildOnboarding {
        GuildOnboarding {
            guild_id,
            enabled: self.enabled,
            prompts: self.prompts.clone(),
            default_channel_ids: self.default_channel_ids.clone(),
            updated_at: Some(self.updated_at),
            ..GuildOnboarding::default()
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StoredAnswers {
    pub option_ids: Vec<String>,
    pub granted_role_ids: Vec<RoleId>,
    pub completed_at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExportedAnswers {
    pub guild_id: GuildId,
    pub option_ids: Vec<String>,
    pub completed_at: i64,
}

type OnboardingRow = (i32, String, String, Option<i64>, i64);

fn prompts_of(raw: &str) -> Vec<OnboardingPrompt> {
    serde_json::from_str(raw).unwrap_or_default()
}

fn ids_of(raw: &str) -> Vec<rcord_proto::ids::Snowflake> {
    serde_json::from_str(raw).unwrap_or_default()
}

fn names_of(raw: &str) -> Vec<String> {
    serde_json::from_str(raw).unwrap_or_default()
}

fn prompts_json(prompts: &[OnboardingPrompt]) -> String {
    serde_json::to_string(prompts).unwrap_or_else(|_| "[]".into())
}

fn ids_json(ids: &[rcord_proto::ids::Snowflake]) -> String {
    serde_json::to_string(ids).unwrap_or_else(|_| "[]".into())
}

fn names_json(names: &[String]) -> String {
    serde_json::to_string(names).unwrap_or_else(|_| "[]".into())
}

pub async fn get(pool: &SqlitePool, guild_id: GuildId) -> sqlx::Result<Option<StoredOnboarding>> {
    let row = sqlx::query_as::<_, OnboardingRow>(
        "SELECT enabled, prompts_json, default_channels_json, editor_id, updated_at
         FROM guild_onboarding WHERE guild_id = ?",
    )
    .bind(guild_id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(
        |(enabled, prompts, defaults, editor_id, updated_at)| StoredOnboarding {
            enabled: enabled != 0,
            prompts: prompts_of(&prompts),
            default_channel_ids: ids_of(&defaults),
            editor_id: editor_id.map(|id| UserId::from_u64(id as u64)),
            updated_at,
        },
    ))
}

pub async fn save(
    pool: &SqlitePool,
    guild_id: GuildId,
    stored: &StoredOnboarding,
    read: Option<i64>,
) -> sqlx::Result<bool> {
    let mut tx = begin_immediate(pool).await?;
    let current =
        sqlx::query_scalar::<_, i64>("SELECT updated_at FROM guild_onboarding WHERE guild_id = ?")
            .bind(guild_id.as_u64() as i64)
            .fetch_optional(&mut *tx)
            .await?;
    if current != read {
        tx.rollback().await?;
        return Ok(false);
    }
    sqlx::query(
        "INSERT INTO guild_onboarding (guild_id, enabled, prompts_json, default_channels_json, editor_id, updated_at)
         VALUES (?, ?, ?, ?, ?, ?)
         ON CONFLICT (guild_id) DO UPDATE SET
             enabled = excluded.enabled,
             prompts_json = excluded.prompts_json,
             default_channels_json = excluded.default_channels_json,
             editor_id = excluded.editor_id,
             updated_at = excluded.updated_at",
    )
    .bind(guild_id.as_u64() as i64)
    .bind(i32::from(stored.enabled))
    .bind(prompts_json(&stored.prompts))
    .bind(ids_json(&stored.default_channel_ids))
    .bind(stored.editor_id.map(|id| id.as_u64() as i64))
    .bind(stored.updated_at)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(true)
}

pub async fn answers(
    pool: &SqlitePool,
    guild_id: GuildId,
    user_id: UserId,
) -> sqlx::Result<Option<StoredAnswers>> {
    let row = sqlx::query_as::<_, (String, String, i64)>(
        "SELECT option_ids_json, granted_roles_json, completed_at
         FROM guild_onboarding_answers WHERE guild_id = ? AND user_id = ?",
    )
    .bind(guild_id.as_u64() as i64)
    .bind(user_id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|(options, granted, completed_at)| StoredAnswers {
        option_ids: names_of(&options),
        granted_role_ids: ids_of(&granted),
        completed_at,
    }))
}

pub async fn save_answers(
    pool: &SqlitePool,
    guild_id: GuildId,
    user_id: UserId,
    answers: &StoredAnswers,
) -> sqlx::Result<bool> {
    let saved = sqlx::query(
        "INSERT INTO guild_onboarding_answers (guild_id, user_id, option_ids_json, granted_roles_json, completed_at)
         SELECT ?, ?, ?, ?, ?
         WHERE EXISTS (SELECT 1 FROM guild_members WHERE guild_id = ? AND user_id = ?)
         ON CONFLICT (guild_id, user_id) DO UPDATE SET
             option_ids_json = excluded.option_ids_json,
             granted_roles_json = excluded.granted_roles_json,
             completed_at = excluded.completed_at",
    )
    .bind(guild_id.as_u64() as i64)
    .bind(user_id.as_u64() as i64)
    .bind(names_json(&answers.option_ids))
    .bind(ids_json(&answers.granted_role_ids))
    .bind(answers.completed_at)
    .bind(guild_id.as_u64() as i64)
    .bind(user_id.as_u64() as i64)
    .execute(pool)
    .await?;
    Ok(saved.rows_affected() == 1)
}

pub async fn role_channel_grants(
    pool: &SqlitePool,
    guild_id: GuildId,
    role_id: RoleId,
) -> sqlx::Result<Permissions> {
    let rows: Vec<i64> = sqlx::query_scalar(
        "SELECT o.allow_bits FROM channel_overwrites o
         JOIN channels c ON c.id = o.channel_id
         WHERE c.guild_id = ? AND o.target_kind = 'role' AND o.target_id = ?",
    )
    .bind(guild_id.as_u64() as i64)
    .bind(role_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().fold(Permissions::empty(), |acc, bits| {
        acc | Permissions::from_bits_truncate(bits as u64)
    }))
}

pub async fn exported(pool: &SqlitePool, user_id: UserId) -> sqlx::Result<Vec<ExportedAnswers>> {
    let rows = sqlx::query_as::<_, (i64, String, i64)>(
        "SELECT guild_id, option_ids_json, completed_at
         FROM guild_onboarding_answers WHERE user_id = ? ORDER BY guild_id",
    )
    .bind(user_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(guild_id, options, completed_at)| ExportedAnswers {
            guild_id: GuildId::from_u64(guild_id as u64),
            option_ids: names_of(&options),
            completed_at,
        })
        .collect())
}
