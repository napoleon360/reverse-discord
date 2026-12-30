use super::client_ip::{rate_network, rate_site, ClientIp, TrustedProxies};
use crate::error::AppError;
use crate::state::AppState;
use axum::extract::{ConnectInfo, Request, State};
use axum::http::header::RETRY_AFTER;
use axum::http::{HeaderValue, Method};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

const MAX_TRACKED_KEYS: usize = 10_000;
const EVICTION_DIVISOR: usize = 16;
const MAX_KEY_CHARS: usize = 96;
const REQUEST_BURST: f64 = 120.0;
const REQUEST_REFILL_PER_SEC: f64 = 20.0;
const EXEMPT_PATHS: [&str; 1] = ["/health"];
const API_PREFIX: &str = "/api/v1/";
const PUBLIC_MEDIA_PREFIXES: [&str; 4] = [
    "/api/v1/avatars/",
    "/api/v1/emojis/",
    rcord_proto::embed::EMBED_THUMB_ROUTE,
    crate::api::app_media::APP_MEDIA_ROUTE,
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tier {
    pub name: &'static str,
    pub burst: f64,
    pub refill_per_sec: f64,
}

pub const LOGIN_TIER: Tier = Tier {
    name: "login",
    burst: 30.0,
    refill_per_sec: 0.1,
};
pub const LOGIN_SITE_TIER: Tier = Tier {
    name: "login-site",
    burst: 90.0,
    refill_per_sec: 0.3,
};
pub const REFRESH_TIER: Tier = Tier {
    name: "refresh",
    burst: 120.0,
    refill_per_sec: 2.0,
};
pub const REGISTER_TIER: Tier = Tier {
    name: "register",
    burst: 20.0,
    refill_per_sec: 20.0 / 3600.0,
};
pub const SEND_TIER: Tier = Tier {
    name: "send",
    burst: 120.0,
    refill_per_sec: 10.0,
};
pub const UPLOAD_TIER: Tier = Tier {
    name: "upload",
    burst: 60.0,
    refill_per_sec: 0.2,
};
pub const MEDIA_TIER: Tier = Tier {
    name: "media",
    burst: 600.0,
    refill_per_sec: 60.0,
};
pub const RECOVERY_TIER: Tier = Tier {
    name: "recovery",
    burst: 20.0,
    refill_per_sec: 20.0 / 3600.0,
};
pub const QR_START_TIER: Tier = Tier {
    name: "qr-start",
    burst: 12.0,
    refill_per_sec: 12.0 / 600.0,
};
pub const QR_POLL_TIER: Tier = Tier {
    name: "qr-poll",
    burst: 120.0,
    refill_per_sec: 1.0,
};
pub const INVITE_TIER: Tier = Tier {
    name: "invite",
    burst: 40.0,
    refill_per_sec: 0.5,
};
pub const PUBLIC_PAGE_TIER: Tier = Tier {
    name: "public-page",
    burst: 60.0,
    refill_per_sec: 1.0,
};
pub const PUBLIC_PICTURE_TIER: Tier = Tier {
    name: "public-picture",
    burst: 300.0,
    refill_per_sec: 10.0,
};
pub const PUBLIC_WHOLE_TIER: Tier = Tier {
    name: "public-whole",
    burst: 450.0,
    refill_per_sec: 45.0,
};
pub const PUBLIC_FIRST_VISIT_TIER: Tier = Tier {
    name: "public-first-visit",
    burst: 20.0,
    refill_per_sec: 0.1,
};
pub const PUBLIC_RESERVE_TIER: Tier = Tier {
    name: "public-reserve",
    burst: 150.0,
    refill_per_sec: 15.0,
};
pub const CONNECTION_TIER: Tier = Tier {
    name: "connection",
    burst: 30.0,
    refill_per_sec: 0.2,
};

pub const DELETION_TIER: Tier = Tier {
    name: "deletion",
    burst: 20.0,
    refill_per_sec: 0.5,
};

pub fn is_public_media(method: &Method, path: &str) -> bool {
    (method == Method::GET || method == Method::HEAD)
        && PUBLIC_MEDIA_PREFIXES
            .iter()
            .any(|prefix| path.starts_with(prefix))
}

struct Window {
    started: Instant,
    period: Duration,
    hits: u32,
}

struct Bucket {
    tokens: f64,
    updated: Instant,
}

pub struct RateLimiter {
    capacity: usize,
    windows: Mutex<HashMap<String, Window>>,
    buckets: Mutex<HashMap<String, Bucket>>,
}

impl Default for RateLimiter {
    fn default() -> Self {
        Self::with_capacity(MAX_TRACKED_KEYS)
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn bounded_key(key: &str) -> String {
    key.chars().take(MAX_KEY_CHARS).collect()
}

fn evict_lowest<V>(table: &mut HashMap<String, V>, rank: impl Fn(&V) -> u64) {
    if table.is_empty() {
        return;
    }
    let batch = (table.len() / EVICTION_DIVISOR).max(1);
    let mut ranks: Vec<u64> = table.values().map(&rank).collect();
    let (_, threshold, _) = ranks.select_nth_unstable(batch - 1);
    let threshold = *threshold;
    let mut remaining = batch;
    table.retain(|_, value| {
        let evicted = remaining > 0 && rank(value) <= threshold;
        if evicted {
            remaining -= 1;
        }
        !evicted
    });
}

fn window_rank(window: &Window, now: Instant) -> u64 {
    let elapsed = now.saturating_duration_since(window.started);
    let remaining_ms = window.period.saturating_sub(elapsed).as_millis();
    let remaining_ms = u64::try_from(remaining_ms)
        .unwrap_or(u64::MAX)
        .min(u64::from(u32::MAX));
    (u64::from(window.hits) << 32) | remaining_ms
}

fn bucket_rank(bucket: &Bucket, capacity: f64, refill_per_sec: f64, now: Instant) -> u64 {
    let idle = now.saturating_duration_since(bucket.updated).as_secs_f64();
    let projected = (bucket.tokens + idle * refill_per_sec).min(capacity);
    ((capacity - projected).max(0.0) * 1000.0) as u64
}

impl RateLimiter {
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            capacity: capacity.max(1),
            windows: Mutex::new(HashMap::new()),
            buckets: Mutex::new(HashMap::new()),
        }
    }

    pub fn allow(&self, key: &str, limit: u32, period: Duration) -> bool {
        self.allow_at(key, limit, period, Instant::now())
    }

    fn allow_at(&self, key: &str, limit: u32, period: Duration, now: Instant) -> bool {
        let key = bounded_key(key);
        let mut windows = lock(&self.windows);
        if windows.len() >= self.capacity && !windows.contains_key(&key) {
            windows.retain(|_, window| now.duration_since(window.started) < window.period);
            if windows.len() >= self.capacity {
                evict_lowest(&mut windows, |window| window_rank(window, now));
            }
        }
        let window = windows.entry(key).or_insert(Window {
            started: now,
            period,
            hits: 0,
        });
        if now.duration_since(window.started) >= window.period {
            window.started = now;
            window.period = period;
            window.hits = 0;
        }
        if window.hits >= limit {
            return false;
        }
        window.hits += 1;
        true
    }

    pub fn take(&self, key: &str, capacity: f64, refill_per_sec: f64) -> Result<(), Duration> {
        self.take_at(key, capacity, refill_per_sec, Instant::now())
    }

    fn take_at(
        &self,
        key: &str,
        capacity: f64,
        refill_per_sec: f64,
        now: Instant,
    ) -> Result<(), Duration> {
        let key = bounded_key(key);
        let mut buckets = lock(&self.buckets);
        if buckets.len() >= self.capacity && !buckets.contains_key(&key) {
            buckets.retain(|_, bucket| bucket_rank(bucket, capacity, refill_per_sec, now) > 0);
            if buckets.len() >= self.capacity {
                evict_lowest(&mut buckets, |bucket| {
                    bucket_rank(bucket, capacity, refill_per_sec, now)
                });
            }
        }
        let bucket = buckets.entry(key).or_insert(Bucket {
            tokens: capacity,
            updated: now,
        });
        let elapsed = now.saturating_duration_since(bucket.updated).as_secs_f64();
        bucket.tokens = (bucket.tokens + elapsed * refill_per_sec).min(capacity);
        bucket.updated = now;
        if bucket.tokens >= 1.0 {
            bucket.tokens -= 1.0;
            return Ok(());
        }
        let wait = (1.0 - bucket.tokens) / refill_per_sec;
        Err(Duration::try_from_secs_f64(wait).unwrap_or(Duration::MAX))
    }

    pub fn give_back(&self, key: &str, capacity: f64) {
        if let Some(bucket) = lock(&self.buckets).get_mut(&bounded_key(key)) {
            bucket.tokens = (bucket.tokens + 1.0).min(capacity);
        }
    }
}

fn client_ip(req: &Request, proxies: &TrustedProxies) -> ClientIp {
    let peer = req
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|ConnectInfo(addr)| addr.ip());
    ClientIp(proxies.client_ip(peer, req.headers()))
}

fn site_key(client: ClientIp) -> Option<String> {
    client
        .0
        .and_then(rate_site)
        .map(|site| format!("site:{site}"))
}

fn client_key(client: ClientIp) -> String {
    match client {
        ClientIp(Some(ip)) => format!("ip:{}", rate_network(ip)),
        ClientIp(None) => "ip:unknown".to_string(),
    }
}

pub fn is_invite_lookup(method: &Method, path: &str) -> bool {
    if method != Method::GET && method != Method::HEAD {
        return false;
    }
    path.strip_prefix(API_PREFIX)
        .and_then(|route| route.strip_prefix("invites/"))
        .map(|route| route.strip_suffix("/application").unwrap_or(route))
        .is_some_and(|code| !code.is_empty() && !code.contains('/'))
}

pub fn invite_page_admitted(state: &AppState, req: &Request) -> bool {
    let key = client_key(client_ip(req, &state.http.trusted_proxies));
    state
        .rate_limiter
        .take(
            &format!("{}:{key}", INVITE_TIER.name),
            INVITE_TIER.burst,
            INVITE_TIER.refill_per_sec,
        )
        .is_ok()
}

pub fn public_page_admitted(
    state: &AppState,
    req: &Request,
    picture: bool,
) -> Result<(), Duration> {
    let tier = if picture {
        PUBLIC_PICTURE_TIER
    } else {
        PUBLIC_PAGE_TIER
    };
    let client = client_ip(req, &state.http.trusted_proxies);
    let key = client_key(client);
    let site = site_key(client).unwrap_or_else(|| key.clone());
    public_share(&state.rate_limiter, tier, &key, &site, Instant::now())
}

fn public_share(
    limiter: &RateLimiter,
    tier: Tier,
    key: &str,
    site: &str,
    now: Instant,
) -> Result<(), Duration> {
    let take = |tier: Tier, key: &str| {
        limiter.take_at(
            &format!("{}:{key}", tier.name),
            tier.burst,
            tier.refill_per_sec,
            now,
        )
    };
    take(tier, key)?;
    let Err(wait) = take(PUBLIC_WHOLE_TIER, "all") else {
        return Ok(());
    };
    take(PUBLIC_FIRST_VISIT_TIER, site)
        .and_then(|()| take(PUBLIC_RESERVE_TIER, "all"))
        .map_err(|_| wait)
}

pub fn connection_page_admitted(state: &AppState, req: &Request) -> bool {
    let key = client_key(client_ip(req, &state.http.trusted_proxies));
    state
        .rate_limiter
        .take(
            &format!("{}:{key}", CONNECTION_TIER.name),
            CONNECTION_TIER.burst,
            CONNECTION_TIER.refill_per_sec,
        )
        .is_ok()
}

pub fn tier_of(method: &Method, path: &str) -> Option<Tier> {
    if is_invite_lookup(method, path) {
        return Some(INVITE_TIER);
    }
    if method != Method::POST {
        return None;
    }
    let route: Vec<&str> = path.strip_prefix(API_PREFIX)?.split('/').collect();
    match route.as_slice() {
        ["auth", "login" | "sudo"] | ["auth", "totp", _] => Some(LOGIN_TIER),
        ["auth", "passkeys", "login", _] | ["auth", "sudo", "passkey", ..] => Some(LOGIN_TIER),
        ["auth", "qr", "scan" | "approve" | "cancel"] => Some(LOGIN_TIER),
        ["auth", "password-reset", _] | ["auth", "email", "verify"] => Some(RECOVERY_TIER),
        ["auth", "qr", "start"] => Some(QR_START_TIER),
        ["auth", "qr", "poll" | "withdraw"] => Some(QR_POLL_TIER),
        ["auth", "refresh"] => Some(REFRESH_TIER),
        ["auth", "register"] => Some(REGISTER_TIER),
        ["channels", _, "messages"] | ["dms", _, "messages"] => Some(SEND_TIER),
        ["webhooks", _, _] | ["interactions"] | ["interactions", _, _, "callback"] => {
            Some(SEND_TIER)
        }
        ["uploads"] | ["uploads", "sessions"] => Some(UPLOAD_TIER),
        ["users", "@me", "avatar" | "banner"] => Some(UPLOAD_TIER),
        ["guilds", _, "icon" | "banner" | "emojis"] => Some(UPLOAD_TIER),
        ["guilds", _, "members", "@me", "avatar"] => Some(UPLOAD_TIER),
        _ => None,
    }
}

fn limited(retry_after: Duration) -> Response {
    let mut response = AppError::TooManyRequests.into_response();
    let seconds = retry_after.as_secs().saturating_add(1);
    response
        .headers_mut()
        .insert(RETRY_AFTER, HeaderValue::from(seconds));
    response
}

pub async fn limit_requests(
    State(state): State<AppState>,
    mut req: Request,
    next: Next,
) -> Response {
    let client = client_ip(&req, &state.http.trusted_proxies);
    req.extensions_mut().insert(client);
    if EXEMPT_PATHS.contains(&req.uri().path()) {
        return next.run(req).await;
    }
    let key = client_key(client);
    let general = if is_public_media(req.method(), req.uri().path()) {
        state.rate_limiter.take(
            &format!("{}:{key}", MEDIA_TIER.name),
            MEDIA_TIER.burst,
            MEDIA_TIER.refill_per_sec,
        )
    } else {
        state
            .rate_limiter
            .take(&key, REQUEST_BURST, REQUEST_REFILL_PER_SEC)
    };
    if let Err(retry_after) = general {
        return limited(retry_after);
    }
    if let Some(tier) = tier_of(req.method(), req.uri().path()) {
        let tier_key = format!("{}:{key}", tier.name);
        if let Err(retry_after) =
            state
                .rate_limiter
                .take(&tier_key, tier.burst, tier.refill_per_sec)
        {
            return limited(retry_after);
        }
        if tier == LOGIN_TIER || tier == REGISTER_TIER {
            if let Some(site) = site_key(client) {
                if let Err(retry_after) = state.rate_limiter.take(
                    &format!("{}:{site}", LOGIN_SITE_TIER.name),
                    LOGIN_SITE_TIER.burst,
                    LOGIN_SITE_TIER.refill_per_sec,
                ) {
                    return limited(retry_after);
                }
            }
        }
    }
    next.run(req).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::middleware::client_ip::{ProxySecret, FORWARDED_FOR, PROXY_SECRET_HEADER};
    use axum::body::Body;

    const SECRET: &str = "rate-limit-proxy-secret-0123456789abcdef";

    fn vouched(proxies: TrustedProxies) -> TrustedProxies {
        proxies.with_secret(ProxySecret::parse(SECRET).expect("secret"))
    }

    fn key(req: Request) -> String {
        client_key(client_ip(&req, &vouched(TrustedProxies::default())))
    }

    fn request(peer: Option<&str>, forwarded: Option<&str>) -> Request {
        let mut builder = axum::http::Request::builder().uri("/api/v1/guilds");
        if let Some(forwarded) = forwarded {
            builder = builder
                .header(FORWARDED_FOR, forwarded)
                .header(PROXY_SECRET_HEADER, SECRET);
        }
        let mut req = builder.body(Body::empty()).expect("request");
        if let Some(peer) = peer {
            let addr: SocketAddr = peer.parse().expect("socket address");
            req.extensions_mut().insert(ConnectInfo(addr));
        }
        req
    }

    #[test]
    fn fixed_window_blocks_until_the_period_ends() {
        let limiter = RateLimiter::default();
        let start = Instant::now();
        let period = Duration::from_secs(10);
        assert!(limiter.allow_at("k", 2, period, start));
        assert!(limiter.allow_at("k", 2, period, start));
        assert!(!limiter.allow_at("k", 2, period, start + Duration::from_secs(9)));
        assert!(limiter.allow_at("other", 2, period, start));
        assert!(limiter.allow_at("k", 2, period, start + Duration::from_secs(10)));
    }

    #[test]
    fn a_few_greedy_addresses_never_close_the_public_pages_to_a_newcomer() {
        let apart = (0..8).map(|id| (format!("greedy-{id}"), format!("greedy-{id}")));
        let one_home = (0..256).map(|id| (format!("greedy-{id}"), "site:home".to_string()));
        for greedy in [apart.collect::<Vec<_>>(), one_home.collect()] {
            let limiter = RateLimiter::default();
            let start = Instant::now();
            let mut refused = 0;
            for tick in 1..=600_u32 {
                let now = start + Duration::from_millis(u64::from(tick) * 100);
                for (key, site) in &greedy {
                    for _ in 0..80 / greedy.len().min(80) {
                        let asked = public_share(&limiter, PUBLIC_PICTURE_TIER, key, site, now);
                        refused += u32::from(asked.is_err());
                    }
                }
                if tick % 50 == 0 {
                    let visitor = format!("visitor-{tick}");
                    for _ in 0..10 {
                        let asked =
                            public_share(&limiter, PUBLIC_PAGE_TIER, &visitor, &visitor, now);
                        assert!(asked.is_ok(), "the first pages of {visitor}");
                    }
                }
            }
            assert!(refused > 0, "the common share was exhausted");
        }
    }

    #[test]
    fn token_bucket_allows_a_burst_then_refills() {
        let limiter = RateLimiter::default();
        let start = Instant::now();
        for _ in 0..5 {
            assert!(limiter.take_at("client", 5.0, 2.0, start).is_ok());
        }
        let wait = limiter
            .take_at("client", 5.0, 2.0, start)
            .expect_err("bucket is empty");
        assert_eq!(wait, Duration::from_millis(500));
        assert!(limiter.take_at("other", 5.0, 2.0, start).is_ok());

        let later = start + Duration::from_secs(1);
        assert!(limiter.take_at("client", 5.0, 2.0, later).is_ok());
        assert!(limiter.take_at("client", 5.0, 2.0, later).is_ok());
        assert!(limiter.take_at("client", 5.0, 2.0, later).is_err());

        let rested = later + Duration::from_secs(60);
        for _ in 0..5 {
            assert!(limiter.take_at("client", 5.0, 2.0, rested).is_ok());
        }
        assert!(limiter.take_at("client", 5.0, 2.0, rested).is_err());
    }

    #[test]
    fn a_full_window_table_admits_new_keys_and_keeps_the_blocked_ones() {
        let limiter = RateLimiter::with_capacity(32);
        let start = Instant::now();
        let period = Duration::from_secs(300);
        for _ in 0..3 {
            assert!(limiter.allow_at("login:victim", 3, period, start));
        }
        assert!(!limiter.allow_at("login:victim", 3, period, start));
        for index in 0..500 {
            let key = format!("login:flood{index}");
            assert!(limiter.allow_at(&key, 3, period, start), "{key}");
        }
        assert!(lock(&limiter.windows).len() <= 32);
        assert!(!limiter.allow_at("login:victim", 3, period, start));
        assert!(limiter.allow_at("message:newcomer", 3, period, start));
        assert!(limiter.allow_at("login:victim", 3, period, start + period));
    }

    #[test]
    fn a_full_bucket_table_still_limits_new_and_exhausted_clients() {
        let limiter = RateLimiter::with_capacity(16);
        let start = Instant::now();
        for _ in 0..4 {
            assert!(limiter.take_at("ip:abuser", 4.0, 0.001, start).is_ok());
        }
        assert!(limiter.take_at("ip:abuser", 4.0, 0.001, start).is_err());
        for index in 0..200 {
            let key = format!("ip:visitor{index}");
            assert!(limiter.take_at(&key, 4.0, 0.001, start).is_ok(), "{key}");
        }
        assert!(lock(&limiter.buckets).len() <= 16);
        assert!(limiter.take_at("ip:abuser", 4.0, 0.001, start).is_err());
        for _ in 0..4 {
            assert!(limiter.take_at("ip:latecomer", 4.0, 0.001, start).is_ok());
        }
        assert!(limiter.take_at("ip:latecomer", 4.0, 0.001, start).is_err());
    }

    #[test]
    fn eviction_removes_exactly_one_batch_of_the_lowest_ranks() {
        let mut table: HashMap<String, u64> = (0..64u64)
            .map(|value| (format!("key{value}"), value % 2))
            .collect();
        evict_lowest(&mut table, |value| *value);
        assert_eq!(table.len(), 60);
        assert_eq!(table.values().filter(|value| **value == 1).count(), 32);
        let mut empty: HashMap<String, u64> = HashMap::new();
        evict_lowest(&mut empty, |value| *value);
        assert!(empty.is_empty());
    }

    #[test]
    fn zero_refill_never_panics() {
        let limiter = RateLimiter::default();
        let now = Instant::now();
        assert!(limiter.take_at("k", 1.0, 0.0, now).is_ok());
        assert_eq!(limiter.take_at("k", 1.0, 0.0, now), Err(Duration::MAX));
    }

    #[test]
    fn client_key_uses_the_peer_and_trusts_forwarding_only_from_loopback() {
        assert_eq!(key(request(None, None)), "ip:unknown");
        assert_eq!(
            key(request(Some("203.0.113.7:4000"), None)),
            "ip:203.0.113.7"
        );
        assert_eq!(
            key(request(Some("203.0.113.7:4000"), Some("10.0.0.1"))),
            "ip:203.0.113.7"
        );
        assert_eq!(
            key(request(
                Some("127.0.0.1:4000"),
                Some("198.51.100.1, 192.0.2.44")
            )),
            "ip:192.0.2.44"
        );
        assert_eq!(
            key(request(Some("127.0.0.1:4000"), Some("not-an-ip"))),
            "ip:127.0.0.1"
        );
        let proxies = vouched(TrustedProxies::parse("172.31.250.1").expect("proxies"));
        assert_eq!(
            client_key(client_ip(
                &request(Some("172.31.250.1:4000"), Some("198.51.100.8")),
                &proxies
            )),
            "ip:198.51.100.8"
        );
        assert_eq!(
            client_key(client_ip(
                &request(Some("127.0.0.1:4000"), Some("198.51.100.8")),
                &TrustedProxies::default()
            )),
            "ip:127.0.0.1"
        );
        assert_eq!(
            key(request(Some("172.31.250.1:4000"), Some("198.51.100.8"))),
            "ip:172.31.250.1"
        );
    }

    #[test]
    fn an_ipv6_client_is_limited_by_its_whole_slash_64() {
        let first = key(request(Some("[2001:db8:1:2:aaaa::1]:4000"), None));
        assert_eq!(first, "ip:2001:db8:1:2::/64");
        assert_eq!(
            key(request(
                Some("[2001:db8:1:2:ffff:ffff:ffff:ffff]:4000"),
                None
            )),
            first
        );
        assert_ne!(key(request(Some("[2001:db8:1:3::1]:4000"), None)), first);
        assert_eq!(
            key(request(Some("[::ffff:203.0.113.7]:4000"), None)),
            "ip:203.0.113.7"
        );
        let tailnet = key(request(
            Some("[fd7a:115c:a1e0:ab12:4843:cd96:626b:430b]:4000"),
            None,
        ));
        assert_eq!(tailnet, "ip:fd7a:115c:a1e0:ab12:4843:cd96:626b:430b");
        assert_ne!(
            key(request(
                Some("[fd7a:115c:a1e0:ab12:4843:cd96:626b:430c]:4000"),
                None
            )),
            tailnet,
            "private addresses are not grouped: a tailnet shares one /64"
        );
        assert_eq!(key(request(Some("[::1]:4000"), None)), "ip:::1");
        assert_eq!(key(request(Some("[fe80::1]:4000"), None)), "ip:fe80::1");
    }

    #[test]
    fn logins_from_one_ipv6_site_also_share_a_slash_48_bucket() {
        let site = |peer: &str| {
            let req = request(Some(peer), None);
            site_key(client_ip(&req, &TrustedProxies::default()))
        };
        assert_eq!(
            site("[2001:db8:1:2::1]:4000").as_deref(),
            Some("site:2001:db8:1::/48")
        );
        assert_eq!(
            site("[2001:db8:1:ffff::9]:4000"),
            site("[2001:db8:1:2::1]:4000")
        );
        assert_ne!(site("[2001:db8:2::1]:4000"), site("[2001:db8:1:2::1]:4000"));
        assert_eq!(site("203.0.113.7:4000"), None);
        assert_eq!(site("[fd7a:115c:a1e0:ab12::1]:4000"), None);
        let limiter = RateLimiter::default();
        let mut admitted = 0;
        for _ in 0..200 {
            if limiter
                .take(
                    "login-site:site:2001:db8:1::/48",
                    LOGIN_SITE_TIER.burst,
                    LOGIN_SITE_TIER.refill_per_sec,
                )
                .is_ok()
            {
                admitted += 1;
            }
        }
        assert_eq!(admitted, 90);
    }

    #[test]
    fn sensitive_routes_get_their_own_tier() {
        let post = Method::POST;
        assert_eq!(tier_of(&post, "/api/v1/auth/login"), Some(LOGIN_TIER));
        assert_eq!(
            tier_of(&post, "/api/v1/auth/totp/disable"),
            Some(LOGIN_TIER)
        );
        assert_eq!(tier_of(&post, "/api/v1/auth/register"), Some(REGISTER_TIER));
        assert_eq!(
            tier_of(&post, "/api/v1/channels/5/messages"),
            Some(SEND_TIER)
        );
        assert_eq!(tier_of(&post, "/api/v1/dms/9/messages"), Some(SEND_TIER));
        assert_eq!(tier_of(&post, "/api/v1/uploads"), Some(UPLOAD_TIER));
        assert_eq!(
            tier_of(&post, "/api/v1/uploads/sessions"),
            Some(UPLOAD_TIER)
        );
        assert_eq!(
            tier_of(&Method::PUT, "/api/v1/uploads/sessions/4/chunks/0"),
            None
        );
        assert_eq!(tier_of(&post, "/api/v1/uploads/sessions/4/complete"), None);
        assert_eq!(
            tier_of(&post, "/api/v1/users/@me/avatar"),
            Some(UPLOAD_TIER)
        );
        for route in [
            "/api/v1/users/@me/banner",
            "/api/v1/guilds/4/icon",
            "/api/v1/guilds/4/banner",
            "/api/v1/guilds/4/emojis",
            "/api/v1/guilds/4/members/@me/avatar",
        ] {
            assert_eq!(tier_of(&post, route), Some(UPLOAD_TIER), "{route}");
        }
        assert_eq!(tier_of(&post, "/api/v1/guilds/4/sounds"), None);
        assert!(is_public_media(&Method::GET, "/api/v1/emojis/12.gif"));
        assert!(is_public_media(&Method::HEAD, "/api/v1/avatars/a_1_ff"));
        assert!(is_public_media(
            &Method::GET,
            "/api/v1/embeds/thumb/0123456789abcdef0123456789abcdef_jpg"
        ));
        assert!(!is_public_media(&post, "/api/v1/embeds/thumb/0123"));
        assert!(!is_public_media(&post, "/api/v1/avatars/a_1_ff"));
        assert!(!is_public_media(&Method::GET, "/api/v1/guilds/4/emojis"));
        let limiter = RateLimiter::default();
        let start = Instant::now();
        for _ in 0..=REQUEST_BURST as usize {
            assert!(limiter
                .take_at(
                    "media:ip:198.51.100.9",
                    MEDIA_TIER.burst,
                    MEDIA_TIER.refill_per_sec,
                    start
                )
                .is_ok());
        }
        assert_eq!(
            tier_of(&post, "/api/v1/channels/5/messages/bulk-delete"),
            None
        );
        assert_eq!(tier_of(&Method::GET, "/api/v1/channels/5/messages"), None);
        assert_eq!(tier_of(&Method::PATCH, "/api/v1/auth/login"), None);
        assert_eq!(tier_of(&post, "/auth/login"), None);
        assert_eq!(tier_of(&post, "/api/v1/guilds"), None);
        let lookup = "/api/v1/invites/0123456789abcdef";
        assert_eq!(tier_of(&Method::GET, lookup), Some(INVITE_TIER));
        assert_eq!(tier_of(&Method::HEAD, lookup), Some(INVITE_TIER));
        let form = "/api/v1/invites/les-amis/application";
        assert_eq!(tier_of(&Method::GET, form), Some(INVITE_TIER));
        assert_eq!(tier_of(&post, form), None);
        assert_eq!(tier_of(&post, lookup), None);
        for route in [
            "/api/v1/invites/",
            "/api/v1/invites/abc/accept",
            "/api/v1/invites/abc/def/application",
            "/api/v1/guilds/4/invites",
            "/api/v1/guilds/4/invites/abc",
            "/api/v1/admin/invites",
            "/invite/0123456789abcdef",
            "/invite/abc/def",
            "/invites/abc",
        ] {
            assert_eq!(tier_of(&Method::GET, route), None, "{route}");
        }
        for tier in [
            LOGIN_TIER,
            REGISTER_TIER,
            SEND_TIER,
            UPLOAD_TIER,
            INVITE_TIER,
        ] {
            assert!(
                tier.burst >= 20.0 && tier.refill_per_sec > 0.0,
                "{}",
                tier.name
            );
        }
    }

    fn deletes(limiter: &RateLimiter, key: &str, now: Instant) -> Result<(), Duration> {
        limiter.take_at(key, DELETION_TIER.burst, DELETION_TIER.refill_per_sec, now)
    }

    #[test]
    fn twenty_deletions_pass_in_a_row_then_one_every_two_seconds() {
        let limiter = RateLimiter::default();
        let start = Instant::now();
        for turn in 0..20 {
            assert!(deletes(&limiter, "deletion:7:1", start).is_ok(), "{turn}");
        }
        assert_eq!(
            deletes(&limiter, "deletion:7:1", start),
            Err(Duration::from_secs(2))
        );
        assert!(deletes(&limiter, "deletion:7:2", start).is_ok());
        assert!(deletes(&limiter, "deletion:8:1", start).is_ok());
        let watched = (1..=100)
            .filter(|tenth| {
                let now = start + Duration::from_millis(tenth * 100);
                deletes(&limiter, "deletion:7:1", now).is_ok()
            })
            .count();
        assert!((4..=5).contains(&watched), "{watched}");
    }

    #[test]
    fn one_deletion_every_two_seconds_never_waits() {
        let limiter = RateLimiter::default();
        let start = Instant::now();
        for turn in 0..3_600 {
            let now = start + Duration::from_secs(turn * 2);
            assert!(deletes(&limiter, "deletion:7:1", now).is_ok(), "{turn}");
        }
        let hurried = (0..3_600)
            .position(|turn| {
                let now = start + Duration::from_secs(turn);
                deletes(&limiter, "deletion:7:2", now).is_err()
            })
            .expect("one deletion a second waits in the end");
        assert!((38..=40).contains(&hurried), "{hurried}");
    }

    #[test]
    fn a_deletion_that_removed_nothing_is_given_back() {
        let limiter = RateLimiter::default();
        let start = Instant::now();
        for turn in 0..60 {
            assert!(deletes(&limiter, "deletion:7:1", start).is_ok(), "{turn}");
            limiter.give_back("deletion:7:1", DELETION_TIER.burst);
        }
        limiter.give_back("deletion:7:1", DELETION_TIER.burst);
        for turn in 0..20 {
            assert!(deletes(&limiter, "deletion:7:1", start).is_ok(), "{turn}");
        }
        assert!(deletes(&limiter, "deletion:7:1", start).is_err());
    }

    #[test]
    fn a_tier_runs_out_before_the_general_bucket() {
        let limiter = RateLimiter::default();
        let start = Instant::now();
        let mut admitted = 0;
        while limiter
            .take_at(
                "register:ip:198.51.100.8",
                REGISTER_TIER.burst,
                REGISTER_TIER.refill_per_sec,
                start,
            )
            .is_ok()
        {
            admitted += 1;
            assert!(limiter
                .take_at(
                    "ip:198.51.100.8",
                    REQUEST_BURST,
                    REQUEST_REFILL_PER_SEC,
                    start
                )
                .is_ok());
        }
        assert_eq!(admitted, 20);
        assert!(limiter
            .take_at(
                "register:ip:203.0.113.1",
                REGISTER_TIER.burst,
                REGISTER_TIER.refill_per_sec,
                start
            )
            .is_ok());
    }
}
