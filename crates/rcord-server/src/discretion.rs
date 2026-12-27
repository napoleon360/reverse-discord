use rcord_db::repos::{ignores, message_requests};
use rcord_proto::calls::{DmCall, CALL_RINGING, CALL_UPDATE};
use rcord_proto::gateway::{GatewayFrame, PresenceUpdateEvent, TYPING_START};
use rcord_proto::ids::{ChannelId, Snowflake, UserId};
use rcord_proto::ignores::{
    IgnoresUpdateEvent, MessageRequestStatus, MessageRequestUpdateEvent, MESSAGE_REQUEST_UPDATE,
    USER_IGNORES_UPDATE,
};
use rcord_proto::presence::PresenceView;
use rcord_proto::social::{
    RelationshipKind, DM_DELETE, DM_REACTION_ADD, DM_REACTION_REMOVE, DM_UPDATE, FRIEND_UPDATE,
    REACTION_ADD, REACTION_REMOVE,
};
use rcord_proto::soundboard::VOICE_SOUNDBOARD;
use rcord_proto::summaries::FRIEND_ONLINE;
use rcord_proto::voice_pro::{VOICE_INVITE_CREATE, VOICE_STREAM_REQUEST};
use serde_json::Value;
use sqlx::SqlitePool;
use std::collections::HashSet;
use tracing::warn;

const PRESENCE_UPDATE: &str = "PRESENCE_UPDATE";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Discretion {
    viewer: UserId,
    ignored: HashSet<UserId>,
    held: HashSet<ChannelId>,
    stale: bool,
}

fn id_at(data: &Value, path: &[&str]) -> Option<Snowflake> {
    let mut current = data;
    for key in path {
        current = current.get(key)?;
    }
    match current {
        Value::String(raw) => Snowflake::parse_decimal(raw),
        Value::Number(raw) => raw.as_u64().map(Snowflake::from_u64),
        _ => None,
    }
}

fn conversations_named(event: &str, data: &Value) -> impl Iterator<Item = ChannelId> {
    let whole = matches!(event, DM_UPDATE | DM_DELETE)
        .then(|| id_at(data, &["id"]))
        .flatten();
    [
        whole,
        id_at(data, &["dm_id"]),
        id_at(data, &["channel_id"]),
        id_at(data, &["channel", "id"]),
        id_at(data, &["message", "dm_id"]),
        id_at(data, &["message", "channel_id"]),
    ]
    .into_iter()
    .flatten()
}

fn actor_of(event: &str, data: &Value) -> Option<UserId> {
    match event {
        TYPING_START | REACTION_ADD | REACTION_REMOVE | DM_REACTION_ADD | DM_REACTION_REMOVE
        | FRIEND_ONLINE | VOICE_SOUNDBOARD => id_at(data, &["user_id"]),
        VOICE_INVITE_CREATE | VOICE_STREAM_REQUEST => id_at(data, &["from", "id"]),
        FRIEND_UPDATE => {
            let requested =
                serde_json::to_value(RelationshipKind::PendingIn).unwrap_or(Value::Null);
            (data.get("kind") == Some(&requested))
                .then(|| id_at(data, &["user", "id"]))
                .flatten()
        }
        _ => None,
    }
}

impl Discretion {
    pub async fn load(pool: &SqlitePool, viewer: UserId) -> sqlx::Result<Self> {
        Ok(Self {
            viewer,
            ignored: ignores::ids(pool, viewer).await?.into_iter().collect(),
            held: message_requests::held(pool, viewer)
                .await?
                .into_iter()
                .collect(),
            stale: false,
        })
    }

    pub fn ignored_user_ids(&self) -> Vec<UserId> {
        let mut listed: Vec<UserId> = self.ignored.iter().copied().collect();
        listed.sort_unstable();
        listed
    }

    pub fn held_dm_ids(&self) -> Vec<ChannelId> {
        let mut listed: Vec<ChannelId> = self.held.iter().copied().collect();
        listed.sort_unstable();
        listed
    }

    pub async fn reload(&mut self, pool: &SqlitePool) -> bool {
        match Self::load(pool, self.viewer).await {
            Ok(fresh) => {
                *self = fresh;
                true
            }
            Err(error) => {
                if !self.stale {
                    warn!(%error, "ignored people and message requests could not be read again");
                }
                self.stale = true;
                false
            }
        }
    }

    pub async fn retry(&mut self, pool: &SqlitePool) {
        if self.stale {
            self.reload(pool).await;
        }
    }

    fn learn(&mut self, event: &str, data: &Value) {
        if event == USER_IGNORES_UPDATE {
            if let Ok(update) = serde_json::from_value::<IgnoresUpdateEvent>(data.clone()) {
                self.ignored = update.ignored_user_ids.into_iter().collect();
            }
        } else if let Ok(update) = serde_json::from_value::<MessageRequestUpdateEvent>(data.clone())
        {
            for dm_id in update.dm_ids {
                if update.status == MessageRequestStatus::Accepted {
                    self.held.remove(&dm_id);
                } else {
                    self.held.insert(dm_id);
                }
            }
        }
    }

    pub async fn admits(&mut self, pool: &SqlitePool, frame: &mut GatewayFrame) -> bool {
        let Some(event) = frame.t.clone() else {
            return true;
        };
        if matches!(event.as_str(), USER_IGNORES_UPDATE | MESSAGE_REQUEST_UPDATE) {
            if !self.reload(pool).await {
                if let Some(data) = &frame.d {
                    self.learn(&event, data);
                }
            }
            return true;
        }
        self.shows(&event, frame)
    }

    fn shows(&self, event: &str, frame: &mut GatewayFrame) -> bool {
        if self.ignored.is_empty() && self.held.is_empty() {
            return true;
        }
        let Some(data) = frame.d.as_mut() else {
            return true;
        };
        if conversations_named(event, data).any(|dm_id| self.held.contains(&dm_id)) {
            return false;
        }
        if actor_of(event, data).is_some_and(|actor| self.ignored.contains(&actor)) {
            return false;
        }
        if event == PRESENCE_UPDATE
            && id_at(data, &["user_id"]).is_some_and(|user_id| self.ignored.contains(&user_id))
        {
            if let Some(presence) = data.as_object_mut() {
                presence.remove("activities");
            }
        }
        if matches!(event, CALL_RINGING | CALL_UPDATE)
            && id_at(data, &["caller_id"]).is_some_and(|caller| self.ignored.contains(&caller))
        {
            if let Some(ringing) = data.get_mut("ringing").and_then(Value::as_array_mut) {
                let own = self.viewer.to_string();
                ringing.retain(|seat| seat.as_str() != Some(own.as_str()));
            }
            frame.t = Some(CALL_UPDATE.to_string());
        }
        true
    }

    pub fn quiet_presences(&self, presences: &mut [PresenceUpdateEvent]) {
        for presence in presences {
            if self.ignored.contains(&presence.user_id) {
                presence.activities.clear();
            }
        }
    }

    pub fn quiet_calls(&self, calls: Vec<DmCall>) -> Vec<DmCall> {
        calls
            .into_iter()
            .filter(|call| !self.held.contains(&call.dm_id))
            .map(|mut call| {
                if self.ignored.contains(&call.caller_id) {
                    call.ringing.retain(|seat| *seat != self.viewer);
                }
                call
            })
            .collect()
    }

    pub fn quiet_view(&self, target: UserId, mut view: PresenceView) -> PresenceView {
        if self.ignored.contains(&target) {
            view.activities.clear();
        }
        view
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rcord_proto::ignores::MessageRequestStatus;
    use serde_json::json;

    const ALICE: UserId = UserId::from_u64(1);
    const BOB: UserId = UserId::from_u64(2);
    const CAROL: UserId = UserId::from_u64(3);
    const HELD: ChannelId = ChannelId::from_u64(40);
    const OPEN: ChannelId = ChannelId::from_u64(41);

    fn discretion() -> Discretion {
        Discretion {
            viewer: ALICE,
            ignored: HashSet::from([BOB]),
            held: HashSet::from([HELD]),
            stale: false,
        }
    }

    fn shown(event: &str, data: Value) -> Option<GatewayFrame> {
        let mut frame = GatewayFrame::dispatch(1, event, data);
        discretion().shows(event, &mut frame).then_some(frame)
    }

    #[test]
    fn nothing_of_a_held_conversation_goes_through() {
        for (event, data) in [
            (
                "DM_MESSAGE_CREATE",
                json!({ "channel": { "id": HELD }, "message": { "id": "9", "dm_id": HELD } }),
            ),
            ("DM_MESSAGE_UPDATE", json!({ "id": "9", "dm_id": HELD })),
            ("DM_MESSAGE_DELETE", json!({ "id": "9", "dm_id": HELD })),
            (
                "DM_REACTION_ADD",
                json!({ "dm_id": HELD, "user_id": CAROL }),
            ),
            ("DM_PINS_UPDATE", json!({ "dm_id": HELD })),
            (DM_UPDATE, json!({ "id": HELD })),
            (
                TYPING_START,
                json!({ "channel_id": HELD, "user_id": CAROL }),
            ),
            (CALL_RINGING, json!({ "dm_id": HELD, "caller_id": CAROL })),
            ("CALL_ENDED", json!({ "dm_id": HELD, "reason": "left" })),
            (
                "ACTIVITY_SESSION_CREATE",
                json!({ "session_id": "8", "channel_id": HELD }),
            ),
            ("MESSAGE_ACK", json!({ "channel_id": HELD })),
        ] {
            assert!(shown(event, data).is_none(), "{event}");
        }
        assert!(shown("DM_MESSAGE_CREATE", json!({ "message": { "dm_id": OPEN } })).is_some());
        assert!(shown(
            TYPING_START,
            json!({ "channel_id": OPEN, "user_id": CAROL })
        )
        .is_some());
    }

    #[test]
    fn the_gestures_of_an_ignored_person_stay_out_while_the_messages_arrive() {
        for (event, data) in [
            (TYPING_START, json!({ "channel_id": OPEN, "user_id": BOB })),
            (REACTION_ADD, json!({ "channel_id": OPEN, "user_id": BOB })),
            (
                REACTION_REMOVE,
                json!({ "channel_id": OPEN, "user_id": BOB }),
            ),
            (DM_REACTION_ADD, json!({ "dm_id": OPEN, "user_id": BOB })),
            (DM_REACTION_REMOVE, json!({ "dm_id": OPEN, "user_id": BOB })),
            (FRIEND_ONLINE, json!({ "user_id": BOB })),
            (
                VOICE_SOUNDBOARD,
                json!({ "channel_id": OPEN, "user_id": BOB }),
            ),
            (VOICE_INVITE_CREATE, json!({ "from": { "id": BOB } })),
            (VOICE_STREAM_REQUEST, json!({ "from": { "id": BOB } })),
            (
                FRIEND_UPDATE,
                json!({ "user": { "id": BOB }, "kind": "pending_in" }),
            ),
        ] {
            assert!(shown(event, data).is_none(), "{event}");
        }
        for (event, data) in [
            (
                TYPING_START,
                json!({ "channel_id": OPEN, "user_id": CAROL }),
            ),
            (
                VOICE_SOUNDBOARD,
                json!({ "channel_id": OPEN, "user_id": CAROL }),
            ),
            ("VOICE_STATE_UPDATE", json!({ "user_id": BOB })),
            ("POLL_VOTE_UPDATE", json!({ "user_id": BOB })),
            ("GUILD_EVENT_USER_ADD", json!({ "user_id": BOB })),
            ("WHITEBOARD_OP", json!({ "user_id": BOB })),
            ("WATCH_STATE_UPDATE", json!({ "user_id": BOB })),
            ("MESSAGE_CREATE", json!({ "message": { "author_id": BOB } })),
            (
                FRIEND_UPDATE,
                json!({ "user": { "id": BOB }, "kind": "friend" }),
            ),
        ] {
            assert!(shown(event, data).is_some(), "{event}");
        }
    }

    #[test]
    fn activities_and_rings_of_an_ignored_person_are_erased() {
        let presence = shown(
            PRESENCE_UPDATE,
            json!({ "user_id": BOB, "status": "online", "activities": [{ "name": "Hades" }] }),
        )
        .expect("presence");
        assert_eq!(
            presence.d,
            Some(json!({ "user_id": BOB, "status": "online" }))
        );
        let call = shown(
            CALL_RINGING,
            json!({ "dm_id": OPEN, "caller_id": BOB, "ringing": [ALICE, CAROL] }),
        )
        .expect("call");
        assert_eq!(call.t.as_deref(), Some(CALL_UPDATE));
        assert_eq!(call.d.expect("payload")["ringing"], json!([CAROL]));
        let calls = discretion().quiet_calls(vec![
            DmCall {
                dm_id: HELD,
                caller_id: CAROL,
                ringing: vec![ALICE],
                participants: Vec::new(),
            },
            DmCall {
                dm_id: OPEN,
                caller_id: BOB,
                ringing: vec![ALICE],
                participants: Vec::new(),
            },
        ]);
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].ringing, []);
    }

    #[test]
    fn an_event_alone_is_enough_when_the_database_does_not_answer() {
        let mut known = discretion();
        known.learn(USER_IGNORES_UPDATE, &json!({ "ignored_user_ids": [CAROL] }));
        assert_eq!(known.ignored_user_ids(), [CAROL]);
        let update = |dm_id, status| {
            serde_json::to_value(MessageRequestUpdateEvent {
                dm_ids: vec![dm_id],
                status,
                request: None,
            })
            .expect("json")
        };
        known.learn(
            MESSAGE_REQUEST_UPDATE,
            &update(OPEN, MessageRequestStatus::Pending),
        );
        assert_eq!(known.held_dm_ids(), [HELD, OPEN]);
        known.learn(
            MESSAGE_REQUEST_UPDATE,
            &update(HELD, MessageRequestStatus::Accepted),
        );
        known.learn(
            MESSAGE_REQUEST_UPDATE,
            &update(OPEN, MessageRequestStatus::Ignored),
        );
        assert_eq!(known.held_dm_ids(), [OPEN]);
    }
}
