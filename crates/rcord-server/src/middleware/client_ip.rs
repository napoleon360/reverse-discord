use axum::http::HeaderMap;
use rcord_proto::voice::constant_time_eq;
use std::fmt;
use std::net::{IpAddr, SocketAddr};

pub const FORWARDED_FOR: &str = "x-forwarded-for";
pub const FORWARDED_PROTO: &str = "x-forwarded-proto";
pub const PROXY_SECRET_HEADER: &str = "x-rcord-proxy-secret";
pub const PROXY_SECRET_VAR: &str = "RCORD_PROXY_SECRET";
const PROXY_SECRET_MIN_BYTES: usize = 32;
const PROXY_SECRET_MAX_BYTES: usize = 512;
const MAX_FORWARDED_HOPS: usize = 16;
const MAX_PROXY_RULES: usize = 64;

#[derive(Clone, PartialEq, Eq)]
pub struct ProxySecret(String);

impl ProxySecret {
    pub fn parse(raw: &str) -> anyhow::Result<Option<Self>> {
        let secret = raw.trim();
        if secret.is_empty() {
            return Ok(None);
        }
        anyhow::ensure!(
            (PROXY_SECRET_MIN_BYTES..=PROXY_SECRET_MAX_BYTES).contains(&secret.len())
                && secret.bytes().all(|byte| byte.is_ascii_graphic()),
            "{PROXY_SECRET_VAR} must be empty or {PROXY_SECRET_MIN_BYTES} to {PROXY_SECRET_MAX_BYTES} printable ASCII characters"
        );
        Ok(Some(Self(secret.to_string())))
    }

    fn matches(&self, candidate: &[u8]) -> bool {
        constant_time_eq(self.0.as_bytes(), candidate)
    }
}

impl fmt::Debug for ProxySecret {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("ProxySecret([redacted])")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClientIp(pub Option<IpAddr>);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProxyRule {
    network: IpAddr,
    prefix: u8,
}

impl ProxyRule {
    pub fn parse(raw: &str) -> Option<Self> {
        let raw = raw.trim();
        let (address, prefix) = match raw.split_once('/') {
            Some((address, prefix)) => (address, Some(prefix.parse::<u8>().ok()?)),
            None => (raw, None),
        };
        let network = address.parse::<IpAddr>().ok()?.to_canonical();
        let width = match network {
            IpAddr::V4(_) => 32,
            IpAddr::V6(_) => 128,
        };
        let prefix = prefix.unwrap_or(width);
        if prefix > width {
            return None;
        }
        Some(Self {
            network: mask(network, prefix),
            prefix,
        })
    }

    pub fn contains(&self, ip: IpAddr) -> bool {
        let ip = ip.to_canonical();
        let same_family = matches!(
            (ip, self.network),
            (IpAddr::V4(_), IpAddr::V4(_)) | (IpAddr::V6(_), IpAddr::V6(_))
        );
        same_family && mask(ip, self.prefix) == self.network
    }
}

fn mask(ip: IpAddr, prefix: u8) -> IpAddr {
    match ip {
        IpAddr::V4(v4) => {
            let bits = u32::from(v4);
            let kept = u32::MAX.checked_shl(32 - u32::from(prefix)).unwrap_or(0);
            IpAddr::V4((bits & kept).into())
        }
        IpAddr::V6(v6) => {
            let bits = u128::from(v6);
            let kept = u128::MAX.checked_shl(128 - u32::from(prefix)).unwrap_or(0);
            IpAddr::V6((bits & kept).into())
        }
    }
}

fn parse_hop(hop: &str) -> Option<IpAddr> {
    let hop = hop.trim();
    hop.parse::<IpAddr>()
        .or_else(|_| hop.parse::<SocketAddr>().map(|socket| socket.ip()))
        .ok()
        .map(|ip| ip.to_canonical())
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TrustedProxies {
    rules: Vec<ProxyRule>,
    secret: Option<ProxySecret>,
}

impl TrustedProxies {
    pub fn parse(raw: &str) -> anyhow::Result<Self> {
        let mut rules = Vec::new();
        for entry in raw
            .split(',')
            .map(str::trim)
            .filter(|entry| !entry.is_empty())
        {
            let rule = ProxyRule::parse(entry).ok_or_else(|| {
                anyhow::anyhow!(
                    "RCORD_TRUSTED_PROXIES entries must be IP addresses or CIDR ranges, got {entry:?}"
                )
            })?;
            rules.push(rule);
        }
        anyhow::ensure!(
            rules.len() <= MAX_PROXY_RULES,
            "RCORD_TRUSTED_PROXIES accepts at most {MAX_PROXY_RULES} entries"
        );
        Ok(Self {
            rules,
            secret: None,
        })
    }

    pub fn with_secret(mut self, secret: Option<ProxySecret>) -> Self {
        self.secret = secret;
        self
    }

    pub fn has_secret(&self) -> bool {
        self.secret.is_some()
    }

    pub fn trusts(&self, ip: IpAddr) -> bool {
        let ip = ip.to_canonical();
        ip.is_loopback() || self.rules.iter().any(|rule| rule.contains(ip))
    }

    pub fn is_loopback_only(&self) -> bool {
        self.rules.is_empty()
    }

    pub fn vouched(&self, peer: Option<IpAddr>, headers: &HeaderMap) -> bool {
        let Some(secret) = &self.secret else {
            return false;
        };
        peer.is_some_and(|peer| self.trusts(peer))
            && headers
                .get(PROXY_SECRET_HEADER)
                .is_some_and(|value| secret.matches(value.as_bytes()))
    }

    pub fn ignores_forwarding(&self, peer: Option<IpAddr>, headers: &HeaderMap) -> bool {
        let forwarded =
            headers.contains_key(FORWARDED_FOR) || headers.contains_key(FORWARDED_PROTO);
        forwarded && peer.is_some_and(|peer| self.trusts(peer)) && !self.vouched(peer, headers)
    }

    pub fn secure_transport(&self, peer: Option<IpAddr>, headers: &HeaderMap) -> bool {
        let Some(peer) = peer.map(|peer| peer.to_canonical()) else {
            return false;
        };
        if !self.vouched(Some(peer), headers) {
            return peer.is_loopback();
        }
        if self.forwarded_https(Some(peer), headers) {
            return true;
        }
        self.client_ip(Some(peer), headers)
            .is_some_and(|client| client.is_loopback())
    }

    pub fn client_ip(&self, peer: Option<IpAddr>, headers: &HeaderMap) -> Option<IpAddr> {
        let peer = peer?.to_canonical();
        if !self.vouched(Some(peer), headers) {
            return Some(peer);
        }
        let hops: Vec<&str> = headers
            .get_all(FORWARDED_FOR)
            .iter()
            .filter_map(|value| value.to_str().ok())
            .flat_map(|value| value.split(','))
            .collect();
        let mut client = peer;
        for hop in hops.iter().rev().take(MAX_FORWARDED_HOPS) {
            let Some(ip) = parse_hop(hop) else {
                break;
            };
            client = ip;
            if !self.trusts(ip) {
                break;
            }
        }
        Some(client)
    }

    pub fn forwarded_https(&self, peer: Option<IpAddr>, headers: &HeaderMap) -> bool {
        self.vouched(peer, headers)
            && headers
                .get(FORWARDED_PROTO)
                .and_then(|value| value.to_str().ok())
                .and_then(|value| value.split(',').next())
                .is_some_and(|scheme| scheme.trim().eq_ignore_ascii_case("https"))
    }
}

const GLOBAL_UNICAST_MASK: u16 = 0xe000;
const GLOBAL_UNICAST_PREFIX: u16 = 0x2000;

pub fn rate_network(ip: IpAddr) -> String {
    match ip.to_canonical() {
        IpAddr::V6(v6) if v6.segments()[0] & GLOBAL_UNICAST_MASK == GLOBAL_UNICAST_PREFIX => {
            format!("{}/64", mask(IpAddr::V6(v6), 64))
        }
        ip => ip.to_string(),
    }
}

pub fn rate_site(ip: IpAddr) -> Option<String> {
    match ip.to_canonical() {
        IpAddr::V6(v6) if v6.segments()[0] & GLOBAL_UNICAST_MASK == GLOBAL_UNICAST_PREFIX => {
            Some(format!("{}/48", mask(IpAddr::V6(v6), 48)))
        }
        _ => None,
    }
}

pub fn approximate(ip: IpAddr) -> String {
    match ip.to_canonical() {
        ip @ IpAddr::V4(_) => format!("{}/24", mask(ip, 24)),
        ip @ IpAddr::V6(_) => format!("{}/48", mask(ip, 48)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::HeaderValue;

    fn ip(raw: &str) -> IpAddr {
        raw.parse().expect("ip")
    }

    const SECRET: &str = "proxy-secret-for-tests-0123456789abcdef";

    fn vouched_by(raw: &str) -> TrustedProxies {
        TrustedProxies::parse(raw)
            .expect("proxies")
            .with_secret(ProxySecret::parse(SECRET).expect("secret"))
    }

    fn forwarded(values: &[&str]) -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert(PROXY_SECRET_HEADER, HeaderValue::from_static(SECRET));
        for value in values {
            headers.append(FORWARDED_FOR, HeaderValue::from_str(value).expect("header"));
        }
        headers
    }

    #[test]
    fn proxy_rules_accept_addresses_and_ranges() {
        let proxies =
            TrustedProxies::parse(" 10.0.0.0/8, 172.31.250.1 ,fd00::/8,").expect("proxies");
        assert!(proxies.trusts(ip("10.200.3.4")));
        assert!(proxies.trusts(ip("172.31.250.1")));
        assert!(!proxies.trusts(ip("172.31.250.2")));
        assert!(proxies.trusts(ip("fd12::1")));
        assert!(proxies.trusts(ip("::ffff:10.1.2.3")));
        assert!(proxies.trusts(ip("127.0.0.1")));
        assert!(proxies.trusts(ip("::1")));
        assert!(!proxies.trusts(ip("203.0.113.9")));
        assert!(!TrustedProxies::default().trusts(ip("192.168.1.10")));
        assert_eq!(
            ProxyRule::parse("10.1.2.3/8"),
            ProxyRule::parse("10.0.0.0/8")
        );
        assert!(ProxyRule::parse("0.0.0.0/0").is_some_and(|rule| rule.contains(ip("8.8.8.8"))));
        for invalid in [
            "10.0.0.0/33",
            "fd00::/129",
            "proxy.local",
            "10.0.0.0/x",
            "/8",
        ] {
            assert!(TrustedProxies::parse(invalid).is_err(), "{invalid}");
        }
        let too_many = vec!["10.0.0.1"; MAX_PROXY_RULES + 1].join(",");
        assert!(TrustedProxies::parse(&too_many).is_err());
    }

    #[test]
    fn forwarded_for_is_read_only_through_trusted_proxies() {
        let proxies = vouched_by("172.31.250.1");
        assert_eq!(proxies.client_ip(None, &HeaderMap::new()), None);
        assert_eq!(
            proxies.client_ip(Some(ip("203.0.113.7")), &forwarded(&["198.51.100.1"])),
            Some(ip("203.0.113.7"))
        );
        assert_eq!(
            proxies.client_ip(
                Some(ip("127.0.0.1")),
                &forwarded(&["198.51.100.1, 192.0.2.44"])
            ),
            Some(ip("192.0.2.44"))
        );
        assert_eq!(
            proxies.client_ip(
                Some(ip("172.31.250.1")),
                &forwarded(&["198.51.100.1", "192.0.2.44, 127.0.0.1"])
            ),
            Some(ip("192.0.2.44"))
        );
        assert_eq!(
            proxies.client_ip(Some(ip("::1")), &forwarded(&["[2001:db8::7]:443"])),
            Some(ip("2001:db8::7"))
        );
        assert_eq!(
            proxies.client_ip(Some(ip("127.0.0.1")), &forwarded(&["198.51.100.1:5000"])),
            Some(ip("198.51.100.1"))
        );
        assert_eq!(
            proxies.client_ip(Some(ip("127.0.0.1")), &forwarded(&["10.9.9.9, garbage"])),
            Some(ip("127.0.0.1"))
        );
        assert_eq!(
            proxies.client_ip(Some(ip("::ffff:127.0.0.1")), &HeaderMap::new()),
            Some(ip("127.0.0.1"))
        );
        let chain: Vec<String> = (0..40).map(|_| "127.0.0.1".to_string()).collect();
        assert_eq!(
            proxies.client_ip(Some(ip("127.0.0.1")), &forwarded(&[&chain.join(",")])),
            Some(ip("127.0.0.1"))
        );
    }

    #[test]
    fn https_is_trusted_only_from_a_proxy() {
        let proxies = vouched_by("");
        let mut headers = HeaderMap::new();
        headers.insert(PROXY_SECRET_HEADER, HeaderValue::from_static(SECRET));
        headers.insert(FORWARDED_PROTO, HeaderValue::from_static("HTTPS"));
        assert!(proxies.forwarded_https(Some(ip("127.0.0.1")), &headers));
        assert!(!proxies.forwarded_https(Some(ip("203.0.113.7")), &headers));
        assert!(!proxies.forwarded_https(None, &headers));
        headers.insert(FORWARDED_PROTO, HeaderValue::from_static("http"));
        assert!(!proxies.forwarded_https(Some(ip("127.0.0.1")), &headers));
        assert!(!proxies.forwarded_https(Some(ip("127.0.0.1")), &HeaderMap::new()));
        let mut without_secret = HeaderMap::new();
        without_secret.insert(FORWARDED_PROTO, HeaderValue::from_static("https"));
        assert!(!proxies.forwarded_https(Some(ip("127.0.0.1")), &without_secret));
        assert!(!TrustedProxies::default().forwarded_https(Some(ip("127.0.0.1")), &headers));
    }

    #[test]
    fn a_local_tcp_forwarder_cannot_choose_the_client_address() {
        let proxies = vouched_by("172.31.250.1");
        let spoofed = |secret: Option<&'static str>| {
            let mut headers = HeaderMap::new();
            headers.insert(FORWARDED_FOR, HeaderValue::from_static("198.51.100.77"));
            headers.insert(FORWARDED_PROTO, HeaderValue::from_static("https"));
            if let Some(secret) = secret {
                headers.insert(PROXY_SECRET_HEADER, HeaderValue::from_static(secret));
            }
            headers
        };
        for headers in [
            spoofed(None),
            spoofed(Some("proxy-secret-for-tests-0123456789abcdeX")),
            spoofed(Some("")),
        ] {
            assert_eq!(
                proxies.client_ip(Some(ip("127.0.0.1")), &headers),
                Some(ip("127.0.0.1"))
            );
            assert!(!proxies.forwarded_https(Some(ip("127.0.0.1")), &headers));
            assert!(proxies.secure_transport(Some(ip("127.0.0.1")), &headers));
            assert!(proxies.ignores_forwarding(Some(ip("127.0.0.1")), &headers));
            assert!(!proxies.secure_transport(Some(ip("172.31.250.1")), &headers));
        }
        let genuine = spoofed(Some(SECRET));
        assert_eq!(
            proxies.client_ip(Some(ip("127.0.0.1")), &genuine),
            Some(ip("198.51.100.77"))
        );
        assert!(!proxies.ignores_forwarding(Some(ip("127.0.0.1")), &genuine));
        assert_eq!(
            proxies.client_ip(Some(ip("203.0.113.5")), &genuine),
            Some(ip("203.0.113.5"))
        );
        let unset = TrustedProxies::parse("172.31.250.1").expect("proxies");
        assert_eq!(
            unset.client_ip(Some(ip("127.0.0.1")), &genuine),
            Some(ip("127.0.0.1"))
        );
        assert!(!unset.has_secret() && proxies.has_secret());
    }

    #[test]
    fn the_proxy_secret_is_long_printable_and_never_printed() {
        assert_eq!(ProxySecret::parse("  ").expect("unset"), None);
        assert!(ProxySecret::parse("short").is_err());
        assert!(ProxySecret::parse(&format!("{}\u{e9}", "a".repeat(40))).is_err());
        assert!(ProxySecret::parse(&"a".repeat(PROXY_SECRET_MAX_BYTES + 1)).is_err());
        let secret = ProxySecret::parse(SECRET).expect("parsed").expect("set");
        assert!(!format!("{secret:?}").contains(SECRET));
        assert!(!format!("{:?}", vouched_by("")).contains(SECRET));
    }

    #[test]
    fn clear_http_is_served_only_to_this_host_or_through_a_proxy_that_forwarded_https() {
        let proxies = vouched_by("172.31.250.1");
        let https = |forwarded_for: Option<&str>| {
            let mut headers = HeaderMap::new();
            headers.insert(PROXY_SECRET_HEADER, HeaderValue::from_static(SECRET));
            headers.insert(FORWARDED_PROTO, HeaderValue::from_static("https"));
            if let Some(chain) = forwarded_for {
                headers.insert(FORWARDED_FOR, HeaderValue::from_str(chain).expect("header"));
            }
            headers
        };
        let plain = |forwarded_for: &str| forwarded(&[forwarded_for]);
        assert!(proxies.secure_transport(Some(ip("127.0.0.1")), &HeaderMap::new()));
        assert!(proxies.secure_transport(Some(ip("::1")), &HeaderMap::new()));
        assert!(proxies.secure_transport(Some(ip("::ffff:127.0.0.1")), &HeaderMap::new()));
        assert!(proxies.secure_transport(Some(ip("127.0.0.1")), &https(Some("203.0.113.9"))));
        assert!(proxies.secure_transport(Some(ip("172.31.250.1")), &https(Some("198.51.100.4"))));
        assert!(!proxies.secure_transport(Some(ip("127.0.0.1")), &plain("203.0.113.9")));
        assert!(!proxies.secure_transport(Some(ip("172.31.250.1")), &HeaderMap::new()));
        assert!(!proxies.secure_transport(Some(ip("192.168.1.20")), &HeaderMap::new()));
        assert!(!proxies.secure_transport(Some(ip("192.168.1.20")), &https(Some("127.0.0.1"))));
        assert!(!proxies.secure_transport(Some(ip("100.64.0.7")), &https(None)));
        assert!(!proxies.secure_transport(None, &https(None)));
        assert!(!proxies.is_loopback_only());
        assert!(TrustedProxies::default().is_loopback_only());
    }

    #[test]
    fn session_addresses_are_approximate() {
        assert_eq!(approximate(ip("203.0.113.77")), "203.0.113.0/24");
        assert_eq!(approximate(ip("::ffff:198.51.100.200")), "198.51.100.0/24");
        assert_eq!(
            approximate(ip("2001:db8:1234:5678::9")),
            "2001:db8:1234::/48"
        );
        assert_eq!(approximate(ip("127.0.0.1")), "127.0.0.0/24");
    }
}
