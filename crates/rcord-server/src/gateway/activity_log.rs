use crate::state::AppState;
use rcord_db::repos::full_profile::{self, ActivitySpan};
use rcord_proto::ids::{SessionId, UserId};
use rcord_proto::presence::{ActivityKind, UserActivity};
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};
use tracing::warn;

#[derive(Clone, Debug)]
struct Open {
    activity: UserActivity,
    since: i64,
    in_guilds: bool,
}

type Seats = HashMap<(UserId, SessionId), Vec<Open>>;

static OPEN: OnceLock<Mutex<Seats>> = OnceLock::new();

fn open() -> MutexGuard<'static, Seats> {
    OPEN.get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

fn started(activity: &UserActivity, now: i64) -> i64 {
    activity
        .started_at
        .map(|ms| ms.div_euclid(1_000))
        .filter(|since| *since <= now)
        .unwrap_or(now)
}

fn closed(entry: Open, now: i64) -> ActivitySpan {
    ActivitySpan {
        kind: entry.activity.kind,
        name: entry.activity.name,
        details: entry.activity.details,
        started_at: entry.since.min(now),
        ended_at: now,
        in_guilds: entry.in_guilds,
    }
}

pub fn observe(
    user_id: UserId,
    seat: SessionId,
    current: &[UserActivity],
    in_guilds: bool,
    now: i64,
) -> Vec<ActivitySpan> {
    let mut table = open();
    let previous = table.remove(&(user_id, seat)).unwrap_or_default();
    let mut finished = Vec::new();
    let mut kept: Vec<Open> = Vec::new();
    for entry in previous {
        if current
            .iter()
            .any(|activity| activity.same_slot(&entry.activity))
        {
            kept.push(entry);
        } else {
            finished.push(closed(entry, now));
        }
    }
    for activity in current {
        if activity.kind == ActivityKind::Custom {
            continue;
        }
        match kept
            .iter_mut()
            .find(|entry| entry.activity.same_slot(activity))
        {
            Some(entry) => {
                entry.activity = activity.clone();
                entry.in_guilds = in_guilds;
            }
            None => kept.push(Open {
                activity: activity.clone(),
                since: started(activity, now),
                in_guilds,
            }),
        }
    }
    if !kept.is_empty() {
        table.insert((user_id, seat), kept);
    }
    finished
}

pub fn close_seat(user_id: UserId, seat: SessionId, now: i64) -> Vec<ActivitySpan> {
    open()
        .remove(&(user_id, seat))
        .unwrap_or_default()
        .into_iter()
        .map(|entry| closed(entry, now))
        .collect()
}

pub fn close_user(user_id: UserId, now: i64) -> Vec<ActivitySpan> {
    let mut table = open();
    let seats: Vec<(UserId, SessionId)> = table
        .keys()
        .filter(|(owner, _)| *owner == user_id)
        .copied()
        .collect();
    seats
        .into_iter()
        .filter_map(|key| table.remove(&key))
        .flatten()
        .map(|entry| closed(entry, now))
        .collect()
}

pub fn forget_user(user_id: UserId) {
    open().retain(|(owner, _), _| *owner != user_id);
}

pub async fn persist(state: &AppState, user_id: UserId, spans: Vec<ActivitySpan>) {
    if spans.is_empty() {
        return;
    }
    if let Err(error) = full_profile::record_activities(&state.db.pool, user_id, &spans).await {
        warn!(%error, "recent activities could not be recorded");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game(name: &str) -> UserActivity {
        UserActivity::named(ActivityKind::Playing, name)
    }

    #[test]
    fn replaced_and_dropped_activities_come_back_with_their_span() {
        let user = UserId::from_u64(4_242);
        let seat = SessionId::from_u64(1);
        assert!(observe(user, seat, &[game("Hades")], true, 100).is_empty());
        assert!(observe(user, seat, &[game("hades")], false, 150).is_empty());
        let ended = observe(user, seat, &[game("Celeste")], true, 400);
        assert_eq!(ended.len(), 1);
        assert_eq!(ended[0].name, "hades");
        assert_eq!((ended[0].started_at, ended[0].ended_at), (100, 400));
        assert!(!ended[0].in_guilds, "the latest sharing choice is kept");
        let custom = UserActivity::named(ActivityKind::Custom, "humeur");
        assert!(observe(user, seat, &[game("Celeste"), custom], true, 450).is_empty());
        let dropped = close_seat(user, seat, 500);
        assert_eq!(dropped.len(), 1);
        assert_eq!(dropped[0].name, "Celeste");
        assert_eq!(dropped[0].ended_at - dropped[0].started_at, 100);
        assert!(close_seat(user, seat, 600).is_empty());
    }

    #[test]
    fn a_reported_start_is_used_and_going_offline_closes_every_seat() {
        let user = UserId::from_u64(4_343);
        let mut listening = UserActivity::named(ActivityKind::Listening, "Spotify");
        listening.started_at = Some(40_000);
        observe(user, SessionId::from_u64(1), &[listening], true, 100);
        observe(user, SessionId::from_u64(2), &[game("Hades")], true, 90);
        let mut ended = close_user(user, 200);
        ended.sort_by_key(|span| span.started_at);
        assert_eq!(ended.len(), 2);
        assert_eq!(
            (ended[0].started_at, ended[0].name.as_str()),
            (40, "Spotify")
        );
        assert_eq!((ended[1].started_at, ended[1].name.as_str()), (90, "Hades"));
        assert!(close_user(user, 300).is_empty());
    }

    #[test]
    fn forgetting_a_user_drops_its_open_activities_without_closing_them() {
        let user = UserId::from_u64(4_444);
        let other = UserId::from_u64(4_445);
        let seat = SessionId::from_u64(1);
        observe(user, seat, &[game("Hades")], true, 100);
        observe(user, SessionId::from_u64(2), &[game("Celeste")], true, 100);
        observe(other, seat, &[game("Tetris")], true, 100);
        forget_user(user);
        assert!(close_seat(user, seat, 200).is_empty());
        assert!(close_user(user, 200).is_empty());
        assert_eq!(close_user(other, 200).len(), 1);
    }
}
