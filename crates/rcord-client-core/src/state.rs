use rcord_proto::gateway::{
    ChannelDeleteEvent, GatewayFrame, GuildCreateEvent, GuildDeleteEvent, MessageCreate,
    MessageDelete, MessageUpdate, Opcode, PresenceStatus, ReadyEvent, CHANNEL_DELETE,
    CHANNEL_UPDATE, GUILD_DELETE, GUILD_UPDATE, USER_UPDATE,
};
use rcord_proto::ids::GuildId;
use rcord_proto::preferences::{UserSettings, USER_SETTINGS_UPDATE};
use rcord_proto::rest::{Channel, Guild, Message, User};
use serde::de::DeserializeOwned;
use std::collections::HashMap;

const MAX_CACHED_MESSAGES: usize = 500;

#[derive(Default)]
pub struct ClientState {
    pub user: Option<User>,
    pub guilds: Vec<Guild>,
    pub channels: HashMap<u64, Vec<Channel>>,
    pub messages: HashMap<u64, Vec<Message>>,
    pub session_id: Option<String>,
    pub last_seq: u64,
    pub settings: UserSettings,
    pub status: PresenceStatus,
}

fn payload<T: DeserializeOwned>(frame: &GatewayFrame) -> Option<T> {
    serde_json::from_value(frame.d.clone()?).ok()
}

impl ClientState {
    pub fn reset_session(&mut self) {
        self.session_id = None;
        self.last_seq = 0;
    }

    pub fn apply_dispatch(&mut self, frame: &GatewayFrame) {
        if frame.op != Opcode::DISPATCH {
            return;
        }
        if let Some(seq) = frame.s {
            self.last_seq = seq;
        }
        match frame.t.as_deref() {
            Some("READY") => self.on_ready(frame),
            Some("GUILD_CREATE") => self.on_guild_create(frame),
            Some(GUILD_UPDATE) => self.on_guild_update(frame),
            Some(GUILD_DELETE) => self.on_guild_delete(frame),
            Some("CHANNEL_CREATE") | Some(CHANNEL_UPDATE) => self.on_channel_upsert(frame),
            Some(CHANNEL_DELETE) => self.on_channel_delete(frame),
            Some(USER_UPDATE) => self.on_user_update(frame),
            Some(USER_SETTINGS_UPDATE) => self.on_settings_update(frame),
            Some("MESSAGE_CREATE") => self.on_message_create(frame),
            Some("MESSAGE_UPDATE") => self.on_message_update(frame),
            Some("MESSAGE_DELETE") => self.on_message_delete(frame),
            _ => {}
        }
    }

    pub fn channels_of(&self, guild_id: GuildId) -> &[Channel] {
        self.channels
            .get(&guild_id.as_u64())
            .map(Vec::as_slice)
            .unwrap_or_default()
    }

    fn store_channel(&mut self, channel: Channel) {
        let listed = self.channels.entry(channel.guild_id.as_u64()).or_default();
        match listed.iter_mut().find(|known| known.id == channel.id) {
            Some(known) => *known = channel,
            None => listed.push(channel),
        }
        listed.sort_by_key(|entry| (entry.position, entry.id));
    }

    fn on_ready(&mut self, frame: &GatewayFrame) {
        let Some(ready) = payload::<ReadyEvent>(frame) else {
            return;
        };
        if self.session_id.as_deref() != Some(ready.session_id.as_str()) {
            self.messages.clear();
        }
        self.channels.clear();
        for guild in &ready.guilds {
            self.channels.entry(guild.id.as_u64()).or_default();
        }
        for channel in ready.channels {
            self.store_channel(channel);
        }
        self.guilds = ready.guilds;
        self.session_id = Some(ready.session_id);
        let known = self.user.take().filter(|user| user.id == ready.user.id);
        let mut user = known.unwrap_or_else(|| User::named(ready.user.id, ""));
        user.username = ready.user.username;
        self.user = Some(user);
        self.status = ready.user.status;
        self.settings = ready.settings;
    }

    fn on_settings_update(&mut self, frame: &GatewayFrame) {
        if let Some(settings) = payload::<UserSettings>(frame) {
            self.settings = settings;
        }
    }

    fn on_guild_create(&mut self, frame: &GatewayFrame) {
        let Some(event) = payload::<GuildCreateEvent>(frame) else {
            return;
        };
        self.channels.remove(&event.guild.id.as_u64());
        self.channels.entry(event.guild.id.as_u64()).or_default();
        for channel in event.channels {
            if channel.guild_id == event.guild.id {
                self.store_channel(channel);
            }
        }
        match self
            .guilds
            .iter_mut()
            .find(|known| known.id == event.guild.id)
        {
            Some(known) => *known = event.guild,
            None => self.guilds.push(event.guild),
        }
    }

    fn on_guild_update(&mut self, frame: &GatewayFrame) {
        let Some(guild) = payload::<Guild>(frame) else {
            return;
        };
        if let Some(known) = self.guilds.iter_mut().find(|known| known.id == guild.id) {
            *known = guild;
        }
    }

    fn on_guild_delete(&mut self, frame: &GatewayFrame) {
        let Some(event) = payload::<GuildDeleteEvent>(frame) else {
            return;
        };
        self.guilds.retain(|guild| guild.id != event.id);
        if let Some(removed) = self.channels.remove(&event.id.as_u64()) {
            for channel in removed {
                self.messages.remove(&channel.id.as_u64());
            }
        }
    }

    fn on_channel_upsert(&mut self, frame: &GatewayFrame) {
        let Some(channel) = payload::<Channel>(frame) else {
            return;
        };
        if self.guilds.iter().any(|guild| guild.id == channel.guild_id) {
            self.store_channel(channel);
        }
    }

    fn on_channel_delete(&mut self, frame: &GatewayFrame) {
        let Some(event) = payload::<ChannelDeleteEvent>(frame) else {
            return;
        };
        if let Some(listed) = self.channels.get_mut(&event.guild_id.as_u64()) {
            listed.retain(|channel| channel.id != event.id);
            for channel in listed.iter_mut() {
                if channel.parent_id == Some(event.id) {
                    channel.parent_id = None;
                }
            }
        }
        self.messages.remove(&event.id.as_u64());
    }

    fn on_user_update(&mut self, frame: &GatewayFrame) {
        let Some(updated) = payload::<User>(frame) else {
            return;
        };
        if self.user.as_ref().is_some_and(|user| user.id == updated.id) {
            self.user = Some(updated);
        }
    }

    fn on_message_create(&mut self, frame: &GatewayFrame) {
        let Some(event) = payload::<MessageCreate>(frame) else {
            return;
        };
        let cached = self.messages.entry(event.channel_id.as_u64()).or_default();
        if let Err(position) = cached.binary_search_by_key(&event.id, |message| message.id) {
            cached.insert(position, event.into_message());
        }
        if cached.len() > MAX_CACHED_MESSAGES {
            let excess = cached.len() - MAX_CACHED_MESSAGES;
            cached.drain(..excess);
        }
    }

    fn on_message_update(&mut self, frame: &GatewayFrame) {
        let Some(event) = payload::<MessageUpdate>(frame) else {
            return;
        };
        let cached = self
            .messages
            .get_mut(&event.channel_id.as_u64())
            .and_then(|list| list.iter_mut().find(|message| message.id == event.id));
        if let Some(message) = cached {
            message.content = event.content;
            message.edited = event.edited;
            message.embeds = event.embeds;
            message.embeds_suppressed = event.embeds_suppressed;
            if let Some(attachments) = event.attachments {
                message.attachments = attachments;
            }
        }
    }

    fn on_message_delete(&mut self, frame: &GatewayFrame) {
        let Some(event) = payload::<MessageDelete>(frame) else {
            return;
        };
        if let Some(cached) = self.messages.get_mut(&event.channel_id.as_u64()) {
            cached.retain(|message| message.id != event.id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn dispatch(seq: u64, event: &str, data: serde_json::Value) -> GatewayFrame {
        GatewayFrame::dispatch(seq, event, data)
    }

    fn ready(session: &str) -> GatewayFrame {
        dispatch(
            1,
            "READY",
            json!({
                "session_id": session,
                "resume_gateway_url": "/gateway",
                "user": { "id": 7, "username": "alice" }
            }),
        )
    }

    fn created(seq: u64, id: u64, content: &str) -> GatewayFrame {
        dispatch(
            seq,
            "MESSAGE_CREATE",
            json!({
                "id": id,
                "channel_id": 5,
                "guild_id": 3,
                "author_id": 7,
                "content": content
            }),
        )
    }

    #[test]
    fn ready_sets_user_and_session() {
        let mut state = ClientState::default();
        state.apply_dispatch(&ready("s1"));
        assert_eq!(state.session_id.as_deref(), Some("s1"));
        assert_eq!(state.last_seq, 1);
        let user = state.user.as_ref().expect("user");
        assert_eq!(user.id.as_u64(), 7);
        assert_eq!(user.username, "alice");
    }

    #[test]
    fn ready_and_settings_updates_carry_preferences_and_status() {
        let mut state = ClientState::default();
        state.apply_dispatch(&ready("s1"));
        assert_eq!(state.status, PresenceStatus::Online);
        assert_eq!(state.settings, UserSettings::default());
        state.apply_dispatch(&dispatch(
            1,
            "READY",
            json!({
                "session_id": "s2",
                "resume_gateway_url": "/gateway",
                "user": { "id": 7, "username": "alice", "status": "dnd" },
                "settings": {
                    "ui": {
                        "theme": "light",
                        "font_scale": 110,
                        "ptt_enabled": true,
                        "ptt_key": "KeyV",
                        "ptt_release_ms": 250,
                        "vad_threshold": 0.04,
                        "updated_at": 1700000000
                    },
                    "notifications": [
                        { "scope": "guild", "scope_id": "3", "level": "nothing", "muted_until": null, "suppress_everyone": false }
                    ]
                }
            }),
        ));
        assert_eq!(state.status, PresenceStatus::Dnd);
        assert_eq!(state.settings.ui.font_scale, 110);
        assert_eq!(state.settings.notifications.len(), 1);
        state.apply_dispatch(&dispatch(
            2,
            USER_SETTINGS_UPDATE,
            json!({ "ui": { "theme": "dark", "font_scale": 90, "ptt_enabled": false, "ptt_key": "Backquote", "ptt_release_ms": 0, "vad_threshold": 0.02 }, "notifications": [] }),
        ));
        assert_eq!(state.settings.ui.font_scale, 90);
        assert!(state.settings.notifications.is_empty());
        state.apply_dispatch(&dispatch(
            3,
            USER_SETTINGS_UPDATE,
            json!({ "ui": "illisible" }),
        ));
        assert_eq!(state.settings.ui.font_scale, 90);
        assert_eq!(state.last_seq, 3);
    }

    fn channel(id: u64, guild_id: u64, name: &str, kind: &str, position: i32) -> serde_json::Value {
        json!({
            "id": id.to_string(),
            "guild_id": guild_id.to_string(),
            "name": name,
            "kind": kind,
            "parent_id": null,
            "position": position
        })
    }

    fn child(id: u64, guild_id: u64, parent_id: u64, name: &str) -> serde_json::Value {
        json!({
            "id": id.to_string(),
            "guild_id": guild_id.to_string(),
            "name": name,
            "kind": "text",
            "parent_id": parent_id.to_string(),
            "position": 0
        })
    }

    fn names(state: &ClientState, guild_id: u64) -> Vec<&str> {
        state
            .channels_of(GuildId::from_u64(guild_id))
            .iter()
            .map(|entry| entry.name.as_str())
            .collect()
    }

    #[test]
    fn ready_fills_guilds_and_channels_and_events_keep_them_current() {
        let mut state = ClientState::default();
        state.apply_dispatch(&dispatch(
            1,
            "READY",
            json!({
                "session_id": "s1",
                "resume_gateway_url": "/gateway",
                "user": { "id": 7, "username": "alice" },
                "guilds": [
                    { "id": 3, "name": "HQ", "owner_id": 7 },
                    { "id": 4, "name": "Empty", "owner_id": 9 }
                ],
                "channels": [
                    channel(31, 3, "Voice", "voice", 1),
                    channel(30, 3, "general", "text", 0)
                ]
            }),
        ));
        assert_eq!(state.guilds.len(), 2);
        assert_eq!(names(&state, 3), ["general", "Voice"]);
        assert!(names(&state, 4).is_empty());
        assert!(state.channels.contains_key(&4));
        assert!(names(&state, 99).is_empty());

        state.apply_dispatch(&dispatch(
            2,
            "CHANNEL_CREATE",
            channel(32, 3, "random", "text", 0),
        ));
        state.apply_dispatch(&dispatch(
            3,
            "CHANNEL_CREATE",
            channel(32, 3, "random", "text", 0),
        ));
        state.apply_dispatch(&dispatch(
            4,
            "CHANNEL_CREATE",
            channel(90, 99, "foreign", "text", 0),
        ));
        assert_eq!(names(&state, 3), ["general", "random", "Voice"]);
        assert!(!state.channels.contains_key(&99));

        state.apply_dispatch(&dispatch(
            5,
            "GUILD_CREATE",
            json!({
                "guild": { "id": 5, "name": "Joined", "owner_id": 9 },
                "channels": [channel(50, 5, "lobby", "text", 0), channel(91, 99, "stray", "text", 0)]
            }),
        ));
        assert_eq!(state.guilds.len(), 3);
        assert_eq!(names(&state, 5), ["lobby"]);
        assert_eq!(state.last_seq, 5);

        state.apply_dispatch(&dispatch(
            6,
            "READY",
            json!({
                "session_id": "s1",
                "resume_gateway_url": "/gateway",
                "user": { "id": 7, "username": "alice" },
                "guilds": [{ "id": 5, "name": "Joined", "owner_id": 9 }],
                "channels": [channel(50, 5, "lobby", "text", 0)]
            }),
        ));
        assert_eq!(state.guilds.len(), 1);
        assert!(names(&state, 3).is_empty());
        assert_eq!(names(&state, 5), ["lobby"]);
    }

    #[test]
    fn guild_and_channel_changes_keep_the_cache_current() {
        let mut state = ClientState::default();
        state.apply_dispatch(&dispatch(
            1,
            "READY",
            json!({
                "session_id": "s1",
                "resume_gateway_url": "/gateway",
                "user": { "id": "7", "username": "alice" },
                "guilds": [
                    { "id": "3", "name": "HQ", "owner_id": "7", "icon_url": null },
                    { "id": "4", "name": "Annexe", "owner_id": "9", "icon_url": null }
                ],
                "channels": [
                    channel(30, 3, "Projets", "category", 0),
                    child(31, 3, 30, "general"),
                    channel(40, 4, "lobby", "text", 0)
                ]
            }),
        ));
        state.apply_dispatch(&created(2, 20, "hello"));
        state.apply_dispatch(&dispatch(
            3,
            "MESSAGE_CREATE",
            json!({
                "id": "21",
                "channel_id": "31",
                "guild_id": "3",
                "author_id": "7",
                "content": "dans la catégorie"
            }),
        ));
        assert_eq!(state.messages[&31].len(), 1);

        state.apply_dispatch(&dispatch(
            4,
            "GUILD_UPDATE",
            json!({
                "id": "3",
                "name": "Quartier général",
                "owner_id": "9",
                "icon_url": "https://cdn.example.org/hq.png"
            }),
        ));
        let renamed = &state.guilds[0];
        assert_eq!(renamed.name, "Quartier général");
        assert_eq!(renamed.owner_id.as_u64(), 9);
        assert_eq!(
            renamed.icon_url.as_deref(),
            Some("https://cdn.example.org/hq.png")
        );
        state.apply_dispatch(&dispatch(
            5,
            "GUILD_UPDATE",
            json!({ "id": "99", "name": "Inconnue", "owner_id": "9" }),
        ));
        assert_eq!(state.guilds.len(), 2);

        let mut moved = child(31, 3, 30, "annonces");
        moved["parent_id"] = serde_json::Value::Null;
        moved["position"] = json!(5);
        state.apply_dispatch(&dispatch(6, "CHANNEL_UPDATE", moved));
        assert_eq!(names(&state, 3), ["Projets", "annonces"]);
        let updated = &state.channels_of(GuildId::from_u64(3))[1];
        assert_eq!(updated.parent_id, None);
        assert_eq!(updated.position, 5);

        state.apply_dispatch(&dispatch(7, "CHANNEL_UPDATE", child(31, 3, 30, "annonces")));
        state.apply_dispatch(&dispatch(
            8,
            "CHANNEL_DELETE",
            json!({ "id": "30", "guild_id": "3" }),
        ));
        assert_eq!(names(&state, 3), ["annonces"]);
        assert_eq!(state.channels_of(GuildId::from_u64(3))[0].parent_id, None);
        assert_eq!(state.messages[&31].len(), 1);

        state.apply_dispatch(&dispatch(
            9,
            "CHANNEL_DELETE",
            json!({ "id": "31", "guild_id": "3" }),
        ));
        assert!(names(&state, 3).is_empty());
        assert!(!state.messages.contains_key(&31));
        assert_eq!(state.messages[&5].len(), 1);

        state.apply_dispatch(&dispatch(
            10,
            "MESSAGE_CREATE",
            json!({
                "id": "22",
                "channel_id": "40",
                "guild_id": "4",
                "author_id": "9",
                "content": "bientôt supprimé"
            }),
        ));
        state.apply_dispatch(&dispatch(11, "GUILD_DELETE", json!({ "id": "4" })));
        assert_eq!(state.guilds.len(), 1);
        assert!(!state.channels.contains_key(&4));
        assert!(!state.messages.contains_key(&40));
        assert_eq!(state.last_seq, 11);
    }

    #[test]
    fn profile_updates_only_replace_the_connected_user() {
        let mut state = ClientState::default();
        state.apply_dispatch(&ready("s1"));
        state.apply_dispatch(&dispatch(
            2,
            "USER_UPDATE",
            json!({
                "id": "8",
                "username": "bob",
                "display_name": "Bob",
                "avatar_url": null
            }),
        ));
        assert_eq!(
            state.user.as_ref().map(|user| user.username.as_str()),
            Some("alice")
        );
        state.apply_dispatch(&dispatch(
            3,
            "USER_UPDATE",
            json!({
                "id": "7",
                "username": "alice",
                "display_name": "Alice L.",
                "avatar_url": null,
                "bio": "Bonjour"
            }),
        ));
        let user = state.user.as_ref().expect("user");
        assert_eq!(user.display_name.as_deref(), Some("Alice L."));
        assert_eq!(user.bio.as_deref(), Some("Bonjour"));
        for ignored in [
            "GUILD_MEMBER_ADD",
            "GUILD_MEMBER_REMOVE",
            "GUILD_MEMBER_UPDATE",
            "GUILD_ROLE_CREATE",
            "GUILD_ROLE_UPDATE",
            "GUILD_ROLE_DELETE",
            "CHANNEL_OVERWRITE_UPDATE",
            "CHANNEL_OVERWRITE_DELETE",
        ] {
            state.apply_dispatch(&dispatch(4, ignored, json!({ "guild_id": "3" })));
        }
        assert_eq!(state.last_seq, 4);
        assert!(state.guilds.is_empty());
    }

    #[test]
    fn message_lifecycle_updates_the_cache() {
        let mut state = ClientState::default();
        state.apply_dispatch(&ready("s1"));
        state.apply_dispatch(&created(2, 20, "second"));
        state.apply_dispatch(&created(3, 10, "first"));
        state.apply_dispatch(&created(4, 20, "duplicate"));
        let ids: Vec<u64> = state.messages[&5].iter().map(|m| m.id.as_u64()).collect();
        assert_eq!(ids, [10, 20]);
        assert_eq!(state.messages[&5][1].content, "second");

        state.apply_dispatch(&dispatch(
            5,
            "MESSAGE_UPDATE",
            json!({ "id": 20, "channel_id": 5, "guild_id": 3, "content": "edited" }),
        ));
        assert_eq!(state.messages[&5][1].content, "edited");
        assert!(state.messages[&5][1].edited);

        state.apply_dispatch(&dispatch(
            6,
            "MESSAGE_DELETE",
            json!({ "id": 10, "channel_id": 5, "guild_id": 3 }),
        ));
        assert_eq!(state.messages[&5].len(), 1);
        assert_eq!(state.last_seq, 6);
    }

    #[test]
    fn new_session_drops_stale_caches_and_non_dispatch_is_ignored() {
        let mut state = ClientState::default();
        state.apply_dispatch(&ready("s1"));
        state.apply_dispatch(&created(2, 20, "hello"));
        state.apply_dispatch(&GatewayFrame::heartbeat_ack());
        assert_eq!(state.last_seq, 2);
        state.apply_dispatch(&ready("s1"));
        assert_eq!(state.messages[&5].len(), 1);
        state.apply_dispatch(&ready("s2"));
        assert!(state.messages.is_empty());
        state.reset_session();
        assert!(state.session_id.is_none());
        assert_eq!(state.last_seq, 0);
    }
}
