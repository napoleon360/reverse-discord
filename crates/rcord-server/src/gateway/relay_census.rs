use crate::gateway::voice_state;
use crate::sfu_link::SfuError;
use crate::state::AppState;
use rcord_proto::ids::{ChannelId, UserId};
use rcord_proto::voice::{SfuCommand, SfuReply, SFU_SESSIONS_LISTED_MAX};
use std::collections::HashMap;
use std::time::{Duration, Instant};
use tokio::time::MissedTickBehavior;
use tracing::{info, warn};

pub const CENSUS_INTERVAL: Duration = Duration::from_secs(30);
pub const CENSUS_GRACE: Duration = Duration::from_secs(25);

#[derive(Clone, PartialEq, Eq, Hash)]
struct Sighting {
    user_id: UserId,
    channel_id: ChannelId,
    session: Option<String>,
}

#[derive(Default)]
pub struct Census {
    unowned: HashMap<Sighting, Instant>,
    blind: bool,
    aged: bool,
}

async fn sighted(state: &AppState) -> Result<Vec<Sighting>, SfuError> {
    match state.sfu.request(&SfuCommand::Sessions).await {
        Ok(SfuReply::Sessions { sessions }) => {
            if sessions.len() >= SFU_SESSIONS_LISTED_MAX {
                warn!(
                    listed = sessions.len(),
                    "the SFU holds more sessions than one list can carry: the most recent ones are not compared"
                );
            }
            Ok(sessions
                .into_iter()
                .map(|open| Sighting {
                    user_id: open.user_id,
                    channel_id: open.channel_id,
                    session: Some(open.session),
                })
                .collect())
        }
        Ok(_) => Err(SfuError::Unreachable),
        Err(SfuError::Refused(_)) => match state.sfu.request(&SfuCommand::Status).await? {
            SfuReply::Status { participants, .. } => Ok(participants
                .into_iter()
                .filter(|participant| !participant.injected)
                .map(|participant| Sighting {
                    user_id: participant.user_id,
                    channel_id: participant.channel_id,
                    session: None,
                })
                .collect()),
            _ => Err(SfuError::Unreachable),
        },
        Err(error) => Err(error),
    }
}

impl Census {
    pub async fn pass(&mut self, state: &AppState, now: Instant) -> usize {
        let listed = match sighted(state).await {
            Ok(listed) => listed,
            Err(SfuError::Disabled) => return 0,
            Err(error) => {
                if !std::mem::replace(&mut self.blind, true) {
                    warn!(%error, "the open sessions of the SFU could not be listed");
                }
                return 0;
            }
        };
        self.blind = false;
        let aged = listed.iter().any(|sighting| sighting.session.is_none());
        if aged && !self.aged {
            warn!("the SFU is older than this server: it cannot tell the sessions of one person apart, update rcord-voice and rcord-server together");
        }
        self.aged = aged || (self.aged && listed.is_empty());
        let owned = state.voice.relay_sessions();
        let mut unowned = HashMap::new();
        let mut closed = 0;
        for sighting in listed {
            let kept = match sighting.session.as_deref() {
                Some(session) => owned.contains(session),
                None => state.voice.sits_in(sighting.user_id, sighting.channel_id),
            };
            if kept {
                continue;
            }
            let since = self.unowned.get(&sighting).copied().unwrap_or(now);
            if now.saturating_duration_since(since) >= CENSUS_GRACE {
                let Sighting {
                    user_id,
                    channel_id,
                    session,
                } = sighting.clone();
                match session {
                    Some(session) => {
                        voice_state::refuse_sfu_session(state, user_id, channel_id, session);
                    }
                    None => voice_state::drop_sfu_session(state, user_id, channel_id),
                }
                info!(user = %user_id, channel = %channel_id, "closed a relay session that no voice seat holds");
                closed += 1;
            }
            unowned.insert(sighting, since);
        }
        self.unowned = unowned;
        closed
    }
}

pub async fn run(state: AppState) {
    if !state.sfu.configured() {
        return;
    }
    let mut census = Census::default();
    let mut timer = tokio::time::interval(CENSUS_INTERVAL);
    timer.set_missed_tick_behavior(MissedTickBehavior::Delay);
    loop {
        timer.tick().await;
        census.pass(&state, Instant::now()).await;
    }
}
