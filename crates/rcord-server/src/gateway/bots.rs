use crate::gateway::shards::Fleets;
use rcord_proto::application::{
    carries_message_content, Intents, BOT_BACKOFF_MAX_SECS, BOT_GATEWAY_SESSIONS_MAX,
    BOT_IDENTIFY_BURST, BOT_IDENTIFY_WINDOW_SECS,
};
use rcord_proto::gateway::GatewayFrame;
use rcord_proto::ids::{ApplicationId, UserId};
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

const TRACKED_APPLICATIONS_MAX: usize = 4_096;

#[derive(Default)]
struct Reconnects {
    recent: VecDeque<Instant>,
    strikes: u32,
    blocked_until: Option<Instant>,
}

#[derive(Default)]
pub struct BotRegistry {
    pub(super) intents: Mutex<HashMap<ApplicationId, Intents>>,
    reconnects: Mutex<HashMap<ApplicationId, Reconnects>>,
    sessions: Mutex<HashMap<ApplicationId, usize>>,
    pub(super) fleets: Mutex<Fleets>,
}

pub struct SessionSlot {
    registry: Arc<BotRegistry>,
    application_id: ApplicationId,
    rank: usize,
}

impl SessionSlot {
    pub fn rank(&self) -> usize {
        self.rank
    }
}

impl Drop for SessionSlot {
    fn drop(&mut self) {
        let mut sessions = lock(&self.registry.sessions);
        if let Some(count) = sessions.get_mut(&self.application_id) {
            *count = count.saturating_sub(1);
            if *count == 0 {
                sessions.remove(&self.application_id);
            }
        }
    }
}

pub enum Admission {
    Admitted(SessionSlot),
    Backoff(Duration),
    Crowded,
}

pub(super) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn backoff_for(strikes: u32) -> Duration {
    let exponent = strikes.saturating_sub(1).min(16);
    Duration::from_secs((1u64 << exponent).min(BOT_BACKOFF_MAX_SECS))
}

impl BotRegistry {
    pub fn admit(
        self: &Arc<Self>,
        application_id: ApplicationId,
        intents: Intents,
        now: Instant,
    ) -> Admission {
        {
            let mut reconnects = lock(&self.reconnects);
            if reconnects.len() >= TRACKED_APPLICATIONS_MAX
                && !reconnects.contains_key(&application_id)
            {
                reconnects.retain(|_, entry| {
                    entry.blocked_until.is_some_and(|until| until > now) || entry.strikes > 0
                });
            }
            let entry = reconnects.entry(application_id).or_default();
            if let Some(until) = entry.blocked_until {
                if until > now {
                    return Admission::Backoff(until - now);
                }
                entry.blocked_until = None;
            }
            let window = Duration::from_secs(BOT_IDENTIFY_WINDOW_SECS);
            while entry
                .recent
                .front()
                .is_some_and(|at| now.saturating_duration_since(*at) >= window)
            {
                entry.recent.pop_front();
            }
            if entry.recent.len() >= BOT_IDENTIFY_BURST {
                entry.strikes = entry.strikes.saturating_add(1);
                let wait = backoff_for(entry.strikes);
                entry.blocked_until = Some(now + wait);
                entry.recent.clear();
                return Admission::Backoff(wait);
            }
            entry.recent.push_back(now);
        }
        match self.occupy(application_id) {
            Some(slot) => {
                lock(&self.intents).insert(application_id, intents);
                Admission::Admitted(slot)
            }
            None => Admission::Crowded,
        }
    }

    pub fn occupy(self: &Arc<Self>, application_id: ApplicationId) -> Option<SessionSlot> {
        let fleets = lock(&self.fleets);
        if fleets.is_live(application_id) {
            return None;
        }
        let mut sessions = lock(&self.sessions);
        let count = sessions.entry(application_id).or_default();
        if *count >= BOT_GATEWAY_SESSIONS_MAX {
            return None;
        }
        *count += 1;
        Some(SessionSlot {
            registry: Arc::clone(self),
            application_id,
            rank: *count,
        })
    }

    pub fn open_sessions(&self, application_id: ApplicationId) -> usize {
        lock(&self.sessions)
            .get(&application_id)
            .copied()
            .unwrap_or(0)
    }

    pub fn settle(&self, application_id: ApplicationId) {
        if let Some(entry) = lock(&self.reconnects).get_mut(&application_id) {
            entry.strikes = 0;
        }
    }

    pub fn intents(&self, application_id: ApplicationId) -> Intents {
        lock(&self.intents)
            .get(&application_id)
            .copied()
            .unwrap_or_else(Intents::empty)
    }

    pub fn set_intents(&self, application_id: ApplicationId, intents: Intents) {
        let mut known = lock(&self.intents);
        if known.contains_key(&application_id) {
            known.insert(application_id, intents);
        }
    }

    pub fn forget(&self, application_id: ApplicationId) {
        lock(&self.intents).insert(application_id, Intents::empty());
        lock(&self.reconnects).remove(&application_id);
    }
}

fn mentions(data: &serde_json::Value, bot: UserId) -> bool {
    let wanted = bot.to_string();
    data.get("mentions")
        .and_then(serde_json::Value::as_array)
        .is_some_and(|listed| {
            listed
                .iter()
                .any(|user| user.get("id").and_then(serde_json::Value::as_str) == Some(&wanted))
        })
}

fn authored_by(data: &serde_json::Value, bot: UserId) -> bool {
    let wanted = bot.to_string();
    data.get("author_id").and_then(serde_json::Value::as_str) == Some(wanted.as_str())
}

pub fn redact_content(frame: &mut GatewayFrame, intents: Intents, bot: UserId) {
    if intents.contains(Intents::MESSAGE_CONTENT) {
        return;
    }
    let Some(event) = frame.t.as_deref() else {
        return;
    };
    if !carries_message_content(event) {
        return;
    }
    let Some(data) = frame.d.as_mut() else {
        return;
    };
    let target = match data.get_mut("message") {
        Some(inner) if inner.is_object() => inner,
        _ => data,
    };
    if authored_by(target, bot) || mentions(target, bot) {
        return;
    }
    if let Some(object) = target.as_object_mut() {
        object.insert("content".into(), serde_json::Value::String(String::new()));
        for list in ["attachments", "embeds"] {
            if object.contains_key(list) {
                object.insert(list.into(), serde_json::Value::Array(Vec::new()));
            }
        }
        if let Some(app) = object
            .get_mut("app")
            .and_then(serde_json::Value::as_object_mut)
        {
            app.remove("embeds");
            app.remove("layout");
        }
        if let Some(alert) = object
            .get_mut("automod")
            .and_then(serde_json::Value::as_object_mut)
        {
            alert.remove("matched");
            alert.remove("reason");
        }
    }
}

pub fn deliverable(frame: &mut GatewayFrame, intents: Intents, bot: UserId) -> bool {
    let admitted = frame
        .t
        .as_deref()
        .is_some_and(|event| rcord_proto::application::admits(event, intents));
    if admitted {
        redact_content(frame, intents, bot);
    }
    admitted
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const APP: ApplicationId = ApplicationId::from_u64(7);
    const BOT: UserId = UserId::from_u64(70);

    fn held(registry: &BotRegistry) -> usize {
        lock(&registry.sessions)
            .get(&APP)
            .copied()
            .unwrap_or_default()
    }

    #[test]
    fn reconnect_loops_are_slowed_down_exponentially_and_reset_by_a_stable_session() {
        let registry = Arc::new(BotRegistry::default());
        let start = Instant::now();
        let mut slots = Vec::new();
        for offset in 0..BOT_IDENTIFY_BURST as u64 {
            match registry.admit(
                APP,
                Intents::default(),
                start + Duration::from_millis(offset),
            ) {
                Admission::Admitted(slot) => slots.push(slot),
                Admission::Crowded => {}
                Admission::Backoff(_) => panic!("burst refused too early"),
            }
            assert_eq!(slots.last().map(SessionSlot::rank), Some(slots.len()));
            assert_eq!(registry.open_sessions(APP), slots.len());
            if slots.len() == BOT_GATEWAY_SESSIONS_MAX {
                slots.clear();
                assert_eq!(registry.open_sessions(APP), 0);
            }
        }
        let later = start + Duration::from_millis(10);
        let Admission::Backoff(first) = registry.admit(APP, Intents::default(), later) else {
            panic!("fourth identify should wait");
        };
        assert_eq!(first, Duration::from_secs(1));
        assert!(matches!(
            registry.admit(APP, Intents::default(), later + Duration::from_millis(500)),
            Admission::Backoff(_)
        ));
        let mut now = later + first;
        for _ in 0..BOT_IDENTIFY_BURST {
            assert!(matches!(
                registry.admit(APP, Intents::default(), now),
                Admission::Admitted(_)
            ));
            now += Duration::from_millis(1);
        }
        let Admission::Backoff(second) = registry.admit(APP, Intents::default(), now) else {
            panic!("second strike");
        };
        assert_eq!(second, Duration::from_secs(2));
        assert_eq!(backoff_for(40), Duration::from_secs(BOT_BACKOFF_MAX_SECS));
        registry.settle(APP);
        now += second;
        for _ in 0..BOT_IDENTIFY_BURST {
            assert!(matches!(
                registry.admit(APP, Intents::default(), now),
                Admission::Admitted(_)
            ));
        }
        let Admission::Backoff(reset) = registry.admit(APP, Intents::default(), now) else {
            panic!("strike after settle");
        };
        assert_eq!(reset, Duration::from_secs(1));
    }

    #[test]
    fn a_bot_holds_two_gateway_sessions_at_most_and_frees_them_on_drop() {
        let registry = Arc::new(BotRegistry::default());
        let first = registry.occupy(APP).expect("first");
        let second = registry.occupy(APP).expect("second");
        assert!(registry.occupy(APP).is_none());
        assert_eq!(held(&registry), 2);
        drop(first);
        assert_eq!(held(&registry), 1);
        let third = registry.occupy(APP).expect("freed slot");
        drop(second);
        drop(third);
        assert_eq!(held(&registry), 0);
        registry.set_intents(APP, Intents::all());
        assert_eq!(registry.intents(APP), Intents::empty());
        let Admission::Admitted(_slot) = registry.admit(APP, Intents::GUILDS, Instant::now())
        else {
            panic!("admitted");
        };
        assert_eq!(registry.intents(APP), Intents::GUILDS);
        registry.set_intents(APP, Intents::all());
        assert_eq!(registry.intents(APP), Intents::all());
        registry.forget(APP);
        assert_eq!(registry.intents(APP), Intents::empty());
    }

    #[test]
    fn message_content_is_hidden_unless_the_intent_or_a_mention_allows_it() {
        let message = |author: &str, mentions: serde_json::Value| {
            GatewayFrame::dispatch(
                0,
                "MESSAGE_CREATE",
                json!({
                    "id": "1",
                    "author_id": author,
                    "content": "secret",
                    "attachments": [{ "id": "2" }],
                    "embeds": [{ "url": "https://example.org/" }],
                    "mentions": mentions,
                    "app": { "embeds": [{ "title": "t" }], "components": [] }
                }),
            )
        };
        let mut plain = message("5", json!([]));
        assert!(deliverable(&mut plain, Intents::GUILD_MESSAGES, BOT));
        let data = plain.d.expect("data");
        assert_eq!(data["content"], "");
        assert_eq!(data["attachments"], json!([]));
        assert_eq!(data["embeds"], json!([]));
        assert!(data["app"].get("embeds").is_none());
        assert_eq!(data["app"]["components"], json!([]));
        let mut mentioned = message("5", json!([{ "id": "70", "username": "bot" }]));
        assert!(deliverable(&mut mentioned, Intents::GUILD_MESSAGES, BOT));
        assert_eq!(mentioned.d.expect("data")["content"], "secret");
        let mut own = message("70", json!([]));
        assert!(deliverable(&mut own, Intents::GUILD_MESSAGES, BOT));
        assert_eq!(own.d.expect("data")["content"], "secret");
        let mut granted = message("5", json!([]));
        assert!(deliverable(
            &mut granted,
            Intents::GUILD_MESSAGES | Intents::MESSAGE_CONTENT,
            BOT
        ));
        assert_eq!(granted.d.expect("data")["content"], "secret");
        let mut filtered = message("5", json!([]));
        assert!(!deliverable(&mut filtered, Intents::GUILDS, BOT));
        let mut presence = GatewayFrame::dispatch(0, "PRESENCE_UPDATE", json!({}));
        assert!(!deliverable(&mut presence, Intents::all(), BOT));
        let mut interaction = GatewayFrame::dispatch(0, "INTERACTION_CREATE", json!({}));
        assert!(deliverable(&mut interaction, Intents::empty(), BOT));
        let mut dm = GatewayFrame::dispatch(
            0,
            "DM_MESSAGE_CREATE",
            json!({ "message": { "author_id": "5", "content": "chut" } }),
        );
        assert!(deliverable(&mut dm, Intents::DIRECT_MESSAGES, BOT));
        assert_eq!(dm.d.expect("data")["message"]["content"], "");
    }
}
