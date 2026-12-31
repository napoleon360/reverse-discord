use rcord_db::repos::{guilds, roles};
use rcord_proto::gateway::{
    GatewayFrame, CHANNEL_CREATE, CHANNEL_DELETE, CHANNEL_OVERWRITE_DELETE,
    CHANNEL_OVERWRITE_UPDATE, CHANNEL_PERMISSIONS_SYNC, CHANNEL_UPDATE, GUILD_MEMBER_UPDATE,
    GUILD_ROLE_DELETE, GUILD_ROLE_UPDATE, GUILD_UPDATE, USER_UPDATE,
};
use rcord_proto::ids::{ChannelId, GuildId, Snowflake, UserId};
use rcord_proto::safety::USER_SAFETY_UPDATE;
use rcord_proto::sharding::{shard_of_event, Shard};
use rcord_proto::Permissions;
use sqlx::SqlitePool;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

const MEMBERSHIP_CACHE_TTL: Duration = Duration::from_secs(30);
const SHARD_HANDOVER: &str = "SHARD_HANDOVER";
const PERMISSION_EVENTS: [&str; 8] = [
    GUILD_UPDATE,
    GUILD_MEMBER_UPDATE,
    GUILD_ROLE_UPDATE,
    GUILD_ROLE_DELETE,
    CHANNEL_DELETE,
    CHANNEL_OVERWRITE_UPDATE,
    CHANNEL_OVERWRITE_DELETE,
    CHANNEL_PERMISSIONS_SYNC,
];
const LISTING_EVENTS: [&str; 5] = [
    CHANNEL_CREATE,
    CHANNEL_UPDATE,
    CHANNEL_OVERWRITE_UPDATE,
    CHANNEL_OVERWRITE_DELETE,
    CHANNEL_PERMISSIONS_SYNC,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    Guild(GuildId),
    Channel {
        guild_id: GuildId,
        channel_id: ChannelId,
    },
    User(UserId),
    Joined {
        user_id: UserId,
        guild_id: GuildId,
    },
    Left {
        user_id: UserId,
        guild_id: GuildId,
    },
    Closed(GuildId),
    Presence(UserId),
    Handover(UserId),
    Everyone,
}

#[derive(Debug)]
pub struct PresenceFanout {
    pub guilds: Vec<GuildId>,
    pub friends: Vec<UserId>,
    pub member_frame: Option<GatewayFrame>,
    pub friend_frame: Option<GatewayFrame>,
}

#[derive(Clone, Debug)]
pub struct GatewayEvent {
    pub scope: Scope,
    pub frame: GatewayFrame,
    pub fanout: Option<Arc<PresenceFanout>>,
    pub witnesses: Option<Arc<HashSet<UserId>>>,
}

impl GatewayEvent {
    pub fn new(scope: Scope, frame: GatewayFrame) -> Self {
        Self {
            scope,
            frame,
            fanout: None,
            witnesses: None,
        }
    }

    pub fn witnessed_by(mut self, witnesses: Vec<UserId>) -> Self {
        self.witnesses = Some(Arc::new(witnesses.into_iter().collect()));
        self
    }

    pub fn presence(emitter: UserId, fanout: PresenceFanout) -> Self {
        Self {
            scope: Scope::Presence(emitter),
            frame: GatewayFrame::dispatch(0, "PRESENCE_UPDATE", serde_json::Value::Null),
            fanout: Some(Arc::new(fanout)),
            witnesses: None,
        }
    }

    pub fn guild(guild_id: GuildId, event: &str, data: serde_json::Value) -> Self {
        Self::new(
            Scope::Guild(guild_id),
            GatewayFrame::dispatch(0, event, data),
        )
    }

    pub fn channel(
        guild_id: GuildId,
        channel_id: ChannelId,
        event: &str,
        data: serde_json::Value,
    ) -> Self {
        Self::new(
            Scope::Channel {
                guild_id,
                channel_id,
            },
            GatewayFrame::dispatch(0, event, data),
        )
    }

    pub fn user(user_id: UserId, event: &str, data: serde_json::Value) -> Self {
        Self::new(Scope::User(user_id), GatewayFrame::dispatch(0, event, data))
    }

    pub fn users(user_ids: &[UserId], event: &str, data: &serde_json::Value) -> Vec<Self> {
        user_ids
            .iter()
            .map(|user_id| Self::user(*user_id, event, data.clone()))
            .collect()
    }

    pub fn joined(
        user_id: UserId,
        guild_id: GuildId,
        event: &str,
        data: serde_json::Value,
    ) -> Self {
        Self::new(
            Scope::Joined { user_id, guild_id },
            GatewayFrame::dispatch(0, event, data),
        )
    }

    pub fn left(user_id: UserId, guild_id: GuildId, event: &str, data: serde_json::Value) -> Self {
        Self::new(
            Scope::Left { user_id, guild_id },
            GatewayFrame::dispatch(0, event, data),
        )
    }

    pub fn everyone(event: &str, data: serde_json::Value) -> Self {
        Self::new(Scope::Everyone, GatewayFrame::dispatch(0, event, data))
    }

    pub fn closed(guild_id: GuildId, event: &str, data: serde_json::Value) -> Self {
        Self::new(
            Scope::Closed(guild_id),
            GatewayFrame::dispatch(0, event, data),
        )
    }

    pub fn handover(bot_user_id: UserId, shard: Shard, session_id: &str) -> Self {
        Self::new(
            Scope::Handover(bot_user_id),
            GatewayFrame::dispatch(
                0,
                SHARD_HANDOVER,
                serde_json::json!({ "shard": shard, "session_id": session_id }),
            ),
        )
    }

    pub fn handed_over(&self) -> Option<(Shard, &str)> {
        let data = self.frame.d.as_ref()?;
        let shard = serde_json::from_value(data.get("shard")?.clone()).ok()?;
        Some((shard, data.get("session_id")?.as_str()?))
    }

    pub fn guild_id(&self) -> Option<GuildId> {
        match self.scope {
            Scope::Guild(guild_id) | Scope::Closed(guild_id) => Some(guild_id),
            Scope::Channel { guild_id, .. }
            | Scope::Joined { guild_id, .. }
            | Scope::Left { guild_id, .. } => Some(guild_id),
            Scope::User(_) | Scope::Presence(_) => payload_guild_id(&self.frame),
            Scope::Handover(_) | Scope::Everyone => None,
        }
    }

    pub fn is_for(&self, shard: Shard) -> bool {
        let name = self.frame.t.as_deref().unwrap_or_default();
        shard_of_event(name, self.frame.d.as_ref(), self.guild_id(), shard.count)
            .is_none_or(|id| id == shard.id)
    }

    pub fn payload<T: serde::Serialize>(data: &T) -> serde_json::Value {
        serde_json::to_value(data).unwrap_or_default()
    }
}

pub fn payload_guild_id(frame: &GatewayFrame) -> Option<GuildId> {
    let value = frame.d.as_ref()?.get("guild_id")?;
    value
        .as_u64()
        .or_else(|| value.as_str().and_then(|raw| raw.parse().ok()))
        .map(GuildId::from_u64)
}

pub fn should_deliver(frame: &GatewayFrame, user_guilds: &[GuildId]) -> bool {
    match payload_guild_id(frame) {
        Some(guild_id) => user_guilds.contains(&guild_id),
        None => true,
    }
}

pub fn changes_permissions(frame: &GatewayFrame) -> bool {
    frame
        .t
        .as_deref()
        .is_some_and(|event| PERMISSION_EVENTS.contains(&event))
}

fn names_a_room_only(frame: &GatewayFrame) -> bool {
    frame
        .t
        .as_deref()
        .is_some_and(|event| LISTING_EVENTS.contains(&event))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Sight {
    listed: bool,
    read: bool,
}

fn describes(frame: &GatewayFrame, user_id: UserId) -> bool {
    frame.t.as_deref() == Some(USER_UPDATE)
        && frame
            .d
            .as_ref()
            .and_then(|data| data.get("id"))
            .and_then(serde_json::Value::as_str)
            .and_then(Snowflake::parse_decimal)
            == Some(user_id)
}

pub struct Audience {
    user_id: UserId,
    guilds: Vec<GuildId>,
    denied: HashMap<GuildId, Instant>,
    visible: HashMap<ChannelId, Sight>,
    refreshed: Instant,
    shard: Option<Shard>,
}

impl Audience {
    pub fn new(user_id: UserId, guilds: Vec<GuildId>) -> Self {
        Self {
            user_id,
            guilds,
            denied: HashMap::new(),
            visible: HashMap::new(),
            refreshed: Instant::now(),
            shard: None,
        }
    }

    pub fn within(mut self, shard: Option<Shard>) -> Self {
        self.shard = shard;
        self
    }

    pub async fn invalidate(&mut self, pool: &SqlitePool) {
        self.refresh(pool, Instant::now()).await;
    }

    pub fn presence_frame(&self, event: &GatewayEvent) -> Option<GatewayFrame> {
        let fanout = event.fanout.as_ref()?;
        if fanout.friends.contains(&self.user_id) {
            return fanout.friend_frame.clone();
        }
        let mut frame = fanout.member_frame.clone()?;
        let shared = fanout
            .guilds
            .iter()
            .copied()
            .find(|guild_id| self.guilds.contains(guild_id))?;
        if let Some(data) = frame.d.as_mut().and_then(serde_json::Value::as_object_mut) {
            data.insert(
                "guild_id".into(),
                serde_json::to_value(shared).unwrap_or_default(),
            );
        }
        Some(frame)
    }

    async fn refresh(&mut self, pool: &SqlitePool, now: Instant) {
        if let Ok(list) = guilds::list_for_user(pool, self.user_id).await {
            self.guilds = list
                .into_iter()
                .map(|guild| guild.id)
                .filter(|guild_id| self.shard.is_none_or(|shard| shard.covers(*guild_id)))
                .collect();
        }
        self.denied.clear();
        self.visible.clear();
        self.refreshed = now;
    }

    async fn is_member(&mut self, pool: &SqlitePool, guild_id: GuildId, now: Instant) -> bool {
        if self.guilds.contains(&guild_id) {
            return true;
        }
        let recently_denied = self
            .denied
            .get(&guild_id)
            .is_some_and(|checked| now.duration_since(*checked) < MEMBERSHIP_CACHE_TTL);
        if recently_denied {
            return false;
        }
        let member = guilds::is_member(pool, guild_id, self.user_id)
            .await
            .unwrap_or(false);
        if member {
            self.guilds.push(guild_id);
        } else {
            self.denied.insert(guild_id, now);
        }
        member
    }

    pub fn guilds(&self) -> &[GuildId] {
        &self.guilds
    }

    pub async fn sees(
        &mut self,
        pool: &SqlitePool,
        guild_id: GuildId,
        channel_id: ChannelId,
    ) -> Option<bool> {
        self.sight(pool, guild_id, channel_id)
            .await
            .map(|sight| sight.listed)
    }

    async fn sight(
        &mut self,
        pool: &SqlitePool,
        guild_id: GuildId,
        channel_id: ChannelId,
    ) -> Option<Sight> {
        if let Some(known) = self.visible.get(&channel_id) {
            return Some(*known);
        }
        let rights = roles::member_channel_rights(pool, guild_id, channel_id, self.user_id)
            .await
            .ok()?;
        let sight = rights.map_or(
            Sight {
                listed: false,
                read: false,
            },
            |rights| Sight {
                listed: rights.listed.contains(Permissions::VIEW_CHANNEL),
                read: rights.granted.contains(Permissions::VIEW_CHANNEL),
            },
        );
        self.visible.insert(channel_id, sight);
        Some(sight)
    }

    fn admit(&mut self, guild_id: GuildId) {
        self.visible.clear();
        self.denied.remove(&guild_id);
        if !self.guilds.contains(&guild_id) {
            self.guilds.push(guild_id);
        }
    }

    fn evict(&mut self, guild_id: GuildId) -> bool {
        let known = self.guilds.contains(&guild_id);
        self.visible.clear();
        if known {
            self.guilds.retain(|candidate| *candidate != guild_id);
            self.denied.insert(guild_id, Instant::now());
        }
        known
    }

    fn targeted(&mut self, scope: Scope) -> Option<bool> {
        match scope {
            Scope::Guild(_) | Scope::Channel { .. } => None,
            Scope::User(user_id) => Some(user_id == self.user_id),
            Scope::Joined { user_id, guild_id } => {
                let recipient = user_id == self.user_id;
                if recipient {
                    self.admit(guild_id);
                }
                Some(recipient)
            }
            Scope::Left { user_id, guild_id } => {
                let recipient = user_id == self.user_id;
                if recipient {
                    self.evict(guild_id);
                }
                Some(recipient)
            }
            Scope::Closed(guild_id) => Some(self.evict(guild_id)),
            Scope::Presence(_) | Scope::Handover(_) => Some(false),
            Scope::Everyone => Some(true),
        }
    }

    pub async fn accepts(&mut self, pool: &SqlitePool, event: &GatewayEvent) -> bool {
        if self.shard.is_some_and(|shard| !event.is_for(shard)) {
            return false;
        }
        if let Some(recipient) = self.targeted(event.scope) {
            if recipient && event.frame.t.as_deref() == Some(USER_SAFETY_UPDATE) {
                self.visible.clear();
            }
            return recipient;
        }
        let (guild_id, channel_id) = match event.scope {
            Scope::Guild(guild_id) => (guild_id, None),
            Scope::Channel {
                guild_id,
                channel_id,
            } => (guild_id, Some(channel_id)),
            _ => return false,
        };
        if describes(&event.frame, self.user_id) {
            return false;
        }
        if changes_permissions(&event.frame) {
            self.visible.clear();
        }
        let now = Instant::now();
        if now.duration_since(self.refreshed) >= MEMBERSHIP_CACHE_TTL {
            self.refresh(pool, now).await;
        }
        if !self.is_member(pool, guild_id, now).await || !should_deliver(&event.frame, &self.guilds)
        {
            return false;
        }
        let witness = event
            .witnesses
            .as_ref()
            .is_some_and(|witnesses| witnesses.contains(&self.user_id));
        if witness {
            return true;
        }
        if event.frame.t.as_deref() == Some(CHANNEL_DELETE) {
            return false;
        }
        match channel_id {
            Some(channel_id) => self
                .sight(pool, guild_id, channel_id)
                .await
                .is_some_and(|sight| {
                    sight.read || (sight.listed && names_a_room_only(&event.frame))
                }),
            None => true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(data: serde_json::Value) -> GatewayFrame {
        GatewayFrame::dispatch(1, "MESSAGE_CREATE", data)
    }

    #[test]
    fn delivers_only_to_members_of_the_payload_guild() {
        let guilds = [GuildId::from_u64(10), GuildId::from_u64(20)];
        assert!(should_deliver(
            &frame(serde_json::json!({ "guild_id": 10 })),
            &guilds
        ));
        assert!(should_deliver(
            &frame(serde_json::json!({ "guild_id": "20" })),
            &guilds
        ));
        assert!(!should_deliver(
            &frame(serde_json::json!({ "guild_id": 30 })),
            &guilds
        ));
        assert!(!should_deliver(
            &frame(serde_json::json!({ "guild_id": 10 })),
            &[]
        ));
    }

    #[test]
    fn frames_without_guild_are_not_filtered() {
        let guilds = [GuildId::from_u64(10)];
        assert!(should_deliver(
            &frame(serde_json::json!({ "guild_id": null })),
            &guilds
        ));
        assert!(should_deliver(
            &frame(serde_json::json!({ "content": "hi" })),
            &guilds
        ));
        assert!(should_deliver(&GatewayFrame::heartbeat_ack(), &guilds));
    }

    #[test]
    fn user_scoped_events_reach_only_their_recipient() {
        let me = UserId::from_u64(1);
        let other = UserId::from_u64(2);
        let mut audience = Audience::new(me, Vec::new());
        assert_eq!(audience.targeted(Scope::User(me)), Some(true));
        assert_eq!(audience.targeted(Scope::User(other)), Some(false));
        assert_eq!(audience.targeted(Scope::Guild(GuildId::from_u64(9))), None);
        assert_eq!(
            audience.targeted(Scope::Channel {
                guild_id: GuildId::from_u64(9),
                channel_id: ChannelId::from_u64(10),
            }),
            None
        );
        let event = GatewayEvent::user(me, "VOICE_SIGNAL", serde_json::json!({}));
        assert_eq!(event.scope, Scope::User(me));
        assert_eq!(event.frame.t.as_deref(), Some("VOICE_SIGNAL"));
    }

    #[test]
    fn channel_events_carry_their_channel_and_permission_changes_reset_visibility() {
        let event = GatewayEvent::channel(
            GuildId::from_u64(1),
            ChannelId::from_u64(2),
            "MESSAGE_CREATE",
            serde_json::json!({ "guild_id": "1", "channel_id": "2" }),
        );
        assert_eq!(
            event.scope,
            Scope::Channel {
                guild_id: GuildId::from_u64(1),
                channel_id: ChannelId::from_u64(2),
            }
        );
        for name in PERMISSION_EVENTS {
            assert!(changes_permissions(&GatewayFrame::dispatch(
                1,
                name,
                serde_json::json!({})
            )));
        }
        for name in [
            "MESSAGE_CREATE",
            "REACTION_ADD",
            "CHANNEL_CREATE",
            "USER_UPDATE",
        ] {
            assert!(!changes_permissions(&GatewayFrame::dispatch(
                1,
                name,
                serde_json::json!({})
            )));
        }
        assert!(!changes_permissions(&GatewayFrame::heartbeat_ack()));

        let mut audience = Audience::new(UserId::from_u64(1), vec![GuildId::from_u64(1)]);
        audience.visible.insert(
            ChannelId::from_u64(2),
            Sight {
                listed: false,
                read: false,
            },
        );
        audience.admit(GuildId::from_u64(3));
        assert!(audience.visible.is_empty());
        audience.visible.insert(
            ChannelId::from_u64(2),
            Sight {
                listed: true,
                read: true,
            },
        );
        audience.evict(GuildId::from_u64(1));
        assert!(audience.visible.is_empty());
    }

    #[test]
    fn fan_out_builds_one_user_scoped_event_per_recipient() {
        let recipients = [UserId::from_u64(1), UserId::from_u64(2)];
        let data = serde_json::json!({ "message": { "content": "salut" } });
        let events = GatewayEvent::users(&recipients, "DM_MESSAGE_CREATE", &data);
        let scopes: Vec<Scope> = events.iter().map(|event| event.scope).collect();
        assert_eq!(
            scopes,
            [Scope::User(recipients[0]), Scope::User(recipients[1])]
        );
        for event in &events {
            assert_eq!(event.frame.t.as_deref(), Some("DM_MESSAGE_CREATE"));
            assert_eq!(event.frame.d.as_ref(), Some(&data));
        }
        assert!(GatewayEvent::users(&[], "FRIEND_UPDATE", &data).is_empty());
    }

    #[test]
    fn joining_a_guild_admits_it_immediately_for_the_new_member_only() {
        let me = UserId::from_u64(1);
        let guild_id = GuildId::from_u64(9);
        let mut audience = Audience::new(me, Vec::new());
        audience.denied.insert(guild_id, Instant::now());
        let foreign = Scope::Joined {
            user_id: UserId::from_u64(2),
            guild_id,
        };
        assert_eq!(audience.targeted(foreign), Some(false));
        assert!(audience.guilds.is_empty());
        assert!(audience.denied.contains_key(&guild_id));

        let mine = Scope::Joined {
            user_id: me,
            guild_id,
        };
        assert_eq!(audience.targeted(mine), Some(true));
        assert_eq!(audience.targeted(mine), Some(true));
        assert_eq!(audience.guilds, [guild_id]);
        assert!(audience.denied.is_empty());
    }

    #[test]
    fn leaving_a_guild_stops_its_events_for_the_departed_member_at_once() {
        let me = UserId::from_u64(1);
        let kept = GuildId::from_u64(8);
        let left = GuildId::from_u64(9);
        let mut audience = Audience::new(me, vec![kept, left]);
        let foreign = Scope::Left {
            user_id: UserId::from_u64(2),
            guild_id: left,
        };
        assert_eq!(audience.targeted(foreign), Some(false));
        assert_eq!(audience.guilds, [kept, left]);

        let mine = Scope::Left {
            user_id: me,
            guild_id: left,
        };
        assert_eq!(audience.targeted(mine), Some(true));
        assert_eq!(audience.guilds, [kept]);
        assert!(audience.denied.contains_key(&left));
        assert!(!should_deliver(
            &frame(serde_json::json!({ "guild_id": "9" })),
            &audience.guilds
        ));

        let rejoined = Scope::Joined {
            user_id: me,
            guild_id: left,
        };
        assert_eq!(audience.targeted(rejoined), Some(true));
        assert_eq!(audience.guilds, [kept, left]);
        assert!(!audience.denied.contains_key(&left));
    }

    #[test]
    fn an_instance_wide_event_reaches_every_session_without_touching_their_guilds() {
        let mut member = Audience::new(UserId::from_u64(1), vec![GuildId::from_u64(9)]);
        let mut loner = Audience::new(UserId::from_u64(2), Vec::new());
        assert_eq!(member.targeted(Scope::Everyone), Some(true));
        assert_eq!(loner.targeted(Scope::Everyone), Some(true));
        assert_eq!(member.guilds, [GuildId::from_u64(9)]);
        assert!(loner.guilds.is_empty());
        let event = GatewayEvent::everyone("MOD_REVOKED", serde_json::json!({ "id": "5" }));
        assert_eq!(event.scope, Scope::Everyone);
        assert_eq!(event.frame.t.as_deref(), Some("MOD_REVOKED"));
    }

    #[test]
    fn a_closed_guild_reaches_its_cached_members_once_and_no_one_else() {
        let guild_id = GuildId::from_u64(9);
        let mut member = Audience::new(UserId::from_u64(1), vec![guild_id]);
        let mut stranger = Audience::new(UserId::from_u64(2), vec![GuildId::from_u64(3)]);
        assert_eq!(member.targeted(Scope::Closed(guild_id)), Some(true));
        assert!(member.guilds.is_empty());
        assert_eq!(member.targeted(Scope::Closed(guild_id)), Some(false));
        assert_eq!(stranger.targeted(Scope::Closed(guild_id)), Some(false));
        assert_eq!(stranger.guilds, [GuildId::from_u64(3)]);

        let event =
            GatewayEvent::closed(guild_id, "GUILD_DELETE", serde_json::json!({ "id": "9" }));
        assert_eq!(event.scope, Scope::Closed(guild_id));
        assert_eq!(event.frame.t.as_deref(), Some("GUILD_DELETE"));
        let departure = GatewayEvent::left(
            UserId::from_u64(1),
            guild_id,
            "GUILD_DELETE",
            serde_json::json!({ "id": "9" }),
        );
        assert_eq!(
            departure.scope,
            Scope::Left {
                user_id: UserId::from_u64(1),
                guild_id
            }
        );
        assert_eq!(GatewayEvent::payload(&guild_id), serde_json::json!("9"));
    }

    #[test]
    fn one_presence_event_reaches_friends_and_guild_mates_with_the_right_view() {
        let shared = GuildId::from_u64(40);
        let emitter = UserId::from_u64(1);
        let for_members = GatewayFrame::dispatch(
            0,
            "PRESENCE_UPDATE",
            serde_json::json!({ "user_id": "1", "guild_id": null, "status": "dnd" }),
        );
        let for_friends = GatewayFrame::dispatch(
            0,
            "PRESENCE_UPDATE",
            serde_json::json!({ "user_id": "1", "guild_id": null, "status": "dnd", "activities": [] }),
        );
        let event = GatewayEvent::presence(
            emitter,
            PresenceFanout {
                guilds: vec![GuildId::from_u64(39), shared],
                friends: vec![UserId::from_u64(3)],
                member_frame: Some(for_members.clone()),
                friend_frame: Some(for_friends.clone()),
            },
        );
        let mate = Audience::new(UserId::from_u64(2), vec![shared]);
        let delivered = mate.presence_frame(&event).expect("guild mate");
        assert_eq!(delivered.d.as_ref().expect("data")["guild_id"], "40");
        let friend = Audience::new(UserId::from_u64(3), vec![shared]);
        let seen = friend.presence_frame(&event).expect("friend");
        assert!(seen.d.as_ref().expect("data")["guild_id"].is_null());
        assert!(seen.d.as_ref().expect("data").get("activities").is_some());
        let stranger = Audience::new(UserId::from_u64(4), vec![GuildId::from_u64(99)]);
        assert!(stranger.presence_frame(&event).is_none());
        let mut plain = Audience::new(UserId::from_u64(2), vec![shared]);
        assert_eq!(plain.targeted(event.scope), Some(false));

        let told = |member: bool, friends: bool| {
            GatewayEvent::presence(
                emitter,
                PresenceFanout {
                    guilds: vec![shared],
                    friends: vec![UserId::from_u64(3)],
                    member_frame: member.then(|| for_members.clone()),
                    friend_frame: friends.then(|| for_friends.clone()),
                },
            )
        };
        assert!(mate.presence_frame(&told(false, true)).is_none());
        assert!(friend.presence_frame(&told(false, true)).is_some());
        assert!(mate.presence_frame(&told(true, false)).is_some());
        assert!(friend.presence_frame(&told(true, false)).is_none());
    }
}
