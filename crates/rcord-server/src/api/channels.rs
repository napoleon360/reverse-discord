use super::audit::Audit;
use super::guilds::{require_member, require_permission, validated_name};
use super::roles::{managed_channel, throttle_changes};
use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::gateway::dispatcher::GatewayEvent;
use crate::gateway::voice_state;
use crate::state::AppState;
use crate::storage::local_fs;
use axum::extract::{Path, State};
use axum::Json;
use rcord_db::repos::channels;
use rcord_proto::gateway::{ChannelDeleteEvent, CHANNEL_DELETE, CHANNEL_UPDATE};
use rcord_proto::ids::{ChannelId, GuildId};
use rcord_proto::moderation::AuditActionType;
use rcord_proto::rest::{
    Channel, ChannelPlacement, ChannelType, CreateChannelRequest, UpdateChannelRequest,
    CHANNEL_POSITION_MAX, CHANNEL_REORDER_MAX,
};
use rcord_proto::Permissions;

fn validated_position(position: i32) -> AppResult<i32> {
    if (0..=CHANNEL_POSITION_MAX).contains(&position) {
        Ok(position)
    } else {
        Err(AppError::BadRequest(format!(
            "position must be between 0 and {CHANNEL_POSITION_MAX}"
        )))
    }
}

fn validated_parent(
    siblings: &[Channel],
    kind: ChannelType,
    parent_id: Option<ChannelId>,
) -> AppResult<Option<ChannelId>> {
    let Some(parent_id) = parent_id else {
        return Ok(None);
    };
    if kind == ChannelType::Category {
        return Err(AppError::BadRequest(
            "a category cannot be placed inside another category".into(),
        ));
    }
    let is_category = siblings
        .iter()
        .any(|candidate| candidate.id == parent_id && candidate.kind == ChannelType::Category);
    if is_category {
        Ok(Some(parent_id))
    } else {
        Err(AppError::BadRequest(
            "parent_id must reference a category of the same guild".into(),
        ))
    }
}

fn merged_channel(
    current: &Channel,
    siblings: &[Channel],
    patch: UpdateChannelRequest,
) -> AppResult<Channel> {
    if patch.is_empty() {
        return Err(AppError::BadRequest(
            "name, position or parent_id is required".into(),
        ));
    }
    let name = match patch.name {
        Some(name) => validated_name(&name)?,
        None => current.name.clone(),
    };
    let position = match patch.position {
        Some(position) => validated_position(position)?,
        None => current.position,
    };
    let parent_id = match patch.parent_id {
        Some(parent_id) => validated_parent(siblings, current.kind, parent_id)?,
        None => current.parent_id,
    };
    Ok(Channel {
        name,
        position,
        parent_id,
        ..current.clone()
    })
}

fn planned_layout(current: &[Channel], placements: &[ChannelPlacement]) -> AppResult<Vec<Channel>> {
    if placements.is_empty() || placements.len() > CHANNEL_REORDER_MAX {
        return Err(AppError::BadRequest(format!(
            "between 1 and {CHANNEL_REORDER_MAX} channels can be placed at once"
        )));
    }
    let mut moved: Vec<Channel> = Vec::with_capacity(placements.len());
    for (index, placement) in placements.iter().enumerate() {
        if placements[..index]
            .iter()
            .any(|earlier| earlier.id == placement.id)
        {
            return Err(AppError::BadRequest(
                "a channel can only be placed once per request".into(),
            ));
        }
        let channel = current
            .iter()
            .find(|candidate| candidate.id == placement.id)
            .ok_or(AppError::NotFound)?;
        let parent_id = match placement.parent_id {
            Some(parent_id) => validated_parent(current, channel.kind, parent_id)?,
            None => channel.parent_id,
        };
        let placed = Channel {
            position: validated_position(placement.position)?,
            parent_id,
            ..channel.clone()
        };
        if placed != *channel {
            moved.push(placed);
        }
    }
    Ok(moved)
}

fn announce_update(state: &AppState, channel: &Channel) {
    let _ = state.events.send(GatewayEvent::guild(
        channel.guild_id,
        CHANNEL_UPDATE,
        GatewayEvent::payload(channel),
    ));
}

pub async fn list(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
) -> AppResult<Json<Vec<Channel>>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_member(&state, guild_id, user.id).await?;
    Ok(Json(channels::list_guild(&state.db.pool, guild_id).await?))
}

pub async fn create(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
    Json(body): Json<CreateChannelRequest>,
) -> AppResult<Json<Channel>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_permission(&state, guild_id, user.id, Permissions::MANAGE_CHANNELS).await?;
    let name = validated_name(&body.name)?;
    let siblings = channels::list_guild(&state.db.pool, guild_id).await?;
    let parent_id = validated_parent(&siblings, body.kind, body.parent_id)?;
    throttle_changes(&state, user.id)?;
    let ch = Channel {
        id: state.next_id().await,
        guild_id,
        name,
        kind: body.kind,
        parent_id,
        position: channels::next_position(&state.db.pool, guild_id)
            .await?
            .min(CHANNEL_POSITION_MAX),
    };
    channels::insert(&state.db.pool, &ch).await?;
    let _ = state.events.send(GatewayEvent::guild(
        guild_id,
        "CHANNEL_CREATE",
        GatewayEvent::payload(&ch),
    ));
    Audit::new(guild_id, user.id, AuditActionType::ChannelCreate)
        .target(ch.id)
        .changes(serde_json::json!({ "old": null, "new": &ch }))
        .record(&state)
        .await;
    Ok(Json(ch))
}

pub async fn update(
    State(state): State<AppState>,
    user: AuthUser,
    Path(channel_id): Path<u64>,
    Json(body): Json<UpdateChannelRequest>,
) -> AppResult<Json<Channel>> {
    let current = managed_channel(&state, channel_id, user.id).await?;
    let siblings = channels::list_guild(&state.db.pool, current.guild_id).await?;
    let next = merged_channel(&current, &siblings, body)?;
    if next == current {
        return Ok(Json(current));
    }
    if !channels::update(&state.db.pool, &next).await? {
        return Err(AppError::NotFound);
    }
    announce_update(&state, &next);
    Audit::new(next.guild_id, user.id, AuditActionType::ChannelUpdate)
        .target(next.id)
        .changes(serde_json::json!({ "old": &current, "new": &next }))
        .record(&state)
        .await;
    Ok(Json(next))
}

pub async fn reorder(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
    Json(placements): Json<Vec<ChannelPlacement>>,
) -> AppResult<Json<Vec<Channel>>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_permission(&state, guild_id, user.id, Permissions::MANAGE_CHANNELS).await?;
    let current = channels::list_guild(&state.db.pool, guild_id).await?;
    let moved = planned_layout(&current, &placements)?;
    throttle_changes(&state, user.id)?;
    if !moved.is_empty() {
        channels::apply_layout(&state.db.pool, &moved).await?;
        for channel in &moved {
            announce_update(&state, channel);
        }
    }
    Ok(Json(channels::list_guild(&state.db.pool, guild_id).await?))
}

pub async fn remove(
    State(state): State<AppState>,
    user: AuthUser,
    Path(channel_id): Path<u64>,
) -> AppResult<&'static str> {
    let channel = managed_channel(&state, channel_id, user.id).await?;
    let stored = channels::delete(&state.db.pool, channel.id)
        .await?
        .ok_or(AppError::NotFound)?;
    voice_state::close_channel(&state, channel.id);
    let _ = state.events.send(GatewayEvent::guild(
        channel.guild_id,
        CHANNEL_DELETE,
        GatewayEvent::payload(&ChannelDeleteEvent {
            id: channel.id,
            guild_id: channel.guild_id,
        }),
    ));
    local_fs::remove_all(&state.config.attachment_dir, &stored).await;
    Audit::new(channel.guild_id, user.id, AuditActionType::ChannelDelete)
        .target(channel.id)
        .changes(serde_json::json!({ "old": &channel, "new": null }))
        .record(&state)
        .await;
    Ok("ok")
}

#[cfg(test)]
mod tests {
    use super::*;

    const GUILD: GuildId = GuildId::from_u64(1);
    const CATEGORY: ChannelId = ChannelId::from_u64(10);
    const ARCHIVE: ChannelId = ChannelId::from_u64(11);
    const GENERAL: ChannelId = ChannelId::from_u64(20);
    const LOBBY: ChannelId = ChannelId::from_u64(21);

    fn channel(
        id: ChannelId,
        kind: ChannelType,
        parent_id: Option<ChannelId>,
        position: i32,
    ) -> Channel {
        Channel {
            id,
            guild_id: GUILD,
            name: format!("salon-{id}"),
            kind,
            parent_id,
            position,
        }
    }

    fn layout() -> Vec<Channel> {
        vec![
            channel(CATEGORY, ChannelType::Category, None, 0),
            channel(ARCHIVE, ChannelType::Category, None, 1),
            channel(GENERAL, ChannelType::Text, None, 2),
            channel(LOBBY, ChannelType::Voice, Some(CATEGORY), 3),
        ]
    }

    fn placement(
        id: ChannelId,
        position: i32,
        parent_id: Option<Option<ChannelId>>,
    ) -> ChannelPlacement {
        ChannelPlacement {
            id,
            position,
            parent_id,
        }
    }

    fn bad_request<T>(result: AppResult<T>) -> bool {
        matches!(result, Err(AppError::BadRequest(_)))
    }

    #[test]
    fn parents_must_be_categories_of_the_guild_and_categories_stay_at_the_root() {
        let listed = layout();
        assert_eq!(
            validated_parent(&listed, ChannelType::Text, None).unwrap(),
            None
        );
        assert_eq!(
            validated_parent(&listed, ChannelType::Voice, Some(CATEGORY)).unwrap(),
            Some(CATEGORY)
        );
        assert!(bad_request(validated_parent(
            &listed,
            ChannelType::Text,
            Some(GENERAL)
        )));
        assert!(bad_request(validated_parent(
            &listed,
            ChannelType::Text,
            Some(ChannelId::from_u64(99))
        )));
        assert!(bad_request(validated_parent(
            &listed,
            ChannelType::Category,
            Some(ARCHIVE)
        )));
        assert_eq!(
            validated_parent(&listed, ChannelType::Category, None).unwrap(),
            None
        );
    }

    #[test]
    fn channel_patches_are_merged_over_the_current_channel() {
        let listed = layout();
        let general = &listed[2];
        let renamed = merged_channel(
            general,
            &listed,
            UpdateChannelRequest {
                name: Some("  annonces ".into()),
                ..UpdateChannelRequest::default()
            },
        )
        .expect("rename");
        assert_eq!(renamed.name, "annonces");
        assert_eq!(renamed.position, general.position);
        assert_eq!(renamed.parent_id, None);

        let moved = merged_channel(
            general,
            &listed,
            UpdateChannelRequest {
                name: None,
                position: Some(7),
                parent_id: Some(Some(ARCHIVE)),
            },
        )
        .expect("move");
        assert_eq!(moved.name, general.name);
        assert_eq!(moved.position, 7);
        assert_eq!(moved.parent_id, Some(ARCHIVE));

        let lobby = &listed[3];
        let detached = merged_channel(
            lobby,
            &listed,
            UpdateChannelRequest {
                parent_id: Some(None),
                ..UpdateChannelRequest::default()
            },
        )
        .expect("detach");
        assert_eq!(detached.parent_id, None);
        assert_eq!(detached.kind, ChannelType::Voice);

        for invalid in [
            UpdateChannelRequest::default(),
            UpdateChannelRequest {
                name: Some("   ".into()),
                ..UpdateChannelRequest::default()
            },
            UpdateChannelRequest {
                position: Some(-1),
                ..UpdateChannelRequest::default()
            },
            UpdateChannelRequest {
                position: Some(CHANNEL_POSITION_MAX + 1),
                ..UpdateChannelRequest::default()
            },
            UpdateChannelRequest {
                parent_id: Some(Some(LOBBY)),
                ..UpdateChannelRequest::default()
            },
        ] {
            assert!(bad_request(merged_channel(general, &listed, invalid)));
        }
        assert!(bad_request(merged_channel(
            &listed[0],
            &listed,
            UpdateChannelRequest {
                parent_id: Some(Some(ARCHIVE)),
                ..UpdateChannelRequest::default()
            }
        )));
    }

    #[test]
    fn layouts_list_only_the_channels_that_really_move() {
        let listed = layout();
        let moved = planned_layout(
            &listed,
            &[
                placement(CATEGORY, 0, None),
                placement(GENERAL, 0, Some(Some(CATEGORY))),
                placement(LOBBY, 1, None),
                placement(ARCHIVE, 1, Some(None)),
            ],
        )
        .expect("valid layout");
        let summary: Vec<(ChannelId, i32, Option<ChannelId>)> = moved
            .iter()
            .map(|channel| (channel.id, channel.position, channel.parent_id))
            .collect();
        assert_eq!(
            summary,
            [(GENERAL, 0, Some(CATEGORY)), (LOBBY, 1, Some(CATEGORY))]
        );
        assert!(planned_layout(&listed, &[placement(GENERAL, 2, None)])
            .expect("unchanged layout")
            .is_empty());
    }

    #[test]
    fn layouts_reject_unknown_duplicated_or_misplaced_channels() {
        let listed = layout();
        assert!(bad_request(planned_layout(&listed, &[])));
        let oversized: Vec<ChannelPlacement> = (0..=CHANNEL_REORDER_MAX)
            .map(|_| placement(GENERAL, 0, None))
            .collect();
        assert!(bad_request(planned_layout(&listed, &oversized)));
        assert!(bad_request(planned_layout(
            &listed,
            &[placement(GENERAL, 0, None), placement(GENERAL, 1, None)]
        )));
        assert!(matches!(
            planned_layout(&listed, &[placement(ChannelId::from_u64(99), 0, None)]),
            Err(AppError::NotFound)
        ));
        assert!(bad_request(planned_layout(
            &listed,
            &[placement(GENERAL, -1, None)]
        )));
        assert!(bad_request(planned_layout(
            &listed,
            &[placement(GENERAL, 0, Some(Some(LOBBY)))]
        )));
        assert!(bad_request(planned_layout(
            &listed,
            &[placement(ARCHIVE, 0, Some(Some(CATEGORY)))]
        )));
    }
}
