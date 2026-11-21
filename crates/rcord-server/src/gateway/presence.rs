use rcord_proto::gateway::{GatewayFrame, PresenceStatus, PresenceUpdateEvent};
use rcord_proto::ids::{GuildId, UserId};
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};

struct Presence {
    status: PresenceStatus,
    connections: u32,
}

static PRESENCES: OnceLock<Mutex<HashMap<UserId, Presence>>> = OnceLock::new();

fn presences() -> MutexGuard<'static, HashMap<UserId, Presence>> {
    PRESENCES
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

pub fn connect(user_id: UserId, chosen: PresenceStatus) -> Option<PresenceStatus> {
    let mut table = presences();
    let presence = table.entry(user_id).or_insert(Presence {
        status: chosen,
        connections: 0,
    });
    if presence.connections == 0 {
        presence.status = chosen;
    }
    presence.connections += 1;
    let first = presence.connections == 1;
    (first && presence.status != PresenceStatus::Offline).then_some(presence.status)
}

pub fn disconnect(user_id: UserId) -> Option<PresenceStatus> {
    let mut table = presences();
    let presence = table.get_mut(&user_id)?;
    if presence.connections == 0 {
        return None;
    }
    presence.connections -= 1;
    if presence.connections > 0 {
        return None;
    }
    let chosen = presence.status;
    table.remove(&user_id);
    (chosen != PresenceStatus::Offline).then_some(PresenceStatus::Offline)
}

pub fn set_status(user_id: UserId, status: PresenceStatus) -> bool {
    let mut table = presences();
    match table.get_mut(&user_id) {
        Some(presence) if presence.connections > 0 && presence.status != status => {
            presence.status = status;
            true
        }
        _ => false,
    }
}

pub fn is_connected(user_id: UserId) -> bool {
    presences()
        .get(&user_id)
        .is_some_and(|presence| presence.connections > 0)
}

pub fn connected_count() -> usize {
    presences()
        .values()
        .filter(|presence| presence.connections > 0)
        .count()
}

pub fn online_count(users: &[UserId]) -> usize {
    let table = presences();
    users
        .iter()
        .filter(|user_id| {
            table.get(user_id).is_some_and(|presence| {
                presence.connections > 0 && presence.status != PresenceStatus::Offline
            })
        })
        .count()
}

pub fn visible(user_id: UserId) -> PresenceStatus {
    match presences().get(&user_id) {
        Some(presence) if presence.connections > 0 => presence.status,
        _ => PresenceStatus::Offline,
    }
}

pub fn snapshot(members: &[(GuildId, UserId)]) -> Vec<PresenceUpdateEvent> {
    let table = presences();
    members
        .iter()
        .filter_map(|&(guild_id, user_id)| {
            let presence = table.get(&user_id)?;
            let shown = presence.connections > 0 && presence.status != PresenceStatus::Offline;
            shown.then_some(PresenceUpdateEvent {
                user_id,
                guild_id: Some(guild_id),
                status: presence.status,
            })
        })
        .collect()
}

pub fn update_frame(
    user_id: UserId,
    guild_id: Option<GuildId>,
    status: PresenceStatus,
) -> GatewayFrame {
    GatewayFrame::dispatch(
        0,
        "PRESENCE_UPDATE",
        serde_json::to_value(PresenceUpdateEvent {
            user_id,
            guild_id,
            status,
        })
        .unwrap_or_default(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tracks_connections_and_status_changes() {
        let user = UserId::from_u64(42_001);
        assert!(!is_connected(user));
        assert_eq!(
            connect(user, PresenceStatus::Online),
            Some(PresenceStatus::Online)
        );
        assert_eq!(connect(user, PresenceStatus::Online), None);
        assert!(is_connected(user));
        assert!(set_status(user, PresenceStatus::Dnd));
        assert!(!set_status(user, PresenceStatus::Dnd));
        assert!(set_status(user, PresenceStatus::Idle));
        assert_eq!(visible(user), PresenceStatus::Idle);
        assert_eq!(disconnect(user), None);
        assert_eq!(disconnect(user), Some(PresenceStatus::Offline));
        assert_eq!(disconnect(user), None);
        assert!(!is_connected(user));
        assert_eq!(visible(user), PresenceStatus::Offline);
        assert!(!set_status(user, PresenceStatus::Online));
    }

    #[test]
    fn a_reconnection_takes_the_stored_status() {
        let user = UserId::from_u64(42_003);
        assert_eq!(
            connect(user, PresenceStatus::Online),
            Some(PresenceStatus::Online)
        );
        assert!(set_status(user, PresenceStatus::Dnd));
        assert_eq!(disconnect(user), Some(PresenceStatus::Offline));
        assert_eq!(visible(user), PresenceStatus::Offline);
        assert_eq!(
            connect(user, PresenceStatus::Dnd),
            Some(PresenceStatus::Dnd)
        );
        assert_eq!(visible(user), PresenceStatus::Dnd);
        assert_eq!(connect(user, PresenceStatus::Online), None);
        assert_eq!(visible(user), PresenceStatus::Dnd);
        assert!(set_status(user, PresenceStatus::Online));
        assert_eq!(disconnect(user), None);
        assert_eq!(disconnect(user), Some(PresenceStatus::Offline));
        assert_eq!(
            connect(user, PresenceStatus::Idle),
            Some(PresenceStatus::Idle)
        );
        assert_eq!(disconnect(user), Some(PresenceStatus::Offline));
    }

    #[test]
    fn invisible_user_leaves_and_returns_silently() {
        let user = UserId::from_u64(42_002);
        assert_eq!(
            connect(user, PresenceStatus::Online),
            Some(PresenceStatus::Online)
        );
        assert!(set_status(user, PresenceStatus::Offline));
        assert_eq!(disconnect(user), None);
        assert_eq!(connect(user, PresenceStatus::Offline), None);
        assert!(is_connected(user));
        assert_eq!(visible(user), PresenceStatus::Offline);
        assert!(set_status(user, PresenceStatus::Online));
        assert_eq!(disconnect(user), Some(PresenceStatus::Offline));
    }

    #[test]
    fn snapshot_lists_only_connected_visible_members() {
        let guild = GuildId::from_u64(42_100);
        let online = UserId::from_u64(42_004);
        let away = UserId::from_u64(42_005);
        let hidden = UserId::from_u64(42_006);
        let absent = UserId::from_u64(42_007);
        let gone = UserId::from_u64(42_008);
        for user in [online, away, hidden, gone] {
            connect(user, PresenceStatus::Online);
        }
        assert!(set_status(away, PresenceStatus::Idle));
        assert!(set_status(hidden, PresenceStatus::Offline));
        assert!(set_status(gone, PresenceStatus::Dnd));
        disconnect(gone);

        let members: Vec<(GuildId, UserId)> = [online, away, hidden, absent, gone]
            .into_iter()
            .map(|user| (guild, user))
            .collect();
        let listed: Vec<(u64, PresenceStatus)> = snapshot(&members)
            .into_iter()
            .map(|entry| (entry.user_id.as_u64(), entry.status))
            .collect();
        assert_eq!(
            listed,
            [
                (online.as_u64(), PresenceStatus::Online),
                (away.as_u64(), PresenceStatus::Idle),
            ]
        );
        assert_eq!(online_count(&[online, away, hidden, absent, gone]), 2);
        assert_eq!(online_count(&[hidden, absent]), 0);
        assert_eq!(online_count(&[]), 0);
        for user in [online, away, hidden] {
            disconnect(user);
        }
    }

    #[test]
    fn builds_presence_update_frame() {
        let frame = update_frame(
            UserId::from_u64(7),
            Some(GuildId::from_u64(3)),
            PresenceStatus::Idle,
        );
        assert_eq!(frame.t.as_deref(), Some("PRESENCE_UPDATE"));
        let data = frame.d.unwrap_or_default();
        assert_eq!(data["user_id"], "7");
        assert_eq!(data["guild_id"], "3");
        assert_eq!(data["status"], "idle");
    }
}
