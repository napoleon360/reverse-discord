use super::{begin_immediate, id_list};
use rcord_proto::automod::{
    AutomodAction, AutomodAlert, AutomodRule, AutomodRuleId, AutomodTrigger,
    AutomodTriggerMetadata, RaidState, AUTOMOD_AI_RULES_MAX, AUTOMOD_RULES_MAX,
};
use rcord_proto::ids::{ChannelId, GuildId, MessageId, RoleId, UserId};
use rcord_proto::rest::Message;
use sqlx::SqlitePool;
use std::collections::HashMap;

type RuleRow = (
    i64,
    i64,
    String,
    i64,
    String,
    String,
    String,
    String,
    String,
    Option<i64>,
    Option<i64>,
    i64,
    i64,
);

type AlertRow = (
    i64,
    i64,
    String,
    String,
    i64,
    Option<String>,
    i64,
    Option<i64>,
    i64,
    Option<i64>,
    Option<String>,
    Option<i64>,
    i64,
);

const RULE_COLUMNS: &str = "id, guild_id, name, enabled, trigger_type, trigger_metadata_json,
     actions_json, exempt_roles_json, exempt_channels_json, creator_id, outside_ack, created_at,
     updated_at";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InsertOutcome {
    Created,
    LimitReached,
    AiLimitReached,
}

fn map_rule(row: RuleRow) -> Option<AutomodRule> {
    let (
        id,
        guild_id,
        name,
        enabled,
        trigger_type,
        metadata,
        actions,
        exempt_roles,
        exempt_channels,
        creator_id,
        outside_ack,
        created_at,
        updated_at,
    ) = row;
    Some(AutomodRule {
        id: AutomodRuleId::from_u64(id as u64),
        guild_id: GuildId::from_u64(guild_id as u64),
        name,
        enabled: enabled != 0,
        trigger_type: AutomodTrigger::parse(&trigger_type)?,
        trigger_metadata: serde_json::from_str::<AutomodTriggerMetadata>(&metadata)
            .unwrap_or_default(),
        actions: serde_json::from_str::<Vec<AutomodAction>>(&actions).unwrap_or_default(),
        exempt_role_ids: serde_json::from_str::<Vec<RoleId>>(&exempt_roles).unwrap_or_default(),
        exempt_channel_ids: serde_json::from_str::<Vec<ChannelId>>(&exempt_channels)
            .unwrap_or_default(),
        creator_id: creator_id.map(|id| UserId::from_u64(id as u64)),
        outside_ack,
        created_at,
        updated_at,
    })
}

pub async fn list(pool: &SqlitePool, guild_id: GuildId) -> sqlx::Result<Vec<AutomodRule>> {
    let rows = sqlx::query_as::<_, RuleRow>(&format!(
        "SELECT {RULE_COLUMNS} FROM automod_rules WHERE guild_id = ? ORDER BY id"
    ))
    .bind(guild_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().filter_map(map_rule).collect())
}

pub async fn enabled(pool: &SqlitePool, guild_id: GuildId) -> sqlx::Result<Vec<AutomodRule>> {
    Ok(list(pool, guild_id)
        .await?
        .into_iter()
        .filter(|rule| rule.enabled)
        .collect())
}

pub async fn get(
    pool: &SqlitePool,
    guild_id: GuildId,
    rule_id: AutomodRuleId,
) -> sqlx::Result<Option<AutomodRule>> {
    let row = sqlx::query_as::<_, RuleRow>(&format!(
        "SELECT {RULE_COLUMNS} FROM automod_rules WHERE guild_id = ? AND id = ?"
    ))
    .bind(guild_id.as_u64() as i64)
    .bind(rule_id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.and_then(map_rule))
}

pub async fn insert(pool: &SqlitePool, rule: &AutomodRule) -> sqlx::Result<InsertOutcome> {
    let mut tx = begin_immediate(pool).await?;
    let (count,) =
        sqlx::query_as::<_, (i64,)>("SELECT COUNT(*) FROM automod_rules WHERE guild_id = ?")
            .bind(rule.guild_id.as_u64() as i64)
            .fetch_one(&mut *tx)
            .await?;
    if count >= AUTOMOD_RULES_MAX {
        tx.rollback().await?;
        return Ok(InsertOutcome::LimitReached);
    }
    if rule.trigger_type.asks_an_ai() {
        let asking: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM automod_rules WHERE guild_id = ? AND trigger_type = ?",
        )
        .bind(rule.guild_id.as_u64() as i64)
        .bind(rule.trigger_type.as_str())
        .fetch_one(&mut *tx)
        .await?;
        if asking >= AUTOMOD_AI_RULES_MAX {
            tx.rollback().await?;
            return Ok(InsertOutcome::AiLimitReached);
        }
    }
    insert_row(&mut tx, rule).await?;
    tx.commit().await?;
    Ok(InsertOutcome::Created)
}

pub(crate) async fn insert_row(
    tx: &mut sqlx::Transaction<'static, sqlx::Sqlite>,
    rule: &AutomodRule,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO automod_rules
             (id, guild_id, name, enabled, trigger_type, trigger_metadata_json, actions_json,
              exempt_roles_json, exempt_channels_json, creator_id, outside_ack, created_at,
              updated_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(rule.id.as_u64() as i64)
    .bind(rule.guild_id.as_u64() as i64)
    .bind(&rule.name)
    .bind(i64::from(rule.enabled))
    .bind(rule.trigger_type.as_str())
    .bind(serde_json::to_string(&rule.trigger_metadata).unwrap_or_else(|_| "{}".into()))
    .bind(serde_json::to_string(&rule.actions).unwrap_or_else(|_| "[]".into()))
    .bind(serde_json::to_string(&rule.exempt_role_ids).unwrap_or_else(|_| "[]".into()))
    .bind(serde_json::to_string(&rule.exempt_channel_ids).unwrap_or_else(|_| "[]".into()))
    .bind(rule.creator_id.map(|id| id.as_u64() as i64))
    .bind(rule.outside_ack)
    .bind(rule.created_at)
    .bind(rule.updated_at)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub async fn update(pool: &SqlitePool, rule: &AutomodRule, read_at: i64) -> sqlx::Result<bool> {
    let updated = sqlx::query(
        "UPDATE automod_rules
         SET name = ?, enabled = ?, trigger_metadata_json = ?, actions_json = ?,
             exempt_roles_json = ?, exempt_channels_json = ?, updated_at = ?, creator_id = ?,
             outside_ack = ?
         WHERE id = ? AND guild_id = ? AND updated_at = ?",
    )
    .bind(&rule.name)
    .bind(i64::from(rule.enabled))
    .bind(serde_json::to_string(&rule.trigger_metadata).unwrap_or_else(|_| "{}".into()))
    .bind(serde_json::to_string(&rule.actions).unwrap_or_else(|_| "[]".into()))
    .bind(serde_json::to_string(&rule.exempt_role_ids).unwrap_or_else(|_| "[]".into()))
    .bind(serde_json::to_string(&rule.exempt_channel_ids).unwrap_or_else(|_| "[]".into()))
    .bind(rule.updated_at)
    .bind(rule.creator_id.map(|creator| creator.as_u64() as i64))
    .bind(rule.outside_ack)
    .bind(rule.id.as_u64() as i64)
    .bind(rule.guild_id.as_u64() as i64)
    .bind(read_at)
    .execute(pool)
    .await?;
    Ok(updated.rows_affected() == 1)
}

pub async fn delete(
    pool: &SqlitePool,
    guild_id: GuildId,
    rule_id: AutomodRuleId,
) -> sqlx::Result<Option<AutomodRule>> {
    let found = get(pool, guild_id, rule_id).await?;
    if found.is_some() {
        sqlx::query("DELETE FROM automod_rules WHERE id = ? AND guild_id = ?")
            .bind(rule_id.as_u64() as i64)
            .bind(guild_id.as_u64() as i64)
            .execute(pool)
            .await?;
    }
    Ok(found)
}

pub async fn guilds_asking_an_ai(pool: &SqlitePool) -> sqlx::Result<Vec<GuildId>> {
    let rows: Vec<i64> = sqlx::query_scalar(
        "SELECT DISTINCT guild_id FROM automod_rules WHERE trigger_type = 'ai_policy'",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|id| GuildId::from_u64(id as u64))
        .collect())
}

pub async fn false_positives(
    pool: &SqlitePool,
    rule_ids: &[AutomodRuleId],
) -> sqlx::Result<HashMap<AutomodRuleId, u32>> {
    let rows: Vec<(i64, i64)> = sqlx::query_as(
        "SELECT rule_id, COUNT(*) FROM automod_alerts
         WHERE false_positive = 1 AND rule_id IN (SELECT value FROM json_each(?))
         GROUP BY rule_id",
    )
    .bind(id_list(rule_ids))
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id, count)| {
            (
                AutomodRuleId::from_u64(id as u64),
                u32::try_from(count).unwrap_or(u32::MAX),
            )
        })
        .collect())
}

pub async fn review_alert(
    pool: &SqlitePool,
    message_id: MessageId,
    false_positive: bool,
) -> sqlx::Result<bool> {
    let changed = sqlx::query(
        "UPDATE automod_alerts SET false_positive = ?1
         WHERE message_id = ?2 AND trigger_type = 'ai_policy' AND false_positive <> ?1",
    )
    .bind(i64::from(false_positive))
    .bind(message_id.as_u64() as i64)
    .execute(pool)
    .await?;
    Ok(changed.rows_affected() == 1)
}

pub async fn record_alert(
    pool: &SqlitePool,
    message_id: MessageId,
    alert: &AutomodAlert,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT OR REPLACE INTO automod_alerts
             (message_id, rule_id, rule_name, trigger_type, channel_id, matched, blocked,
              timeout_secs, deleted, confidence, reason, source_message_id, false_positive)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(message_id.as_u64() as i64)
    .bind(alert.rule_id.as_u64() as i64)
    .bind(&alert.rule_name)
    .bind(alert.trigger_type.as_str())
    .bind(alert.channel_id.as_u64() as i64)
    .bind(&alert.matched)
    .bind(i64::from(alert.blocked))
    .bind(alert.timeout_secs.map(i64::from))
    .bind(i64::from(alert.deleted))
    .bind(alert.confidence.map(i64::from))
    .bind(&alert.reason)
    .bind(alert.message_id.map(|id| id.as_u64() as i64))
    .bind(i64::from(alert.false_positive))
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn alerts_for(
    pool: &SqlitePool,
    ids: &[MessageId],
) -> sqlx::Result<HashMap<MessageId, AutomodAlert>> {
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    let rows = sqlx::query_as::<_, AlertRow>(
        "SELECT message_id, rule_id, rule_name, trigger_type, channel_id, matched, blocked,
                timeout_secs, deleted, confidence, reason, source_message_id, false_positive
         FROM automod_alerts WHERE message_id IN (SELECT value FROM json_each(?))",
    )
    .bind(id_list(ids))
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .filter_map(
            |(
                message_id,
                rule_id,
                rule_name,
                trigger,
                channel_id,
                matched,
                blocked,
                timeout,
                deleted,
                confidence,
                reason,
                source,
                false_positive,
            )| {
                Some((
                    MessageId::from_u64(message_id as u64),
                    AutomodAlert {
                        rule_id: AutomodRuleId::from_u64(rule_id as u64),
                        rule_name,
                        trigger_type: AutomodTrigger::parse(&trigger)?,
                        channel_id: ChannelId::from_u64(channel_id as u64),
                        matched,
                        blocked: blocked != 0,
                        timeout_secs: timeout.and_then(|secs| u32::try_from(secs).ok()),
                        deleted: deleted != 0,
                        confidence: confidence.and_then(|share| u32::try_from(share).ok()),
                        reason,
                        message_id: source.map(|id| MessageId::from_u64(id as u64)),
                        false_positive: false_positive != 0,
                    },
                ))
            },
        )
        .collect())
}

pub async fn is_alert(pool: &SqlitePool, message_id: MessageId) -> sqlx::Result<bool> {
    let found = sqlx::query_as::<_, (i64,)>("SELECT 1 FROM automod_alerts WHERE message_id = ?")
        .bind(message_id.as_u64() as i64)
        .fetch_optional(pool)
        .await?;
    Ok(found.is_some())
}

pub async fn attach(pool: &SqlitePool, listed: &mut [Message]) -> sqlx::Result<()> {
    let ids: Vec<MessageId> = listed.iter().map(|message| message.id).collect();
    let mut alerts = alerts_for(pool, &ids).await?;
    for message in listed.iter_mut() {
        message.automod = alerts.remove(&message.id).map(Box::new);
    }
    Ok(())
}

type RaidRow = (Option<i64>, i64, i64, i64, i64, i32, i32);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lockdown {
    pub rule_id: Option<AutomodRuleId>,
    pub started_at: i64,
    pub since: i64,
    pub until: i64,
    pub joins: u32,
    pub pause_invites: bool,
    pub hold_newcomers: bool,
}

impl Lockdown {
    pub fn active(&self, now: i64) -> bool {
        self.until > now
    }

    pub fn view(&self, guild_id: GuildId, now: i64) -> RaidState {
        if !self.active(now) {
            return RaidState::idle(guild_id);
        }
        RaidState {
            guild_id,
            active: true,
            rule_id: self.rule_id,
            started_at: Some(self.started_at),
            until: Some(self.until),
            joins: self.joins,
            pause_invites: self.pause_invites,
            hold_newcomers: self.hold_newcomers,
        }
    }
}

pub async fn lockdown(pool: &SqlitePool, guild_id: GuildId) -> sqlx::Result<Option<Lockdown>> {
    let row = sqlx::query_as::<_, RaidRow>(
        "SELECT rule_id, started_at, since, until, joins, pause_invites, hold_newcomers
         FROM guild_raid_states WHERE guild_id = ?",
    )
    .bind(guild_id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(
        |(rule_id, started_at, since, until, joins, pause_invites, hold_newcomers)| Lockdown {
            rule_id: rule_id.map(|id| AutomodRuleId::from_u64(id as u64)),
            started_at,
            since,
            until,
            joins: u32::try_from(joins).unwrap_or(u32::MAX),
            pause_invites: pause_invites != 0,
            hold_newcomers: hold_newcomers != 0,
        },
    ))
}

pub async fn start_lockdown(
    pool: &SqlitePool,
    guild_id: GuildId,
    lockdown: &Lockdown,
    now: i64,
) -> sqlx::Result<bool> {
    let changed = sqlx::query(
        "INSERT INTO guild_raid_states
             (guild_id, rule_id, started_at, since, until, joins, pause_invites, hold_newcomers)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT (guild_id) DO UPDATE SET
             rule_id = excluded.rule_id,
             started_at = excluded.started_at,
             since = excluded.since,
             until = excluded.until,
             joins = excluded.joins,
             pause_invites = excluded.pause_invites,
             hold_newcomers = excluded.hold_newcomers
         WHERE guild_raid_states.until <= ?",
    )
    .bind(guild_id.as_u64() as i64)
    .bind(lockdown.rule_id.map(|id| id.as_u64() as i64))
    .bind(lockdown.started_at)
    .bind(lockdown.since)
    .bind(lockdown.until)
    .bind(i64::from(lockdown.joins))
    .bind(i32::from(lockdown.pause_invites))
    .bind(i32::from(lockdown.hold_newcomers))
    .bind(now)
    .execute(pool)
    .await?
    .rows_affected();
    Ok(changed == 1)
}

pub async fn count_lockdown_join(
    pool: &SqlitePool,
    guild_id: GuildId,
    now: i64,
) -> sqlx::Result<()> {
    sqlx::query("UPDATE guild_raid_states SET joins = joins + 1 WHERE guild_id = ? AND until > ?")
        .bind(guild_id.as_u64() as i64)
        .bind(now)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn lift_lockdown(pool: &SqlitePool, guild_id: GuildId, now: i64) -> sqlx::Result<bool> {
    let changed = sqlx::query(
        "UPDATE guild_raid_states SET until = MAX(started_at, ?) WHERE guild_id = ? AND until > ?",
    )
    .bind(now)
    .bind(guild_id.as_u64() as i64)
    .bind(now)
    .execute(pool)
    .await?
    .rows_affected();
    Ok(changed == 1)
}

pub async fn invites_paused(pool: &SqlitePool, guild_id: GuildId, now: i64) -> sqlx::Result<bool> {
    let paused: Option<i64> = sqlx::query_scalar(
        "SELECT 1 FROM guild_raid_states WHERE guild_id = ? AND pause_invites = 1 AND until > ?",
    )
    .bind(guild_id.as_u64() as i64)
    .bind(now)
    .fetch_optional(pool)
    .await?;
    Ok(paused.is_some())
}

pub async fn prune_lockdowns(pool: &SqlitePool, now: i64) -> sqlx::Result<u64> {
    Ok(
        sqlx::query("DELETE FROM guild_raid_states WHERE until <= ?")
            .bind(now.saturating_sub(86_400))
            .execute(pool)
            .await?
            .rows_affected(),
    )
}
