use crate::gateway::dispatcher::GatewayEvent;
use crate::gateway::presence;
use crate::state::AppState;
use rcord_proto::gateway::VoiceStateEvent;
use rcord_proto::ids::{ChannelId, GuildId, UserId};
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

const ORPHAN_GRACE: Duration = Duration::from_secs(60);
const ORPHAN_SWEEP: Duration = Duration::from_secs(30);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VoiceState {
    pub guild_id: GuildId,
    pub channel_id: ChannelId,
    pub self_mute: bool,
    pub self_deaf: bool,
    pub joined_at: Instant,
}

pub struct Joined {
    pub previous: Option<VoiceState>,
    pub participants: Vec<UserId>,
}

#[derive(Default)]
pub struct VoiceRegistry {
    states: Mutex<HashMap<UserId, VoiceState>>,
}

impl VoiceRegistry {
    fn table(&self) -> MutexGuard<'_, HashMap<UserId, VoiceState>> {
        self.states.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn join(&self, user_id: UserId, guild_id: GuildId, channel_id: ChannelId) -> Joined {
        let mut table = self.table();
        let mut participants: Vec<UserId> = table
            .iter()
            .filter(|(other, state)| **other != user_id && state.channel_id == channel_id)
            .map(|(other, _)| *other)
            .collect();
        participants.sort_unstable();
        let previous = table.insert(
            user_id,
            VoiceState {
                guild_id,
                channel_id,
                self_mute: false,
                self_deaf: false,
                joined_at: Instant::now(),
            },
        );
        Joined {
            previous,
            participants,
        }
    }

    pub fn orphans(
        &self,
        now: Instant,
        grace: Duration,
        connected: impl Fn(UserId) -> bool,
    ) -> Vec<UserId> {
        self.table()
            .iter()
            .filter(|(_, state)| now.saturating_duration_since(state.joined_at) >= grace)
            .map(|(user_id, _)| *user_id)
            .filter(|user_id| !connected(*user_id))
            .collect()
    }

    pub fn leave(&self, user_id: UserId) -> Option<VoiceState> {
        self.table().remove(&user_id)
    }

    pub fn update(
        &self,
        user_id: UserId,
        channel_id: ChannelId,
        self_mute: bool,
        self_deaf: bool,
    ) -> Option<VoiceState> {
        let mut table = self.table();
        let state = table.get_mut(&user_id)?;
        let unchanged = state.self_mute == self_mute && state.self_deaf == self_deaf;
        if state.channel_id != channel_id || unchanged {
            return None;
        }
        state.self_mute = self_mute;
        state.self_deaf = self_deaf;
        Some(*state)
    }

    pub fn get(&self, user_id: UserId) -> Option<VoiceState> {
        self.table().get(&user_id).copied()
    }

    pub fn snapshot(&self, guild_ids: &[GuildId]) -> Vec<VoiceStateEvent> {
        let mut listed: Vec<VoiceStateEvent> = self
            .table()
            .iter()
            .filter(|(_, state)| guild_ids.contains(&state.guild_id))
            .map(|(user_id, state)| VoiceStateEvent {
                guild_id: state.guild_id,
                channel_id: Some(state.channel_id),
                user_id: *user_id,
                self_mute: state.self_mute,
                self_deaf: state.self_deaf,
            })
            .collect();
        listed.sort_unstable_by_key(|entry| entry.user_id);
        listed
    }
}

pub fn joined_event(user_id: UserId, state: VoiceState) -> GatewayEvent {
    event(VoiceStateEvent {
        guild_id: state.guild_id,
        channel_id: Some(state.channel_id),
        user_id,
        self_mute: state.self_mute,
        self_deaf: state.self_deaf,
    })
}

pub fn left_event(user_id: UserId, guild_id: GuildId) -> GatewayEvent {
    event(VoiceStateEvent {
        guild_id,
        channel_id: None,
        user_id,
        self_mute: false,
        self_deaf: false,
    })
}

fn event(payload: VoiceStateEvent) -> GatewayEvent {
    GatewayEvent::guild(
        payload.guild_id,
        "VOICE_STATE_UPDATE",
        serde_json::to_value(&payload).unwrap_or_default(),
    )
}

pub fn leave(state: &AppState, user_id: UserId) -> bool {
    match state.voice.leave(user_id) {
        Some(previous) => {
            let _ = state.events.send(left_event(user_id, previous.guild_id));
            true
        }
        None => false,
    }
}

pub async fn sweep_orphans(state: AppState) {
    let mut timer = tokio::time::interval(ORPHAN_SWEEP);
    loop {
        timer.tick().await;
        let orphaned = state
            .voice
            .orphans(Instant::now(), ORPHAN_GRACE, presence::is_connected);
        for user_id in orphaned {
            leave(&state, user_id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gateway::dispatcher::Scope;

    const GUILD: GuildId = GuildId::from_u64(1);
    const LOBBY: ChannelId = ChannelId::from_u64(10);
    const STAGE: ChannelId = ChannelId::from_u64(11);

    fn user(id: u64) -> UserId {
        UserId::from_u64(id)
    }

    #[test]
    fn join_lists_the_peers_already_in_the_channel() {
        let registry = VoiceRegistry::default();
        let first = registry.join(user(3), GUILD, LOBBY);
        assert!(first.previous.is_none());
        assert!(first.participants.is_empty());
        registry.join(user(2), GUILD, LOBBY);
        registry.join(user(9), GUILD, STAGE);
        let third = registry.join(user(1), GUILD, LOBBY);
        assert_eq!(third.participants, [user(2), user(3)]);

        let rejoined = registry.join(user(3), GUILD, LOBBY);
        assert_eq!(rejoined.previous.map(|state| state.channel_id), Some(LOBBY));
        assert_eq!(rejoined.participants, [user(1), user(2)]);

        let moved = registry.join(user(2), GUILD, STAGE);
        assert_eq!(moved.previous.map(|state| state.channel_id), Some(LOBBY));
        assert_eq!(moved.participants, [user(9)]);
    }

    #[test]
    fn update_only_applies_to_the_joined_channel_and_real_changes() {
        let registry = VoiceRegistry::default();
        assert!(registry.update(user(1), LOBBY, true, false).is_none());
        registry.join(user(1), GUILD, LOBBY);
        assert!(registry.update(user(1), STAGE, true, false).is_none());
        assert!(registry.update(user(1), LOBBY, false, false).is_none());
        let muted = registry
            .update(user(1), LOBBY, true, false)
            .expect("mute applies");
        assert!(muted.self_mute && !muted.self_deaf);
        assert_eq!(registry.get(user(1)), Some(muted));
        assert_eq!(
            registry.leave(user(1)).map(|state| state.self_mute),
            Some(true)
        );
        assert!(registry.leave(user(1)).is_none());
        assert!(registry.get(user(1)).is_none());
    }

    #[test]
    fn snapshot_is_limited_to_the_requested_guilds() {
        let registry = VoiceRegistry::default();
        let other_guild = GuildId::from_u64(2);
        registry.join(user(5), GUILD, LOBBY);
        registry.join(user(4), GUILD, STAGE);
        registry.join(user(6), other_guild, ChannelId::from_u64(20));
        let listed = registry.snapshot(&[GUILD]);
        let users: Vec<u64> = listed.iter().map(|entry| entry.user_id.as_u64()).collect();
        assert_eq!(users, [4, 5]);
        assert_eq!(listed[0].channel_id, Some(STAGE));
        assert!(registry.snapshot(&[]).is_empty());
    }

    #[test]
    fn orphans_are_gatewayless_states_older_than_the_grace_period() {
        let registry = VoiceRegistry::default();
        registry.join(user(1), GUILD, LOBBY);
        registry.join(user(2), GUILD, LOBBY);
        let grace = Duration::from_secs(60);
        let online = |candidate: UserId| candidate == user(1);
        let now = Instant::now();
        assert!(registry.orphans(now, grace, online).is_empty());
        let later = now + grace + Duration::from_secs(1);
        assert_eq!(registry.orphans(later, grace, online), [user(2)]);
        assert!(registry.orphans(later, grace, |_| true).is_empty());
        registry.leave(user(2));
        assert!(registry.orphans(later, grace, online).is_empty());
    }

    #[test]
    fn events_target_the_guild_and_describe_the_transition() {
        let state = VoiceState {
            guild_id: GUILD,
            channel_id: LOBBY,
            self_mute: true,
            self_deaf: false,
            joined_at: Instant::now(),
        };
        let joined = joined_event(user(7), state);
        assert_eq!(joined.scope, Scope::Guild(GUILD));
        assert_eq!(joined.frame.t.as_deref(), Some("VOICE_STATE_UPDATE"));
        let data = joined.frame.d.unwrap_or_default();
        assert_eq!(data["channel_id"], 10);
        assert_eq!(data["user_id"], 7);
        assert_eq!(data["self_mute"], true);

        let left = left_event(user(7), GUILD);
        let data = left.frame.d.unwrap_or_default();
        assert!(data["channel_id"].is_null());
        assert_eq!(data["guild_id"], 1);
    }
}
