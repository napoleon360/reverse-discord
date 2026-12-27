use rand::RngCore;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpStream, UdpSocket};

pub const RESOLVER_VAR: &str = "RCORD_DNS_RESOLVER";
pub const DNS_TIMEOUT: Duration = Duration::from_secs(3);
pub const TYPE_A: u16 = 1;
pub const TYPE_TXT: u16 = 16;
pub const TYPE_AAAA: u16 = 28;
const TYPE_OPT: u16 = 41;
const CLASS_IN: u16 = 1;
const UDP_PAYLOAD: u16 = 4096;
const TCP_MAX_BYTES: usize = 16 * 1024;
const NAME_MAX_BYTES: usize = 255;
const LABEL_MAX_BYTES: usize = 63;
const RESOLV_CONF: &str = "/etc/resolv.conf";
const DNS_PORT: u16 = 53;

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum DnsError {
    #[error("no DNS resolver is configured")]
    NoResolver,
    #[error("the name cannot be queried")]
    Name,
    #[error("the DNS resolver did not answer in time")]
    Timeout,
    #[error("the DNS answer is malformed")]
    Malformed,
    #[error("the DNS resolver failed with code {0}")]
    Failed(u8),
    #[error("the DNS exchange failed")]
    Transport,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Record {
    Text(String),
    Address(IpAddr),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Answer {
    pub truncated: bool,
    pub records: Vec<Record>,
}

#[derive(Clone, Debug)]
pub struct Resolver {
    server: Option<SocketAddr>,
    timeout: Duration,
}

impl Default for Resolver {
    fn default() -> Self {
        Self::new(system_resolver())
    }
}

pub fn parse_server(raw: &str) -> Option<SocketAddr> {
    let text = raw.trim();
    if let Ok(address) = text.parse::<SocketAddr>() {
        return Some(address);
    }
    text.trim_start_matches('[')
        .trim_end_matches(']')
        .parse::<IpAddr>()
        .ok()
        .map(|ip| SocketAddr::new(ip, DNS_PORT))
}

pub fn nameserver_in(conf: &str) -> Option<SocketAddr> {
    conf.lines()
        .map(str::trim)
        .filter(|line| !line.starts_with('#') && !line.starts_with(';'))
        .filter_map(|line| line.strip_prefix("nameserver"))
        .filter_map(|rest| {
            rest.split_whitespace()
                .next()
                .and_then(|value| value.split('%').next())
        })
        .find_map(parse_server)
}

fn system_resolver() -> Option<SocketAddr> {
    std::fs::read_to_string(RESOLV_CONF)
        .ok()
        .and_then(|conf| nameserver_in(&conf))
}

impl Resolver {
    pub fn new(server: Option<SocketAddr>) -> Self {
        Self {
            server,
            timeout: DNS_TIMEOUT,
        }
    }

    pub fn from_env() -> anyhow::Result<Self> {
        let raw = std::env::var(RESOLVER_VAR).unwrap_or_default();
        if raw.trim().is_empty() {
            return Ok(Self::default());
        }
        let server = parse_server(&raw).ok_or_else(|| {
            anyhow::anyhow!("{RESOLVER_VAR} must be an IP address, optionally with a port")
        })?;
        Ok(Self::new(Some(server)))
    }

    pub fn server(&self) -> Option<SocketAddr> {
        self.server
    }

    pub async fn txt(&self, name: &str) -> Result<Vec<String>, DnsError> {
        Ok(self
            .query(name, TYPE_TXT)
            .await?
            .into_iter()
            .filter_map(|record| match record {
                Record::Text(text) => Some(text),
                Record::Address(_) => None,
            })
            .collect())
    }

    pub async fn addresses(&self, name: &str) -> Result<Vec<IpAddr>, DnsError> {
        let mut found = Vec::new();
        for kind in [TYPE_A, TYPE_AAAA] {
            for record in self.query(name, kind).await? {
                if let Record::Address(address) = record {
                    if !found.contains(&address) {
                        found.push(address);
                    }
                }
            }
        }
        Ok(found)
    }

    async fn query(&self, name: &str, kind: u16) -> Result<Vec<Record>, DnsError> {
        let server = self.server.ok_or(DnsError::NoResolver)?;
        let id = (rand::thread_rng().next_u32() & 0xffff) as u16;
        let packet = encode_query(id, name, kind).ok_or(DnsError::Name)?;
        if kind == TYPE_TXT {
            let proof = exchange_tcp(server, &packet, id, name, kind);
            match tokio::time::timeout(self.timeout / 2, proof).await {
                Ok(Ok(answer)) => return Ok(answer.records),
                Ok(Err(failed @ DnsError::Failed(_))) => return Err(failed),
                Ok(Err(_)) | Err(_) => {}
            }
        }
        let answer =
            tokio::time::timeout(self.timeout, exchange_udp(server, &packet, id, name, kind))
                .await
                .map_err(|_| DnsError::Timeout)??;
        if !answer.truncated {
            return Ok(answer.records);
        }
        let answer =
            tokio::time::timeout(self.timeout, exchange_tcp(server, &packet, id, name, kind))
                .await
                .map_err(|_| DnsError::Timeout)??;
        Ok(answer.records)
    }
}

async fn exchange_udp(
    server: SocketAddr,
    packet: &[u8],
    id: u16,
    name: &str,
    kind: u16,
) -> Result<Answer, DnsError> {
    let local: SocketAddr = if server.is_ipv4() {
        SocketAddr::from((Ipv4Addr::UNSPECIFIED, 0))
    } else {
        SocketAddr::from((Ipv6Addr::UNSPECIFIED, 0))
    };
    let socket = UdpSocket::bind(local)
        .await
        .map_err(|_| DnsError::Transport)?;
    socket
        .connect(server)
        .await
        .map_err(|_| DnsError::Transport)?;
    socket.send(packet).await.map_err(|_| DnsError::Transport)?;
    let mut buffer = vec![0u8; usize::from(UDP_PAYLOAD)];
    loop {
        let read = socket
            .recv(&mut buffer)
            .await
            .map_err(|_| DnsError::Transport)?;
        match parse_answer(&buffer[..read], id, name, kind) {
            Err(DnsError::Malformed) => continue,
            other => return other,
        }
    }
}

async fn exchange_tcp(
    server: SocketAddr,
    packet: &[u8],
    id: u16,
    name: &str,
    kind: u16,
) -> Result<Answer, DnsError> {
    let mut stream = TcpStream::connect(server)
        .await
        .map_err(|_| DnsError::Transport)?;
    let length = u16::try_from(packet.len()).map_err(|_| DnsError::Name)?;
    let mut framed = length.to_be_bytes().to_vec();
    framed.extend_from_slice(packet);
    stream
        .write_all(&framed)
        .await
        .map_err(|_| DnsError::Transport)?;
    let mut prefix = [0u8; 2];
    stream
        .read_exact(&mut prefix)
        .await
        .map_err(|_| DnsError::Transport)?;
    let size = usize::from(u16::from_be_bytes(prefix));
    if size > TCP_MAX_BYTES {
        return Err(DnsError::Malformed);
    }
    let mut body = vec![0u8; size];
    stream
        .read_exact(&mut body)
        .await
        .map_err(|_| DnsError::Transport)?;
    parse_answer(&body, id, name, kind)
}

fn labels_of(name: &str) -> Option<Vec<&str>> {
    let trimmed = name.trim_end_matches('.');
    if trimmed.is_empty() || trimmed.len() > NAME_MAX_BYTES - 2 {
        return None;
    }
    let labels: Vec<&str> = trimmed.split('.').collect();
    labels
        .iter()
        .all(|label| {
            !label.is_empty()
                && label.len() <= LABEL_MAX_BYTES
                && label
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
        })
        .then_some(labels)
}

pub fn encode_query(id: u16, name: &str, kind: u16) -> Option<Vec<u8>> {
    let labels = labels_of(name)?;
    let mut packet = Vec::with_capacity(32 + name.len());
    packet.extend_from_slice(&id.to_be_bytes());
    packet.extend_from_slice(&0x0100u16.to_be_bytes());
    packet.extend_from_slice(&1u16.to_be_bytes());
    packet.extend_from_slice(&0u16.to_be_bytes());
    packet.extend_from_slice(&0u16.to_be_bytes());
    packet.extend_from_slice(&1u16.to_be_bytes());
    for label in labels {
        packet.push(label.len() as u8);
        packet.extend_from_slice(label.to_ascii_lowercase().as_bytes());
    }
    packet.push(0);
    packet.extend_from_slice(&kind.to_be_bytes());
    packet.extend_from_slice(&CLASS_IN.to_be_bytes());
    packet.push(0);
    packet.extend_from_slice(&TYPE_OPT.to_be_bytes());
    packet.extend_from_slice(&UDP_PAYLOAD.to_be_bytes());
    packet.extend_from_slice(&0u32.to_be_bytes());
    packet.extend_from_slice(&0u16.to_be_bytes());
    Some(packet)
}

fn read_u16(packet: &[u8], at: usize) -> Result<u16, DnsError> {
    packet
        .get(at..at + 2)
        .map(|bytes| u16::from_be_bytes([bytes[0], bytes[1]]))
        .ok_or(DnsError::Malformed)
}

fn skip_name(packet: &[u8], mut at: usize) -> Result<usize, DnsError> {
    for _ in 0..128 {
        let length = *packet.get(at).ok_or(DnsError::Malformed)?;
        if length == 0 {
            return Ok(at + 1);
        }
        if length & 0xc0 == 0xc0 {
            packet.get(at + 1).ok_or(DnsError::Malformed)?;
            return Ok(at + 2);
        }
        if length & 0xc0 != 0 {
            return Err(DnsError::Malformed);
        }
        at += 1 + usize::from(length);
    }
    Err(DnsError::Malformed)
}

fn read_question_name(packet: &[u8], mut at: usize) -> Result<(String, usize), DnsError> {
    let mut labels: Vec<String> = Vec::new();
    for _ in 0..128 {
        let length = usize::from(*packet.get(at).ok_or(DnsError::Malformed)?);
        if length == 0 {
            return Ok((labels.join("."), at + 1));
        }
        if length > LABEL_MAX_BYTES {
            return Err(DnsError::Malformed);
        }
        let label = packet
            .get(at + 1..at + 1 + length)
            .ok_or(DnsError::Malformed)?;
        labels.push(String::from_utf8_lossy(label).to_ascii_lowercase());
        at += 1 + length;
    }
    Err(DnsError::Malformed)
}

fn text_of(data: &[u8]) -> Result<String, DnsError> {
    let mut joined: Vec<u8> = Vec::with_capacity(data.len());
    let mut at = 0;
    while at < data.len() {
        let length = usize::from(data[at]);
        let chunk = data
            .get(at + 1..at + 1 + length)
            .ok_or(DnsError::Malformed)?;
        joined.extend_from_slice(chunk);
        at += 1 + length;
    }
    Ok(String::from_utf8_lossy(&joined).into_owned())
}

pub fn parse_answer(packet: &[u8], id: u16, name: &str, kind: u16) -> Result<Answer, DnsError> {
    if read_u16(packet, 0)? != id {
        return Err(DnsError::Malformed);
    }
    let flags = read_u16(packet, 2)?;
    if flags & 0x8000 == 0 {
        return Err(DnsError::Malformed);
    }
    let questions = read_u16(packet, 4)?;
    let answers = read_u16(packet, 6)?;
    if questions != 1 {
        return Err(DnsError::Malformed);
    }
    let (asked, after) = read_question_name(packet, 12)?;
    let expected = name.trim_end_matches('.').to_ascii_lowercase();
    if asked != expected
        || read_u16(packet, after)? != kind
        || read_u16(packet, after + 2)? != CLASS_IN
    {
        return Err(DnsError::Malformed);
    }
    let truncated = flags & 0x0200 != 0;
    let code = (flags & 0x000f) as u8;
    if code == 3 {
        return Ok(Answer {
            truncated: false,
            records: Vec::new(),
        });
    }
    if code != 0 {
        return Err(DnsError::Failed(code));
    }
    let mut at = after + 4;
    let mut records = Vec::new();
    for _ in 0..answers {
        at = skip_name(packet, at)?;
        let record_kind = read_u16(packet, at)?;
        let class = read_u16(packet, at + 2)?;
        let length = usize::from(read_u16(packet, at + 8)?);
        let data = packet
            .get(at + 10..at + 10 + length)
            .ok_or(DnsError::Malformed)?;
        at += 10 + length;
        if class != CLASS_IN || record_kind != kind {
            continue;
        }
        match record_kind {
            TYPE_TXT => records.push(Record::Text(text_of(data)?)),
            TYPE_A => {
                let octets: [u8; 4] = data.try_into().map_err(|_| DnsError::Malformed)?;
                records.push(Record::Address(IpAddr::V4(Ipv4Addr::from(octets))));
            }
            TYPE_AAAA => {
                let octets: [u8; 16] = data.try_into().map_err(|_| DnsError::Malformed)?;
                records.push(Record::Address(IpAddr::V6(Ipv6Addr::from(octets))));
            }
            _ => {}
        }
    }
    Ok(Answer { truncated, records })
}

pub fn encode_answer(
    query: &[u8],
    records: &[Record],
    code: u8,
    truncated: bool,
) -> Option<Vec<u8>> {
    let id = read_u16(query, 0).ok()?;
    let (_, after) = read_question_name(query, 12).ok()?;
    let question = query.get(12..after + 4)?;
    let mut flags: u16 = 0x8180 | u16::from(code & 0x0f);
    if truncated {
        flags |= 0x0200;
    }
    let mut packet = Vec::with_capacity(64);
    packet.extend_from_slice(&id.to_be_bytes());
    packet.extend_from_slice(&flags.to_be_bytes());
    packet.extend_from_slice(&1u16.to_be_bytes());
    packet.extend_from_slice(&u16::try_from(records.len()).ok()?.to_be_bytes());
    packet.extend_from_slice(&0u16.to_be_bytes());
    packet.extend_from_slice(&0u16.to_be_bytes());
    packet.extend_from_slice(question);
    for record in records {
        packet.extend_from_slice(&0xc00cu16.to_be_bytes());
        let (kind, data) = match record {
            Record::Text(text) => {
                let mut data = Vec::new();
                for chunk in text.as_bytes().chunks(255) {
                    data.push(chunk.len() as u8);
                    data.extend_from_slice(chunk);
                }
                (TYPE_TXT, data)
            }
            Record::Address(IpAddr::V4(address)) => (TYPE_A, address.octets().to_vec()),
            Record::Address(IpAddr::V6(address)) => (TYPE_AAAA, address.octets().to_vec()),
        };
        packet.extend_from_slice(&kind.to_be_bytes());
        packet.extend_from_slice(&CLASS_IN.to_be_bytes());
        packet.extend_from_slice(&60u32.to_be_bytes());
        packet.extend_from_slice(&u16::try_from(data.len()).ok()?.to_be_bytes());
        packet.extend_from_slice(&data);
    }
    Some(packet)
}

pub fn question_of(query: &[u8]) -> Option<(String, u16)> {
    let (name, after) = read_question_name(query, 12).ok()?;
    let kind = read_u16(query, after).ok()?;
    Some((name, kind))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queries_and_answers_round_trip_with_compression() {
        let query = encode_query(0x1234, "_rcord.Alice.dev.", TYPE_TXT).expect("query");
        assert_eq!(
            question_of(&query),
            Some(("_rcord.alice.dev".into(), TYPE_TXT))
        );
        let long = "x".repeat(300);
        let answer = encode_answer(
            &query,
            &[
                Record::Text("rcord-verification=abc".into()),
                Record::Text(long.clone()),
            ],
            0,
            false,
        )
        .expect("answer");
        let parsed = parse_answer(&answer, 0x1234, "_rcord.alice.dev", TYPE_TXT).expect("parsed");
        assert!(!parsed.truncated);
        assert_eq!(
            parsed.records,
            vec![
                Record::Text("rcord-verification=abc".into()),
                Record::Text(long)
            ]
        );
        assert_eq!(
            parse_answer(&answer, 0x9999, "_rcord.alice.dev", TYPE_TXT),
            Err(DnsError::Malformed),
            "another transaction id is ignored"
        );
        assert_eq!(
            parse_answer(&answer, 0x1234, "_rcord.bob.dev", TYPE_TXT),
            Err(DnsError::Malformed),
            "an answer for another name is ignored"
        );
    }

    #[test]
    fn addresses_missing_names_and_failures_are_told_apart() {
        let query = encode_query(7, "alice.dev", TYPE_A).expect("query");
        let answer = encode_answer(
            &query,
            &[
                Record::Address("203.0.113.9".parse().expect("ip")),
                Record::Address("2001:db8::1".parse().expect("ip")),
            ],
            0,
            false,
        )
        .expect("answer");
        assert_eq!(
            parse_answer(&answer, 7, "alice.dev", TYPE_A)
                .expect("parsed")
                .records,
            vec![Record::Address("203.0.113.9".parse().expect("ip"))]
        );
        let missing = encode_answer(&query, &[], 3, false).expect("nxdomain");
        assert_eq!(
            parse_answer(&missing, 7, "alice.dev", TYPE_A)
                .expect("parsed")
                .records,
            Vec::new()
        );
        let failed = encode_answer(&query, &[], 2, false).expect("servfail");
        assert_eq!(
            parse_answer(&failed, 7, "alice.dev", TYPE_A),
            Err(DnsError::Failed(2))
        );
        let cut = encode_answer(&query, &[], 0, true).expect("truncated");
        assert!(
            parse_answer(&cut, 7, "alice.dev", TYPE_A)
                .expect("tc")
                .truncated
        );
        assert_eq!(
            parse_answer(&answer[..answer.len() - 3], 7, "alice.dev", TYPE_A),
            Err(DnsError::Malformed)
        );
        assert_eq!(encode_query(1, "bad name.dev", TYPE_A), None);
        assert_eq!(encode_query(1, &"a".repeat(64), TYPE_A), None);
    }

    #[test]
    fn resolvers_are_read_from_the_environment_or_resolv_conf() {
        assert_eq!(
            parse_server("192.0.2.53"),
            Some("192.0.2.53:53".parse().expect("addr"))
        );
        assert_eq!(
            parse_server("127.0.0.1:5353"),
            Some("127.0.0.1:5353".parse().expect("addr"))
        );
        assert_eq!(
            parse_server("[2001:db8::53]:5300"),
            Some("[2001:db8::53]:5300".parse().expect("addr"))
        );
        assert_eq!(parse_server("dns.example.org"), None);
        assert_eq!(
            nameserver_in("# local\nsearch lan\nnameserver fe80::1%eth0\nnameserver 127.0.0.53\n"),
            Some("[fe80::1]:53".parse().expect("addr"))
        );
        assert_eq!(nameserver_in("search lan\n"), None);
    }

    struct Told {
        text: &'static str,
        address: &'static str,
        truncated: bool,
    }

    fn told(query: &[u8], reply: &Told) -> Option<Vec<u8>> {
        let record = match question_of(query)?.1 {
            TYPE_TXT => Record::Text(reply.text.into()),
            _ => Record::Address(reply.address.parse().ok()?),
        };
        let records = [record];
        let kept = if reply.truncated { &[] } else { &records[..] };
        encode_answer(query, kept, 0, reply.truncated)
    }

    async fn answer_one(stream: &mut TcpStream, reply: &Told) -> Option<()> {
        let mut prefix = [0u8; 2];
        stream.read_exact(&mut prefix).await.ok()?;
        let mut query = vec![0u8; usize::from(u16::from_be_bytes(prefix))];
        stream.read_exact(&mut query).await.ok()?;
        let reply = told(&query, reply)?;
        let mut framed = (reply.len() as u16).to_be_bytes().to_vec();
        framed.extend_from_slice(&reply);
        stream.write_all(&framed).await.ok()
    }

    async fn resolver_telling(datagram: Told, connection: Option<Told>) -> Resolver {
        let udp = UdpSocket::bind("127.0.0.1:0").await.expect("udp");
        let address = udp.local_addr().expect("addr");
        if let Some(reply) = connection {
            let tcp = tokio::net::TcpListener::bind(address).await.expect("tcp");
            tokio::spawn(async move {
                while let Ok((mut stream, _)) = tcp.accept().await {
                    let _ = answer_one(&mut stream, &reply).await;
                }
            });
        }
        tokio::spawn(async move {
            let mut buffer = [0u8; 512];
            while let Ok((read, peer)) = udp.recv_from(&mut buffer).await {
                if let Some(reply) = told(&buffer[..read], &datagram) {
                    let _ = udp.send_to(&reply, peer).await;
                }
            }
        });
        Resolver::new(Some(address))
    }

    const DATAGRAM: Told = Told {
        text: "rcord-verification=datagram",
        address: "203.0.113.1",
        truncated: false,
    };
    const CONNECTION: Told = Told {
        text: "rcord-verification=connection",
        address: "203.0.113.2",
        truncated: false,
    };

    #[tokio::test]
    async fn a_real_socket_exchange_falls_back_to_tcp_when_truncated() {
        let cut = Told {
            truncated: true,
            ..DATAGRAM
        };
        let resolver = resolver_telling(cut, Some(CONNECTION)).await;
        assert_eq!(
            resolver.query("alice.dev", TYPE_A).await,
            Ok(vec![Record::Address("203.0.113.2".parse().expect("ip"))])
        );
        assert_eq!(
            Resolver::new(None).txt("_rcord.alice.dev").await,
            Err(DnsError::NoResolver)
        );
    }

    #[tokio::test]
    async fn the_proof_of_a_domain_is_read_over_a_connection_whenever_the_resolver_takes_one() {
        let resolver = resolver_telling(DATAGRAM, Some(CONNECTION)).await;
        assert_eq!(
            resolver.txt("_rcord.alice.dev").await,
            Ok(vec![CONNECTION.text.to_string()]),
            "a forged datagram is never read"
        );
        assert_eq!(
            resolver.query("alice.dev", TYPE_A).await,
            Ok(vec![Record::Address("203.0.113.1".parse().expect("ip"))])
        );
        let resolver = resolver_telling(DATAGRAM, None).await;
        assert_eq!(
            resolver.txt("_rcord.alice.dev").await,
            Ok(vec![DATAGRAM.text.to_string()]),
            "a resolver that takes no connection still answers"
        );
    }
}
