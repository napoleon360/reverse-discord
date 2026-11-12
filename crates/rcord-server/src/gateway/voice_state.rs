use crate::gateway::dispatcher::GatewayEvent;
use crate::gateway::presence;
use crate::state::AppState;
use rcord_db::repos::roles;
use rcord_db::repos::voice::Moderation;
use rcord_proto::gateway::{
    VoiceModeEvent, VoiceStateEvent, VOICE_MODE_UPDATE, VOICE_STATE_UPDATE,
};
use rcord_proto::ids::{ChannelId, GuildId, UserId};
use rcord_proto::voice::{SfuCommand, VoiceMode};
use rcord_proto::Permissions;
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
    pub self_stream: bool,
    pub self_video: bool,
    pub server_mute: bool,
    pub server_deaf: bool,
    pub joined_at: Instant,
}

impl VoiceState {
    pub fn muted(&self) -> bool {
        self.self_mute || self.server_mute
    }

    pub fn deafened(&self) -> bool {
        self.self_deaf || self.server_deaf
    }

    pub fn broadcasting(&self) -> bool {
        self.self_stream || self.self_video
    }

    pub fn flags(&self) -> VoiceFlags {
        VoiceFlags {
            self_mute: self.self_mute,
            self_deaf: self.self_deaf,
            self_stream: self.self_stream,
            self_video: self.self_video,
        }
    }

    pub fn event(&self, user_id: UserId) -> VoiceStateEvent {
        VoiceStateEvent {
            guild_id: self.guild_id,
            channel_id: Some(self.channel_id),
            user_id,
            self_mute: self.self_mute,
            self_deaf: self.self_deaf,
            self_stream: self.self_stream,
            self_video: self.self_video,
            server_mute: self.server_mute,
            server_deaf: self.server_deaf,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VoiceFlags {
    pub self_mute: bool,
    pub self_deaf: bool,
    pub self_stream: bool,
    pub self_video: bool,
}

impl VoiceFlags {
    pub fn enables_video_over(&self, current: &VoiceFlags) -> bool {
        (self.self_stream && !current.self_stream) || (self.self_video && !current.self_video)
    }

    pub fn without_video(self) -> Self {
        Self {
            self_stream: false,
            self_video: false,
            ..self
        }
    }
}

pub struct Joined {
    pub previous: Option<VoiceState>,
    pub participants: Vec<UserId>,
    pub mode: VoiceMode,
}

#[derive(Default)]
struct Table {
    states: HashMap<UserId, VoiceState>,
    modes: HashMap<ChannelId, VoiceMode>,
}

impl Table {
    fn occupied(&self, channel_id: ChannelId) -> bool {
        self.states
            .values()
            .any(|state| state.channel_id == channel_id)
    }

    fn forget_if_empty(&mut self, channel_id: ChannelId) {
        if !self.occupied(channel_id) {
            self.modes.remove(&channel_id);
        }
    }
}

#[derive(Default)]
pub struct VoiceRegistry {
    table: Mutex<Table>,
}

impl VoiceRegistry {
    fn table(&self) -> MutexGuard<'_, Table> {
        self.table.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn join(
        &self,
        user_id: UserId,
        guild_id: GuildId,
        channel_id: ChannelId,
        moderation: Moderation,
        preferred: VoiceMode,
    ) -> Joined {
        let mut table = self.table();
        let mut participants: Vec<UserId> = table
            .states
            .iter()
            .filter(|(other, state)| **other != user_id && state.channel_id == channel_id)
            .map(|(other, _)| *other)
            .collect();
        participants.sort_unstable();
        if !table.occupied(channel_id) {
            table.modes.insert(channel_id, preferred);
        }
        let mode = *table.modes.entry(channel_id).or_insert(preferred);
        let previous = table.states.insert(
            user_id,
            VoiceState {
                guild_id,
                channel_id,
                self_mute: false,
                self_deaf: false,
                self_stream: false,
                self_video: false,
                server_mute: moderation.server_mute,
                server_deaf: moderation.server_deaf,
                joined_at: Instant::now(),
            },
        );
        if let Some(previous) = previous.filter(|previous| previous.channel_id != channel_id) {
            table.forget_if_empty(previous.channel_id);
        }
        Joined {
            previous,
            participants,
            mode,
        }
    }

    pub fn mode_of(&self, channel_id: ChannelId) -> Option<VoiceMode> {
        self.table().modes.get(&channel_id).copied()
    }

    pub fn set_mode(&self, channel_id: ChannelId, mode: VoiceMode) -> bool {
        let mut table = self.table();
        if !table.occupied(channel_id) {
            return false;
        }
        table.modes.insert(channel_id, mode) != Some(mode)
    }

    pub fn orphans(
        &self,
        now: Instant,
        grace: Duration,
        connected: impl Fn(UserId) -> bool,
    ) -> Vec<UserId> {
        self.table()
            .states
            .iter()
            .filter(|(_, state)| now.saturating_duration_since(state.joined_at) >= grace)
            .map(|(user_id, _)| *user_id)
            .filter(|user_id| !connected(*user_id))
            .collect()
    }

    pub fn leave(&self, user_id: UserId) -> Option<VoiceState> {
        let mut table = self.table();
        let previous = table.states.remove(&user_id)?;
        table.forget_if_empty(previous.channel_id);
        Some(previous)
    }

    fn evict(&self, matches: impl Fn(&VoiceState) -> bool) -> Vec<(UserId, VoiceState)> {
        let mut table = self.table();
        let mut evicted: Vec<(UserId, VoiceState)> = table
            .states
            .iter()
            .filter(|(_, state)| matches(state))
            .map(|(user_id, state)| (*user_id, *state))
            .collect();
        evicted.sort_unstable_by_key(|(user_id, _)| *user_id);
        for (user_id, state) in &evicted {
            table.states.remove(user_id);
            table.forget_if_empty(state.channel_id);
        }
        evicted
    }

    pub fn leave_channel(&self, channel_id: ChannelId) -> Vec<(UserId, VoiceState)> {
        self.evict(|state| state.channel_id == channel_id)
    }

    pub fn leave_guild(&self, guild_id: GuildId) -> Vec<(UserId, VoiceState)> {
        self.evict(|state| state.guild_id == guild_id)
    }

    pub fn update(
        &self,
        user_id: UserId,
        channel_id: ChannelId,
        flags: VoiceFlags,
    ) -> Option<VoiceState> {
        let mut table = self.table();
        let state = table.states.get_mut(&user_id)?;
        if state.channel_id != channel_id || state.flags() == flags {
            return None;
        }
        state.self_mute = flags.self_mute;
        state.self_deaf = flags.self_deaf;
        state.self_stream = flags.self_stream;
        state.self_video = flags.self_video;
        Some(*state)
    }

    pub fn moderate(
        &self,
        user_id: UserId,
        guild_id: GuildId,
        moderation: Moderation,
    ) -> Option<(VoiceState, bool)> {
        let mut table = self.table();
        let state = table
            .states
            .get_mut(&user_id)
            .filter(|state| state.guild_id == guild_id)?;
        let changed = state.server_mute != moderation.server_mute
            || state.server_deaf != moderation.server_deaf;
        state.server_mute = moderation.server_mute;
        state.server_deaf = moderation.server_deaf;
        Some((*state, changed))
    }

    pub fn move_to(
        &self,
        user_id: UserId,
        channel_id: ChannelId,
    ) -> Option<(VoiceState, VoiceState)> {
        let mut table = self.table();
        let previous = *table.states.get(&user_id)?;
        if previous.channel_id == channel_id {
            return Some((previous, previous));
        }
        let inherited = table
            .modes
            .get(&previous.channel_id)
            .copied()
            .unwrap_or_default();
        if !table.occupied(channel_id) {
            table.modes.insert(channel_id, inherited);
        }
        let state = table.states.get_mut(&user_id)?;
        state.channel_id = channel_id;
        state.joined_at = Instant::now();
        state.self_stream = false;
        state.self_video = false;
        let current = *state;
        table.forget_if_empty(previous.channel_id);
        Some((previous, current))
    }

    pub fn get(&self, user_id: UserId) -> Option<VoiceState> {
        self.table().states.get(&user_id).copied()
    }

    pub fn session_count(&self) -> usize {
        self.table().states.len()
    }

    pub fn in_guild(&self, guild_id: GuildId) -> Vec<(UserId, VoiceState)> {
        let mut listed: Vec<(UserId, VoiceState)> = self
            .table()
            .states
            .iter()
            .filter(|(_, state)| state.guild_id == guild_id)
            .map(|(user_id, state)| (*user_id, *state))
            .collect();
        listed.sort_unstable_by_key(|(user_id, _)| *user_id);
        listed
    }

    pub fn snapshot(&self, guild_ids: &[GuildId]) -> Vec<VoiceStateEvent> {
        let mut listed: Vec<VoiceStateEvent> = self
            .table()
            .states
            .iter()
            .filter(|(_, state)| guild_ids.contains(&state.guild_id))
            .map(|(user_id, state)| state.event(*user_id))
            .collect();
        listed.sort_unstable_by_key(|entry| entry.user_id);
        listed
    }
}

pub fn joined_event(user_id: UserId, state: VoiceState) -> GatewayEvent {
    event(state.event(user_id))
}

pub fn left_event(user_id: UserId, guild_id: GuildId) -> GatewayEvent {
    event(VoiceStateEvent {
        guild_id,
        channel_id: None,
        user_id,
        self_mute: false,
        self_deaf: false,
        self_stream: false,
        self_video: false,
        server_mute: false,
        server_deaf: false,
    })
}

pub fn mode_event(guild_id: GuildId, channel_id: ChannelId, mode: VoiceMode) -> GatewayEvent {
    GatewayEvent::guild(
        guild_id,
        VOICE_MODE_UPDATE,
        GatewayEvent::payload(&VoiceModeEvent {
            guild_id,
            channel_id,
            mode,
        }),
    )
}

fn event(payload: VoiceStateEvent) -> GatewayEvent {
    GatewayEvent::guild(
        payload.guild_id,
        VOICE_STATE_UPDATE,
        serde_json::to_value(&payload).unwrap_or_default(),
    )
}

pub fn sync_sfu(state: &AppState, user_id: UserId, current: &VoiceState) {
    if state.voice.mode_of(current.channel_id) == Some(VoiceMode::Sfu) {
        state.sfu.notify(SfuCommand::State {
            user_id,
            channel_id: current.channel_id,
            mute: current.muted(),
            deaf: current.deafened(),
            stream: current.self_stream,
            video: current.self_video,
        });
    }
}

pub async fn may_stream(
    state: &AppState,
    guild_id: GuildId,
    channel_id: ChannelId,
    user_id: UserId,
) -> crate::error::AppResult<bool> {
    let granted = roles::channel_permissions(&state.db.pool, guild_id, channel_id, user_id).await?;
    Ok(granted.is_some_and(|granted| {
        granted.contains(Permissions::VIEW_CHANNEL | Permissions::CONNECT | Permissions::STREAM)
    }))
}

pub fn apply_flags(state: &AppState, user_id: UserId, channel_id: ChannelId, flags: VoiceFlags) {
    if let Some(updated) = state.voice.update(user_id, channel_id, flags) {
        let _ = state.events.send(joined_event(user_id, updated));
        sync_sfu(state, user_id, &updated);
    }
}

pub fn drop_sfu_session(state: &AppState, user_id: UserId, channel_id: ChannelId) {
    state.sfu.notify(SfuCommand::Disconnect {
        user_id,
        channel_id: Some(channel_id),
    });
}

fn depart(state: &AppState, user_id: UserId, previous: &VoiceState, announce: bool) {
    if announce {
        let _ = state.events.send(left_event(user_id, previous.guild_id));
    }
    drop_sfu_session(state, user_id, previous.channel_id);
}

pub fn leave(state: &AppState, user_id: UserId) -> bool {
    match state.voice.leave(user_id) {
        Some(previous) => {
            depart(state, user_id, &previous, true);
            true
        }
        None => false,
    }
}

pub fn leave_guild_member(state: &AppState, guild_id: GuildId, user_id: UserId) -> bool {
    let inside = state
        .voice
        .get(user_id)
        .is_some_and(|current| current.guild_id == guild_id);
    inside && leave(state, user_id)
}

pub fn close_channel(state: &AppState, channel_id: ChannelId) -> usize {
    let evicted = state.voice.leave_channel(channel_id);
    for (user_id, previous) in &evicted {
        depart(state, *user_id, previous, true);
    }
    evicted.len()
}

pub fn close_guild(state: &AppState, guild_id: GuildId) -> usize {
    let evicted = state.voice.leave_guild(guild_id);
    for (user_id, previous) in &evicted {
        depart(state, *user_id, previous, false);
    }
    evicted.len()
}

pub fn fall_back_to_peers(state: &AppState, current: &VoiceState) -> bool {
    if !state.voice.set_mode(current.channel_id, VoiceMode::P2p) {
        return false;
    }
    let _ = state.events.send(mode_event(
        current.guild_id,
        current.channel_id,
        VoiceMode::P2p,
    ));
    true
}

pub async fn reconcile(state: &AppState, guild_id: GuildId) -> usize {
    let required = Permissions::VIEW_CHANNEL | Permissions::CONNECT;
    let mut evicted = 0;
    for (user_id, current) in state.voice.in_guild(guild_id) {
        let granted =
            roles::channel_permissions(&state.db.pool, guild_id, current.channel_id, user_id).await;
        let (allowed, streams) = match granted {
            Ok(Some(granted)) => (
                granted.contains(required),
                granted.contains(Permissions::STREAM),
            ),
            Ok(None) => (false, false),
            Err(_) => (true, true),
        };
        let latest = state
            .voice
            .get(user_id)
            .filter(|now| now.channel_id == current.channel_id);
        let Some(latest) = latest else {
            continue;
        };
        if !allowed {
            if leave(state, user_id) {
                evicted += 1;
            }
        } else if !streams && latest.broadcasting() {
            apply_flags(
                state,
                user_id,
                latest.channel_id,
                latest.flags().without_video(),
            );
        }
    }
    evicted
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
    const FREE: Moderation = Moderation {
        server_mute: false,
        server_deaf: false,
    };

    fn user(id: u64) -> UserId {
        UserId::from_u64(id)
    }

    fn flags(self_mute: bool, self_deaf: bool, self_stream: bool) -> VoiceFlags {
        VoiceFlags {
            self_mute,
            self_deaf,
            self_stream,
            self_video: false,
        }
    }

    fn join(registry: &VoiceRegistry, id: u64, channel_id: ChannelId) -> Joined {
        registry.join(user(id), GUILD, channel_id, FREE, VoiceMode::Sfu)
    }

    #[test]
    fn join_lists_the_peers_already_in_the_channel() {
        let registry = VoiceRegistry::default();
        let first = join(&registry, 3, LOBBY);
        assert!(first.previous.is_none());
        assert!(first.participants.is_empty());
        join(&registry, 2, LOBBY);
        join(&registry, 9, STAGE);
        let third = join(&registry, 1, LOBBY);
        assert_eq!(third.participants, [user(2), user(3)]);

        let rejoined = join(&registry, 3, LOBBY);
        assert_eq!(rejoined.previous.map(|state| state.channel_id), Some(LOBBY));
        assert_eq!(rejoined.participants, [user(1), user(2)]);

        let moved = join(&registry, 2, STAGE);
        assert_eq!(moved.previous.map(|state| state.channel_id), Some(LOBBY));
        assert_eq!(moved.participants, [user(9)]);
    }

    #[test]
    fn the_mode_of_a_channel_is_frozen_while_it_is_occupied() {
        let registry = VoiceRegistry::default();
        let first = registry.join(user(1), GUILD, LOBBY, FREE, VoiceMode::Sfu);
        assert_eq!(first.mode, VoiceMode::Sfu);
        let second = registry.join(user(2), GUILD, LOBBY, FREE, VoiceMode::P2p);
        assert_eq!(second.mode, VoiceMode::Sfu);
        assert!(registry.set_mode(LOBBY, VoiceMode::P2p));
        assert!(!registry.set_mode(LOBBY, VoiceMode::P2p));
        assert!(!registry.set_mode(STAGE, VoiceMode::P2p));
        let third = registry.join(user(3), GUILD, LOBBY, FREE, VoiceMode::Sfu);
        assert_eq!(third.mode, VoiceMode::P2p);
        for id in 1..=3 {
            registry.leave(user(id));
        }
        assert_eq!(registry.mode_of(LOBBY), None);
        let fresh = registry.join(user(4), GUILD, LOBBY, FREE, VoiceMode::Sfu);
        assert_eq!(fresh.mode, VoiceMode::Sfu);
        let elsewhere = registry.join(user(4), GUILD, STAGE, FREE, VoiceMode::P2p);
        assert_eq!(elsewhere.mode, VoiceMode::P2p);
        assert_eq!(registry.mode_of(LOBBY), None);
    }

    #[test]
    fn moderation_flags_are_kept_and_moves_inherit_the_mode() {
        let registry = VoiceRegistry::default();
        let muted = Moderation {
            server_mute: true,
            server_deaf: false,
        };
        let joined = registry.join(user(1), GUILD, LOBBY, muted, VoiceMode::Sfu);
        assert!(joined.previous.is_none());
        let state = registry.get(user(1)).expect("state");
        assert!(state.server_mute && state.muted() && !state.deafened());
        let event = state.event(user(1));
        assert!(event.server_mute && !event.server_deaf);

        let deafened = Moderation {
            server_mute: true,
            server_deaf: true,
        };
        let (updated, changed) = registry
            .moderate(user(1), GUILD, deafened)
            .expect("connected");
        assert!(changed && updated.deafened());
        let (_, again) = registry
            .moderate(user(1), GUILD, deafened)
            .expect("connected");
        assert!(!again);
        assert!(registry
            .moderate(user(1), GuildId::from_u64(2), deafened)
            .is_none());
        assert!(registry.moderate(user(9), GUILD, deafened).is_none());

        let (before, after) = registry.move_to(user(1), STAGE).expect("moved");
        assert_eq!(before.channel_id, LOBBY);
        assert_eq!(after.channel_id, STAGE);
        assert!(after.server_mute && after.server_deaf);
        assert_eq!(registry.mode_of(STAGE), Some(VoiceMode::Sfu));
        assert_eq!(registry.mode_of(LOBBY), None);
        let (same, unchanged) = registry.move_to(user(1), STAGE).expect("same channel");
        assert_eq!(same, unchanged);
        assert!(registry.move_to(user(9), STAGE).is_none());
        assert_eq!(registry.in_guild(GUILD).len(), 1);
        assert!(registry.in_guild(GuildId::from_u64(2)).is_empty());
    }

    #[test]
    fn update_only_applies_to_the_joined_channel_and_real_changes() {
        let registry = VoiceRegistry::default();
        let mute = flags(true, false, false);
        assert!(registry.update(user(1), LOBBY, mute).is_none());
        join(&registry, 1, LOBBY);
        assert!(registry.update(user(1), STAGE, mute).is_none());
        assert!(registry
            .update(user(1), LOBBY, VoiceFlags::default())
            .is_none());
        let muted = registry.update(user(1), LOBBY, mute).expect("mute applies");
        assert!(muted.self_mute && !muted.self_deaf && !muted.self_stream);
        let live = registry
            .update(user(1), LOBBY, flags(true, false, true))
            .expect("stream flag applies");
        assert!(live.self_stream);
        assert!(registry
            .update(user(1), LOBBY, flags(true, false, true))
            .is_none());
        let muted = registry
            .update(user(1), LOBBY, mute)
            .expect("stream flag clears");
        assert!(!muted.self_stream);
        assert_eq!(registry.get(user(1)), Some(muted));
        assert_eq!(
            registry.leave(user(1)).map(|state| state.self_mute),
            Some(true)
        );
        assert!(registry.leave(user(1)).is_none());
        assert!(registry.get(user(1)).is_none());
    }

    #[test]
    fn video_flags_are_tracked_and_reset_by_a_move() {
        let registry = VoiceRegistry::default();
        join(&registry, 1, LOBBY);
        let camera = VoiceFlags {
            self_video: true,
            ..VoiceFlags::default()
        };
        assert!(camera.enables_video_over(&VoiceFlags::default()));
        assert!(!camera.enables_video_over(&camera));
        assert!(flags(false, false, true).enables_video_over(&camera));
        assert!(!camera
            .without_video()
            .enables_video_over(&VoiceFlags::default()));
        let filming = registry.update(user(1), LOBBY, camera).expect("camera on");
        assert!(filming.self_video && !filming.self_stream && filming.broadcasting());
        assert_eq!(filming.flags(), camera);
        let both = VoiceFlags {
            self_stream: true,
            ..camera
        };
        let live = registry.update(user(1), LOBBY, both).expect("screen on");
        assert!(live.self_stream && live.self_video);
        assert!(registry.snapshot(&[GUILD])[0].self_video);
        let (before, after) = registry.move_to(user(1), STAGE).expect("moved");
        assert!(before.broadcasting());
        assert!(!after.broadcasting());
        assert!(!after.self_stream && !after.self_video);
        let quiet = registry
            .update(user(1), STAGE, flags(true, false, false))
            .expect("mute applies");
        assert!(!quiet.broadcasting());
    }

    #[test]
    fn snapshot_is_limited_to_the_requested_guilds() {
        let registry = VoiceRegistry::default();
        let other_guild = GuildId::from_u64(2);
        join(&registry, 5, LOBBY);
        join(&registry, 4, STAGE);
        registry.join(
            user(6),
            other_guild,
            ChannelId::from_u64(20),
            FREE,
            VoiceMode::P2p,
        );
        let listed = registry.snapshot(&[GUILD]);
        let users: Vec<u64> = listed.iter().map(|entry| entry.user_id.as_u64()).collect();
        assert_eq!(users, [4, 5]);
        assert_eq!(listed[0].channel_id, Some(STAGE));
        assert!(registry.snapshot(&[]).is_empty());
    }

    #[test]
    fn deleted_channels_and_guilds_evict_their_participants() {
        let registry = VoiceRegistry::default();
        let other_guild = GuildId::from_u64(2);
        join(&registry, 3, LOBBY);
        join(&registry, 1, LOBBY);
        join(&registry, 2, STAGE);
        registry.join(
            user(4),
            other_guild,
            ChannelId::from_u64(20),
            FREE,
            VoiceMode::P2p,
        );

        let evicted: Vec<UserId> = registry
            .leave_channel(LOBBY)
            .into_iter()
            .map(|(user_id, _)| user_id)
            .collect();
        assert_eq!(evicted, [user(1), user(3)]);
        assert!(registry.leave_channel(LOBBY).is_empty());
        assert_eq!(registry.mode_of(LOBBY), None);
        assert!(registry.get(user(1)).is_none());
        assert_eq!(
            registry.get(user(2)).map(|state| state.channel_id),
            Some(STAGE)
        );

        let evicted = registry.leave_guild(GUILD);
        assert_eq!(evicted.len(), 1);
        assert_eq!(evicted[0].0, user(2));
        assert!(registry.leave_guild(GUILD).is_empty());
        assert_eq!(
            registry.get(user(4)).map(|state| state.guild_id),
            Some(other_guild)
        );
        assert_eq!(registry.leave_guild(other_guild).len(), 1);
    }

    #[test]
    fn orphans_are_gatewayless_states_older_than_the_grace_period() {
        let registry = VoiceRegistry::default();
        join(&registry, 1, LOBBY);
        join(&registry, 2, LOBBY);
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
            self_stream: true,
            self_video: true,
            server_mute: false,
            server_deaf: true,
            joined_at: Instant::now(),
        };
        let joined = joined_event(user(7), state);
        assert_eq!(joined.scope, Scope::Guild(GUILD));
        assert_eq!(joined.frame.t.as_deref(), Some("VOICE_STATE_UPDATE"));
        let data = joined.frame.d.unwrap_or_default();
        assert_eq!(data["channel_id"], "10");
        assert_eq!(data["user_id"], "7");
        assert_eq!(data["self_mute"], true);
        assert_eq!(data["self_stream"], true);
        assert_eq!(data["self_video"], true);
        assert_eq!(data["server_mute"], false);
        assert_eq!(data["server_deaf"], true);

        let left = left_event(user(7), GUILD);
        let data = left.frame.d.unwrap_or_default();
        assert!(data["channel_id"].is_null());
        assert_eq!(data["guild_id"], "1");

        let mode = mode_event(GUILD, LOBBY, VoiceMode::P2p);
        assert_eq!(mode.scope, Scope::Guild(GUILD));
        assert_eq!(mode.frame.t.as_deref(), Some("VOICE_MODE_UPDATE"));
        let data = mode.frame.d.unwrap_or_default();
        assert_eq!(data["mode"], "p2p");
        assert_eq!(data["channel_id"], "10");
    }
}
