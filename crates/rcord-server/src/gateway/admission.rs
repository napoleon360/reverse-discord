use crate::middleware::client_ip::{rate_network, ClientIp};
use rcord_proto::ids::UserId;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub const LOBBY_PER_NETWORK: usize = 8;
pub const IDENTIFY_DEADLINE: Duration = Duration::from_secs(3);
pub const HUMAN_GATEWAY_SOCKETS_MAX: usize = 16;
pub const CLOSE_TRY_AGAIN_LATER: u16 = 1013;
pub const SERVER_FULL_REASON: &str =
    "the server holds its maximum number of live connections, retry later";
pub const UNREADABLE_REASON: &str =
    "the session cannot be read right now, nothing was refused: reconnect in a few seconds";
pub const ACCOUNT_FULL_REASON: &str =
    "this account already holds its maximum number of gateway connections";

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

pub fn network_of(client: Option<&ClientIp>) -> String {
    match client.and_then(|client| client.0) {
        Some(ip) => rate_network(ip),
        None => "unknown".into(),
    }
}

pub struct Lobby {
    waiting: Mutex<HashMap<String, usize>>,
    per_network: usize,
    total: usize,
}

pub struct LobbyTicket {
    lobby: Arc<Lobby>,
    network: String,
}

impl Lobby {
    pub fn new(per_network: usize, total: usize) -> Self {
        Self {
            waiting: Mutex::new(HashMap::new()),
            per_network: per_network.max(1),
            total: total.max(1),
        }
    }

    pub fn enter(self: &Arc<Self>, network: String) -> Option<LobbyTicket> {
        let mut waiting = lock(&self.waiting);
        let everyone: usize = waiting.values().sum();
        let mine = waiting.get(&network).copied().unwrap_or_default();
        if mine >= self.per_network || everyone >= self.total {
            return None;
        }
        waiting.insert(network.clone(), mine + 1);
        Some(LobbyTicket {
            lobby: Arc::clone(self),
            network,
        })
    }

    pub fn waiting(&self, network: &str) -> usize {
        lock(&self.waiting)
            .get(network)
            .copied()
            .unwrap_or_default()
    }
}

impl Drop for LobbyTicket {
    fn drop(&mut self) {
        let mut waiting = lock(&self.lobby.waiting);
        if let Some(count) = waiting.get_mut(&self.network) {
            *count = count.saturating_sub(1);
            if *count == 0 {
                waiting.remove(&self.network);
            }
        }
    }
}

#[derive(Default)]
pub struct AccountSockets {
    held: Mutex<HashMap<UserId, usize>>,
}

pub struct AccountTicket {
    sockets: Arc<AccountSockets>,
    user_id: UserId,
}

impl AccountSockets {
    pub fn hold(self: &Arc<Self>, user_id: UserId, max: usize) -> Option<AccountTicket> {
        let mut held = lock(&self.held);
        let count = held.entry(user_id).or_default();
        if *count >= max {
            return None;
        }
        *count += 1;
        Some(AccountTicket {
            sockets: Arc::clone(self),
            user_id,
        })
    }

    pub fn held(&self, user_id: UserId) -> usize {
        lock(&self.held).get(&user_id).copied().unwrap_or_default()
    }
}

impl Drop for AccountTicket {
    fn drop(&mut self) {
        let mut held = lock(&self.sockets.held);
        if let Some(count) = held.get_mut(&self.user_id) {
            *count = count.saturating_sub(1);
            if *count == 0 {
                held.remove(&self.user_id);
            }
        }
    }
}

pub struct FrameBucket {
    capacity: f64,
    tokens: f64,
    refill_per_sec: f64,
    last: std::time::Instant,
}

impl FrameBucket {
    pub fn new(capacity: u32, per: Duration) -> Self {
        let capacity = f64::from(capacity.max(1));
        let seconds = per.as_secs_f64().max(0.001);
        Self {
            capacity,
            tokens: capacity,
            refill_per_sec: capacity / seconds,
            last: std::time::Instant::now(),
        }
    }

    pub fn take(&mut self, now: std::time::Instant) -> bool {
        let elapsed = now.saturating_duration_since(self.last).as_secs_f64();
        self.last = now;
        self.tokens = (self.tokens + elapsed * self.refill_per_sec).min(self.capacity);
        if self.tokens >= 1.0 {
            self.tokens -= 1.0;
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::IpAddr;

    #[test]
    fn the_lobby_caps_each_network_and_frees_seats_on_drop() {
        let lobby = Arc::new(Lobby::new(2, 3));
        let first = lobby.enter("a".into()).expect("first");
        let second = lobby.enter("a".into()).expect("second");
        assert!(lobby.enter("a".into()).is_none(), "per network cap");
        let other = lobby.enter("b".into()).expect("another network");
        assert!(lobby.enter("c".into()).is_none(), "total cap");
        drop(first);
        assert_eq!(lobby.waiting("a"), 1);
        let again = lobby.enter("a".into()).expect("a seat came back");
        drop((second, other, again));
        assert_eq!(lobby.waiting("a"), 0);
        assert_eq!(lobby.waiting("b"), 0);
    }

    #[test]
    fn account_tickets_cap_live_sockets_per_user() {
        let sockets = Arc::new(AccountSockets::default());
        let user = UserId::from_u64(7);
        let held: Vec<AccountTicket> = (0..3)
            .map(|_| sockets.hold(user, 3).expect("under the cap"))
            .collect();
        assert!(sockets.hold(user, 3).is_none());
        assert!(sockets.hold(UserId::from_u64(8), 3).is_some());
        drop(held);
        assert_eq!(sockets.held(user), 0);
    }

    #[test]
    fn networks_group_ipv6_by_slash_64_and_unknown_peers_together() {
        let left: IpAddr = "2001:db8:1:2::1".parse().expect("ip");
        let right: IpAddr = "2001:db8:1:2:ffff::9".parse().expect("ip");
        assert_eq!(
            network_of(Some(&ClientIp(Some(left)))),
            network_of(Some(&ClientIp(Some(right))))
        );
        assert_eq!(network_of(None), "unknown");
        assert_eq!(network_of(Some(&ClientIp(None))), "unknown");
    }

    #[test]
    fn the_frame_bucket_refills_over_time() {
        let start = std::time::Instant::now();
        let mut bucket = FrameBucket::new(3, Duration::from_secs(3));
        assert!(bucket.take(start));
        assert!(bucket.take(start));
        assert!(bucket.take(start));
        assert!(!bucket.take(start));
        assert!(bucket.take(start + Duration::from_millis(1_100)));
        assert!(!bucket.take(start + Duration::from_millis(1_100)));
    }
}
