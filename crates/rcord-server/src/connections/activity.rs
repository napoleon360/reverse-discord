use super::providers::{self, Failure, NowPlaying};
use super::Column;
use crate::gateway::presence;
use crate::state::AppState;
use rcord_db::repos::connections::{self, StoredConnection, Tokens};
use rcord_proto::connections::ConnectionProvider;
use rcord_proto::ids::UserId;
use rcord_proto::presence::{ActivityKind, UserActivity};
use std::collections::HashSet;
use tokio::time::MissedTickBehavior;
use tracing::{debug, warn};

pub const SWEEP_MAX_USERS: usize = 200;
pub const SPOTIFY_ACTIVITY_NAME: &str = "Spotify";
const EXPIRY_MARGIN_SECS: i64 = 60;
const START_DRIFT_SECS: i64 = 3;

pub fn activity_of(playing: &NowPlaying) -> UserActivity {
    UserActivity {
        kind: ActivityKind::Listening,
        name: SPOTIFY_ACTIVITY_NAME.into(),
        details: Some(playing.title.clone()),
        state: (!playing.artists.is_empty()).then(|| playing.artists.clone()),
        started_at: Some(playing.started_at),
        ends_at: Some(playing.ends_at),
        app_icon_hint: Some("spotify".into()),
    }
}

pub fn steady(current: Option<UserActivity>, next: Option<UserActivity>) -> Option<UserActivity> {
    match (current, next) {
        (Some(current), Some(next))
            if current.details == next.details
                && current.state == next.state
                && current
                    .started_at
                    .zip(next.started_at)
                    .is_some_and(|(before, now)| (before - now).abs() <= START_DRIFT_SECS) =>
        {
            Some(current)
        }
        (_, next) => next,
    }
}

pub async fn access_token(
    state: &AppState,
    stored: &StoredConnection,
    now: i64,
) -> Result<String, Failure> {
    let connection = &stored.connection;
    let service = &state.connections;
    let open = |column: Column, sealed: Option<&str>| {
        sealed.and_then(|sealed| {
            service.open_token(
                stored.user_id,
                connection.provider,
                column,
                &connection.external_id,
                sealed,
            )
        })
    };
    let seal = |column: Column, plain: &str| {
        service
            .seal_token(
                stored.user_id,
                connection.provider,
                column,
                &connection.external_id,
                plain,
            )
            .map_err(|_| Failure::Unconfigured)
    };
    let current = open(Column::Access, stored.access_token.as_deref());
    let fresh = stored
        .token_expires_at
        .is_none_or(|expires_at| expires_at > now + EXPIRY_MARGIN_SECS);
    if let Some(token) = current.filter(|_| fresh) {
        return Ok(token);
    }
    let refresh_token =
        open(Column::Refresh, stored.refresh_token.as_deref()).ok_or(Failure::Refused)?;
    let grant = providers::refresh(state, connection.provider, &refresh_token, now).await?;
    let access = seal(Column::Access, &grant.access_token)?;
    let rotated = seal(
        Column::Refresh,
        grant.refresh_token.as_deref().unwrap_or(&refresh_token),
    )?;
    connections::store_tokens(
        &state.db.pool,
        stored.user_id,
        connection.id,
        Tokens {
            access_token: Some(&access),
            refresh_token: Some(&rotated),
            expires_at: grant.expires_at,
            dpop_key: None,
        },
    )
    .await
    .map_err(|_| Failure::Unreachable)?;
    Ok(grant.access_token)
}

pub async fn show(state: &AppState, user_id: UserId, activity: Option<UserActivity>) {
    if presence::set_linked(user_id, activity) {
        presence::broadcast(state, user_id).await;
    }
}

pub async fn refresh_user(state: &AppState, stored: &StoredConnection, now: i64) -> bool {
    if !presence::is_connected(stored.user_id) {
        return false;
    }
    let playing = match access_token(state, stored, now).await {
        Ok(token) => providers::now_playing(state, &token, now).await,
        Err(failure) => Err(failure),
    };
    let activity = match playing {
        Ok(found) => found.as_ref().map(activity_of),
        Err(Failure::Refused) => None,
        Err(failure) => {
            debug!(%failure, "spotify playback unavailable for this round");
            return presence::linked(stored.user_id).is_some();
        }
    };
    let activity = steady(presence::linked(stored.user_id), activity);
    let shown = activity.is_some();
    show(state, stored.user_id, activity).await;
    shown
}

pub async fn sweep(state: &AppState, now: i64) -> anyhow::Result<usize> {
    if !state.connections.available(ConnectionProvider::Spotify) {
        return Ok(0);
    }
    let sources = connections::activity_sources(&state.db.pool).await?;
    let mut seen: HashSet<UserId> = HashSet::new();
    let mut shown = 0;
    for stored in sources {
        if seen.len() >= SWEEP_MAX_USERS {
            break;
        }
        if !presence::is_connected(stored.user_id) || !seen.insert(stored.user_id) {
            continue;
        }
        if refresh_user(state, &stored, now).await {
            shown += 1;
        }
    }
    Ok(shown)
}

pub async fn run(state: AppState) {
    let mut every = tokio::time::interval(state.connections.activity_every);
    every.set_missed_tick_behavior(MissedTickBehavior::Delay);
    loop {
        every.tick().await;
        match sweep(&state, presence::now_secs()).await {
            Ok(0) => {}
            Ok(shown) => debug!(shown, "spotify activities refreshed"),
            Err(error) => warn!(%error, "spotify activities could not be refreshed"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn playing(title: &str, started_at: i64) -> UserActivity {
        activity_of(&NowPlaying {
            title: title.into(),
            artists: "Debussy".into(),
            started_at,
            ends_at: started_at + 300,
        })
    }

    #[test]
    fn the_same_track_keeps_its_start_to_avoid_presence_storms() {
        let first = playing("Clair de lune", 1_000);
        assert_eq!(
            steady(Some(first.clone()), Some(playing("Clair de lune", 1_002))),
            Some(first.clone()),
            "one second of polling jitter is not a change"
        );
        assert_eq!(
            steady(Some(first.clone()), Some(playing("Clair de lune", 1_060))),
            Some(playing("Clair de lune", 1_060)),
            "a seek moves the start"
        );
        assert_eq!(
            steady(Some(first.clone()), Some(playing("Rêverie", 1_001))),
            Some(playing("Rêverie", 1_001))
        );
        assert_eq!(steady(Some(first), None), None);
        assert_eq!(playing("x", 0).kind, ActivityKind::Listening);
    }
}
