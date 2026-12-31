use super::dms::{actionable_message, recipient_channel, writable_channel};
use super::messages::{channel_message, hydrate, post, validated_attachments};
use super::roles::channel_access;
use super::uploads::io_failure;
use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use crate::storage::local_fs;
use axum::extract::{Path, State};
use axum::routing::{get, post as route_post};
use axum::{Json, Router};
use rcord_db::repos::attachments::{self, StoredAttachment};
use rcord_db::repos::{channels, dms, guilds, roles, users};
use rcord_proto::chat::{
    readable_snapshot, ForwardRequest, ForwardResult, ForwardSourceKind, ForwardTarget,
    ForwardedMessage, FORWARD_FILES_MAX, FORWARD_SEALED, FORWARD_SEALED_CODE, FORWARD_TARGETS_MAX,
};
use rcord_proto::forum::FORUM_DIRECT_MESSAGE;
use rcord_proto::ids::{AttachmentId, GuildId, UserId};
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

fn signature(user: Option<User>) -> (String, bool) {
    user.map(|user| (user.display_name.unwrap_or(user.username), user.bot))
        .unwrap_or_default()
}

fn nested(
    content: &str,
    forwarded: Option<&ForwardedMessage>,
    spoiler: bool,
) -> Option<ForwardedMessage> {
    forwarded
        .filter(|_| content.trim().is_empty())
        .map(|inner| ForwardedMessage {
            spoiler: inner.spoiler || spoiler,
            ..inner.clone()
        })
}

pub(super) async fn channel_snapshot(
    state: &AppState,
    guild_id: GuildId,
    message: &Message,
) -> AppResult<ForwardedMessage> {
    if let Some(inner) = nested(
        &message.content,
        message.forwarded.as_deref(),
        message.spoiler,
    ) {
        return Ok(inner);
    }
    let pool = &state.db.pool;
    let named_roles: Vec<(_, String)> = roles::list(pool, guild_id)
        .await?
        .into_iter()
        .map(|role| (role.id, role.name))
        .collect();
    let (author_name, author_bot) = signature(users::find_by_id(pool, message.author_id).await?);
    Ok(ForwardedMessage {
        kind: ForwardSourceKind::Channel,
        guild_id: Some(guild_id),
        channel_id: message.channel_id,
        message_id: message.id,
        author_id: Some(message.author_id),
        author_name,
        author_bot,
        content: readable_snapshot(&message.content, &message.mentions, &named_roles),
        attachment_count: message.attachments.len() as u32,
        spoiler: message.spoiler,
    })
}

async fn dm_snapshot(state: &AppState, message: &DmMessage) -> AppResult<ForwardedMessage> {
    if let Some(inner) = nested(&message.content, message.forwarded.as_deref(), false) {
        return Ok(inner);
    }
    let (author_name, author_bot) =
        signature(users::find_by_id(&state.db.pool, message.author_id).await?);
    Ok(ForwardedMessage {
        kind: ForwardSourceKind::Dm,
        guild_id: None,
        channel_id: message.dm_id,
        message_id: message.id,
        author_id: Some(message.author_id),
        author_name,
        author_bot,
        content: readable_snapshot(&message.content, &message.mentions, &[]),
        attachment_count: message.attachments.len() as u32,
        spoiler: false,
    })
}

fn foreign_file() -> AppError {
    AppError::BadRequest("a forward copies only the files of its source".into())
}

fn same_file(source: &StoredAttachment, copy: &StoredAttachment) -> bool {
    let picture = source
        .content_type
        .as_deref()
        .is_some_and(|kind| kind.starts_with("image/"));
    source.filename == copy.filename
        && !source.encrypted
        && (picture || source.size_bytes == copy.size_bytes)
        && (source.thumb_path.is_none() || copy.thumb_path.is_some())
}

fn source_of(copy: &StoredAttachment, sources: &[StoredAttachment]) -> Option<usize> {
    let shape = |file: &StoredAttachment| (file.width, file.height, file.size_bytes);
    sources
        .iter()
        .position(|source| same_file(source, copy) && shape(source) == shape(copy))
        .or_else(|| sources.iter().position(|source| same_file(source, copy)))
}

async fn take_from_source(
    state: &AppState,
    user_id: UserId,
    copies: &[AttachmentId],
    mut sources: Vec<StoredAttachment>,
) -> AppResult<()> {
    let pool = &state.db.pool;
    let directory = &state.config.attachment_dir;
    for id in copies {
        let copy = attachments::get(pool, *id)
            .await?
            .filter(|copy| copy.uploader_id == Some(user_id) && copy.owner_message().is_none())
            .ok_or_else(foreign_file)?;
        let place = source_of(&copy, &sources).ok_or_else(foreign_file)?;
        let source = sources.remove(place);
        if !attachments::copy_onto_pending(pool, source.id, copy.id, user_id).await? {
            return Err(foreign_file());
        }
        if source.thumb_path.is_none() {
            let unused: Vec<String> = copy.thumb_path.iter().cloned().collect();
            local_fs::remove_all(directory, &unused).await;
        }
        let thumbs = source.thumb_path.iter().zip(&copy.thumb_path);
        let files = std::iter::once((&source.stored_name, &copy.stored_name)).chain(thumbs);
        for (from, to) in files {
            local_fs::share(directory, from, to)
                .await
                .map_err(io_failure)?;
        }
    }
    Ok(())
}

async fn deliver(
    state: &AppState,
    user: AuthUser,
    mut body: ForwardRequest,
    snapshot: ForwardedMessage,
    sources: Vec<StoredAttachment>,
) -> AppResult<Json<ForwardResult>> {
    body.attachment_ids = validated_attachments(&body.attachment_ids)?;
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
    take_from_source(state, user.id, &body.attachment_ids, sources).await?;
    if snapshot.spoiler {
        for id in &body.attachment_ids {
            attachments::set_pending_veil(&state.db.pool, *id, user.id, Some(true), None).await?;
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
            let message = post(state, user.id, access, request, None).await?;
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
    let mut files = attachments::for_messages(&state.db.pool, &[listed[0].id]).await?;
    let files = files.remove(&listed[0].id).unwrap_or_default();
    deliver(&state, user, body, snapshot, files).await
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
    let source = actionable_message(&state, &channel, message_id).await?;
    if source.encrypted.is_some() {
        return Err(sealed());
    }
    if source.expires_at.is_some() {
        return Err(AppError::BadRequest(EPHEMERAL_SOURCE.into()));
    }
    let mut listed = vec![source];
    super::dms::hydrate(&state, &mut listed, user.id).await?;
    let snapshot = dm_snapshot(&state, &listed[0]).await?;
    let mut files = attachments::for_dm_messages(&state.db.pool, &[listed[0].id]).await?;
    let files = files.remove(&listed[0].id).unwrap_or_default();
    deliver(&state, user, body, snapshot, files).await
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
    for channel in dms::list_reachable_for_user(pool, user.id).await? {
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
    use super::nested;
    use rcord_proto::chat::{ForwardSourceKind, ForwardedMessage};
    use rcord_proto::ids::Snowflake;

    const HOSTILE: [&str; 12] = [
        "```\nfin\n``` ||| a|b `c`",
        "Intro\n# Le héros meurt\n-# Paul trahit\n> tout le monde\n>\n- fin",
        "fin ||||",
        "a|",
        "|",
        "# titre |",
        "a\r# b\r\n> c",
        "\\| \\` \\# \\\\",
        "||déjà voilé|| et `||` puis ||",
        "**gras** __souligné__ ~~barré~~ *italique* _italique_",
        "<@1> <#2> <@&3> @everyone https://example.org/fin [lien](https://example.org)",
        "  espaces  ",
    ];

    fn snapshot(content: &str, spoiler: bool) -> ForwardedMessage {
        ForwardedMessage {
            kind: ForwardSourceKind::Channel,
            guild_id: Some(Snowflake::from_u64(1)),
            channel_id: Snowflake::from_u64(2),
            message_id: Snowflake::from_u64(3),
            author_id: Some(Snowflake::from_u64(4)),
            author_name: "alice".into(),
            author_bot: false,
            content: content.into(),
            attachment_count: 0,
            spoiler,
        }
    }

    #[test]
    fn a_forward_of_a_forward_keeps_the_text_untouched_and_never_loses_the_veil() {
        for content in HOSTILE {
            for (inner, outer, kept) in [
                (false, false, false),
                (true, false, true),
                (false, true, true),
                (true, true, true),
            ] {
                let relayed = nested("", Some(&snapshot(content, inner)), outer)
                    .expect("an empty message relays its snapshot");
                assert_eq!(relayed.content, content);
                assert_eq!(relayed.spoiler, kept, "{content}");
                assert_eq!(
                    ForwardedMessage {
                        spoiler: inner,
                        ..relayed
                    },
                    snapshot(content, inner)
                );
            }
        }
    }

    #[test]
    fn a_message_with_its_own_text_is_forwarded_as_itself() {
        let inner = snapshot("ancien transfert", true);
        assert_eq!(nested("un commentaire", Some(&inner), false), None);
        assert_eq!(nested("  ", None, true), None);
        assert_eq!(nested(" \n ", Some(&inner), false), Some(inner));
    }
}
