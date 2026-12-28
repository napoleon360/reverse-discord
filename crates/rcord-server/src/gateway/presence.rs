use crate::gateway::dispatcher::{GatewayEvent, PresenceFanout, Scope};
use crate::state::AppState;
use rcord_common::time::unix_now_secs;
use rcord_db::repos::{friends, guilds};
use rcord_proto::gateway::{GatewayFrame, PresenceStatus, PresenceUpdateEvent};
use rcord_proto::ids::{GuildId, SessionId, UserId};
use rcord_proto::presence::{CustomStatus, PresenceView, UserActivity, ACTIVITIES_SHOWN_MAX};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::Duration;

#[derive(Default)]
struct Seat {
    connections: u32,
    activities: Vec<UserActivity>,
    in_guilds: bool,
}

struct Presence {
    status: PresenceStatus,
    connections: u32,
    custom: Option<CustomStatus>,
    seats: BTreeMap<SessionId, Seat>,
    linked: Option<UserActivity>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Viewer {
    Owner,
    Friend,
    Member,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Departure {
    Offline,
    Changed,
    Quiet,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActivityOutcome {
    Changed,
    Unchanged,
    Hidden,
    Absent,
}

#[derive(Debug, PartialEq, Eq)]
struct Told {
    view: PresenceView,
    moved: bool,
}

impl Told {
    fn nothing() -> Self {
        Self {
            view: PresenceView::offline(),
            moved: false,
        }
    }

    fn compare(&mut self, current: &PresenceView) {
        self.moved |= self.view != *current;
    }

    fn take(&mut self, current: PresenceView) -> Option<PresenceView> {
        self.compare(&current);
        self.view = current;
        std::mem::take(&mut self.moved).then(|| self.view.clone())
    }

    fn settled(&self) -> bool {
        !self.moved && self.view == PresenceView::offline()
    }
}

#[derive(Debug, PartialEq, Eq)]
struct Announced {
    member: Told,
    friend: Told,
    owner: Told,
}

impl Announced {
    fn nothing() -> Self {
        Self {
            member: Told::nothing(),
            friend: Told::nothing(),
            owner: Told::nothing(),
        }
    }

    fn settled(&self) -> bool {
        self.member.settled() && self.friend.settled() && self.owner.settled()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Stirred {
    others: bool,
    owner: bool,
}

#[derive(Debug, Default, PartialEq, Eq)]
struct News {
    member: Option<PresenceView>,
    friend: Option<PresenceView>,
    owner: Option<PresenceView>,
}

static PRESENCES: OnceLock<Mutex<HashMap<UserId, Presence>>> = OnceLock::new();
static ANNOUNCED: OnceLock<Mutex<HashMap<UserId, Announced>>> = OnceLock::new();

fn announced() -> MutexGuard<'static, HashMap<UserId, Announced>> {
    ANNOUNCED
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

fn stir(user_id: UserId, now: i64) -> Stirred {
    let mut table = announced();
    let kept = table.entry(user_id).or_insert_with(Announced::nothing);
    kept.member.compare(&view(user_id, Viewer::Member, now));
    kept.friend.compare(&view(user_id, Viewer::Friend, now));
    kept.owner.compare(&view(user_id, Viewer::Owner, now));
    let stirred = Stirred {
        others: kept.member.moved || kept.friend.moved,
        owner: kept.owner.moved,
    };
    if kept.settled() {
        table.remove(&user_id);
    }
    stirred
}

fn news(table: &mut HashMap<UserId, Announced>, user_id: UserId, others: bool, now: i64) -> News {
    let kept = table.entry(user_id).or_insert_with(Announced::nothing);
    let told = News {
        member: others
            .then(|| kept.member.take(view(user_id, Viewer::Member, now)))
            .flatten(),
        friend: others
            .then(|| kept.friend.take(view(user_id, Viewer::Friend, now)))
            .flatten(),
        owner: kept.owner.take(view(user_id, Viewer::Owner, now)),
    };
    if kept.settled() {
        table.remove(&user_id);
    }
    told
}

fn owner_knows(user_id: UserId) {
    let mut table = announced();
    let kept = table.entry(user_id).or_insert_with(Announced::nothing);
    kept.owner = Told {
        view: view(user_id, Viewer::Owner, now_secs()),
        moved: false,
    };
    if kept.settled() {
        table.remove(&user_id);
    }
}

fn presences() -> MutexGuard<'static, HashMap<UserId, Presence>> {
    PRESENCES
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

pub fn now_secs() -> i64 {
    i64::try_from(unix_now_secs()).unwrap_or(i64::MAX)
}

pub fn connect(
    user_id: UserId,
    seat: SessionId,
    chosen: PresenceStatus,
    custom: Option<CustomStatus>,
) -> Option<PresenceStatus> {
    let shown = seated(user_id, seat, chosen, custom);
    owner_knows(user_id);
    shown
}

fn seated(
    user_id: UserId,
    seat: SessionId,
    chosen: PresenceStatus,
    custom: Option<CustomStatus>,
) -> Option<PresenceStatus> {
    let mut table = presences();
    let presence = table.entry(user_id).or_insert(Presence {
        status: chosen,
        connections: 0,
        custom: None,
        seats: BTreeMap::new(),
        linked: None,
    });
    if presence.connections == 0 {
        presence.status = chosen;
        presence.custom = custom;
        presence.seats.clear();
        presence.linked = None;
    }
    presence.connections += 1;
    presence.seats.entry(seat).or_default().connections += 1;
    let first = presence.connections == 1;
    (first && presence.status != PresenceStatus::Offline).then_some(presence.status)
}

pub fn disconnect(user_id: UserId, seat: SessionId) -> Departure {
    let departure = unseated(user_id, seat);
    if !is_connected(user_id) {
        owner_knows(user_id);
    }
    departure
}

fn unseated(user_id: UserId, seat: SessionId) -> Departure {
    let mut table = presences();
    let Some(presence) = table.get_mut(&user_id) else {
        return Departure::Quiet;
    };
    if presence.connections == 0 {
        return Departure::Quiet;
    }
    presence.connections -= 1;
    let mut dropped = false;
    if let Some(entry) = presence.seats.get_mut(&seat) {
        entry.connections = entry.connections.saturating_sub(1);
        if entry.connections == 0 {
            dropped = !entry.activities.is_empty();
            presence.seats.remove(&seat);
        }
    }
    if presence.connections > 0 {
        return if dropped && presence.status != PresenceStatus::Offline {
            Departure::Changed
        } else {
            Departure::Quiet
        };
    }
    let chosen = presence.status;
    table.remove(&user_id);
    if chosen == PresenceStatus::Offline {
        Departure::Quiet
    } else {
        Departure::Offline
    }
}

pub fn set_status(user_id: UserId, status: PresenceStatus) -> bool {
    let mut table = presences();
    match table.get_mut(&user_id) {
        Some(presence) if presence.connections > 0 && presence.status != status => {
            presence.status = status;
            if status == PresenceStatus::Offline {
                for seat in presence.seats.values_mut() {
                    seat.activities.clear();
                }
            }
            true
        }
        _ => false,
    }
}

pub fn set_custom(user_id: UserId, custom: Option<CustomStatus>) -> bool {
    let mut table = presences();
    match table.get_mut(&user_id) {
        Some(presence) if presence.connections > 0 && presence.custom != custom => {
            presence.custom = custom;
            true
        }
        _ => false,
    }
}

pub fn set_activities(
    user_id: UserId,
    seat: SessionId,
    activities: Vec<UserActivity>,
    in_guilds: bool,
) -> ActivityOutcome {
    let mut table = presences();
    let Some(presence) = table
        .get_mut(&user_id)
        .filter(|presence| presence.connections > 0)
    else {
        return ActivityOutcome::Absent;
    };
    let hidden = presence.status == PresenceStatus::Offline;
    let Some(entry) = presence.seats.get_mut(&seat) else {
        return ActivityOutcome::Absent;
    };
    if hidden {
        entry.activities.clear();
        return ActivityOutcome::Hidden;
    }
    if entry.activities == activities && entry.in_guilds == in_guilds {
        return ActivityOutcome::Unchanged;
    }
    entry.activities = activities;
    entry.in_guilds = in_guilds;
    ActivityOutcome::Changed
}

pub fn set_linked(user_id: UserId, activity: Option<UserActivity>) -> bool {
    let mut table = presences();
    match table.get_mut(&user_id) {
        Some(presence) if presence.connections > 0 && presence.linked != activity => {
            presence.linked = activity;
            presence.status != PresenceStatus::Offline
        }
        _ => false,
    }
}

pub fn linked(user_id: UserId) -> Option<UserActivity> {
    presences()
        .get(&user_id)
        .and_then(|presence| presence.linked.clone())
}

pub fn expire_custom(user_ids: &[UserId]) -> Vec<UserId> {
    let mut table = presences();
    user_ids
        .iter()
        .filter_map(|user_id| {
            let presence = table.get_mut(user_id)?;
            (presence.connections > 0 && presence.custom.take().is_some()).then_some(*user_id)
        })
        .collect()
}

fn sheltered() -> MutexGuard<'static, HashSet<UserId>> {
    static SHELTERED: OnceLock<Mutex<HashSet<UserId>>> = OnceLock::new();
    SHELTERED
        .get_or_init(|| Mutex::new(HashSet::new()))
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

pub fn shelter(user_id: UserId, protected: bool) {
    let mut table = sheltered();
    if protected {
        table.insert(user_id);
    } else {
        table.remove(&user_id);
    }
}

fn view_of(user_id: UserId, presence: &Presence, viewer: Viewer, now: i64) -> PresenceView {
    if presence.connections == 0
        || (presence.status == PresenceStatus::Offline && viewer != Viewer::Owner)
    {
        return PresenceView::offline();
    }
    let mut activities: Vec<UserActivity> = Vec::new();
    let withheld = viewer == Viewer::Member && sheltered().contains(&user_id);
    if presence.status != PresenceStatus::Offline && !withheld {
        activities.extend(presence.linked.iter().cloned());
        let shared = presence
            .seats
            .values()
            .filter(|seat| viewer != Viewer::Member || seat.in_guilds)
            .flat_map(|seat| seat.activities.iter());
        for activity in shared {
            if activities.len() == ACTIVITIES_SHOWN_MAX {
                break;
            }
            if !activities.iter().any(|known| known.same_slot(activity)) {
                activities.push(activity.clone());
            }
        }
    }
    PresenceView {
        status: presence.status,
        custom_status: CustomStatus::shown_at(presence.custom.as_ref(), now),
        activities,
    }
}

pub fn view(user_id: UserId, viewer: Viewer, now: i64) -> PresenceView {
    presences()
        .get(&user_id)
        .map(|presence| view_of(user_id, presence, viewer, now))
        .unwrap_or_else(PresenceView::offline)
}

pub fn is_connected(user_id: UserId) -> bool {
    presences()
        .get(&user_id)
        .is_some_and(|presence| presence.connections > 0)
}

pub fn seat_connected(user_id: UserId, seat: SessionId) -> bool {
    presences().get(&user_id).is_some_and(|presence| {
        presence
            .seats
            .get(&seat)
            .is_some_and(|entry| entry.connections > 0)
    })
}

pub fn visible_count() -> usize {
    presences()
        .values()
        .filter(|presence| presence.connections > 0 && presence.status != PresenceStatus::Offline)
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

fn viewer_of(viewer: UserId, user_id: UserId, friends: &HashSet<UserId>) -> Viewer {
    if viewer == user_id {
        Viewer::Owner
    } else if friends.contains(&user_id) {
        Viewer::Friend
    } else {
        Viewer::Member
    }
}

pub fn snapshot(
    viewer: UserId,
    members: &[(GuildId, UserId)],
    friends: &HashSet<UserId>,
    now: i64,
) -> Vec<PresenceUpdateEvent> {
    let table = presences();
    members
        .iter()
        .filter_map(|&(guild_id, user_id)| {
            let presence = table.get(&user_id)?;
            let shown = presence.connections > 0 && presence.status != PresenceStatus::Offline;
            shown.then(|| {
                update_event(
                    user_id,
                    Some(guild_id),
                    view_of(user_id, presence, viewer_of(viewer, user_id, friends), now),
                )
            })
        })
        .collect()
}

pub fn friend_snapshot(friends: &[UserId], now: i64) -> Vec<PresenceUpdateEvent> {
    let table = presences();
    friends
        .iter()
        .filter_map(|&user_id| {
            let presence = table.get(&user_id)?;
            let shown = presence.connections > 0 && presence.status != PresenceStatus::Offline;
            shown.then(|| {
                update_event(
                    user_id,
                    None,
                    view_of(user_id, presence, Viewer::Friend, now),
                )
            })
        })
        .collect()
}

pub fn update_event(
    user_id: UserId,
    guild_id: Option<GuildId>,
    view: PresenceView,
) -> PresenceUpdateEvent {
    PresenceUpdateEvent {
        user_id,
        guild_id,
        status: view.status,
        custom_status: view.custom_status,
        activities: view.activities,
    }
}

pub fn update_frame(
    user_id: UserId,
    guild_id: Option<GuildId>,
    view: PresenceView,
) -> GatewayFrame {
    GatewayFrame::dispatch(
        0,
        "PRESENCE_UPDATE",
        serde_json::to_value(update_event(user_id, guild_id, view)).unwrap_or_default(),
    )
}

pub const FANOUT_LIMIT: u32 = 24;
pub const FANOUT_WINDOW: Duration = Duration::from_secs(10);
const RETELLING_PAUSE_MAX: Duration = Duration::from_secs(60);
const RETELLINGS: usize = 12;

fn deferred() -> MutexGuard<'static, HashSet<UserId>> {
    static DEFERRED: OnceLock<Mutex<HashSet<UserId>>> = OnceLock::new();
    DEFERRED
        .get_or_init(|| Mutex::new(HashSet::new()))
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

pub async fn broadcast(state: &AppState, user_id: UserId) {
    let stirred = stir(user_id, now_secs());
    if stirred.owner && !stirred.others {
        tell(state, user_id, None);
    }
    if !stirred.others {
        return;
    }
    let admitted = state.rate_limiter.allow(
        &format!("presence-fanout:{user_id}"),
        FANOUT_LIMIT,
        FANOUT_WINDOW,
    );
    if admitted {
        fan_out(state, user_id).await;
        return;
    }
    fan_out_later(state, user_id);
}

fn fan_out_later(state: &AppState, user_id: UserId) {
    if !deferred().insert(user_id) {
        return;
    }
    let state = state.clone();
    tokio::spawn(async move {
        for pause in retellings() {
            tokio::time::sleep(pause).await;
            if let Ok(circle) = circle_of(&state, user_id).await {
                deferred().remove(&user_id);
                tell(&state, user_id, Some(circle));
                return;
            }
        }
        deferred().remove(&user_id);
        tracing::warn!("a presence change waits for the next one: the database keeps refusing");
    });
}

fn retellings() -> impl Iterator<Item = Duration> {
    std::iter::successors(Some(FANOUT_WINDOW), |pause| {
        Some((*pause * 2).min(RETELLING_PAUSE_MAX))
    })
    .take(RETELLINGS)
}

struct Circle {
    guilds: Vec<GuildId>,
    friends: Vec<UserId>,
}

async fn circle_of(state: &AppState, user_id: UserId) -> sqlx::Result<Circle> {
    let guilds = guilds::list_for_user(&state.db.pool, user_id).await?;
    Ok(Circle {
        guilds: guilds.into_iter().map(|guild| guild.id).collect(),
        friends: friends::friend_ids(&state.db.pool, user_id).await?,
    })
}

async fn fan_out(state: &AppState, user_id: UserId) {
    match circle_of(state, user_id).await {
        Ok(circle) => tell(state, user_id, Some(circle)),
        Err(error) => {
            tracing::warn!(%error, "a presence change will be told again later");
            fan_out_later(state, user_id);
        }
    }
}

fn tell(state: &AppState, user_id: UserId, circle: Option<Circle>) {
    let mut table = announced();
    let news = news(&mut table, user_id, circle.is_some(), now_secs());
    if let Some(circle) = circle.filter(|_| news.member.is_some() || news.friend.is_some()) {
        let _ = state.events.send(GatewayEvent::presence(
            user_id,
            PresenceFanout {
                guilds: circle.guilds,
                friends: circle.friends,
                member_frame: news.member.map(|view| update_frame(user_id, None, view)),
                friend_frame: news.friend.map(|view| update_frame(user_id, None, view)),
            },
        ));
    }
    if let Some(own) = news.owner.filter(|_| is_connected(user_id)) {
        let _ = state.events.send(GatewayEvent::new(
            Scope::User(user_id),
            update_frame(user_id, None, own),
        ));
    }
}

pub async fn end_friendship(state: &AppState, viewer: UserId, user_id: UserId) {
    let shared = match guilds::list_for_user(&state.db.pool, viewer).await {
        Ok(joined) => first_shared(state, joined, user_id).await,
        Err(_) => None,
    };
    let table = announced();
    let now = now_secs();
    let left = match shared {
        Some(_) => view(user_id, Viewer::Member, now),
        None => PresenceView::offline(),
    };
    let known = view(user_id, Viewer::Friend, now);
    let told = table.get(&user_id).map(|kept| &kept.friend.view);
    if known != left || told.is_some_and(|told| *told != left) {
        let _ = state.events.send(GatewayEvent::new(
            Scope::User(viewer),
            update_frame(user_id, shared, left),
        ));
    }
}

async fn first_shared(
    state: &AppState,
    joined: Vec<rcord_proto::rest::Guild>,
    user_id: UserId,
) -> Option<GuildId> {
    for guild in joined {
        if let Ok(true) = guilds::is_member(&state.db.pool, guild.id, user_id).await {
            return Some(guild.id);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use rcord_proto::presence::ActivityKind;

    const NOW: i64 = 1_800_000_000;

    fn seat(id: u64) -> SessionId {
        SessionId::from_u64(id)
    }

    fn game(name: &str) -> UserActivity {
        UserActivity::named(ActivityKind::Playing, name)
    }

    fn raid(expires_at: Option<i64>) -> CustomStatus {
        CustomStatus {
            text: Some("En raid".into()),
            emoji: Some("🎮".into()),
            expires_at,
        }
    }

    #[test]
    fn a_change_the_database_keeps_refusing_is_tried_less_and_less_often_then_no_more() {
        let seconds: Vec<u64> = retellings().map(|pause| pause.as_secs()).collect();
        assert_eq!(seconds[..5], [10, 20, 40, 60, 60]);
        assert_eq!((seconds.len(), seconds.iter().sum::<u64>()), (12, 610));
    }

    #[test]
    fn tracks_connections_and_status_changes() {
        let user = UserId::from_u64(42_001);
        assert!(!is_connected(user));
        assert_eq!(
            connect(user, seat(1), PresenceStatus::Online, None),
            Some(PresenceStatus::Online)
        );
        assert_eq!(connect(user, seat(1), PresenceStatus::Online, None), None);
        assert!(is_connected(user));
        assert!(set_status(user, PresenceStatus::Dnd));
        assert!(!set_status(user, PresenceStatus::Dnd));
        assert!(set_status(user, PresenceStatus::Idle));
        assert_eq!(visible(user), PresenceStatus::Idle);
        assert_eq!(disconnect(user, seat(1)), Departure::Quiet);
        assert_eq!(disconnect(user, seat(1)), Departure::Offline);
        assert_eq!(disconnect(user, seat(1)), Departure::Quiet);
        assert!(!is_connected(user));
        assert_eq!(visible(user), PresenceStatus::Offline);
        assert!(!set_status(user, PresenceStatus::Online));
    }

    #[test]
    fn a_reconnection_takes_the_stored_status() {
        let user = UserId::from_u64(42_003);
        assert_eq!(
            connect(user, seat(1), PresenceStatus::Online, None),
            Some(PresenceStatus::Online)
        );
        assert!(set_status(user, PresenceStatus::Dnd));
        assert_eq!(disconnect(user, seat(1)), Departure::Offline);
        assert_eq!(visible(user), PresenceStatus::Offline);
        assert_eq!(
            connect(user, seat(1), PresenceStatus::Dnd, None),
            Some(PresenceStatus::Dnd)
        );
        assert_eq!(visible(user), PresenceStatus::Dnd);
        assert_eq!(connect(user, seat(2), PresenceStatus::Online, None), None);
        assert_eq!(visible(user), PresenceStatus::Dnd);
        assert!(set_status(user, PresenceStatus::Online));
        assert_eq!(disconnect(user, seat(1)), Departure::Quiet);
        assert_eq!(disconnect(user, seat(2)), Departure::Offline);
        assert_eq!(
            connect(user, seat(3), PresenceStatus::Idle, None),
            Some(PresenceStatus::Idle)
        );
        assert_eq!(disconnect(user, seat(3)), Departure::Offline);
    }

    #[test]
    fn a_linked_activity_is_shown_to_every_viewer_until_the_user_leaves() {
        let user = UserId::from_u64(42_050);
        let spotify = UserActivity::named(ActivityKind::Listening, "Spotify");
        assert!(
            !set_linked(user, Some(spotify.clone())),
            "nobody is connected"
        );
        connect(user, seat(1), PresenceStatus::Online, None);
        assert!(set_linked(user, Some(spotify.clone())));
        assert!(!set_linked(user, Some(spotify.clone())), "unchanged");
        for viewer in [Viewer::Owner, Viewer::Friend, Viewer::Member] {
            assert_eq!(view(user, viewer, NOW).activities, vec![spotify.clone()]);
        }
        assert!(set_status(user, PresenceStatus::Offline));
        assert!(view(user, Viewer::Member, NOW).activities.is_empty());
        assert!(
            !set_linked(user, None),
            "an invisible user changes nothing visible"
        );
        assert!(set_status(user, PresenceStatus::Online));
        assert!(set_linked(user, Some(spotify.clone())));
        assert_eq!(disconnect(user, seat(1)), Departure::Offline);
        connect(user, seat(2), PresenceStatus::Online, None);
        assert_eq!(linked(user), None, "a new session starts without it");
        assert_eq!(disconnect(user, seat(2)), Departure::Offline);
    }

    #[test]
    fn invisible_user_leaves_and_returns_silently() {
        let user = UserId::from_u64(42_002);
        assert_eq!(
            connect(user, seat(1), PresenceStatus::Online, None),
            Some(PresenceStatus::Online)
        );
        assert!(set_status(user, PresenceStatus::Offline));
        assert_eq!(disconnect(user, seat(1)), Departure::Quiet);
        assert_eq!(connect(user, seat(1), PresenceStatus::Offline, None), None);
        assert!(is_connected(user));
        assert_eq!(visible(user), PresenceStatus::Offline);
        assert!(set_status(user, PresenceStatus::Online));
        assert_eq!(disconnect(user, seat(1)), Departure::Offline);
    }

    #[test]
    fn snapshot_lists_only_connected_visible_members() {
        let guild = GuildId::from_u64(42_100);
        let viewer = UserId::from_u64(42_099);
        let online = UserId::from_u64(42_004);
        let away = UserId::from_u64(42_005);
        let hidden = UserId::from_u64(42_006);
        let absent = UserId::from_u64(42_007);
        let gone = UserId::from_u64(42_008);
        for user in [online, away, hidden, gone] {
            connect(user, seat(1), PresenceStatus::Online, None);
        }
        assert!(set_status(away, PresenceStatus::Idle));
        assert!(set_status(hidden, PresenceStatus::Offline));
        assert!(set_status(gone, PresenceStatus::Dnd));
        disconnect(gone, seat(1));

        let members: Vec<(GuildId, UserId)> = [online, away, hidden, absent, gone]
            .into_iter()
            .map(|user| (guild, user))
            .collect();
        let listed: Vec<(u64, PresenceStatus)> = snapshot(viewer, &members, &HashSet::new(), NOW)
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
        let friends: Vec<(u64, PresenceStatus)> = friend_snapshot(&[online, hidden, absent], NOW)
            .into_iter()
            .map(|entry| (entry.user_id.as_u64(), entry.status))
            .collect();
        assert_eq!(friends, [(online.as_u64(), PresenceStatus::Online)]);
        assert_eq!(online_count(&[online, away, hidden, absent, gone]), 2);
        assert_eq!(online_count(&[hidden, absent]), 0);
        assert_eq!(online_count(&[]), 0);
        for user in [online, away, hidden] {
            disconnect(user, seat(1));
        }
    }

    #[test]
    fn activities_belong_to_a_session_and_follow_the_audience() {
        let user = UserId::from_u64(42_010);
        connect(user, seat(7), PresenceStatus::Online, Some(raid(None)));
        connect(user, seat(8), PresenceStatus::Online, None);
        assert_eq!(
            set_activities(user, seat(9), vec![game("Elden Ring")], true),
            ActivityOutcome::Absent
        );
        assert_eq!(
            set_activities(user, seat(7), vec![game("Elden Ring")], false),
            ActivityOutcome::Changed
        );
        assert_eq!(
            set_activities(user, seat(7), vec![game("Elden Ring")], false),
            ActivityOutcome::Unchanged
        );
        assert_eq!(
            view(user, Viewer::Friend, NOW).activities,
            vec![game("Elden Ring")]
        );
        assert!(view(user, Viewer::Member, NOW).activities.is_empty());
        assert_eq!(
            view(user, Viewer::Member, NOW).custom_status,
            Some(raid(None))
        );
        assert_eq!(
            set_activities(user, seat(8), vec![game("elden ring"), game("Hades")], true),
            ActivityOutcome::Changed
        );
        assert_eq!(
            view(user, Viewer::Member, NOW).activities,
            vec![game("elden ring"), game("Hades")]
        );
        assert_eq!(
            view(user, Viewer::Friend, NOW).activities,
            vec![game("Elden Ring"), game("Hades")]
        );
        assert!(seat_connected(user, seat(8)));
        assert_eq!(disconnect(user, seat(8)), Departure::Changed);
        assert!(!seat_connected(user, seat(8)));
        assert!(view(user, Viewer::Member, NOW).activities.is_empty());
        assert_eq!(view(user, Viewer::Friend, NOW).activities.len(), 1);
        assert_eq!(disconnect(user, seat(7)), Departure::Offline);
        assert_eq!(view(user, Viewer::Friend, NOW), PresenceView::offline());
    }

    #[test]
    fn going_invisible_clears_and_hides_activities() {
        let user = UserId::from_u64(42_011);
        connect(user, seat(1), PresenceStatus::Online, Some(raid(None)));
        set_activities(user, seat(1), vec![game("Hades")], true);
        assert!(set_status(user, PresenceStatus::Offline));
        assert_eq!(view(user, Viewer::Friend, NOW), PresenceView::offline());
        assert_eq!(view(user, Viewer::Member, NOW), PresenceView::offline());
        let own = view(user, Viewer::Owner, NOW);
        assert_eq!(own.status, PresenceStatus::Offline);
        assert_eq!(own.custom_status, Some(raid(None)));
        assert!(own.activities.is_empty());
        assert_eq!(
            set_activities(user, seat(1), vec![game("Hades")], true),
            ActivityOutcome::Hidden
        );
        assert!(set_custom(user, None), "the owner hears about it");
        assert_eq!(
            stir(user, NOW),
            Stirred {
                others: false,
                owner: true
            }
        );
        assert!(set_status(user, PresenceStatus::Online));
        let back = view(user, Viewer::Friend, NOW);
        assert_eq!(back.status, PresenceStatus::Online);
        assert!(back.activities.is_empty());
        assert_eq!(back.custom_status, None);
        assert_eq!(disconnect(user, seat(1)), Departure::Offline);
    }

    #[test]
    fn custom_statuses_expire_on_read_and_on_sweep() {
        let user = UserId::from_u64(42_012);
        let quiet = UserId::from_u64(42_013);
        connect(
            user,
            seat(1),
            PresenceStatus::Online,
            Some(raid(Some(NOW + 60))),
        );
        connect(quiet, seat(1), PresenceStatus::Online, None);
        assert!(view(user, Viewer::Member, NOW).custom_status.is_some());
        assert_eq!(view(user, Viewer::Member, NOW + 60).custom_status, None);
        assert_eq!(
            expire_custom(&[user, quiet, UserId::from_u64(42_014)]),
            vec![user]
        );
        assert_eq!(view(user, Viewer::Member, NOW).custom_status, None);
        assert!(set_custom(user, Some(raid(None))));
        assert!(!set_custom(user, Some(raid(None))));
        for gone in [user, quiet] {
            disconnect(gone, seat(1));
        }
        assert!(!set_custom(user, None));
    }

    #[test]
    fn builds_presence_update_frame() {
        let frame = update_frame(
            UserId::from_u64(7),
            Some(GuildId::from_u64(3)),
            PresenceView {
                status: PresenceStatus::Idle,
                custom_status: None,
                activities: Vec::new(),
            },
        );
        assert_eq!(frame.t.as_deref(), Some("PRESENCE_UPDATE"));
        let data = frame.d.unwrap_or_default();
        assert_eq!(data["user_id"], "7");
        assert_eq!(data["guild_id"], "3");
        assert_eq!(data["status"], "idle");
        assert!(data.get("custom_status").is_none());
        assert!(data.get("activities").is_none());
        let rich = update_frame(
            UserId::from_u64(7),
            None,
            PresenceView {
                status: PresenceStatus::Online,
                custom_status: Some(raid(None)),
                activities: vec![game("Hades")],
            },
        );
        let data = rich.d.unwrap_or_default();
        assert_eq!(data["custom_status"]["emoji"], "🎮");
        assert_eq!(data["activities"][0]["kind"], "playing");
        assert_eq!(data["activities"][0]["name"], "Hades");
    }
}
