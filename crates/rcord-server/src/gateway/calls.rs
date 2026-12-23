use crate::gateway::dispatcher::GatewayEvent;
use crate::gateway::voice_state::{self, Declined, Evicted, Expired};
use crate::state::AppState;
use rcord_proto::calls::{
    CallEndReason, CallEndedEvent, DmCall, CALL_ENDED, CALL_RINGING, CALL_UPDATE,
};
use rcord_proto::ids::{ChannelId, UserId};

fn tell(state: &AppState, dm_id: ChannelId, name: &str, payload: serde_json::Value) {
    let recipients = state.voice.recipients(dm_id);
    for event in GatewayEvent::users(&recipients, name, &payload) {
        let _ = state.events.send(event);
    }
}

fn ended(state: &AppState, dm_id: ChannelId, reason: CallEndReason) {
    tell(
        state,
        dm_id,
        CALL_ENDED,
        GatewayEvent::payload(&CallEndedEvent { dm_id, reason }),
    );
}

pub fn refresh(state: &AppState, dm_id: ChannelId) {
    if let Some(call) = state.voice.call(dm_id) {
        tell(state, dm_id, CALL_UPDATE, GatewayEvent::payload(&call));
    }
}

pub fn settle(state: &AppState, dm_id: ChannelId) {
    match state.voice.call(dm_id) {
        Some(call) => tell(state, dm_id, CALL_UPDATE, GatewayEvent::payload(&call)),
        None => ended(state, dm_id, CallEndReason::Left),
    }
}

pub fn finish(state: &AppState, dm_id: ChannelId, evicted: &Evicted, reason: CallEndReason) {
    voice_state::dismiss(state, evicted);
    ended(state, dm_id, reason);
}

pub fn ring(state: &AppState, dm_id: ChannelId, epoch: u64) -> Option<DmCall> {
    let call = state.voice.call(dm_id)?;
    tell(state, dm_id, CALL_RINGING, GatewayEvent::payload(&call));
    let pool = state.db.pool.clone();
    tokio::spawn(async move {
        if let Err(error) = rcord_db::repos::dms::reopen_for_everyone(&pool, dm_id).await {
            tracing::warn!(%error, "a ringing conversation could not be reopened");
        }
    });
    let delay = state.call_ring_timeout;
    let state = state.clone();
    tokio::spawn(async move {
        tokio::time::sleep(delay).await;
        expire(&state, dm_id, epoch);
    });
    Some(call)
}

fn expire(state: &AppState, dm_id: ChannelId, epoch: u64) {
    match state.voice.expire(dm_id, epoch) {
        Expired::Stale => {}
        Expired::Silenced(call) => tell(state, dm_id, CALL_UPDATE, GatewayEvent::payload(&call)),
        Expired::Ended(evicted) => finish(state, dm_id, &evicted, CallEndReason::Unanswered),
    }
}

pub fn decline(state: &AppState, dm_id: ChannelId, user_id: UserId) -> Option<DmCall> {
    match state.voice.decline(dm_id, user_id) {
        Declined::Idle => None,
        Declined::Updated(call) => {
            tell(state, dm_id, CALL_UPDATE, GatewayEvent::payload(&call));
            Some(call)
        }
        Declined::Ended(evicted) => {
            finish(state, dm_id, &evicted, CallEndReason::Declined);
            None
        }
    }
}

pub fn resync(state: &AppState, dm_id: ChannelId, recipients: &[UserId], departed: Option<UserId>) {
    state.voice.doubt_call(dm_id);
    if let Some(user_id) = departed {
        let inside = state
            .voice
            .get(user_id)
            .is_some_and(|current| current.dm_id() == Some(dm_id));
        if inside {
            voice_state::leave(state, user_id);
        }
    }
    if !state.voice.reseat(dm_id, recipients) {
        return;
    }
    if let Some(user_id) = departed {
        let _ = state.events.send(GatewayEvent::user(
            user_id,
            CALL_ENDED,
            GatewayEvent::payload(&CallEndedEvent {
                dm_id,
                reason: CallEndReason::Left,
            }),
        ));
    }
    refresh(state, dm_id);
}

pub fn sever(state: &AppState, left: UserId, right: UserId) {
    for (dm_id, evicted) in state.voice.sever(left, right) {
        finish(state, dm_id, &evicted, CallEndReason::Blocked);
    }
}
