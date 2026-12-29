use super::guilds::{require_member, require_permission};
use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::gateway::dispatcher::GatewayEvent;
use crate::state::AppState;
use axum::extract::{Path, State};
use axum::routing::{get, patch, put};
use axum::{Json, Router};
use rcord_db::repos::{channels, guild_events, roles};
use rcord_proto::event::{
    CreateGuildEventRequest, GuildEvent, GuildEventDeleteEvent, GuildEventStatus,
    GuildEventUserEvent, UpdateGuildEventRequest, GUILD_EVENTS_MAX, GUILD_EVENT_CREATE,
    GUILD_EVENT_DELETE, GUILD_EVENT_DESCRIPTION_MAX_CHARS, GUILD_EVENT_MAX_HORIZON_SECS,
    GUILD_EVENT_NAME_MAX_CHARS, GUILD_EVENT_UPDATE, GUILD_EVENT_USER_ADD, GUILD_EVENT_USER_REMOVE,
};
use rcord_proto::ids::{ChannelId, GuildEventId, GuildId, UserId};
use rcord_proto::Permissions;
use std::collections::HashSet;
use std::time::Duration;

const CHANGE_LIMIT: u32 = 20;
const CHANGE_WINDOW: Duration = Duration::from_secs(60);
const INTEREST_LIMIT: u32 = 30;
const INTEREST_WINDOW: Duration = Duration::from_secs(60);
const START_TOLERANCE_SECS: i64 = 300;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/guilds/{guild_id}/events", get(list).post(create))
        .route(
            "/guilds/{guild_id}/events/{event_id}",
            patch(update).delete(remove),
        )
        .route(
            "/guilds/{guild_id}/events/{event_id}/interested",
            put(interested).delete(uninterested),
        )
}

fn now() -> i64 {
    i64::try_from(AppState::now_secs()).unwrap_or(i64::MAX)
}

fn invalid(reason: impl Into<String>) -> AppError {
    AppError::BadRequest(reason.into())
}

fn validated_name(raw: &str) -> AppResult<String> {
    let name = raw.trim();
    let printable = name.chars().all(|c| !c.is_control());
    if (1..=GUILD_EVENT_NAME_MAX_CHARS).contains(&name.chars().count()) && printable {
        Ok(name.to_string())
    } else {
        Err(invalid(format!(
            "name must contain between 1 and {GUILD_EVENT_NAME_MAX_CHARS} printable characters"
        )))
    }
}

fn validated_description(raw: &str) -> AppResult<String> {
    let description = raw.trim();
    let printable = description.chars().all(|c| !c.is_control() || c == '\n');
    if description.chars().count() <= GUILD_EVENT_DESCRIPTION_MAX_CHARS && printable {
        Ok(description.to_string())
    } else {
        Err(invalid(format!(
            "description must contain at most {GUILD_EVENT_DESCRIPTION_MAX_CHARS} printable characters"
        )))
    }
}

fn validated_window(starts_at: i64, ends_at: Option<i64>, now: i64) -> AppResult<()> {
    let horizon = now.saturating_add(GUILD_EVENT_MAX_HORIZON_SECS);
    if starts_at < now.saturating_sub(START_TOLERANCE_SECS) || starts_at > horizon {
        return Err(invalid(
            "starts_at must be a Unix time in seconds, in the future and within five years",
        ));
    }
    if ends_at.is_some_and(|ends_at| ends_at <= starts_at || ends_at > horizon) {
        return Err(invalid(
            "ends_at must come after starts_at and within five years",
        ));
    }
    Ok(())
}

async fn sees(
    state: &AppState,
    guild_id: GuildId,
    viewer: UserId,
    channel_id: ChannelId,
) -> AppResult<bool> {
    let granted = roles::listed_permissions(&state.db.pool, guild_id, channel_id, viewer).await?;
    Ok(granted.is_some_and(|granted| granted.contains(Permissions::VIEW_CHANNEL)))
}

async fn validated_channel(
    state: &AppState,
    guild_id: GuildId,
    actor: UserId,
    channel_id: Option<ChannelId>,
) -> AppResult<Option<ChannelId>> {
    let Some(channel_id) = channel_id else {
        return Ok(None);
    };
    let found = channels::get(&state.db.pool, channel_id)
        .await?
        .filter(|channel| channel.guild_id == guild_id && channel.kind.is_voice());
    match found {
        Some(channel) if sees(state, guild_id, actor, channel.id).await? => Ok(Some(channel.id)),
        _ => Err(invalid("channel_id must name a voice channel of the guild")),
    }
}

pub(crate) async fn shown_to(
    state: &AppState,
    viewer: UserId,
    event: GuildEvent,
) -> AppResult<GuildEvent> {
    let channel_id = match event.channel_id {
        Some(channel_id) if sees(state, event.guild_id, viewer, channel_id).await? => {
            Some(channel_id)
        }
        _ => None,
    };
    Ok(GuildEvent {
        channel_id,
        ..event
    })
}

fn broadcast(event: &GuildEvent) -> GuildEvent {
    GuildEvent {
        interested: false,
        reminder_at: None,
        ..event.clone()
    }
}

fn announce(state: &AppState, name: &str, event: &GuildEvent) {
    let _ = state.events.send(GatewayEvent::guild(
        event.guild_id,
        name,
        GatewayEvent::payload(&broadcast(event)),
    ));
}

pub(super) async fn room_reread(state: &AppState, channel_id: ChannelId) -> AppResult<()> {
    for event in guild_events::upcoming_in(&state.db.pool, channel_id, now()).await? {
        announce(state, GUILD_EVENT_UPDATE, &event);
    }
    Ok(())
}

pub(super) async fn adult_rooms_reread(state: &AppState, member: UserId) -> AppResult<()> {
    for event in guild_events::upcoming_in_adult_rooms(&state.db.pool, member, now()).await? {
        let _ = state.events.send(GatewayEvent::user(
            member,
            GUILD_EVENT_UPDATE,
            GatewayEvent::payload(&event),
        ));
    }
    Ok(())
}

async fn known_event(
    state: &AppState,
    guild_id: GuildId,
    event_id: u64,
    viewer: UserId,
) -> AppResult<GuildEvent> {
    guild_events::get(
        &state.db.pool,
        guild_id,
        GuildEventId::from_u64(event_id),
        viewer,
        now(),
    )
    .await?
    .ok_or(AppError::NotFound)
}

fn throttle_changes(state: &AppState, user_id: UserId) -> AppResult<()> {
    state.throttle(
        &format!("guild-event:{user_id}"),
        CHANGE_LIMIT,
        CHANGE_WINDOW,
    )
}

pub async fn list(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
) -> AppResult<Json<Vec<GuildEvent>>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_member(&state, guild_id, user.id).await?;
    let visible: HashSet<ChannelId> = roles::listed_channel_ids(&state.db.pool, guild_id, user.id)
        .await?
        .unwrap_or_default()
        .into_iter()
        .collect();
    let mut listed = guild_events::list(&state.db.pool, guild_id, user.id, now()).await?;
    for event in &mut listed {
        event.channel_id = event.channel_id.filter(|room| visible.contains(room));
    }
    Ok(Json(listed))
}

pub async fn create(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
    Json(body): Json<CreateGuildEventRequest>,
) -> AppResult<Json<GuildEvent>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_permission(&state, guild_id, user.id, Permissions::MANAGE_GUILD).await?;
    let name = validated_name(&body.name)?;
    let description = validated_description(&body.description)?;
    let current = now();
    validated_window(body.starts_at, body.ends_at, current)?;
    let channel_id = validated_channel(&state, guild_id, user.id, body.channel_id).await?;
    throttle_changes(&state, user.id)?;
    let event = GuildEvent {
        id: state.next_id().await,
        guild_id,
        channel_id,
        creator_id: user.id,
        name,
        description,
        starts_at: body.starts_at,
        ends_at: body.ends_at,
        status: GuildEventStatus::Scheduled.at(body.starts_at, body.ends_at, current),
        interested_count: 0,
        interested: false,
        reminder_at: None,
    };
    if !guild_events::insert(&state.db.pool, &event, current).await? {
        return Err(invalid(format!(
            "a guild cannot hold more than {GUILD_EVENTS_MAX} upcoming events"
        )));
    }
    announce(&state, GUILD_EVENT_CREATE, &event);
    Ok(Json(event))
}

fn merged(
    current: &GuildEvent,
    body: &UpdateGuildEventRequest,
    channel_id: Option<ChannelId>,
    now: i64,
) -> AppResult<GuildEvent> {
    if current.status.is_over() {
        return Err(invalid("this event is over"));
    }
    let name = match &body.name {
        Some(name) => validated_name(name)?,
        None => current.name.clone(),
    };
    let description = match &body.description {
        Some(description) => validated_description(description)?,
        None => current.description.clone(),
    };
    let starts_at = body.starts_at.unwrap_or(current.starts_at);
    let ends_at = body.ends_at.unwrap_or(current.ends_at);
    let rescheduled = starts_at != current.starts_at || ends_at != current.ends_at;
    if starts_at != current.starts_at && current.status != GuildEventStatus::Scheduled {
        return Err(invalid("an event that has started cannot be moved"));
    }
    if rescheduled {
        validated_window(starts_at, ends_at, now)?;
    }
    let status = match body.status {
        Some(next) if next == current.status => current.status,
        Some(next) if current.status.can_become(next) => next,
        Some(_) => return Err(invalid(
            "status can only go from scheduled to active or canceled, and from active to completed",
        )),
        None => current.status,
    };
    Ok(GuildEvent {
        channel_id,
        name,
        description,
        starts_at,
        ends_at,
        status,
        ..current.clone()
    })
}

pub async fn update(
    State(state): State<AppState>,
    user: AuthUser,
    Path((guild_id, event_id)): Path<(u64, u64)>,
    Json(body): Json<UpdateGuildEventRequest>,
) -> AppResult<Json<GuildEvent>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_permission(&state, guild_id, user.id, Permissions::MANAGE_GUILD).await?;
    if body.is_empty() {
        return Err(invalid("at least one field is required"));
    }
    let current = known_event(&state, guild_id, event_id, user.id).await?;
    let shown = shown_to(&state, user.id, current.clone()).await?;
    let channel_id = match body.channel_id {
        Some(requested) if requested != shown.channel_id => {
            validated_channel(&state, guild_id, user.id, requested).await?
        }
        _ => current.channel_id,
    };
    let next = merged(&current, &body, channel_id, now())?;
    throttle_changes(&state, user.id)?;
    if next == current {
        return Ok(Json(shown));
    }
    if !guild_events::update(&state.db.pool, &next).await? {
        return Err(AppError::NotFound);
    }
    let updated = known_event(&state, guild_id, event_id, user.id).await?;
    announce(&state, GUILD_EVENT_UPDATE, &updated);
    Ok(Json(shown_to(&state, user.id, updated).await?))
}

pub async fn remove(
    State(state): State<AppState>,
    user: AuthUser,
    Path((guild_id, event_id)): Path<(u64, u64)>,
) -> AppResult<&'static str> {
    let guild_id = GuildId::from_u64(guild_id);
    require_permission(&state, guild_id, user.id, Permissions::MANAGE_GUILD).await?;
    throttle_changes(&state, user.id)?;
    let id = GuildEventId::from_u64(event_id);
    if !guild_events::delete(&state.db.pool, guild_id, id).await? {
        return Err(AppError::NotFound);
    }
    let _ = state.events.send(GatewayEvent::guild(
        guild_id,
        GUILD_EVENT_DELETE,
        GatewayEvent::payload(&GuildEventDeleteEvent { guild_id, id }),
    ));
    Ok("ok")
}

async fn set_interest(
    state: &AppState,
    user_id: UserId,
    guild_id: u64,
    event_id: u64,
    wanted: bool,
) -> AppResult<GuildEvent> {
    let guild_id = GuildId::from_u64(guild_id);
    require_member(state, guild_id, user_id).await?;
    let event = known_event(state, guild_id, event_id, user_id).await?;
    if event.status.is_over() {
        return Err(invalid("this event is over"));
    }
    state.throttle(
        &format!("guild-event-interest:{user_id}"),
        INTEREST_LIMIT,
        INTEREST_WINDOW,
    )?;
    let interest =
        guild_events::set_interested(&state.db.pool, event.id, user_id, wanted, now()).await?;
    if interest.changed {
        let name = if wanted {
            GUILD_EVENT_USER_ADD
        } else {
            GUILD_EVENT_USER_REMOVE
        };
        let _ = state.events.send(GatewayEvent::guild(
            guild_id,
            name,
            GatewayEvent::payload(&GuildEventUserEvent {
                guild_id,
                event_id: event.id,
                user_id,
                interested_count: interest.count,
            }),
        ));
    }
    let seen = known_event(state, guild_id, event.id.as_u64(), user_id).await?;
    let seen = shown_to(state, user_id, seen).await?;
    Ok(GuildEvent {
        interested: wanted,
        interested_count: interest.count,
        ..seen
    })
}

pub async fn interested(
    State(state): State<AppState>,
    user: AuthUser,
    Path((guild_id, event_id)): Path<(u64, u64)>,
) -> AppResult<Json<GuildEvent>> {
    Ok(Json(
        set_interest(&state, user.id, guild_id, event_id, true).await?,
    ))
}

pub async fn uninterested(
    State(state): State<AppState>,
    user: AuthUser,
    Path((guild_id, event_id)): Path<(u64, u64)>,
) -> AppResult<Json<GuildEvent>> {
    Ok(Json(
        set_interest(&state, user.id, guild_id, event_id, false).await?,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_800_000_000;

    fn event(status: GuildEventStatus) -> GuildEvent {
        GuildEvent {
            id: GuildEventId::from_u64(70),
            guild_id: GuildId::from_u64(1),
            channel_id: None,
            creator_id: UserId::from_u64(7),
            name: "Soirée jeux".into(),
            description: String::new(),
            starts_at: NOW + 3600,
            ends_at: Some(NOW + 7200),
            status,
            interested_count: 4,
            interested: true,
            reminder_at: None,
        }
    }

    fn rejected<T>(result: AppResult<T>) -> bool {
        matches!(result, Err(AppError::BadRequest(_)))
    }

    #[test]
    fn names_descriptions_and_windows_are_bounded() {
        assert_eq!(validated_name("  Soirée ").unwrap(), "Soirée");
        assert!(rejected(validated_name("  ")));
        assert!(rejected(validated_name(
            &"a".repeat(GUILD_EVENT_NAME_MAX_CHARS + 1)
        )));
        assert_eq!(
            validated_description(" ligne 1\nligne 2 ").unwrap(),
            "ligne 1\nligne 2"
        );
        assert!(rejected(validated_description(
            &"a".repeat(GUILD_EVENT_DESCRIPTION_MAX_CHARS + 1)
        )));
        assert!(validated_window(NOW + 60, None, NOW).is_ok());
        assert!(validated_window(NOW - START_TOLERANCE_SECS, Some(NOW + 60), NOW).is_ok());
        assert!(rejected(validated_window(
            NOW - START_TOLERANCE_SECS - 1,
            None,
            NOW
        )));
        assert!(rejected(validated_window(NOW + 60, Some(NOW + 60), NOW)));
        assert!(rejected(validated_window(
            NOW + GUILD_EVENT_MAX_HORIZON_SECS + 1,
            None,
            NOW
        )));
    }

    #[test]
    fn updates_merge_over_the_event_and_only_move_its_status_forward() {
        let scheduled = event(GuildEventStatus::Scheduled);
        let renamed = merged(
            &scheduled,
            &UpdateGuildEventRequest {
                name: Some(" Tournoi ".into()),
                ..UpdateGuildEventRequest::default()
            },
            None,
            NOW,
        )
        .unwrap();
        assert_eq!(renamed.name, "Tournoi");
        assert_eq!(renamed.starts_at, scheduled.starts_at);
        assert_eq!(renamed.interested_count, 4);
        let started = merged(
            &scheduled,
            &UpdateGuildEventRequest {
                status: Some(GuildEventStatus::Active),
                ..UpdateGuildEventRequest::default()
            },
            None,
            NOW,
        )
        .unwrap();
        assert_eq!(started.status, GuildEventStatus::Active);
        let open_ended = merged(
            &scheduled,
            &UpdateGuildEventRequest {
                ends_at: Some(None),
                ..UpdateGuildEventRequest::default()
            },
            None,
            NOW,
        )
        .unwrap();
        assert_eq!(open_ended.ends_at, None);
        let active = event(GuildEventStatus::Active);
        assert!(rejected(merged(
            &active,
            &UpdateGuildEventRequest {
                starts_at: Some(NOW + 60),
                ..UpdateGuildEventRequest::default()
            },
            None,
            NOW,
        )));
        assert!(rejected(merged(
            &active,
            &UpdateGuildEventRequest {
                status: Some(GuildEventStatus::Canceled),
                ..UpdateGuildEventRequest::default()
            },
            None,
            NOW,
        )));
        assert!(rejected(merged(
            &event(GuildEventStatus::Completed),
            &UpdateGuildEventRequest {
                name: Some("Trop tard".into()),
                ..UpdateGuildEventRequest::default()
            },
            None,
            NOW,
        )));
        assert!(!broadcast(&scheduled).interested);
        assert_eq!(broadcast(&scheduled).interested_count, 4);
    }
}
