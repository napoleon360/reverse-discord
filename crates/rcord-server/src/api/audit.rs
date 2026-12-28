use super::guilds::require_permission;
use crate::auth::Caller;
use crate::error::{AppError, AppResult};
use crate::gateway::dispatcher::GatewayEvent;
use crate::state::AppState;
use axum::extract::{Path, Query, Request, State};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::Json;
use rcord_db::repos::{guilds, moderation, safety};
use rcord_proto::ids::{GuildId, Snowflake, UserId};
use rcord_proto::moderation::{
    AuditActionType, AuditLogEntry, AuditLogPage, AuditLogQuery, AUDIT_LOG_ENTRY_CREATE,
    REASON_MAX_CHARS,
};
use rcord_proto::Permissions;

pub const AUDIT_REASON_HEADER: &str = "x-audit-log-reason";

tokio::task_local! {
    static HEADER_REASON: Option<String>;
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

pub(crate) fn decoded_reason(raw: &str) -> Option<String> {
    let bytes = raw.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        let byte = bytes[index];
        if byte == b'%' {
            let high = hex_value(*bytes.get(index + 1)?)?;
            let low = hex_value(*bytes.get(index + 2)?)?;
            decoded.push(high * 16 + low);
            index += 3;
        } else {
            decoded.push(byte);
            index += 1;
        }
    }
    String::from_utf8(decoded).ok()
}

pub async fn reason_header(request: Request, next: Next) -> Response {
    let Some(raw) = request.headers().get(AUDIT_REASON_HEADER) else {
        return next.run(request).await;
    };
    let reason = match raw.to_str().ok().and_then(decoded_reason) {
        Some(decoded) => validated_reason(Some(decoded)),
        None => Err(AppError::BadRequest(
            "X-Audit-Log-Reason must be URL-encoded UTF-8".into(),
        )),
    };
    match reason {
        Ok(reason) => HEADER_REASON.scope(reason, next.run(request)).await,
        Err(error) => error.into_response(),
    }
}

fn header_reason() -> Option<String> {
    HEADER_REASON.try_with(Clone::clone).ok().flatten()
}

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
            reason: self
                .reason
                .or_else(|| self.actor_id.and_then(|_| header_reason())),
            created_at: 0,
        };
        let stored = match moderation::record(&state.db.pool, &draft).await {
            Ok(stored) => stored,
            Err(error) => {
                tracing::error!(%error, action = draft.action_type.as_str(), "audit entry could not be written");
                return None;
            }
        };
        match readers_of(state, &stored).await {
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

async fn readers_of(state: &AppState, entry: &AuditLogEntry) -> sqlx::Result<Vec<UserId>> {
    let pool = &state.db.pool;
    let mut readers =
        guilds::members_with(pool, entry.guild_id, Permissions::VIEW_AUDIT_LOG).await?;
    let sheltered = safety::protected_members(pool, entry.guild_id).await?;
    if readers.iter().any(|reader| sheltered.contains(reader))
        && moderation::tells_of_an_adult_room(pool, entry.guild_id, entry.id).await?
    {
        readers.retain(|reader| !sheltered.contains(reader));
    }
    Ok(readers)
}

pub async fn list(
    State(state): State<AppState>,
    user: Caller,
    Path(guild_id): Path<u64>,
    Query(query): Query<AuditLogQuery>,
) -> AppResult<Json<AuditLogPage>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_permission(&state, guild_id, user.id, Permissions::VIEW_AUDIT_LOG).await?;
    let sheltered = safety::is_protected(&state.db.pool, user.id).await?;
    let entries = moderation::audit_log(&state.db.pool, guild_id, &query, sheltered).await?;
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
    fn header_reasons_are_percent_decoded_utf8() {
        assert_eq!(
            decoded_reason("Spam%20r%C3%A9p%C3%A9t%C3%A9"),
            Some("Spam répété".into())
        );
        assert_eq!(decoded_reason("tel+quel"), Some("tel+quel".into()));
        assert_eq!(decoded_reason("bris%"), None);
        assert_eq!(decoded_reason("bris%2"), None);
        assert_eq!(decoded_reason("%ZZ"), None);
        assert_eq!(decoded_reason("%C3%28"), None);
    }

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
