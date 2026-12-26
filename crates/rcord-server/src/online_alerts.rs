use crate::gateway::dispatcher::GatewayEvent;
use crate::gateway::presence;
use crate::state::AppState;
use rcord_db::repos::{ignores, online_alerts, preferences, users};
use rcord_proto::gateway::PresenceStatus;
use rcord_proto::ids::UserId;
use rcord_proto::push::{friend_alert_allowed, PushPayload};
use rcord_proto::summaries::{FriendOnlineEvent, FRIEND_ONLINE};
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use tracing::info;

pub const ALERT_COOLDOWN: Duration = Duration::from_secs(10 * 60);
pub const RECONNECT_GRACE: Duration = Duration::from_secs(2 * 60);
pub const STARTUP_QUIET: Duration = Duration::from_secs(2 * 60);
const BOOK_PRUNE_AT: usize = 4_096;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AlertTiming {
    pub cooldown: Duration,
    pub grace: Duration,
    pub startup_quiet: Duration,
}

impl Default for AlertTiming {
    fn default() -> Self {
        Self {
            cooldown: ALERT_COOLDOWN,
            grace: RECONNECT_GRACE,
            startup_quiet: STARTUP_QUIET,
        }
    }
}

#[derive(Default)]
pub struct AlertBook {
    timing: AlertTiming,
    sent: Mutex<HashMap<(UserId, UserId), Instant>>,
    left: Mutex<HashMap<UserId, Instant>>,
}

fn guard<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(PoisonError::into_inner)
}

impl AlertBook {
    pub fn new(timing: AlertTiming) -> Self {
        Self {
            timing,
            sent: Mutex::new(HashMap::new()),
            left: Mutex::new(HashMap::new()),
        }
    }

    pub fn timing(&self) -> AlertTiming {
        self.timing
    }

    pub fn went_offline(&self, user_id: UserId, now: Instant) {
        let mut left = guard(&self.left);
        if left.len() >= BOOK_PRUNE_AT {
            let grace = self.timing.grace;
            left.retain(|_, at| now.duration_since(*at) < grace);
        }
        left.insert(user_id, now);
    }

    pub fn back_too_soon(&self, user_id: UserId, now: Instant) -> bool {
        guard(&self.left)
            .remove(&user_id)
            .is_some_and(|at| now.duration_since(at) < self.timing.grace)
    }

    pub fn claim(&self, watcher: UserId, friend: UserId, now: Instant) -> bool {
        let mut sent = guard(&self.sent);
        if sent.len() >= BOOK_PRUNE_AT {
            let cooldown = self.timing.cooldown;
            sent.retain(|_, at| now.duration_since(*at) < cooldown);
        }
        match sent.get(&(watcher, friend)) {
            Some(at) if now.duration_since(*at) < self.timing.cooldown => false,
            _ => {
                sent.insert((watcher, friend), now);
                true
            }
        }
    }

    pub fn forget(&self, users_to_forget: &[UserId]) {
        guard(&self.sent).retain(|(watcher, friend), _| {
            !users_to_forget.contains(watcher) && !users_to_forget.contains(friend)
        });
    }
}

pub fn departed(state: &AppState, user_id: UserId) {
    state.online_alerts.went_offline(user_id, Instant::now());
}

pub fn arrived(state: &AppState, user_id: UserId) {
    let now = Instant::now();
    let quiet = state.started_at.elapsed() < state.online_alerts.timing().startup_quiet;
    if state.online_alerts.back_too_soon(user_id, now) || quiet {
        return;
    }
    let state = state.clone();
    tokio::spawn(async move {
        if let Err(error) = notify_watchers(&state, user_id).await {
            info!(%error, "friend online alerts could not be delivered");
        }
    });
}

async fn notify_watchers(state: &AppState, friend_id: UserId) -> anyhow::Result<()> {
    let pool = &state.db.pool;
    let watchers = online_alerts::watchers(pool, friend_id).await?;
    if watchers.is_empty() {
        return Ok(());
    }
    let Some(friend) = users::find_by_id(pool, friend_id).await? else {
        return Ok(());
    };
    let name = friend
        .display_name
        .clone()
        .filter(|name| !name.trim().is_empty())
        .unwrap_or_else(|| friend.username.clone());
    let deaf = ignores::deaf_among(pool, &watchers, friend_id).await?;
    for watcher in watchers
        .into_iter()
        .filter(|watcher| !deaf.contains(watcher))
    {
        if presence::visible(friend_id) == PresenceStatus::Offline {
            return Ok(());
        }
        if let Err(error) = deliver(state, watcher, friend_id, &name).await {
            info!(%error, "a friend online alert could not be delivered");
        }
    }
    Ok(())
}

async fn deliver(
    state: &AppState,
    watcher: UserId,
    friend_id: UserId,
    name: &str,
) -> anyhow::Result<()> {
    let pool = &state.db.pool;
    let connected = presence::is_connected(watcher);
    let status = if connected {
        presence::visible(watcher)
    } else {
        users::presence_status(pool, watcher).await?
    };
    let settings = preferences::settings(pool, watcher).await?;
    if !friend_alert_allowed(&settings, status, presence::now_secs()) {
        return Ok(());
    }
    if !state
        .online_alerts
        .claim(watcher, friend_id, Instant::now())
    {
        return Ok(());
    }
    if connected {
        for outbound in GatewayEvent::users(
            &[watcher],
            FRIEND_ONLINE,
            &GatewayEvent::payload(&FriendOnlineEvent { user_id: friend_id }),
        ) {
            let _ = state.events.send(outbound);
        }
        return Ok(());
    }
    let payload = PushPayload {
        title: format!("{name} est en ligne"),
        body: "Vous avez demandé à être averti de sa connexion.".into(),
        url: "/channels/@me".into(),
        tag: format!("friend-online-{friend_id}"),
        vip: false,
        silent: false,
    };
    let Some(payload) = crate::push::streamer_view(
        settings.ui.streamer_mode,
        payload,
        crate::push::VEILED_FRIEND_ONLINE,
    ) else {
        return Ok(());
    };
    crate::push::send_to_user(state, watcher, &payload).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALICE: UserId = UserId::from_u64(1);
    const BOB: UserId = UserId::from_u64(2);

    #[test]
    fn one_alert_per_friend_and_cooldown_and_quick_returns_stay_silent() {
        let book = AlertBook::new(AlertTiming {
            cooldown: Duration::from_secs(600),
            grace: Duration::from_secs(120),
            startup_quiet: Duration::ZERO,
        });
        let start = Instant::now();
        assert!(book.claim(ALICE, BOB, start));
        assert!(!book.claim(ALICE, BOB, start + Duration::from_secs(599)));
        assert!(book.claim(BOB, ALICE, start));
        assert!(book.claim(ALICE, BOB, start + Duration::from_secs(600)));
        book.went_offline(BOB, start);
        assert!(book.back_too_soon(BOB, start + Duration::from_secs(30)));
        assert!(!book.back_too_soon(BOB, start + Duration::from_secs(31)));
        book.went_offline(BOB, start);
        assert!(!book.back_too_soon(BOB, start + Duration::from_secs(121)));
        book.forget(&[BOB]);
        assert!(book.claim(ALICE, BOB, start + Duration::from_secs(601)));
        assert_eq!(AlertBook::default().timing(), AlertTiming::default());
    }
}
