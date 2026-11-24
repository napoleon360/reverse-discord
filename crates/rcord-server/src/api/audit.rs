use super::guilds::require_permission;
use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::gateway::dispatcher::GatewayEvent;
use crate::state::AppState;
use axum::extract::{Path, Query, State};
use axum::Json;
use rcord_db::repos::{guilds, moderation};
use rcord_proto::ids::{GuildId, Snowflake, UserId};
use rcord_proto::moderation::{
    AuditActionType, AuditLogEntry, AuditLogPage, AuditLogQuery, AUDIT_LOG_ENTRY_CREATE,
    REASON_MAX_CHARS,
};
use rcord_proto::Permissions;

pub(super) fn validated_reason(raw: Option<String>) -> AppResult<Option<String>> {
    let Some(raw) = raw else {
        return Ok(None);
    };
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    let printable = trimmed.chars().all(|c| !c.is_control() || c == '\n');
    if trimmed.chars().count() > REASON_MAX_CHARS || !printable {
        return Err(AppError::BadRequest(format!(
            "reason must contain at most {REASON_MAX_CHARS} printable characters"
        )));
    }
    Ok(Some(trimmed.to_string()))
}

pub(super) struct Audit {
    guild_id: GuildId,
    actor_id: Option<UserId>,
    action: AuditActionType,
    target_id: Option<Snowflake>,
    changes: Option<serde_json::Value>,
    reason: Option<String>,
}

impl Audit {
    pub fn new(guild_id: GuildId, actor_id: UserId, action: AuditActionType) -> Self {
        Self {
            guild_id,
            actor_id: Some(actor_id),
            action,
            target_id: None,
            changes: None,
            reason: None,
        }
    }

    pub fn system(guild_id: GuildId, action: AuditActionType) -> Self {
        Self {
            guild_id,
            actor_id: None,
            action,
            target_id: None,
            changes: None,
            reason: None,
        }
    }

    pub fn target(mut self, target_id: Snowflake) -> Self {
        self.target_id = Some(target_id);
        self
    }

    pub fn changes(mut self, changes: serde_json::Value) -> Self {
        self.changes = Some(changes);
        self
    }

    pub fn reason(mut self, reason: Option<String>) -> Self {
        self.reason = reason;
        self
    }

    pub async fn record(self, state: &AppState) -> Option<AuditLogEntry> {
        let draft = AuditLogEntry {
            id: state.next_id().await,
            guild_id: self.guild_id,
            actor_id: self.actor_id,
            target_id: self.target_id,
            action_type: self.action,
            changes: self.changes,
            reason: self.reason,
            created_at: 0,
        };
        let stored = match moderation::record(&state.db.pool, &draft).await {
            Ok(stored) => stored,
            Err(error) => {
                tracing::error!(%error, action = draft.action_type.as_str(), "audit entry could not be written");
                return None;
            }
        };
        match guilds::members_with(&state.db.pool, stored.guild_id, Permissions::VIEW_AUDIT_LOG)
            .await
        {
            Ok(readers) => {
                let payload = GatewayEvent::payload(&stored);
                for event in GatewayEvent::users(&readers, AUDIT_LOG_ENTRY_CREATE, &payload) {
                    let _ = state.events.send(event);
                }
            }
            Err(error) => tracing::warn!(%error, "audit readers could not be listed"),
        }
        Some(stored)
    }
}

pub async fn list(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
    Query(query): Query<AuditLogQuery>,
) -> AppResult<Json<AuditLogPage>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_permission(&state, guild_id, user.id, Permissions::VIEW_AUDIT_LOG).await?;
    let entries = moderation::audit_log(&state.db.pool, guild_id, &query).await?;
    let mut ids: Vec<Snowflake> = entries
        .iter()
        .flat_map(|entry| entry.actor_id.into_iter().chain(entry.target_id))
        .collect();
    ids.sort();
    ids.dedup();
    let users = moderation::users_named(&state.db.pool, &ids).await?;
    Ok(Json(AuditLogPage { entries, users }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reasons_are_trimmed_optional_and_bounded() {
        assert_eq!(validated_reason(None).unwrap(), None);
        assert_eq!(validated_reason(Some("   ".into())).unwrap(), None);
        assert_eq!(
            validated_reason(Some("  spam\nrépété ".into())).unwrap(),
            Some("spam\nrépété".into())
        );
        assert!(validated_reason(Some("é".repeat(REASON_MAX_CHARS))).is_ok());
        assert!(matches!(
            validated_reason(Some("é".repeat(REASON_MAX_CHARS + 1))),
            Err(AppError::BadRequest(_))
        ));
        assert!(matches!(
            validated_reason(Some("bip\u{7}".into())),
            Err(AppError::BadRequest(_))
        ));
    }
}
