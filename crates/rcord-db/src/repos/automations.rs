use super::applications::insert_bot_user;
use super::begin_immediate;
use rcord_proto::automation::{
    Automation, AutomationAction, StoredTrigger, TriggerKind, AUTOMATIONS_MAX,
};
use rcord_proto::ids::{AutomationId, GuildId, Snowflake, UserId};
use sqlx::{Sqlite, SqlitePool, Transaction};

type AutomationRow = (
    i64,
    i64,
    String,
    i64,
    String,
    String,
    String,
    Option<i64>,
    i64,
);

const COLUMNS: &str = "id, guild_id, name, enabled, trigger_kind, trigger_config_json,
     actions_json, created_by, created_at";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WriteOutcome {
    Written,
    Missing,
    LimitReached,
    CommandTaken,
}

#[derive(Clone, Copy, Debug)]
pub struct Identity<'a> {
    pub user_id: UserId,
    pub username: &'a str,
    pub display_name: &'a str,
}

fn snowflake(raw: i64) -> Snowflake {
    Snowflake::from_u64(raw as u64)
}

fn map_row(row: AutomationRow) -> Option<Automation> {
    let (id, guild_id, name, enabled, kind, config, actions, created_by, created_at) = row;
    let kind = TriggerKind::parse(&kind)?;
    let stored = serde_json::from_str::<StoredTrigger>(&config).ok()?;
    if stored.trigger.kind() != kind {
        return None;
    }
    Some(Automation {
        id: snowflake(id),
        guild_id: snowflake(guild_id),
        name,
        enabled: enabled != 0,
        trigger: stored.trigger,
        actions: serde_json::from_str::<Vec<AutomationAction>>(&actions).unwrap_or_default(),
        cooldown_secs: stored.cooldown_secs,
        created_by: created_by.map(snowflake),
        created_at,
    })
}

fn config_of(automation: &Automation) -> String {
    serde_json::to_string(&StoredTrigger {
        trigger: automation.trigger.clone(),
        cooldown_secs: automation.cooldown_secs,
    })
    .unwrap_or_else(|_| "{}".into())
}

fn actions_of(automation: &Automation) -> String {
    serde_json::to_string(&automation.actions).unwrap_or_else(|_| "[]".into())
}

pub async fn list(pool: &SqlitePool, guild_id: GuildId) -> sqlx::Result<Vec<Automation>> {
    let rows = sqlx::query_as::<_, AutomationRow>(&format!(
        "SELECT {COLUMNS} FROM guild_automations WHERE guild_id = ? ORDER BY created_at, id"
    ))
    .bind(guild_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().filter_map(map_row).collect())
}

pub async fn enabled(
    pool: &SqlitePool,
    guild_id: GuildId,
    kind: TriggerKind,
) -> sqlx::Result<Vec<Automation>> {
    let rows = sqlx::query_as::<_, AutomationRow>(&format!(
        "SELECT {COLUMNS} FROM guild_automations
         WHERE guild_id = ? AND trigger_kind = ? AND enabled = 1 ORDER BY created_at, id"
    ))
    .bind(guild_id.as_u64() as i64)
    .bind(kind.as_str())
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().filter_map(map_row).collect())
}

pub async fn get(
    pool: &SqlitePool,
    guild_id: GuildId,
    id: AutomationId,
) -> sqlx::Result<Option<Automation>> {
    let row = sqlx::query_as::<_, AutomationRow>(&format!(
        "SELECT {COLUMNS} FROM guild_automations WHERE guild_id = ? AND id = ?"
    ))
    .bind(guild_id.as_u64() as i64)
    .bind(id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.and_then(map_row))
}

pub async fn identity(pool: &SqlitePool, guild_id: GuildId) -> sqlx::Result<Option<UserId>> {
    let found: Option<i64> =
        sqlx::query_scalar("SELECT user_id FROM automation_identities WHERE guild_id = ?")
            .bind(guild_id.as_u64() as i64)
            .fetch_optional(pool)
            .await?;
    Ok(found.map(snowflake))
}

async fn command_taken(
    tx: &mut Transaction<'static, Sqlite>,
    automation: &Automation,
) -> sqlx::Result<bool> {
    let Some(name) = automation.trigger.command_name() else {
        return Ok(false);
    };
    let clash: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM guild_automations
         WHERE guild_id = ? AND trigger_kind = 'slash_command' AND id <> ?
           AND json_extract(trigger_config_json, '$.name') = ?
         LIMIT 1",
    )
    .bind(automation.guild_id.as_u64() as i64)
    .bind(automation.id.as_u64() as i64)
    .bind(name)
    .fetch_optional(&mut **tx)
    .await?;
    Ok(clash.is_some())
}

pub(crate) async fn ensure_identity_with(
    tx: &mut Transaction<'static, Sqlite>,
    guild_id: GuildId,
    identity: Identity<'_>,
) -> sqlx::Result<UserId> {
    let known: Option<i64> =
        sqlx::query_scalar("SELECT user_id FROM automation_identities WHERE guild_id = ?")
            .bind(guild_id.as_u64() as i64)
            .fetch_optional(&mut **tx)
            .await?;
    if let Some(known) = known {
        return Ok(snowflake(known));
    }
    insert_bot_user(
        tx,
        identity.user_id,
        identity.username,
        identity.display_name,
        None,
    )
    .await?;
    sqlx::query("INSERT INTO automation_identities (guild_id, user_id) VALUES (?, ?)")
        .bind(guild_id.as_u64() as i64)
        .bind(identity.user_id.as_u64() as i64)
        .execute(&mut **tx)
        .await?;
    Ok(identity.user_id)
}

pub async fn ensure_identity(
    pool: &SqlitePool,
    guild_id: GuildId,
    identity: Identity<'_>,
) -> sqlx::Result<UserId> {
    let mut tx = begin_immediate(pool).await?;
    let user_id = ensure_identity_with(&mut tx, guild_id, identity).await?;
    tx.commit().await?;
    Ok(user_id)
}

pub(crate) async fn insert_row(
    tx: &mut Transaction<'static, Sqlite>,
    automation: &Automation,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO guild_automations
             (id, guild_id, name, enabled, trigger_kind, trigger_config_json, actions_json,
              created_by, created_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(automation.id.as_u64() as i64)
    .bind(automation.guild_id.as_u64() as i64)
    .bind(&automation.name)
    .bind(i64::from(automation.enabled))
    .bind(automation.trigger.kind().as_str())
    .bind(config_of(automation))
    .bind(actions_of(automation))
    .bind(automation.created_by.map(|id| id.as_u64() as i64))
    .bind(automation.created_at)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub async fn insert(
    pool: &SqlitePool,
    automation: &Automation,
    identity: Identity<'_>,
) -> sqlx::Result<WriteOutcome> {
    let mut tx = begin_immediate(pool).await?;
    let held: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM guild_automations WHERE guild_id = ?")
        .bind(automation.guild_id.as_u64() as i64)
        .fetch_one(&mut *tx)
        .await?;
    if usize::try_from(held).unwrap_or(usize::MAX) >= AUTOMATIONS_MAX {
        tx.rollback().await?;
        return Ok(WriteOutcome::LimitReached);
    }
    if command_taken(&mut tx, automation).await? {
        tx.rollback().await?;
        return Ok(WriteOutcome::CommandTaken);
    }
    ensure_identity_with(&mut tx, automation.guild_id, identity).await?;
    insert_row(&mut tx, automation).await?;
    tx.commit().await?;
    Ok(WriteOutcome::Written)
}

pub async fn update(pool: &SqlitePool, automation: &Automation) -> sqlx::Result<WriteOutcome> {
    let mut tx = begin_immediate(pool).await?;
    if command_taken(&mut tx, automation).await? {
        tx.rollback().await?;
        return Ok(WriteOutcome::CommandTaken);
    }
    let changed = sqlx::query(
        "UPDATE guild_automations
         SET name = ?, enabled = ?, trigger_kind = ?, trigger_config_json = ?, actions_json = ?,
             created_by = ?
         WHERE id = ? AND guild_id = ?",
    )
    .bind(&automation.name)
    .bind(i64::from(automation.enabled))
    .bind(automation.trigger.kind().as_str())
    .bind(config_of(automation))
    .bind(actions_of(automation))
    .bind(automation.created_by.map(|id| id.as_u64() as i64))
    .bind(automation.id.as_u64() as i64)
    .bind(automation.guild_id.as_u64() as i64)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    tx.commit().await?;
    Ok(if changed == 1 {
        WriteOutcome::Written
    } else {
        WriteOutcome::Missing
    })
}

pub async fn delete(
    pool: &SqlitePool,
    guild_id: GuildId,
    id: AutomationId,
) -> sqlx::Result<Option<Automation>> {
    let found = get(pool, guild_id, id).await?;
    if found.is_some() {
        sqlx::query("DELETE FROM guild_automations WHERE id = ? AND guild_id = ?")
            .bind(id.as_u64() as i64)
            .bind(guild_id.as_u64() as i64)
            .execute(pool)
            .await?;
    }
    Ok(found)
}
