use axum::http::HeaderMap;
use std::net::{IpAddr, SocketAddr};

pub const FORWARDED_FOR: &str = "x-forwarded-for";
pub const FORWARDED_PROTO: &str = "x-forwarded-proto";
const MAX_FORWARDED_HOPS: usize = 16;
const MAX_PROXY_RULES: usize = 64;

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
        Ok(Self { rules })
    }

    pub fn trusts(&self, ip: IpAddr) -> bool {
        let ip = ip.to_canonical();
        ip.is_loopback() || self.rules.iter().any(|rule| rule.contains(ip))
    }

    pub fn client_ip(&self, peer: Option<IpAddr>, headers: &HeaderMap) -> Option<IpAddr> {
        let peer = peer?.to_canonical();
        if !self.trusts(peer) {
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
        let trusted = peer.is_some_and(|peer| self.trusts(peer));
        trusted
            && headers
                .get(FORWARDED_PROTO)
                .and_then(|value| value.to_str().ok())
                .and_then(|value| value.split(',').next())
                .is_some_and(|scheme| scheme.trim().eq_ignore_ascii_case("https"))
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

    fn forwarded(values: &[&str]) -> HeaderMap {
        let mut headers = HeaderMap::new();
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
        let proxies = TrustedProxies::parse("172.31.250.1").expect("proxies");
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
        let proxies = TrustedProxies::default();
        let mut headers = HeaderMap::new();
        headers.insert(FORWARDED_PROTO, HeaderValue::from_static("HTTPS"));
        assert!(proxies.forwarded_https(Some(ip("127.0.0.1")), &headers));
        assert!(!proxies.forwarded_https(Some(ip("203.0.113.7")), &headers));
        assert!(!proxies.forwarded_https(None, &headers));
        headers.insert(FORWARDED_PROTO, HeaderValue::from_static("http"));
        assert!(!proxies.forwarded_https(Some(ip("127.0.0.1")), &headers));
        assert!(!proxies.forwarded_https(Some(ip("127.0.0.1")), &HeaderMap::new()));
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
