use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::gateway::dispatcher::GatewayEvent;
use crate::gateway::presence;
use crate::gateway::voice_round::Change;
use crate::gateway::voice_state::rounds::Mark;
use crate::state::AppState;
use axum::extract::State;
use axum::routing::get;
use axum::{Json, Router};
use rcord_db::repos::family::Moment;
use rcord_db::repos::safety::{self, Protection};
use rcord_db::repos::{channels, roles};
use rcord_proto::gateway::{ChannelDeleteEvent, CHANNEL_CREATE, CHANNEL_DELETE};
use rcord_proto::ids::{ChannelId, GuildId, UserId};
use rcord_proto::rest::Channel;
use rcord_proto::safety::{
    FamilySetting, SafetySettings, UpdateSafetyRequest, FAMILY_REFUSED, FAMILY_REFUSED_CODE,
    PROTECTED_ACCOUNT, PROTECTED_ACCOUNT_CODE, PROTECTION_LOCKED, PROTECTION_LOCKED_CODE,
    USER_SAFETY_UPDATE,
};
use rcord_proto::{Permissions, ProtoError};
use std::time::Duration;

const CHANGE_LIMIT: u32 = 20;
const CHANGE_WINDOW: Duration = Duration::from_secs(60);

pub fn routes() -> Router<AppState> {
    Router::new().route("/users/@me/safety", get(show).patch(update))
}

pub(super) fn refusal(code: i32, message: &str) -> AppError {
    AppError::Refused(ProtoError::new(code, message))
}

pub async fn show(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<Json<SafetySettings>> {
    Ok(Json(safety::settings(&state.db.pool, user.id).await?))
}

pub async fn update(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<UpdateSafetyRequest>,
) -> AppResult<Json<SafetySettings>> {
    state.throttle(&format!("safety:{}", user.id), CHANGE_LIMIT, CHANGE_WINDOW)?;
    if body.protected == Some(true) && body.age_confirmed == Some(true) {
        return Err(refusal(PROTECTED_ACCOUNT_CODE, PROTECTED_ACCOUNT));
    }
    let pool = &state.db.pool;
    let before = safety::settings(pool, user.id).await?;
    let change = Change::of(&state, Mark::Person(user.id));
    if let Some(protected) = body.protected {
        match change
            .write(safety::set_protected(pool, user.id, protected))
            .await?
        {
            Protection::Changed | Protection::Unchanged => {}
            Protection::Unknown => return Err(AppError::NotFound),
            Protection::Locked => return Err(refusal(PROTECTION_LOCKED_CODE, PROTECTION_LOCKED)),
            Protection::Parent => return Err(refusal(FAMILY_REFUSED_CODE, FAMILY_REFUSED)),
        }
    }
    if let Some(confirmed) = body.age_confirmed {
        let now = AppState::now_secs() as i64;
        let stored = change
            .write(safety::set_age_confirmed(pool, user.id, confirmed, now))
            .await?;
        if !stored && confirmed {
            return Err(refusal(PROTECTED_ACCOUNT_CODE, PROTECTED_ACCOUNT));
        }
    }
    if let Some(media) = body.sensitive_media {
        safety::set_sensitive_media(pool, user.id, media).await?;
    }
    let after = safety::settings(pool, user.id).await?;
    let shielded = before.protected != after.protected;
    if shielded || before.age_confirmed != after.age_confirmed {
        change.followed().await;
        standing_changed(&state, user.id, after, shielded).await?;
    } else if before != after {
        tell(&state, user.id, after);
    }
    if shielded {
        super::family::witness(&state, user.id, Moment::Setting(FamilySetting::Protection)).await;
    }
    Ok(Json(after))
}

pub(super) fn tell(state: &AppState, user_id: UserId, settings: SafetySettings) {
    let _ = state.events.send(GatewayEvent::user(
        user_id,
        USER_SAFETY_UPDATE,
        GatewayEvent::payload(&settings),
    ));
}

async fn standing_changed(
    state: &AppState,
    user_id: UserId,
    settings: SafetySettings,
    shielded: bool,
) -> AppResult<()> {
    let pool = &state.db.pool;
    let guild_ids = safety::guilds_with_adult_rooms(pool, user_id).await?;
    for guild_id in &guild_ids {
        state.access.revoke_guild(*guild_id);
    }
    tell(state, user_id, settings);
    if !shielded {
        return Ok(());
    }
    if settings.protected {
        super::personal_apps::tell(state, &[user_id]);
    }
    super::guild_events::adult_rooms_reread(state, user_id).await?;
    presence::shelter(user_id, settings.protected);
    presence::broadcast(state, user_id).await;
    for guild_id in guild_ids {
        for channel_id in roles::adult_rooms_open_by_role(pool, guild_id, user_id).await? {
            if settings.protected {
                withdraw(state, user_id, guild_id, channel_id);
            } else if let Some(channel) = channels::get(pool, channel_id).await? {
                hand_over(state, user_id, &channel).await?;
            }
        }
    }
    Ok(())
}

fn withdraw(state: &AppState, user_id: UserId, guild_id: GuildId, channel_id: ChannelId) {
    let _ = state.events.send(GatewayEvent::user(
        user_id,
        CHANNEL_DELETE,
        GatewayEvent::payload(&ChannelDeleteEvent {
            id: channel_id,
            guild_id,
        }),
    ));
}

async fn hand_over(state: &AppState, user_id: UserId, channel: &Channel) -> AppResult<()> {
    let listed =
        roles::listed_permissions(&state.db.pool, channel.guild_id, channel.id, user_id).await?;
    if listed.is_some_and(|granted| granted.contains(Permissions::VIEW_CHANNEL)) {
        let shown = super::channels::with_overwrites(state, channel.clone()).await?;
        let _ = state.events.send(GatewayEvent::user(
            user_id,
            CHANNEL_CREATE,
            GatewayEvent::payload(&shown),
        ));
    }
    Ok(())
}

pub(super) async fn room_changed(state: &AppState, channel: &Channel) -> AppResult<()> {
    let pool = &state.db.pool;
    let guild_id = channel.guild_id;
    super::channels::announce_new_reading(state, channel);
    for user_id in safety::protected_members(pool, guild_id).await? {
        if !channel.nsfw {
            hand_over(state, user_id, channel).await?;
        } else if roles::adult_rooms_open_by_role(pool, guild_id, user_id)
            .await?
            .contains(&channel.id)
        {
            withdraw(state, user_id, guild_id, channel.id);
        }
    }
    super::guild_events::room_reread(state, channel.id).await
}
