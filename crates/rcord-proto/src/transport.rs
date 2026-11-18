use thiserror::Error;

pub const CLEAR_TEXT_HOSTS: [&str; 2] = ["localhost", "127.0.0.1"];
const AUTHORITY_MAX_CHARS: usize = 255;

#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum InsecureUrl {
    #[error("{0:?} is not an http(s) or ws(s) address")]
    Unsupported(String),
    #[error("{0:?} names no usable host")]
    Malformed(String),
    #[error("{0:?} is not encrypted: use https:// (http:// is only accepted for localhost and 127.0.0.1)")]
    ClearText(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Http,
    Socket,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SecureUrl {
    pub encrypted: bool,
    pub kind: Kind,
    pub host: String,
    pub base: String,
}

fn host_of(authority: &str) -> Option<&str> {
    if let Some(rest) = authority.strip_prefix('[') {
        let end = rest.find(']')?;
        let after = &rest[end + 1..];
        if !after.is_empty() && !after.strip_prefix(':').is_some_and(valid_port) {
            return None;
        }
        return Some(&authority[..end + 2]);
    }
    match authority.rsplit_once(':') {
        Some((host, port)) => valid_port(port).then_some(host),
        None => Some(authority),
    }
}

fn valid_port(port: &str) -> bool {
    !port.is_empty() && port.parse::<u16>().is_ok_and(|port| port > 0)
}

fn valid_host(host: &str) -> bool {
    if host.starts_with('[') {
        return host.len() > 2
            && host[1..host.len() - 1]
                .chars()
                .all(|c| c.is_ascii_hexdigit() || matches!(c, ':' | '.'));
    }
    !host.is_empty()
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.'))
        && !host.starts_with(['.', '-'])
}

pub fn is_clear_text_host(host: &str) -> bool {
    CLEAR_TEXT_HOSTS
        .iter()
        .any(|allowed| allowed.eq_ignore_ascii_case(host))
}

pub fn parse_secure_url(raw: &str) -> Result<SecureUrl, InsecureUrl> {
    let trimmed = raw.trim();
    let (scheme, rest) = trimmed
        .split_once("://")
        .ok_or_else(|| InsecureUrl::Unsupported(trimmed.to_string()))?;
    let (encrypted, kind) = match scheme.to_ascii_lowercase().as_str() {
        "https" => (true, Kind::Http),
        "http" => (false, Kind::Http),
        "wss" => (true, Kind::Socket),
        "ws" => (false, Kind::Socket),
        _ => return Err(InsecureUrl::Unsupported(trimmed.to_string())),
    };
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..end];
    let malformed = || InsecureUrl::Malformed(trimmed.to_string());
    if authority.is_empty()
        || authority.len() > AUTHORITY_MAX_CHARS
        || authority.contains(['@', '\\', ' '])
    {
        return Err(malformed());
    }
    let host = host_of(authority)
        .filter(|host| valid_host(host))
        .ok_or_else(malformed)?;
    if !encrypted && !is_clear_text_host(host) {
        return Err(InsecureUrl::ClearText(trimmed.to_string()));
    }
    Ok(SecureUrl {
        encrypted,
        kind,
        host: host.to_ascii_lowercase(),
        base: trimmed.trim_end_matches('/').to_string(),
    })
}

pub fn require_secure_base(raw: &str) -> Result<String, InsecureUrl> {
    let parsed = parse_secure_url(raw)?;
    if parsed.kind != Kind::Http {
        return Err(InsecureUrl::Unsupported(raw.trim().to_string()));
    }
    Ok(parsed.base)
}

pub fn require_secure_socket(raw: &str) -> Result<String, InsecureUrl> {
    let parsed = parse_secure_url(raw)?;
    if parsed.kind != Kind::Socket {
        return Err(InsecureUrl::Unsupported(raw.trim().to_string()));
    }
    Ok(parsed.base)
}

pub fn socket_url(base: &str, path: &str) -> Result<String, InsecureUrl> {
    let base = require_secure_base(base)?;
    let (scheme, rest) = base
        .split_once("://")
        .ok_or_else(|| InsecureUrl::Unsupported(base.clone()))?;
    let socket_scheme = if scheme.eq_ignore_ascii_case("https") {
        "wss"
    } else {
        "ws"
    };
    Ok(format!("{socket_scheme}://{rest}{path}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encrypted_addresses_are_accepted_everywhere() {
        for accepted in [
            "https://chat.example.org",
            "https://pi.tailnet.ts.net/",
            "HTTPS://Pi.Tailnet.ts.net:8443",
            "https://100.64.0.1",
            "https://[2001:db8::1]:443",
        ] {
            assert!(require_secure_base(accepted).is_ok(), "{accepted}");
        }
        assert_eq!(
            require_secure_base(" https://chat.example.org/// ").as_deref(),
            Ok("https://chat.example.org")
        );
        assert!(require_secure_socket("wss://chat.example.org/gateway").is_ok());
    }

    #[test]
    fn clear_text_is_only_accepted_for_localhost_and_127_0_0_1() {
        for accepted in [
            "http://localhost:8080",
            "http://LOCALHOST",
            "http://127.0.0.1:8080/",
            "http://127.0.0.1",
        ] {
            assert!(require_secure_base(accepted).is_ok(), "{accepted}");
        }
        assert!(require_secure_socket("ws://127.0.0.1:8080/gateway").is_ok());
        for refused in [
            "http://100.64.0.1:8080",
            "http://192.168.1.20:8080",
            "http://chat.example.org",
            "http://pi.tailnet.ts.net",
            "http://[::1]:8080",
            "http://127.0.0.2:8080",
            "http://localhost.evil.example",
            "http://127.0.0.1.evil.example",
        ] {
            assert!(
                matches!(require_secure_base(refused), Err(InsecureUrl::ClearText(_))),
                "{refused}"
            );
        }
        assert!(matches!(
            require_secure_socket("ws://chat.example.org/gateway"),
            Err(InsecureUrl::ClearText(_))
        ));
    }

    #[test]
    fn credentials_odd_schemes_and_broken_hosts_are_refused() {
        for refused in [
            "http://127.0.0.1:8080@evil.example",
            "https://user:pass@chat.example.org",
            "ftp://chat.example.org",
            "chat.example.org",
            "https://",
            "https:///nohost",
            "https://bad host",
            "https://chat.example.org:99999",
            "https://chat.example.org:0",
            "https://[::1",
            "https://.example.org",
            "javascript://127.0.0.1",
        ] {
            assert!(require_secure_base(refused).is_err(), "{refused}");
        }
        assert!(matches!(
            require_secure_base("wss://chat.example.org"),
            Err(InsecureUrl::Unsupported(_))
        ));
    }

    #[test]
    fn sockets_follow_the_scheme_of_their_base() {
        assert_eq!(
            socket_url("https://chat.example.org/", "/gateway").as_deref(),
            Ok("wss://chat.example.org/gateway")
        );
        assert_eq!(
            socket_url("http://127.0.0.1:8080", "/gateway").as_deref(),
            Ok("ws://127.0.0.1:8080/gateway")
        );
        assert!(socket_url("http://pi.lan:8080", "/gateway").is_err());
    }
}
