use super::audit::Audit;
use super::guilds::require_member;
use super::message_requests::refuse_held;
use crate::auth::{AuthUser, Caller};
use crate::error::{AppError, AppResult};
use crate::gateway::calls;
use crate::gateway::dispatcher::GatewayEvent;
use crate::gateway::presence;
use crate::gateway::voice_places;
use crate::gateway::voice_rights::{self, Entry, Holder, Standing as Confirmed};
use crate::gateway::voice_round::Change;
use crate::gateway::voice_state::rounds::Mark;
use crate::gateway::voice_state::{self, Joined, VoiceState};
use crate::metrics;
use crate::sfu_link::SfuError;
use crate::state::AppState;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::Json;
use rand::RngCore;
use rcord_common::time::unix_now_secs;
use rcord_db::repos::voice::Moderation;
use rcord_db::repos::{channels, guilds, roles, voice};
use rcord_proto::error::VOICE_ENTRY_ENDED_CODE;
use rcord_proto::gateway::{VoiceStateEvent, PRIORITY_SPEAKER_REFUSED};
use rcord_proto::ids::{ChannelId, GuildId, UserId};
use rcord_proto::moderation::AuditActionType;
use rcord_proto::rest::{Channel, ChannelType};
use rcord_proto::voice::{
    SfuCommand, SfuLimits, SfuOfferRequest, SfuOfferResponse, SfuParticipantStatus, SfuProbeToken,
    SfuPublication, SfuReply, TrackKind, VoiceAgreementsRequest, VoiceCodecUpdate,
    VoiceJoinRequest, VoiceMode, VoiceModeration, VoiceServerUpdate, VoiceStreamRequest,
    VoiceTarget, VoiceTokenClaims, AGREEMENTS_NONCE_MAX_BYTES, SFU_MID_MAX_BYTES,
    SFU_PUBLICATIONS_MAX, SFU_SDP_MAX_BYTES, SFU_SUBSCRIPTIONS_MAX,
};
use rcord_proto::Permissions;
use std::time::Duration;

const JOIN_LIMIT: u32 = 20;
const JOIN_WINDOW: Duration = Duration::from_secs(60);
const OFFER_LIMIT: u32 = 60;
const OFFER_WINDOW: Duration = Duration::from_secs(60);
const MODERATION_LIMIT: u32 = 30;
const MODERATION_WINDOW: Duration = Duration::from_secs(60);
const STREAM_LIMIT: u32 = 30;
const STREAM_WINDOW: Duration = Duration::from_secs(60);
const WHISPER_LIMIT: u32 = 120;
const WHISPER_WINDOW: Duration = Duration::from_secs(60);
const PROBE_LIMIT: u32 = 6;
const PROBE_WINDOW: Duration = Duration::from_secs(60);
const SEAT_HELD_ELSEWHERE: &str =
    "another device holds this voice seat: only that device changes or ends it";
const STATS_LIMIT: u32 = 45;
const STATS_WINDOW: Duration = Duration::from_secs(60);

fn held_seat(state: &AppState, user: &AuthUser) -> Option<VoiceState> {
    state
        .voice
        .get(user.id)
        .filter(|seat| seat.held_by(user.session_id))
}

fn not_back(state: &AppState, user: &AuthUser, target: VoiceTarget, error: AppError) -> AppError {
    match state.voice.ask_back(user.id, user.session_id) {
        None => AppError::VoiceSeatEnded,
        Some(place) if place != target || cut_short(&error) => AppError::VoiceRightsUnreadable,
        Some(_) => {
            if lost_right(&error) {
                state.voice.turn_away(user.id);
            }
            error
        }
    }
}

fn cut_short(error: &AppError) -> bool {
    match error {
        AppError::BadRequest(_) => true,
        AppError::Proto(refusal) => refusal.code == VOICE_ENTRY_ENDED_CODE,
        _ => false,
    }
}

fn lost_right(refusal: &AppError) -> bool {
    matches!(
        refusal,
        AppError::Unauthorized
            | AppError::Forbidden
            | AppError::Refused(_)
            | AppError::NotFound
            | AppError::TimedOut(_)
    )
}

async fn closed_door(state: &AppState, user_id: UserId, target: VoiceTarget) -> AppError {
    let room = target.channel_id().as_u64();
    match super::roles::channel_access(state, room, user_id).await {
        Err(asked @ AppError::Refused(_)) if target.guild_id().is_some() => asked,
        _ => AppError::Forbidden,
    }
}

pub async fn join(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<VoiceJoinRequest>,
) -> AppResult<Json<VoiceServerUpdate>> {
    let mut target = body.target().ok_or_else(|| {
        AppError::BadRequest("name guild_id and channel_id, or dm_id alone".into())
    })?;
    state.throttle(&format!("voice:{}", user.id), JOIN_LIMIT, JOIN_WINDOW)?;
    if body.returning {
        voice_places::recall(&state).await.map_err(|error| {
            tracing::warn!(%error, "a voice return waits for the kept places to be read");
            AppError::VoiceRightsUnreadable
        })?;
        target = state
            .voice
            .ask_back(user.id, user.session_id)
            .ok_or(AppError::VoiceSeatEnded)?;
    } else {
        state.voice.ask_in(user.id, target);
    }
    if let VoiceTarget::Dm(dm_id) = target {
        refuse_held(&state, dm_id, user.id)
            .await
            .map_err(voice_rights::shown)?;
    }
    let preferred = if state.sfu.reachable().await {
        VoiceMode::Sfu
    } else {
        VoiceMode::P2p
    };
    let entry = seat_or_spawn(&state, &user, target, preferred, &body);
    let entered = if body.returning {
        voice_state::coming_back(entry).await
    } else {
        entry.await
    };
    let joined = match entered {
        Ok((joined, room)) => {
            target = room;
            joined
        }
        Err(error) if body.returning => return Err(not_back(&state, &user, target, error)),
        Err(AppError::Forbidden) => return Err(closed_door(&state, user.id, target).await),
        Err(error) => return Err(error),
    };
    metrics::voice_join_total();
    let ssrc = rand::thread_rng().next_u32().max(1);
    let secret = &state.config.voice_token_secret;
    let (endpoint, token) = if secret.is_empty() {
        (None, None)
    } else {
        let claims = VoiceTokenClaims {
            user_id: user.id,
            guild_id: target.guild_id(),
            channel_id: target.channel_id(),
            exp: unix_now_secs().saturating_add(state.config.voice_token_ttl_secs),
            ssrc,
        };
        let endpoint = format!(
            "{}:{}",
            state.config.public_host, state.config.voice_public_port
        );
        (Some(endpoint), Some(claims.encode_signed(secret)))
    };
    if let Some(previous) = joined.previous {
        voice_state::moved(&state, user.id, &previous, target, Some(user.session_id));
    }
    if let Some(current) = state.voice.get(user.id) {
        voice_state::announce_state(&state, user.id, &current);
        voice_state::greet_whispers(&state, user.id);
        if current.on_stage() {
            super::stage::announce_later(&state, current.channel_id);
        }
        let entered_new_channel = joined
            .previous
            .as_ref()
            .is_none_or(|previous| previous.channel_id != current.channel_id);
        if current.guild_id.is_some() && entered_new_channel {
            super::sounds::play_entrance(&state, user.id).await;
        }
        let called = current.guild_id.is_none() && entered_new_channel;
        if called && state.voice.first_entry(current.channel_id, user.id) && !body.returning {
            super::family::witness(&state, user.id, rcord_db::repos::family::Moment::VoiceCall)
                .await;
        }
    }
    if let VoiceTarget::Dm(dm_id) = target {
        match joined.ring {
            Some(epoch) => {
                calls::ring(&state, dm_id, epoch);
            }
            None => calls::refresh(&state, dm_id),
        }
    }
    let participants = joined
        .participants
        .into_iter()
        .filter(|peer| presence::is_connected(*peer))
        .filter(|peer| {
            joined.mode == VoiceMode::Sfu
                || !state.voice.get(*peer).is_some_and(|current| current.bot)
        })
        .collect();
    Ok(Json(VoiceServerUpdate {
        guild_id: target.guild_id(),
        channel_id: target.channel_id(),
        dm_id: match target {
            VoiceTarget::Dm(dm_id) => Some(dm_id),
            VoiceTarget::Guild { .. } => None,
        },
        mode: joined.mode,
        endpoint,
        token,
        ssrc,
        participants,
        ice_servers: state.config.stun_servers.clone(),
        turn: state.turn.credentials(user.id, AppState::now_secs()),
        encrypted: joined.encrypted,
    }))
}

async fn hosts_room(
    state: &AppState,
    guild_owner: UserId,
    guild_id: GuildId,
    channel_id: ChannelId,
    actor: UserId,
    target: UserId,
) -> AppResult<bool> {
    if actor == target || target == guild_owner {
        return Ok(false);
    }
    let owned = channels::get(&state.db.pool, channel_id)
        .await?
        .is_some_and(|channel| channel.temp_voice_owner_id == Some(actor));
    if !owned {
        return Ok(false);
    }
    let manager = rcord_db::repos::guilds::member_permissions(&state.db.pool, guild_id, target)
        .await?
        .grants(Permissions::MANAGE_CHANNELS);
    Ok(!manager)
}

async fn discard_spawned(state: &AppState, channel: &Channel) {
    if let Err(error) = super::voice_channels::remove_temporary(state, channel).await {
        tracing::warn!(%error, channel_id = %channel.id, "an unused temporary voice channel could not be removed");
    }
}

async fn seat_or_spawn(
    state: &AppState,
    user: &AuthUser,
    target: VoiceTarget,
    preferred: VoiceMode,
    asked: &VoiceJoinRequest,
) -> AppResult<(Joined, VoiceTarget)> {
    let holder = Holder {
        session: Some(user.session_id),
        bot: false,
        encrypts: asked.encrypts_media,
    };
    let entry = voice_rights::enter(state, user.id, target, holder, preferred).await?;
    if let Entry::Seated(joined) = entry {
        return Ok((joined, target));
    }
    if asked.returning {
        return Err(AppError::VoiceSeatEnded);
    }
    let generator = channels::get(&state.db.pool, target.channel_id())
        .await
        .map_err(|error| voice_rights::shown(error.into()))?
        .ok_or(AppError::NotFound)?;
    let created = super::voice_channels::spawn_temporary(state, &generator, user.id)
        .await
        .map_err(voice_rights::shown)?;
    let own = VoiceTarget::Guild {
        guild_id: created.guild_id,
        channel_id: created.id,
    };
    let refusal = match voice_rights::enter(state, user.id, own, holder, preferred).await {
        Ok(Entry::Seated(joined)) => return Ok((joined, own)),
        Ok(Entry::Generator) => AppError::NotFound,
        Err(error) => error,
    };
    discard_spawned(state, &created).await;
    Err(refusal)
}

async fn confirmed(state: &AppState, user_id: UserId, seat: &VoiceState) -> AppResult<VoiceState> {
    match voice_rights::confirm(state, user_id, user_id, seat).await {
        Confirmed::Kept(current) => Ok(current),
        Confirmed::Ended(error) => Err(error),
        Confirmed::Unread => Err(AppError::VoiceRightsUnreadable),
    }
}

pub async fn leave(State(state): State<AppState>, user: AuthUser) -> AppResult<&'static str> {
    if state
        .voice
        .get(user.id)
        .is_some_and(|seat| !seat.held_by(user.session_id))
    {
        return Err(AppError::BadRequest(SEAT_HELD_ELSEWHERE.into()));
    }
    voice_state::leave(&state, user.id);
    Ok("ok")
}

pub async fn probe_token(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<Json<SfuProbeToken>> {
    let current = held_seat(&state, &user).ok_or_else(|| {
        AppError::BadRequest("join a voice channel before probing the SFU".into())
    })?;
    if state.voice.mode_of(current.channel_id) != Some(VoiceMode::Sfu) {
        return Err(AppError::BadRequest(
            "this voice channel uses peer-to-peer mode".into(),
        ));
    }
    let secret = &state.config.voice_token_secret;
    if secret.is_empty() {
        return Err(AppError::Unavailable);
    }
    state.throttle(
        &format!("voice-probe:{}", user.id),
        PROBE_LIMIT,
        PROBE_WINDOW,
    )?;
    let ssrc = rand::thread_rng().next_u32().max(1);
    let claims = VoiceTokenClaims {
        user_id: user.id,
        guild_id: current.guild_id,
        channel_id: current.channel_id,
        exp: unix_now_secs().saturating_add(state.config.voice_token_ttl_secs),
        ssrc,
    };
    Ok(Json(SfuProbeToken {
        channel_id: current.channel_id,
        token: claims.encode_signed(secret),
        ssrc,
    }))
}

pub async fn agreements(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<VoiceAgreementsRequest>,
) -> AppResult<StatusCode> {
    if !body.is_valid() {
        return Err(AppError::BadRequest(format!(
            "nonce must contain between 1 and {AGREEMENTS_NONCE_MAX_BYTES} printable ASCII characters"
        )));
    }
    let current = held_seat(&state, &user).ok_or_else(|| {
        AppError::BadRequest("join a voice channel before asking for its agreements".into())
    })?;
    state.throttle(
        &format!("voice-agreements:{}", user.id),
        WHISPER_LIMIT,
        WHISPER_WINDOW,
    )?;
    voice_state::tell_agreements(&state, user.id, &current, body.nonce);
    Ok(StatusCode::ACCEPTED)
}

fn withdraw_consents(
    state: &AppState,
    user_id: UserId,
    channel_id: ChannelId,
    body: &VoiceStreamRequest,
) {
    let withdraws = |consent: Option<bool>| consent == Some(false);
    if !withdraws(body.allow_voice_replay) && !withdraws(body.allow_stream_clips) {
        return;
    }
    let repeats = state
        .throttle(
            &format!("voice-withdrawal:{user_id}"),
            WHISPER_LIMIT,
            WHISPER_WINDOW,
        )
        .is_ok();
    if withdraws(body.allow_voice_replay) {
        voice_state::apply_replay(state, user_id, channel_id, false, repeats);
    }
    if withdraws(body.allow_stream_clips) {
        voice_state::apply_stream_clips(state, user_id, channel_id, false, repeats);
    }
}

pub async fn stream(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<VoiceStreamRequest>,
) -> AppResult<Json<VoiceStateEvent>> {
    if body.is_empty() {
        return Err(AppError::BadRequest(
            "self_stream, self_video, whisper_targets, priority_speaking, allow_voice_replay or allow_stream_clips is required"
                .into(),
        ));
    }
    let mut current = state.voice.get(user.id).ok_or_else(|| {
        AppError::BadRequest("join a voice channel before changing the voice state".into())
    })?;
    withdraw_consents(&state, user.id, current.channel_id, &body);
    if !current.held_by(user.session_id) && !body.only_withdraws_consents() {
        return Err(AppError::BadRequest(SEAT_HELD_ELSEWHERE.into()));
    }
    let publishes = body.priority_speaking == Some(true)
        || body.self_stream == Some(true)
        || body.self_video == Some(true)
        || body
            .whisper_targets
            .as_deref()
            .is_some_and(|targets| !targets.is_empty());
    if current.stage_listener() && publishes {
        return Err(super::stage::listener_refusal());
    }
    let prioritizes = body.priority_speaking == Some(true);
    let wanted = voice_state::VoiceFlags {
        self_stream: body.self_stream.unwrap_or(current.self_stream),
        self_video: body.self_video.unwrap_or(current.self_video),
        ..current.flags()
    };
    let shows_more = body.changes_video() && wanted.enables_video_over(&current.flags());
    if prioritizes && current.guild_id.is_none() {
        return Err(AppError::BadRequest(PRIORITY_SPEAKER_REFUSED.into()));
    }
    if body.priority_speaking.is_some() {
        state.throttle(
            &format!("voice-priority:{}", user.id),
            WHISPER_LIMIT,
            WHISPER_WINDOW,
        )?;
    }
    if body.changes_video() {
        state.throttle(
            &format!("voice-stream:{}", user.id),
            STREAM_LIMIT,
            STREAM_WINDOW,
        )?;
    }
    if prioritizes || shows_more {
        current = confirmed(&state, user.id, &current).await?;
        if current.stage_listener() {
            return Err(super::stage::listener_refusal());
        }
        if prioritizes && (current.server_mute || current.speak_denied) {
            return Err(AppError::BadRequest(PRIORITY_SPEAKER_REFUSED.into()));
        }
        if (prioritizes && !current.may_prioritize) || (shows_more && !current.may_stream) {
            return Err(AppError::Forbidden);
        }
    }
    if current.guild_id.is_none() && wanted.self_video && !current.self_video {
        super::family::call_filmed(&state, user.id).await;
    }
    if let Some(speaking) = body.priority_speaking {
        voice_state::apply_priority(&state, user.id, current.channel_id, speaking);
    }
    if body.allow_voice_replay == Some(true) {
        state.throttle(
            &format!("voice-replay:{}", user.id),
            WHISPER_LIMIT,
            WHISPER_WINDOW,
        )?;
        voice_state::apply_replay(&state, user.id, current.channel_id, true, false);
    }
    if body.allow_stream_clips == Some(true) {
        state.throttle(
            &format!("voice-clips:{}", user.id),
            WHISPER_LIMIT,
            WHISPER_WINDOW,
        )?;
        voice_state::apply_stream_clips(&state, user.id, current.channel_id, true, false);
    }
    if let Some(targets) = body.whisper_targets.as_deref() {
        state.throttle(
            &format!("voice-whisper:{}", user.id),
            WHISPER_LIMIT,
            WHISPER_WINDOW,
        )?;
        voice_state::apply_whisper(&state, user.id, current.channel_id, targets)
            .await
            .map_err(|refusal| match refusal {
                voice_state::WhisperRefusal::Unavailable => AppError::Unavailable,
                other => AppError::BadRequest(other.reason()),
            })?;
    }
    if body.changes_video() {
        let latest = state.voice.get(user.id).unwrap_or(current).flags();
        let flags = voice_state::VoiceFlags {
            self_stream: body.self_stream.unwrap_or(latest.self_stream),
            self_video: body.self_video.unwrap_or(latest.self_video),
            ..latest
        };
        voice_state::apply_flags(&state, user.id, current.channel_id, flags);
    }
    let latest = state.voice.get(user.id).unwrap_or(current);
    Ok(Json(latest.event(user.id)))
}

fn validated_offer(body: &SfuOfferRequest) -> AppResult<()> {
    match body.sdp.as_deref() {
        Some(sdp) if sdp.is_empty() || sdp.len() > SFU_SDP_MAX_BYTES => {
            return Err(AppError::BadRequest(format!(
                "sdp must contain between 1 and {SFU_SDP_MAX_BYTES} bytes"
            )));
        }
        None if body.session.is_none() => {
            return Err(AppError::BadRequest(
                "a subscription update without sdp needs the session".into(),
            ));
        }
        _ => {}
    }
    if body.subscriptions.len() > SFU_SUBSCRIPTIONS_MAX {
        return Err(AppError::BadRequest(format!(
            "at most {SFU_SUBSCRIPTIONS_MAX} subscriptions are accepted"
        )));
    }
    let printable = |mid: &str| {
        !mid.is_empty()
            && mid.len() <= SFU_MID_MAX_BYTES
            && mid.chars().all(|c| c.is_ascii_graphic())
    };
    if !body
        .subscriptions
        .iter()
        .all(|subscription| printable(&subscription.mid))
    {
        return Err(AppError::BadRequest(format!(
            "every subscription needs a printable mid of at most {SFU_MID_MAX_BYTES} bytes"
        )));
    }
    if body.publications.len() > SFU_PUBLICATIONS_MAX {
        return Err(AppError::BadRequest(format!(
            "at most {SFU_PUBLICATIONS_MAX} video publications are accepted"
        )));
    }
    if !body
        .publications
        .iter()
        .all(|publication| printable(&publication.mid))
    {
        return Err(AppError::BadRequest(format!(
            "every publication needs a printable mid of at most {SFU_MID_MAX_BYTES} bytes"
        )));
    }
    if !body.publications.iter().all(SfuPublication::is_valid_track) {
        return Err(AppError::BadRequest(
            "only the screen can publish an audio track".into(),
        ));
    }
    if body.subscriptions.iter().any(|subscription| {
        subscription.track == TrackKind::Audio && !subscription.is_screen_audio()
    }) {
        return Err(AppError::BadRequest(
            "only the screen carries an audio track".into(),
        ));
    }
    let doubled = body
        .publications
        .iter()
        .enumerate()
        .any(|(index, publication)| {
            body.publications[..index].iter().any(|earlier| {
                (earlier.source == publication.source && earlier.track == publication.track)
                    || earlier.mid == publication.mid
            })
        });
    if doubled {
        return Err(AppError::BadRequest(
            "each video source and mid can be published once".into(),
        ));
    }
    if body.sdp.is_none() && !body.publications.is_empty() {
        return Err(AppError::BadRequest(
            "publications are declared with an sdp offer".into(),
        ));
    }
    if body.token.is_none() && body.session.is_none() {
        return Err(AppError::BadRequest("token or session is required".into()));
    }
    if body
        .codecs
        .as_ref()
        .is_some_and(|codecs| !codecs.is_valid())
    {
        return Err(AppError::BadRequest(format!(
            "codecs lists at most {} distinct video codecs in each direction",
            rcord_proto::voice::VIDEO_CODECS_MAX
        )));
    }
    if body.sdp.is_none() && body.codecs.is_some() {
        return Err(AppError::BadRequest(
            "codecs are declared with an sdp offer".into(),
        ));
    }
    Ok(())
}

pub(crate) async fn flush_codec_notices(
    state: &AppState,
    caller: Option<UserId>,
) -> (SfuLimits, Vec<VoiceCodecUpdate>) {
    let Ok(SfuReply::Codecs { notices, limits }) = state.sfu.request(&SfuCommand::Codecs).await
    else {
        return (SfuLimits::default(), Vec::new());
    };
    let mut own = Vec::new();
    for notice in notices {
        let still_there = state
            .voice
            .get(notice.user_id)
            .is_some_and(|current| current.channel_id == notice.channel_id);
        if !still_there {
            continue;
        }
        let update = VoiceCodecUpdate {
            channel_id: notice.channel_id,
            source: notice.source,
            codec: notice.codec,
        };
        if Some(notice.user_id) == caller {
            own.push(update);
        }
        let _ = state.events.send(GatewayEvent::user(
            notice.user_id,
            rcord_proto::voice::VOICE_CODEC_UPDATE,
            serde_json::to_value(update).unwrap_or_default(),
        ));
    }
    (limits, own)
}

pub async fn sfu_stats(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<Json<SfuParticipantStatus>> {
    let current = state.voice.get(user.id).ok_or(AppError::NotFound)?;
    if state.voice.mode_of(current.channel_id) != Some(VoiceMode::Sfu) {
        return Err(AppError::NotFound);
    }
    state.throttle(
        &format!("voice-sfu-stats:{}", user.id),
        STATS_LIMIT,
        STATS_WINDOW,
    )?;
    match state
        .sfu
        .request(&SfuCommand::Inspect {
            user_id: user.id,
            channel_id: current.channel_id,
        })
        .await
    {
        Ok(SfuReply::Participant {
            status: Some(status),
        }) => Ok(Json(*status)),
        Ok(SfuReply::Participant { status: None }) => Err(AppError::NotFound),
        Ok(_) | Err(_) => Err(AppError::Unavailable),
    }
}

fn left_before_the_answer() -> AppError {
    AppError::BadRequest("the voice channel was left before the SFU answered".into())
}

pub async fn sfu_offer(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<SfuOfferRequest>,
) -> AppResult<Json<SfuOfferResponse>> {
    validated_offer(&body)?;
    let current = held_seat(&state, &user).ok_or_else(|| {
        AppError::BadRequest("join a voice channel before negotiating with the SFU".into())
    })?;
    if state.voice.mode_of(current.channel_id) != Some(VoiceMode::Sfu) {
        return Err(AppError::BadRequest(
            "this voice channel uses peer-to-peer mode".into(),
        ));
    }
    if let Some(token) = body.token.as_deref() {
        let claims = VoiceTokenClaims::decode_verified(
            token,
            &state.config.voice_token_secret,
            unix_now_secs(),
        )
        .ok_or(AppError::Forbidden)?;
        if claims.user_id != user.id || claims.channel_id != current.channel_id {
            return Err(AppError::Forbidden);
        }
    }
    state.throttle(&format!("voice-sfu:{}", user.id), OFFER_LIMIT, OFFER_WINDOW)?;
    if let Some(session) = body.session.as_deref() {
        if !state.voice.holds_relay_session(current.occupation, session) {
            return Err(AppError::BadRequest(
                "the SFU refused the offer: invalid_session".into(),
            ));
        }
    }
    let subscriptions: Vec<_> = body
        .subscriptions
        .into_iter()
        .filter(|subscription| subscription.user_id != user.id)
        .collect();
    let command = match (body.sdp, body.session) {
        (Some(sdp), session) => SfuCommand::Offer {
            user_id: user.id,
            channel_id: current.channel_id,
            token: body.token,
            session,
            sdp,
            subscriptions,
            publications: body.publications,
            mute: current.muted(),
            deaf: current.deafened(),
            stream: current.self_stream,
            video: current.self_video,
            whisper_targets: state.voice.whisper_of(user.id).to_vec(),
            silenced: current.server_mute,
            codecs: body.codecs,
            encrypted: current.encrypted,
        },
        (None, Some(session)) => SfuCommand::Subscribe {
            user_id: user.id,
            channel_id: current.channel_id,
            session,
            subscriptions,
        },
        (None, None) => {
            return Err(AppError::BadRequest(
                "a subscription update without sdp needs the session".into(),
            ))
        }
    };
    let session = match &command {
        SfuCommand::Subscribe { session, .. } => session.clone(),
        _ => String::new(),
    };
    match state.sfu.request(&command).await {
        Ok(SfuReply::Answer { session, sdp }) => {
            let Some(latest) =
                state
                    .voice
                    .adopt_relay_session(user.id, current.occupation, &session)
            else {
                voice_state::refuse_sfu_session(&state, user.id, current.channel_id, session);
                return Err(left_before_the_answer());
            };
            voice_state::sync_sfu(&state, user.id, &latest);
            let (limits, codecs) = flush_codec_notices(&state, Some(user.id)).await;
            Ok(Json(SfuOfferResponse {
                session,
                sdp: Some(sdp),
                limits,
                codecs,
            }))
        }
        Ok(SfuReply::Done { applied: true })
            if state.voice.occupying(user.id, current.occupation).is_none() =>
        {
            Err(left_before_the_answer())
        }
        Ok(SfuReply::Done { applied: true }) => {
            let (limits, codecs) = flush_codec_notices(&state, Some(user.id)).await;
            Ok(Json(SfuOfferResponse {
                session,
                sdp: None,
                limits,
                codecs,
            }))
        }
        Ok(SfuReply::Done { applied: false }) => Err(AppError::BadRequest(
            "the SFU refused the subscriptions: invalid_session".into(),
        )),
        Ok(_) => Err(AppError::Unavailable),
        Err(SfuError::Refused(reason)) => Err(AppError::BadRequest(format!(
            "the SFU refused the offer: {reason}"
        ))),
        Err(SfuError::Disabled | SfuError::Unreachable) => {
            if !current.on_stage() {
                voice_state::fall_back_to_peers(&state, &current);
            }
            Err(AppError::Unavailable)
        }
    }
}

pub(super) struct Standing {
    pub owner: bool,
    pub top_position: i32,
}

impl Standing {
    pub fn outranks(&self, other: &Standing) -> bool {
        !other.owner && (self.owner || self.top_position > other.top_position)
    }
}

pub(super) async fn standing(
    state: &AppState,
    guild_owner: UserId,
    guild_id: GuildId,
    user_id: UserId,
) -> AppResult<Standing> {
    let owner = guild_owner == user_id;
    let top_position = if owner {
        i32::MAX
    } else {
        roles::top_position(&state.db.pool, guild_id, user_id)
            .await?
            .unwrap_or(i32::MIN)
    };
    Ok(Standing {
        owner,
        top_position,
    })
}

async fn granted_in(
    state: &AppState,
    guild_id: GuildId,
    channel_id: Option<ChannelId>,
    user_id: UserId,
) -> AppResult<Permissions> {
    match channel_id {
        Some(channel_id) => {
            Ok(
                roles::channel_permissions(&state.db.pool, guild_id, channel_id, user_id)
                    .await?
                    .unwrap_or_else(Permissions::empty),
            )
        }
        None => Ok(guilds::member_permissions(&state.db.pool, guild_id, user_id).await?),
    }
}

struct Order {
    guild_id: GuildId,
    owner: UserId,
    actor: UserId,
    target: UserId,
    required: Permissions,
    ends_only: bool,
}

impl Order {
    async fn sees(&self, state: &AppState, seat: Option<VoiceState>) -> AppResult<bool> {
        let Some(seat) = seat.filter(|_| self.actor != self.target) else {
            return Ok(true);
        };
        let place = Some(seat.channel_id);
        let granted = granted_in(state, self.guild_id, place, self.actor).await?;
        Ok(granted.contains(Permissions::VIEW_CHANNEL))
    }

    async fn allowed_in(&self, state: &AppState, place: Option<ChannelId>) -> AppResult<()> {
        let (guild_id, owner) = (self.guild_id, self.owner);
        let granted = granted_in(state, guild_id, place, self.actor).await?;
        if !granted.grants(self.required) {
            return Err(AppError::Forbidden);
        }
        if self.actor == self.target {
            return Ok(());
        }
        if let Some(channel_id) = place.filter(|_| self.ends_only) {
            if hosts_room(state, owner, guild_id, channel_id, self.actor, self.target).await? {
                return Ok(());
            }
        }
        let mover = standing(state, owner, guild_id, self.actor).await?;
        let moved = standing(state, owner, guild_id, self.target).await?;
        if moved.owner || (!mover.owner && mover.top_position <= moved.top_position) {
            return Err(AppError::Forbidden);
        }
        Ok(())
    }

    async fn still_allowed(
        &self,
        state: &AppState,
        read: Option<ChannelId>,
    ) -> AppResult<Option<VoiceState>> {
        let mut read = read;
        loop {
            let seat = state.voice.get_in(self.target, self.guild_id);
            let found = seat.or_else(|| state.voice.expected_in(self.target, self.guild_id));
            let place = found.map(|place| place.channel_id);
            if place.is_none() || place == read {
                return Ok(seat);
            }
            if !self.sees(state, found).await? {
                return Err(not_connected());
            }
            self.allowed_in(state, place).await?;
            read = place;
        }
    }
}

fn not_connected() -> AppError {
    AppError::BadRequest("the member is not connected to a voice channel of this guild".into())
}

fn required_for(body: &VoiceModeration) -> Permissions {
    let mut required = Permissions::empty();
    if body.server_mute.is_some() {
        required |= Permissions::MUTE_MEMBERS;
    }
    if body.server_deaf.is_some() {
        required |= Permissions::DEAFEN_MEMBERS;
    }
    if body.channel_id.is_some() || body.disconnect == Some(true) {
        required |= Permissions::MOVE_MEMBERS;
    }
    required
}

fn described(
    user_id: UserId,
    guild_id: GuildId,
    current: Option<VoiceState>,
    moderation: Moderation,
) -> VoiceStateEvent {
    match current {
        Some(current) => current.event(user_id),
        None => VoiceStateEvent {
            server_mute: moderation.server_mute,
            server_deaf: moderation.server_deaf,
            ..voice_state::absence(Some(guild_id), None, user_id, false)
        },
    }
}

pub async fn moderate(
    State(state): State<AppState>,
    actor: Caller,
    Path((guild_id, user_id)): Path<(u64, u64)>,
    Json(body): Json<VoiceModeration>,
) -> AppResult<Json<VoiceStateEvent>> {
    let guild_id = GuildId::from_u64(guild_id);
    let target = UserId::from_u64(user_id);
    if actor.is_bot() && actor.id == target {
        return Err(AppError::Forbidden);
    }
    require_member(&state, guild_id, actor.id).await?;
    super::moderation::require_participation(&state, guild_id, actor.id).await?;
    let guild = guilds::get(&state.db.pool, guild_id)
        .await?
        .ok_or(AppError::NotFound)?;
    let persisted = voice::moderation(&state.db.pool, guild_id, target)
        .await?
        .ok_or(AppError::NotFound)?;
    if body.is_empty() {
        return Err(AppError::BadRequest(
            "server_mute, server_deaf, channel_id or disconnect is required".into(),
        ));
    }
    let disconnect = body.disconnect == Some(true);
    if disconnect && body.channel_id.is_some() {
        return Err(AppError::BadRequest(
            "channel_id and disconnect cannot be combined".into(),
        ));
    }
    let current = state.voice.get_in(target, guild_id);
    let moves = body.channel_id.is_some();
    let expected = match current {
        None if disconnect || moves => state.voice.expected_in(target, guild_id),
        seated => seated,
    };
    let order = Order {
        guild_id,
        owner: guild.owner_id,
        actor: actor.id,
        target,
        required: required_for(&body),
        ends_only: disconnect && body.server_mute.is_none() && body.server_deaf.is_none(),
    };
    let hidden = !order.sees(&state, expected).await?;
    let place = expected.filter(|_| !hidden).map(|state| state.channel_id);
    order.allowed_in(&state, place).await?;
    if hidden && (disconnect || moves) || moves && expected.is_none() {
        return Err(not_connected());
    }
    if moves && current.is_none() {
        return Err(voice_rights::member_away());
    }
    let destination = match body.channel_id {
        Some(channel_id) => {
            let channel = channels::get(&state.db.pool, channel_id).await?;
            let mover = granted_in(&state, guild_id, Some(channel_id), actor.id).await?;
            let channel = channel
                .filter(|channel| channel.guild_id == guild_id)
                .filter(|_| mover.contains(Permissions::VIEW_CHANNEL))
                .ok_or(AppError::NotFound)?;
            if channel.kind != ChannelType::Voice {
                return Err(AppError::BadRequest(
                    "channel_id must reference a voice channel".into(),
                ));
            }
            if !mover.grants(Permissions::VIEW_CHANNEL | Permissions::MOVE_MEMBERS) {
                return Err(AppError::Forbidden);
            }
            Some(channel.id)
        }
        None => None,
    };
    state.throttle(
        &format!("voice-moderation:{}", actor.id),
        MODERATION_LIMIT,
        MODERATION_WINDOW,
    )?;
    if disconnect || moves {
        order.still_allowed(&state, place).await?;
    }
    if disconnect
        && expected.is_none()
        && !voice_state::leave_guild_member(&state, guild_id, target)
    {
        return Err(not_connected());
    }
    let sanctioned = body.server_mute.is_some() || body.server_deaf.is_some();
    if let (true, Some(seat), Some(channel_id)) = (sanctioned, current, destination) {
        let room = VoiceTarget::Guild {
            guild_id,
            channel_id,
        };
        voice_rights::admits(&state, actor.id, target, &seat, room).await?;
    }
    let audit = |action: AuditActionType, changes: serde_json::Value| {
        Audit::new(guild_id, actor.id, action)
            .target(target)
            .changes(changes)
    };
    let moderation = if sanctioned {
        Change::of(&state, Mark::MemberOf(target, guild_id))
            .write(voice::set_moderation(
                &state.db.pool,
                guild_id,
                target,
                body.server_mute,
                body.server_deaf,
            ))
            .await?
            .ok_or(AppError::NotFound)?
    } else {
        persisted
    };
    if let Some((updated, true)) = state.voice.moderate(target, guild_id, moderation) {
        if !disconnect {
            voice_state::announce_state(&state, target, &updated);
            voice_state::sync_sfu(&state, target, &updated);
        }
    }
    if let Some(muted) = body.server_mute {
        let changes =
            serde_json::json!({ "server_mute": { "old": persisted.server_mute, "new": muted } });
        audit(AuditActionType::MemberServerMute, changes)
            .record(&state)
            .await;
    }
    if let Some(deafened) = body.server_deaf {
        let changes =
            serde_json::json!({ "server_deaf": { "old": persisted.server_deaf, "new": deafened } });
        audit(AuditActionType::MemberServerDeafen, changes)
            .record(&state)
            .await;
    }
    if disconnect {
        order.still_allowed(&state, place).await?;
        voice_state::leave_guild_member(&state, guild_id, target);
        let changes = serde_json::json!({ "channel_id": expected.map(|state| state.channel_id) });
        audit(AuditActionType::MemberDisconnect, changes)
            .record(&state)
            .await;
    }
    if let Some(channel_id) = destination {
        let seat = order
            .still_allowed(&state, place)
            .await?
            .ok_or_else(not_connected)?;
        if seat.channel_id != channel_id {
            let room = VoiceTarget::Guild {
                guild_id,
                channel_id,
            };
            let (before, after) =
                voice_rights::relocate(&state, actor.id, target, &seat, room).await?;
            voice_state::end_occupation(&state, target, &before);
            voice_state::announce_state(&state, target, &after);
            voice_state::sync_sfu(&state, target, &after);
            voice_state::greet_whispers(&state, target);
        }
        let changes =
            serde_json::json!({ "channel_id": { "old": seat.channel_id, "new": channel_id } });
        audit(AuditActionType::MemberMove, changes)
            .record(&state)
            .await;
    }
    let latest = state.voice.get_in(target, guild_id);
    let shown = order.sees(&state, latest).await?;
    let latest = latest.filter(|_| shown);
    Ok(Json(described(target, guild_id, latest, moderation)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::bench;
    use crate::gateway::voice_state::{SeatRights, Settled};
    use rcord_proto::error::VOICE_MEMBER_AWAY_CODE;
    use rcord_proto::ids::SessionId;
    use rcord_proto::voice::{SfuPublication, SfuSubscription, StreamQuality, VideoSource};

    fn offer(sdp: &str, subscriptions: Vec<SfuSubscription>) -> SfuOfferRequest {
        SfuOfferRequest {
            token: Some("t".into()),
            session: None,
            sdp: Some(sdp.into()),
            subscriptions,
            publications: Vec::new(),
            codecs: None,
        }
    }

    fn subscription(mid: &str) -> SfuSubscription {
        SfuSubscription::audio(mid, UserId::from_u64(2))
    }

    fn publication(mid: &str, source: VideoSource) -> SfuPublication {
        SfuPublication::video(mid, source, None)
    }

    const DAVE: UserId = UserId::from_u64(4);

    fn sit(state: &AppState, channel_id: ChannelId) {
        let target = VoiceTarget::Guild {
            guild_id: bench::GUILD,
            channel_id,
        };
        let device = Some(SessionId::from_u64(9));
        let claim = state
            .voice
            .claim(bench::CAROL, target, false, device, None, false);
        let began = state.voice.begin_slice(Vec::new()).began;
        let settled = state
            .voice
            .settle(claim, began, &SeatRights::default(), VoiceMode::P2p);
        assert!(matches!(settled, Settled::Seated(_)));
    }

    #[tokio::test]
    async fn an_order_is_judged_again_in_the_room_where_the_person_sits_at_that_moment() {
        let state = bench::workshop().await;
        let order = Order {
            guild_id: bench::GUILD,
            owner: bench::ALICE,
            actor: bench::BOB,
            target: bench::CAROL,
            required: Permissions::MOVE_MEMBERS,
            ends_only: false,
        };
        let read = Some(bench::LOBBY);
        assert!(order.allowed_in(&state, read).await.is_ok());
        assert!(matches!(order.still_allowed(&state, None).await, Ok(None)));

        sit(&state, bench::LOBBY);
        let seat = order.still_allowed(&state, read).await.expect("allowed");
        assert_eq!(seat.map(|seat| seat.channel_id), read);

        sit(&state, bench::OFFICE);
        for before in [read, None] {
            let refused = order.still_allowed(&state, before).await;
            assert!(matches!(refused, Err(AppError::Forbidden)), "{before:?}");
        }

        sit(&state, bench::STUDIO);
        let seat = order.still_allowed(&state, read).await.expect("allowed");
        assert_eq!(seat.map(|seat| seat.channel_id), Some(bench::STUDIO));
    }

    async fn order(state: AppState, actor: UserId, order: VoiceModeration) -> AppResult<()> {
        let caller = Caller {
            id: actor,
            application_id: None,
        };
        let place = Path((bench::GUILD.as_u64(), bench::CAROL.as_u64()));
        moderate(State(state), caller, place, Json(order))
            .await
            .map(|_| ())
    }

    #[tokio::test]
    async fn only_someone_who_may_move_people_learns_whether_a_person_is_connected() {
        let state = bench::workshop().await;
        let to_the_studio = VoiceModeration {
            channel_id: Some(bench::STUDIO),
            ..VoiceModeration::default()
        };
        let told = order(state.clone(), DAVE, to_the_studio).await;
        assert!(matches!(told, Err(AppError::Forbidden)));
        let told = order(state.clone(), bench::BOB, to_the_studio).await;
        assert!(matches!(told, Err(AppError::BadRequest(_))));
        sit(&state, bench::LOBBY);
        let told = order(state, DAVE, to_the_studio).await;
        assert!(matches!(told, Err(AppError::Forbidden)));
    }

    #[tokio::test]
    async fn nobody_is_disconnected_from_a_room_where_the_actor_may_not_move_people() {
        let shared = bench::workshop().await;
        let out = VoiceModeration {
            disconnect: Some(true),
            ..VoiceModeration::default()
        };
        let (mut obeyed, mut refused) = (0, 0);
        for later in 0..100 {
            let state = AppState {
                rate_limiter: std::sync::Arc::default(),
                ..shared.clone()
            };
            sit(&state, bench::LOBBY);
            let answer = tokio::spawn(order(state.clone(), bench::BOB, out));
            for _ in 0..later * 20 {
                tokio::task::yield_now().await;
            }
            sit(&state, bench::OFFICE);
            match answer.await.expect("an answer") {
                Ok(()) => obeyed += 1,
                Err(AppError::Forbidden) => refused += 1,
                Err(error) => panic!("{later}: {error}"),
            }
            let seat = state.voice.get_in(bench::CAROL, bench::GUILD);
            let room = seat.map(|seat| seat.channel_id);
            assert_eq!(room, Some(bench::OFFICE), "{later}");
        }
        assert!(refused > 0, "{obeyed} obeyed");
    }

    #[tokio::test]
    async fn nobody_is_moved_out_of_a_room_where_the_actor_may_not_move_people() {
        let shared = bench::workshop().await;
        let to_the_studio = VoiceModeration {
            channel_id: Some(bench::STUDIO),
            ..VoiceModeration::default()
        };
        sit(&shared, bench::LOBBY);
        let undisturbed = order(shared.clone(), bench::BOB, to_the_studio).await;
        assert!(undisturbed.is_ok(), "{undisturbed:?}");
        let seat = shared.voice.get_in(bench::CAROL, bench::GUILD);
        assert_eq!(seat.map(|seat| seat.channel_id), Some(bench::STUDIO));
        let (mut obeyed, mut refused) = (0, 0);
        for later in 0..100 {
            let state = AppState {
                rate_limiter: std::sync::Arc::default(),
                ..shared.clone()
            };
            sit(&state, bench::LOBBY);
            let answer = tokio::spawn(order(state.clone(), bench::BOB, to_the_studio));
            for _ in 0..later * 20 {
                tokio::task::yield_now().await;
            }
            sit(&state, bench::OFFICE);
            match answer.await.expect("an answer") {
                Ok(()) => obeyed += 1,
                Err(AppError::Forbidden) => refused += 1,
                Err(AppError::Proto(away)) if away.code == VOICE_MEMBER_AWAY_CODE => refused += 1,
                Err(error) => panic!("{later}: {error}"),
            }
            let seat = state.voice.get_in(bench::CAROL, bench::GUILD);
            let room = seat.map(|seat| seat.channel_id);
            assert_eq!(room, Some(bench::OFFICE), "{later}");
        }
        assert!(refused > 0, "{obeyed} obeyed");
    }

    #[test]
    fn video_publications_are_bounded_and_unique() {
        let mut shared = offer(
            "v=0",
            vec![SfuSubscription::video(
                "2",
                UserId::from_u64(2),
                VideoSource::Screen,
                StreamQuality::Hd1080,
            )],
        );
        shared.publications = vec![
            publication("1", VideoSource::Screen),
            publication("3", VideoSource::Camera),
        ];
        assert!(validated_offer(&shared).is_ok());
        let crowded = SfuOfferRequest {
            publications: vec![
                publication("1", VideoSource::Screen),
                publication("3", VideoSource::Camera),
                publication("4", VideoSource::Camera),
            ],
            ..shared.clone()
        };
        assert!(validated_offer(&crowded).is_err());
        let twice = SfuOfferRequest {
            publications: vec![
                publication("1", VideoSource::Screen),
                publication("3", VideoSource::Screen),
            ],
            ..shared.clone()
        };
        assert!(validated_offer(&twice).is_err());
        let same_mid = SfuOfferRequest {
            publications: vec![
                publication("1", VideoSource::Screen),
                publication("1", VideoSource::Camera),
            ],
            ..shared.clone()
        };
        assert!(validated_offer(&same_mid).is_err());
        let unprintable = SfuOfferRequest {
            publications: vec![publication("a b", VideoSource::Screen)],
            ..shared.clone()
        };
        assert!(validated_offer(&unprintable).is_err());
        let with_sound = SfuOfferRequest {
            publications: vec![
                SfuPublication::video("1", VideoSource::Screen, Some(StreamQuality::Hd1080p60)),
                SfuPublication::screen_audio("2"),
                publication("3", VideoSource::Camera),
            ],
            subscriptions: vec![
                SfuSubscription::video(
                    "4",
                    UserId::from_u64(2),
                    VideoSource::Screen,
                    StreamQuality::Qhd1440p60,
                ),
                SfuSubscription::screen_audio("5", UserId::from_u64(2)),
            ],
            ..shared.clone()
        };
        assert!(validated_offer(&with_sound).is_ok());
        let four = SfuOfferRequest {
            publications: vec![
                publication("1", VideoSource::Screen),
                SfuPublication::screen_audio("2"),
                publication("3", VideoSource::Camera),
                publication("4", VideoSource::Camera),
            ],
            ..shared.clone()
        };
        assert!(validated_offer(&four).is_err());
        let two_sounds = SfuOfferRequest {
            publications: vec![
                SfuPublication::screen_audio("1"),
                SfuPublication::screen_audio("2"),
            ],
            ..shared.clone()
        };
        assert!(validated_offer(&two_sounds).is_err());
        let camera_sound = SfuOfferRequest {
            publications: vec![SfuPublication {
                track: TrackKind::Audio,
                ..publication("1", VideoSource::Camera)
            }],
            ..shared.clone()
        };
        assert!(validated_offer(&camera_sound).is_err());
        let camera_ear = SfuOfferRequest {
            subscriptions: vec![SfuSubscription {
                track: TrackKind::Audio,
                ..SfuSubscription::video(
                    "4",
                    UserId::from_u64(2),
                    VideoSource::Camera,
                    StreamQuality::Auto,
                )
            }],
            ..shared.clone()
        };
        assert!(validated_offer(&camera_ear).is_err());
        let without_sdp = SfuOfferRequest {
            token: None,
            session: Some("k".into()),
            sdp: None,
            ..shared
        };
        assert!(validated_offer(&without_sdp).is_err());
    }

    #[test]
    fn offers_are_bounded_before_reaching_the_sfu() {
        assert!(validated_offer(&offer("v=0", vec![subscription("1")])).is_ok());
        assert!(validated_offer(&offer("", Vec::new())).is_err());
        assert!(validated_offer(&offer(&"v".repeat(SFU_SDP_MAX_BYTES + 1), Vec::new())).is_err());
        assert!(validated_offer(&offer("v=0", vec![subscription("")])).is_err());
        assert!(validated_offer(&offer("v=0", vec![subscription("a b")])).is_err());
        assert!(validated_offer(&offer(
            "v=0",
            vec![subscription(&"m".repeat(SFU_MID_MAX_BYTES + 1))]
        ))
        .is_err());
        let crowded = (0..=SFU_SUBSCRIPTIONS_MAX)
            .map(|_| subscription("1"))
            .collect();
        assert!(validated_offer(&offer("v=0", crowded)).is_err());
        let anonymous = SfuOfferRequest {
            token: None,
            session: None,
            sdp: Some("v=0".into()),
            subscriptions: Vec::new(),
            publications: Vec::new(),
            codecs: None,
        };
        assert!(validated_offer(&anonymous).is_err());
        let resubscribe = SfuOfferRequest {
            token: None,
            session: Some("k".into()),
            sdp: None,
            subscriptions: vec![subscription("3")],
            publications: Vec::new(),
            codecs: None,
        };
        assert!(validated_offer(&resubscribe).is_ok());
        let late_codecs = SfuOfferRequest {
            codecs: Some(rcord_proto::voice::SfuCodecs::legacy()),
            ..resubscribe.clone()
        };
        assert!(validated_offer(&late_codecs).is_err());
        let announced = SfuOfferRequest {
            codecs: Some(rcord_proto::voice::SfuCodecs {
                send: rcord_proto::voice::VideoCodec::PREFERENCE.to_vec(),
                receive: rcord_proto::voice::VideoCodec::PREFERENCE.to_vec(),
            }),
            ..offer("v=0", Vec::new())
        };
        assert!(validated_offer(&announced).is_ok());
        let doubled_codec = SfuOfferRequest {
            codecs: Some(rcord_proto::voice::SfuCodecs {
                send: vec![rcord_proto::voice::VideoCodec::Vp8; 2],
                receive: Vec::new(),
            }),
            ..offer("v=0", Vec::new())
        };
        assert!(validated_offer(&doubled_codec).is_err());
        let sessionless = SfuOfferRequest {
            session: None,
            ..resubscribe
        };
        assert!(validated_offer(&sessionless).is_err());
    }

    #[test]
    fn each_moderation_action_needs_its_own_permission() {
        let mute = VoiceModeration {
            server_mute: Some(true),
            ..VoiceModeration::default()
        };
        assert_eq!(required_for(&mute), Permissions::MUTE_MEMBERS);
        let deafen = VoiceModeration {
            server_deaf: Some(false),
            ..VoiceModeration::default()
        };
        assert_eq!(required_for(&deafen), Permissions::DEAFEN_MEMBERS);
        let moving = VoiceModeration {
            channel_id: Some(ChannelId::from_u64(4)),
            ..VoiceModeration::default()
        };
        assert_eq!(required_for(&moving), Permissions::MOVE_MEMBERS);
        let kick = VoiceModeration {
            disconnect: Some(true),
            server_mute: Some(true),
            ..VoiceModeration::default()
        };
        assert_eq!(
            required_for(&kick),
            Permissions::MOVE_MEMBERS | Permissions::MUTE_MEMBERS
        );
        let noop = VoiceModeration {
            disconnect: Some(false),
            ..VoiceModeration::default()
        };
        assert_eq!(required_for(&noop), Permissions::empty());
    }
}
