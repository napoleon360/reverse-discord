use super::dms::{dm_message, recipient_channel, writable_channel};
use super::messages::{channel_message, hydrate, post};
use super::roles::channel_access;
use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use axum::extract::{Path, State};
use axum::routing::{get, post as route_post};
use axum::{Json, Router};
use rcord_db::repos::{channels, dms, guilds, roles, users};
use rcord_proto::chat::{
    readable_snapshot, ForwardRequest, ForwardResult, ForwardSourceKind, ForwardTarget,
    ForwardedMessage, FORWARD_FILES_MAX, FORWARD_SEALED, FORWARD_SEALED_CODE, FORWARD_TARGETS_MAX,
};
use rcord_proto::forum::FORUM_DIRECT_MESSAGE;
use rcord_proto::ids::{GuildId, UserId};
use rcord_proto::rest::{ChannelType, CreateMessageRequest, Message, User};
use rcord_proto::social::{CreateDmMessageRequest, DmMessage};
use rcord_proto::{Permissions, ProtoError};
use std::time::Duration;

const FORWARD_LIMIT: u32 = 10;
const FORWARD_WINDOW: Duration = Duration::from_secs(60);
const SAVED_NOTES_NAME: &str = "Messages enregistrés";
const EPHEMERAL_SOURCE: &str = "disappearing messages cannot be forwarded";
const TARGETS_LIMIT: u32 = 20;
const TARGETS_WINDOW: Duration = Duration::from_secs(60);

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/channels/{channel_id}/messages/{message_id}/forward",
            route_post(from_channel),
        )
        .route(
            "/dms/{dm_id}/messages/{message_id}/forward",
            route_post(from_dm),
        )
        .route("/users/@me/forward-targets", get(targets))
}

fn sealed() -> AppError {
    AppError::Proto(ProtoError::new(FORWARD_SEALED_CODE, FORWARD_SEALED))
}

fn shown_name(user: Option<User>) -> String {
    user.map(|user| user.display_name.unwrap_or(user.username))
        .unwrap_or_default()
}

fn spoiled_snapshot(content: String, spoiler: bool) -> String {
    let trimmed = content.trim();
    if !spoiler || trimmed.is_empty() {
        return content;
    }
    let lines: Vec<String> = trimmed
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .replace('|', "\\|")
        .replace('`', "\\`")
        .split('\n')
        .map(|line| {
            if line.starts_with(['#', '-', '>']) {
                format!("\\{line}")
            } else {
                line.to_string()
            }
        })
        .collect();
    let inner = lines.join("\n");
    let gap = if inner.ends_with('|') { " " } else { "" };
    format!("||{inner}{gap}||")
}

fn unveiled(content: &str) -> Option<String> {
    let inner = content.strip_prefix("||")?.strip_suffix("||")?;
    let inner = inner
        .strip_suffix(' ')
        .filter(|rest| rest.ends_with("\\|"))
        .unwrap_or(inner);
    let lines: Vec<&str> = inner
        .split('\n')
        .map(|line| {
            line.strip_prefix('\\')
                .filter(|rest| rest.starts_with(['#', '-', '>']))
                .unwrap_or(line)
        })
        .collect();
    Some(lines.join("\n").replace("\\|", "|").replace("\\`", "`"))
}

fn kept_veiled(content: String) -> String {
    let already = unveiled(&content).is_some_and(|raw| spoiled_snapshot(raw, true) == content);
    if already {
        content
    } else {
        spoiled_snapshot(content, true)
    }
}

fn nested(content: &str, forwarded: Option<&ForwardedMessage>) -> Option<ForwardedMessage> {
    forwarded.filter(|_| content.trim().is_empty()).cloned()
}

pub(super) async fn channel_snapshot(
    state: &AppState,
    guild_id: GuildId,
    message: &Message,
) -> AppResult<ForwardedMessage> {
    if let Some(inner) = nested(&message.content, message.forwarded.as_deref()) {
        return Ok(if message.spoiler {
            ForwardedMessage {
                content: kept_veiled(inner.content),
                ..inner
            }
        } else {
            inner
        });
    }
    let pool = &state.db.pool;
    let named_roles: Vec<(_, String)> = roles::list(pool, guild_id)
        .await?
        .into_iter()
        .map(|role| (role.id, role.name))
        .collect();
    let named_channels: Vec<(_, String)> = channels::list_guild(pool, guild_id)
        .await?
        .into_iter()
        .map(|channel| (channel.id, channel.name))
        .collect();
    Ok(ForwardedMessage {
        kind: ForwardSourceKind::Channel,
        guild_id: Some(guild_id),
        channel_id: message.channel_id,
        message_id: message.id,
        author_id: Some(message.author_id),
        author_name: shown_name(users::find_by_id(pool, message.author_id).await?),
        content: spoiled_snapshot(
            readable_snapshot(
                &message.content,
                &message.mentions,
                &named_roles,
                &named_channels,
            ),
            message.spoiler,
        ),
        attachment_count: message.attachments.len() as u32,
    })
}

async fn dm_snapshot(state: &AppState, message: &DmMessage) -> AppResult<ForwardedMessage> {
    if let Some(inner) = nested(&message.content, message.forwarded.as_deref()) {
        return Ok(inner);
    }
    Ok(ForwardedMessage {
        kind: ForwardSourceKind::Dm,
        guild_id: None,
        channel_id: message.dm_id,
        message_id: message.id,
        author_id: Some(message.author_id),
        author_name: shown_name(users::find_by_id(&state.db.pool, message.author_id).await?),
        content: readable_snapshot(&message.content, &message.mentions, &[], &[]),
        attachment_count: message.attachments.len() as u32,
    })
}

async fn deliver(
    state: &AppState,
    user: AuthUser,
    body: ForwardRequest,
    snapshot: ForwardedMessage,
    spoiler: bool,
) -> AppResult<Json<ForwardResult>> {
    if body.attachment_ids.len() > snapshot.attachment_count as usize {
        return Err(AppError::BadRequest(
            "a forward copies at most the files of its source".into(),
        ));
    }
    if body.attachment_ids.len() > FORWARD_FILES_MAX {
        return Err(AppError::BadRequest(format!(
            "a forward copies at most {FORWARD_FILES_MAX} files"
        )));
    }
    if spoiler {
        for id in &body.attachment_ids {
            rcord_db::repos::attachments::set_pending_spoiler(&state.db.pool, *id, user.id, true)
                .await?;
        }
    }
    match (body.channel_id, body.dm_id) {
        (Some(channel_id), None) => {
            let access = channel_access(state, channel_id.as_u64(), user.id).await?;
            if access.channel.kind.holds_posts() {
                return Err(AppError::BadRequest(FORUM_DIRECT_MESSAGE.into()));
            }
            let request = CreateMessageRequest {
                attachment_ids: body.attachment_ids,
                forwarded: Some(snapshot),
                ..CreateMessageRequest::default()
            };
            let message = post(state, user.id, access, request, None, None).await?;
            Ok(Json(ForwardResult {
                message: Some(Box::new(message)),
                dm_message: None,
            }))
        }
        (None, Some(dm_id)) => {
            let channel = writable_channel(state, dm_id.as_u64(), user.id).await?;
            if channel.is_encrypted {
                return Err(sealed());
            }
            let request = CreateDmMessageRequest {
                attachment_ids: body.attachment_ids,
                forwarded: Some(snapshot),
                ..CreateDmMessageRequest::default()
            };
            let message = super::dms::deliver(
                state,
                &crate::auth::Caller {
                    id: user.id,
                    application_id: None,
                },
                dm_id.as_u64(),
                request,
                None,
            )
            .await?;
            Ok(Json(ForwardResult {
                message: None,
                dm_message: Some(Box::new(message)),
            }))
        }
        _ => Err(AppError::BadRequest(
            "exactly one of channel_id and dm_id is required".into(),
        )),
    }
}

fn throttle(state: &AppState, user_id: UserId) -> AppResult<()> {
    state.throttle(&format!("forward:{user_id}"), FORWARD_LIMIT, FORWARD_WINDOW)
}

pub async fn from_channel(
    State(state): State<AppState>,
    user: AuthUser,
    Path((channel_id, message_id)): Path<(u64, u64)>,
    Json(body): Json<ForwardRequest>,
) -> AppResult<Json<ForwardResult>> {
    throttle(&state, user.id)?;
    let access = channel_access(&state, channel_id, user.id).await?;
    let source = channel_message(&state, &access.channel, message_id).await?;
    if source.expires_at.is_some() {
        return Err(AppError::BadRequest(EPHEMERAL_SOURCE.into()));
    }
    let mut listed = vec![source];
    hydrate(&state, &mut listed, user.id).await?;
    let snapshot = channel_snapshot(&state, access.channel.guild_id, &listed[0]).await?;
    let spoiler = listed[0].spoiler;
    deliver(&state, user, body, snapshot, spoiler).await
}

pub async fn from_dm(
    State(state): State<AppState>,
    user: AuthUser,
    Path((dm_id, message_id)): Path<(u64, u64)>,
    Json(body): Json<ForwardRequest>,
) -> AppResult<Json<ForwardResult>> {
    throttle(&state, user.id)?;
    let channel = recipient_channel(&state, dm_id, user.id).await?;
    if channel.is_encrypted {
        return Err(sealed());
    }
    let source = dm_message(&state, &channel, message_id).await?;
    if source.encrypted.is_some() {
        return Err(sealed());
    }
    if source.expires_at.is_some() {
        return Err(AppError::BadRequest(EPHEMERAL_SOURCE.into()));
    }
    let mut listed = vec![source];
    super::dms::hydrate(&state, &mut listed, user.id).await?;
    let snapshot = dm_snapshot(&state, &listed[0]).await?;
    deliver(&state, user, body, snapshot, false).await
}

fn dm_label(channel: &rcord_proto::social::DmChannel, viewer: UserId) -> String {
    if channel.saved_notes {
        return SAVED_NOTES_NAME.to_string();
    }
    if let Some(name) = channel
        .name
        .as_deref()
        .filter(|name| !name.trim().is_empty())
    {
        return name.to_string();
    }
    let others: Vec<String> = channel
        .recipients
        .iter()
        .filter(|recipient| recipient.id != viewer)
        .map(|recipient| {
            recipient
                .display_name
                .clone()
                .unwrap_or_else(|| recipient.username.clone())
        })
        .collect();
    if others.is_empty() {
        SAVED_NOTES_NAME.to_string()
    } else {
        others.join(", ")
    }
}

pub async fn targets(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<Json<Vec<ForwardTarget>>> {
    state.throttle(
        &format!("forward-targets:{}", user.id),
        TARGETS_LIMIT,
        TARGETS_WINDOW,
    )?;
    let pool = &state.db.pool;
    let mut listed: Vec<ForwardTarget> = Vec::new();
    for channel in dms::list_for_user(pool, user.id).await? {
        if channel.is_encrypted || channel.is_system_dm {
            continue;
        }
        listed.push(ForwardTarget {
            kind: ForwardSourceKind::Dm,
            guild_id: None,
            guild_name: None,
            channel_id: channel.id,
            name: dm_label(&channel, user.id),
            saved_notes: channel.saved_notes,
            attach: true,
        });
    }
    listed.sort_by_key(|target| !target.saved_notes);
    for guild in guilds::list_for_user(pool, user.id).await? {
        if listed.len() >= FORWARD_TARGETS_MAX {
            break;
        }
        if super::moderation::require_participation(&state, guild.id, user.id)
            .await
            .is_err()
        {
            continue;
        }
        for channel in channels::list_guild(pool, guild.id).await? {
            if channel.kind != ChannelType::Text || listed.len() >= FORWARD_TARGETS_MAX {
                continue;
            }
            let granted = roles::channel_permissions(pool, guild.id, channel.id, user.id)
                .await?
                .unwrap_or_else(Permissions::empty);
            if !granted.contains(Permissions::VIEW_CHANNEL | Permissions::SEND_MESSAGES) {
                continue;
            }
            listed.push(ForwardTarget {
                kind: ForwardSourceKind::Channel,
                guild_id: Some(guild.id),
                guild_name: Some(guild.name.clone()),
                channel_id: channel.id,
                name: channel.name,
                saved_notes: false,
                attach: granted.contains(Permissions::ATTACH_FILES),
            });
        }
    }
    listed.truncate(FORWARD_TARGETS_MAX);
    Ok(Json(listed))
}

#[cfg(test)]
mod tests {
    use super::{kept_veiled, spoiled_snapshot, unveiled};

    fn opens_a_block(line: &str) -> bool {
        line.starts_with(['#', '-', '>'])
    }

    #[test]
    fn a_spoiler_snapshot_never_leaves_a_heading_subtext_or_quote_outside_its_veil() {
        let source = "Intro\n# Le héros meurt\n-# Paul trahit\n> tout le monde\n>\n- fin";
        let wrapped = spoiled_snapshot(source.into(), true);
        let inner = wrapped
            .strip_prefix("||")
            .and_then(|rest| rest.strip_suffix("||"))
            .expect("wrapped");
        assert!(!inner.split('\n').any(opens_a_block), "{wrapped}");
        assert_eq!(unveiled(&wrapped).as_deref(), Some(source));
        let carriage = spoiled_snapshot("a\r# b\r\n> c".into(), true);
        assert!(!carriage.contains('\r'), "{carriage}");
        assert!(!carriage
            .trim_start_matches('|')
            .split('\n')
            .any(opens_a_block));
        assert_eq!(kept_veiled(wrapped.clone()), wrapped);
        let forged = "||# Le héros meurt\nfin||".to_string();
        let rewrapped = kept_veiled(forged.clone());
        assert_ne!(rewrapped, forged);
        assert!(!rewrapped
            .trim_start_matches('|')
            .split('\n')
            .any(opens_a_block));
        let plain = kept_veiled("Le héros meurt".into());
        assert_eq!(plain, "||Le héros meurt||");
        assert_eq!(kept_veiled(String::new()), "");
    }

    #[test]
    fn a_spoiler_snapshot_cannot_close_its_wrapper_early() {
        assert_eq!(spoiled_snapshot("  ".into(), true), "  ");
        assert_eq!(spoiled_snapshot("visible".into(), false), "visible");
        assert_eq!(spoiled_snapshot(" fin ".into(), true), "||fin||");
        let wrapped = spoiled_snapshot("```\nfin\n``` ||| a|b `c`".into(), true);
        let inner = wrapped
            .strip_prefix("||")
            .and_then(|rest| rest.strip_suffix("||"))
            .expect("wrapped");
        assert!(!inner.contains("``"), "{wrapped}");
        assert!(!inner.contains("||"), "{wrapped}");
        assert_eq!(
            inner.replace("\\|", "|").replace("\\`", "`"),
            "```\nfin\n``` ||| a|b `c`"
        );
    }

    #[test]
    fn a_spoiler_snapshot_ending_with_a_pipe_still_closes_on_its_own_wrapper() {
        for source in ["fin ||||", "a|", "|", "# titre |"] {
            let wrapped = spoiled_snapshot(source.into(), true);
            let closing = wrapped.len() - 2;
            assert_eq!(wrapped.find("||"), Some(0), "{wrapped}");
            assert_eq!(
                wrapped[2..].find("||").map(|at| at + 2),
                Some(closing),
                "{wrapped}"
            );
            assert_eq!(unveiled(&wrapped).as_deref(), Some(source), "{wrapped}");
            assert_eq!(kept_veiled(wrapped.clone()), wrapped);
        }
        assert_eq!(
            spoiled_snapshot("fin ||||".into(), true),
            "||fin \\|\\|\\|\\| ||"
        );
    }
}
