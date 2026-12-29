use crate::gateway::dispatcher::{changes_permissions, Audience, GatewayEvent, Scope};
use crate::gateway::voice_state::absence;
use crate::state::AppState;
use rcord_db::repos::safety;
use rcord_proto::event::{GUILD_EVENT_CREATE, GUILD_EVENT_DELETE, GUILD_EVENT_UPDATE};
use rcord_proto::gateway::{
    GatewayFrame, VoiceStateEvent, GUILD_MEMBER_UPDATE, VOICE_STATE_UPDATE,
};
use rcord_proto::ids::{ChannelId, GuildId, UserId};
use rcord_proto::safety::USER_SAFETY_UPDATE;
use serde_json::Value;
use sqlx::SqlitePool;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Shown {
    channel_id: ChannelId,
    bot: bool,
}

pub struct VoiceSight {
    viewer: UserId,
    shown: BTreeMap<(GuildId, UserId), Shown>,
    unsettled: BTreeSet<GuildId>,
}

fn concerns(viewer: UserId, frame: &GatewayFrame) -> bool {
    if frame.t.as_deref() != Some(GUILD_MEMBER_UPDATE) {
        return changes_permissions(frame);
    }
    let member = frame.d.as_ref().and_then(|data| data.get("user_id"));
    read::<UserId>(member).is_none_or(|member| member == viewer)
}

fn changed_guild(viewer: UserId, event: &GatewayEvent) -> Option<GuildId> {
    match event.scope {
        Scope::Guild(guild_id) | Scope::Channel { guild_id, .. }
            if concerns(viewer, &event.frame) =>
        {
            Some(guild_id)
        }
        _ => None,
    }
}

fn seat_frame(seat: &VoiceStateEvent) -> GatewayFrame {
    GatewayFrame::dispatch(0, VOICE_STATE_UPDATE, GatewayEvent::payload(seat))
}

async fn shut_to(pool: &SqlitePool, viewer: UserId, channel_id: ChannelId) -> bool {
    match safety::shut_rooms(pool, viewer, &[channel_id]).await {
        Ok(shut) => shut.contains(&channel_id),
        Err(error) => {
            tracing::warn!(%error, "the standing of a reader could not be read");
            true
        }
    }
}

fn read<T: serde::de::DeserializeOwned>(value: Option<&Value>) -> Option<T> {
    value.and_then(|value| serde_json::from_value(value.clone()).ok())
}

impl VoiceSight {
    pub fn new(viewer: UserId, guilds: &[GuildId], listed: &[VoiceStateEvent]) -> Self {
        let mut sight = Self {
            viewer,
            shown: BTreeMap::new(),
            unsettled: guilds.iter().copied().collect(),
        };
        sight.learn(listed);
        sight
    }

    fn learn(&mut self, listed: &[VoiceStateEvent]) {
        for seat in listed.iter().filter(|seat| seat.user_id != self.viewer) {
            if let (Some(guild_id), Some(channel_id)) = (seat.guild_id, seat.channel_id) {
                let shown = Shown {
                    channel_id,
                    bot: seat.bot,
                };
                self.shown.insert((guild_id, seat.user_id), shown);
            }
        }
    }

    fn forget(&mut self, guild_id: GuildId) {
        self.shown.retain(|(shown, _), _| *shown != guild_id);
        self.unsettled.remove(&guild_id);
    }

    pub async fn restart(&mut self, state: &AppState, audience: &mut Audience) {
        self.shown.clear();
        self.unsettled = audience.guilds().iter().copied().collect();
        self.catch_up(state, audience).await;
    }

    pub async fn catch_up(
        &mut self,
        state: &AppState,
        audience: &mut Audience,
    ) -> Vec<GatewayFrame> {
        let mut frames = Vec::new();
        for guild_id in std::mem::take(&mut self.unsettled) {
            frames.extend(self.settle(state, audience, guild_id).await);
        }
        frames
    }

    pub async fn frames(
        &mut self,
        state: &AppState,
        audience: &mut Audience,
        event: GatewayEvent,
    ) -> Vec<GatewayFrame> {
        let accepted = audience.accepts(&state.db.pool, &event).await;
        let changed = changed_guild(self.viewer, &event);
        let shifted = accepted && event.frame.t.as_deref() == Some(USER_SAFETY_UPDATE);
        if let (true, Scope::Left { guild_id, .. } | Scope::Closed(guild_id)) =
            (accepted, event.scope)
        {
            self.forget(guild_id);
        }
        let mut frames = Vec::new();
        if accepted {
            frames.extend(self.screen(&state.db.pool, audience, event.frame).await);
        }
        if let Some(guild_id) = changed.filter(|guild_id| audience.guilds().contains(guild_id)) {
            frames.extend(self.settle(state, audience, guild_id).await);
        }
        if shifted {
            for guild_id in audience.guilds().to_vec() {
                frames.extend(self.settle(state, audience, guild_id).await);
            }
        }
        frames
    }

    async fn screen(
        &mut self,
        pool: &SqlitePool,
        audience: &mut Audience,
        mut frame: GatewayFrame,
    ) -> Option<GatewayFrame> {
        match frame.t.as_deref() {
            Some(VOICE_STATE_UPDATE) => {
                let Some(seat) = read::<VoiceStateEvent>(frame.d.as_ref()) else {
                    return Some(frame);
                };
                self.seat(pool, audience, seat, frame).await
            }
            Some("GUILD_CREATE") => {
                let listed = frame.d.as_ref().and_then(|data| data.get("voice_states"));
                self.learn(&read::<Vec<VoiceStateEvent>>(listed).unwrap_or_default());
                Some(frame)
            }
            Some(GUILD_EVENT_CREATE | GUILD_EVENT_UPDATE) => {
                let data = frame.d.as_mut()?;
                let room = read(data.get("guild_id")).zip(read(data.get("channel_id")));
                if let Some((guild_id, channel_id)) = room {
                    if shut_to(pool, self.viewer, channel_id).await {
                        let id = data.get("id").cloned();
                        return Some(GatewayFrame::dispatch(
                            0,
                            GUILD_EVENT_DELETE,
                            serde_json::json!({ "guild_id": guild_id, "id": id }),
                        ));
                    }
                    if audience.sees(pool, guild_id, channel_id).await != Some(true) {
                        data["channel_id"] = Value::Null;
                    }
                }
                Some(frame)
            }
            _ => Some(frame),
        }
    }

    async fn seat(
        &mut self,
        pool: &SqlitePool,
        audience: &mut Audience,
        seat: VoiceStateEvent,
        frame: GatewayFrame,
    ) -> Option<GatewayFrame> {
        let guild_id = match seat.guild_id {
            Some(guild_id) if seat.user_id != self.viewer => guild_id,
            _ => return Some(frame),
        };
        let place = (guild_id, seat.user_id);
        let known = self.shown.get(&place).copied();
        let Some(channel_id) = seat.channel_id else {
            self.shown.remove(&place);
            let told = known.is_some() || self.unsettled.contains(&guild_id);
            return told.then_some(frame);
        };
        match audience.sees(pool, guild_id, channel_id).await {
            Some(true) => {
                let bot = seat.bot;
                self.shown.insert(place, Shown { channel_id, bot });
                Some(frame)
            }
            Some(false) => {
                let shown = self.shown.remove(&place)?;
                Some(seat_frame(&absence(
                    Some(guild_id),
                    None,
                    seat.user_id,
                    shown.bot,
                )))
            }
            None => {
                self.unsettled.insert(guild_id);
                known
                    .is_some_and(|shown| shown.channel_id == channel_id)
                    .then_some(frame)
            }
        }
    }

    async fn settle(
        &mut self,
        state: &AppState,
        audience: &mut Audience,
        guild_id: GuildId,
    ) -> Vec<GatewayFrame> {
        let pool = &state.db.pool;
        let mut frames = Vec::new();
        self.unsettled.remove(&guild_id);
        let listed: Vec<(UserId, Shown)> = self
            .shown
            .iter()
            .filter(|((shown, _), _)| *shown == guild_id)
            .map(|((_, user_id), shown)| (*user_id, *shown))
            .collect();
        for (user_id, shown) in listed {
            match audience.sees(pool, guild_id, shown.channel_id).await {
                Some(true) => {}
                Some(false) => {
                    self.shown.remove(&(guild_id, user_id));
                    frames.push(seat_frame(&absence(
                        Some(guild_id),
                        None,
                        user_id,
                        shown.bot,
                    )));
                }
                None => {
                    self.unsettled.insert(guild_id);
                }
            }
        }
        for (user_id, seat) in state.voice.in_guild(guild_id) {
            if user_id == self.viewer || self.shown.contains_key(&(guild_id, user_id)) {
                continue;
            }
            match audience.sees(pool, guild_id, seat.channel_id).await {
                Some(true) => {
                    let shown = seat.event(user_id);
                    self.learn(std::slice::from_ref(&shown));
                    frames.push(seat_frame(&shown));
                }
                Some(false) => {}
                None => {
                    self.unsettled.insert(guild_id);
                }
            }
        }
        frames
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rcord_proto::gateway::GUILD_ROLE_UPDATE;
    use serde_json::json;

    #[test]
    fn a_change_of_one_member_makes_only_that_member_look_again() {
        let guild_id = GuildId::from_u64(10);
        let (anna, bruno) = (UserId::from_u64(1), UserId::from_u64(2));
        let told = |name: &str, data: Value| GatewayEvent::guild(guild_id, name, data);
        let member = told(
            GUILD_MEMBER_UPDATE,
            json!({ "guild_id": guild_id, "user_id": anna, "role_ids": [] }),
        );
        assert_eq!(changed_guild(anna, &member), Some(guild_id));
        assert_eq!(changed_guild(bruno, &member), None);
        let unreadable = told(GUILD_MEMBER_UPDATE, json!({ "guild_id": guild_id }));
        assert_eq!(changed_guild(bruno, &unreadable), Some(guild_id));
        let role = told(GUILD_ROLE_UPDATE, json!({ "guild_id": guild_id }));
        for viewer in [anna, bruno] {
            assert_eq!(changed_guild(viewer, &role), Some(guild_id));
        }
        let message = told("MESSAGE_CREATE", json!({ "guild_id": guild_id }));
        assert_eq!(changed_guild(anna, &message), None);
    }
}
