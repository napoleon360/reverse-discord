use rcord_db::repos::guilds;
use rcord_proto::gateway::GatewayFrame;
use rcord_proto::ids::{GuildId, UserId};
use sqlx::SqlitePool;
use std::collections::HashMap;
use std::time::{Duration, Instant};

const MEMBERSHIP_CACHE_TTL: Duration = Duration::from_secs(30);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    Guild(GuildId),
    User(UserId),
    Joined { user_id: UserId, guild_id: GuildId },
}

#[derive(Clone, Debug)]
pub struct GatewayEvent {
    pub scope: Scope,
    pub frame: GatewayFrame,
}

impl GatewayEvent {
    pub fn guild(guild_id: GuildId, event: &str, data: serde_json::Value) -> Self {
        Self {
            scope: Scope::Guild(guild_id),
            frame: GatewayFrame::dispatch(0, event, data),
        }
    }

    pub fn user(user_id: UserId, event: &str, data: serde_json::Value) -> Self {
        Self {
            scope: Scope::User(user_id),
            frame: GatewayFrame::dispatch(0, event, data),
        }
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
        Self {
            scope: Scope::Joined { user_id, guild_id },
            frame: GatewayFrame::dispatch(0, event, data),
        }
    }
}

fn payload_guild_id(frame: &GatewayFrame) -> Option<GuildId> {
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

pub struct Audience {
    user_id: UserId,
    guilds: Vec<GuildId>,
    denied: HashMap<GuildId, Instant>,
    refreshed: Instant,
}

impl Audience {
    pub fn new(user_id: UserId, guilds: Vec<GuildId>) -> Self {
        Self {
            user_id,
            guilds,
            denied: HashMap::new(),
            refreshed: Instant::now(),
        }
    }

    async fn refresh(&mut self, pool: &SqlitePool, now: Instant) {
        if let Ok(list) = guilds::list_for_user(pool, self.user_id).await {
            self.guilds = list.into_iter().map(|guild| guild.id).collect();
        }
        self.denied.clear();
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

    fn admit(&mut self, guild_id: GuildId) {
        self.denied.remove(&guild_id);
        if !self.guilds.contains(&guild_id) {
            self.guilds.push(guild_id);
        }
    }

    fn targeted(&mut self, scope: Scope) -> Option<bool> {
        match scope {
            Scope::Guild(_) => None,
            Scope::User(user_id) => Some(user_id == self.user_id),
            Scope::Joined { user_id, guild_id } => {
                let recipient = user_id == self.user_id;
                if recipient {
                    self.admit(guild_id);
                }
                Some(recipient)
            }
        }
    }

    pub async fn accepts(&mut self, pool: &SqlitePool, event: &GatewayEvent) -> bool {
        if let Some(recipient) = self.targeted(event.scope) {
            return recipient;
        }
        let Scope::Guild(guild_id) = event.scope else {
            return false;
        };
        let now = Instant::now();
        if now.duration_since(self.refreshed) >= MEMBERSHIP_CACHE_TTL {
            self.refresh(pool, now).await;
        }
        self.is_member(pool, guild_id, now).await && should_deliver(&event.frame, &self.guilds)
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
        let event = GatewayEvent::user(me, "VOICE_SIGNAL", serde_json::json!({}));
        assert_eq!(event.scope, Scope::User(me));
        assert_eq!(event.frame.t.as_deref(), Some("VOICE_SIGNAL"));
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
}
