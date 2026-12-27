use crate::engine::Engine;
use rcord_common::config::env_or;
use rcord_common::time::unix_now_ms;
use rcord_proto::bot_voice::BOT_VOICE_PACKET_MAX_BYTES;
use rcord_proto::voice::{
    SfuCommand, SfuEnvelope, SfuFeedOpen, SfuLimits, SfuReply, SFU_CONTROL_MAX_BYTES,
    SFU_CONTROL_SKEW_SECS,
};
use std::collections::HashMap;
use std::io::ErrorKind;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket as StdUdpSocket};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream, UdpSocket};
use tokio::sync::{mpsc, oneshot};
use tracing::{debug, info, warn};

pub const MAX_DATAGRAM: usize = 2048;
const RECEIVE_BUFFER: usize = 65_535;
const CONTROL_QUEUE: usize = 256;
const CONTROL_READ_TIMEOUT: Duration = Duration::from_secs(10);
const ACCEPT_BACKOFF: Duration = Duration::from_millis(100);
const ROUTE_PROBE: SocketAddr = SocketAddr::new(IpAddr::V4(Ipv4Addr::new(192, 0, 2, 1)), 9);
const LOAD_LOG_INTERVAL: Duration = Duration::from_secs(60);
const FEED_QUEUE: usize = 512;
pub const FEED_IDLE_READ: Duration = Duration::from_secs(30);

pub struct Job {
    pub command: SfuCommand,
    pub reply: oneshot::Sender<SfuReply>,
}

pub enum FeedInput {
    Open {
        open: SfuFeedOpen,
        reply: oneshot::Sender<Result<u64, &'static str>>,
    },
    Frame {
        feed: u64,
        payload: Vec<u8>,
    },
    End {
        feed: u64,
    },
}

#[derive(Clone)]
struct Lanes {
    jobs: mpsc::Sender<Job>,
    feeds: mpsc::Sender<FeedInput>,
    heard: Arc<Heard>,
}

#[derive(Default)]
struct Heard(Mutex<HashMap<String, u64>>);

impl Heard {
    fn first_time(&self, order: &SfuEnvelope, now_secs: u64) -> bool {
        if order.once().is_none() {
            return true;
        }
        let mut heard = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        heard.retain(|_, at| at.saturating_add(2 * SFU_CONTROL_SKEW_SECS) >= now_secs);
        heard.insert(order.mac.clone(), order.at).is_none()
    }
}

#[derive(Clone, Debug)]
pub struct SfuConfig {
    pub bind: SocketAddr,
    pub control_bind: SocketAddr,
    pub candidate: SocketAddr,
    pub secret: String,
    pub limits: SfuLimits,
}

pub const LAYER_CAP_KBPS: std::ops::RangeInclusive<u32> = 100..=50_000;
pub const EGRESS_CAP_KBPS: std::ops::RangeInclusive<u32> = 500..=10_000_000;
pub const EGRESS_CAP_WARNING: &str = "RCORD_VOICE_EGRESS_MAX_KBPS is set: sharing the outgoing video rate between viewers is experimental and not recommended, because it has known defects: the quality some viewers receive can drop for no visible reason. Leave it empty or set it to 0 to turn this sharing off";

fn cap(
    name: &str,
    value: Option<&str>,
    range: std::ops::RangeInclusive<u32>,
) -> anyhow::Result<Option<u32>> {
    let Some(value) = value.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(None);
    };
    let kbps: u32 = value
        .parse()
        .map_err(|_| anyhow::anyhow!("{name} must be a whole number of kbit/s"))?;
    if kbps == 0 {
        return Ok(None);
    }
    if !range.contains(&kbps) {
        anyhow::bail!(
            "{name} must be 0 (no cap) or between {} and {} kbit/s",
            range.start(),
            range.end()
        );
    }
    Ok(Some(kbps))
}

pub fn parse_limits(layer: Option<&str>, egress: Option<&str>) -> anyhow::Result<SfuLimits> {
    Ok(SfuLimits {
        layer_kbps: cap("RCORD_VOICE_LAYER_MAX_KBPS", layer, LAYER_CAP_KBPS)?,
        egress_kbps: cap("RCORD_VOICE_EGRESS_MAX_KBPS", egress, EGRESS_CAP_KBPS)?,
    })
}

impl SfuConfig {
    pub fn from_env() -> anyhow::Result<Self> {
        let bind: SocketAddr = env_or("RCORD_VOICE_BIND", "0.0.0.0:50000").parse()?;
        let control_bind: SocketAddr =
            env_or("RCORD_VOICE_CONTROL_BIND", "127.0.0.1:50001").parse()?;
        let public_addr = std::env::var("RCORD_VOICE_PUBLIC_ADDR").ok();
        let public_host = std::env::var("RCORD_PUBLIC_HOST").ok();
        let public_port = std::env::var("RCORD_VOICE_PUBLIC_PORT")
            .ok()
            .and_then(|port| port.parse().ok());
        let candidate = candidate_address(
            bind,
            public_addr
                .as_deref()
                .filter(|value| !value.trim().is_empty()),
            public_host.as_deref(),
            public_port,
            primary_ip(),
        )?;
        Ok(Self {
            bind,
            control_bind,
            candidate,
            secret: env_or("RCORD_VOICE_TOKEN_SECRET", ""),
            limits: parse_limits(
                std::env::var("RCORD_VOICE_LAYER_MAX_KBPS").ok().as_deref(),
                std::env::var("RCORD_VOICE_EGRESS_MAX_KBPS").ok().as_deref(),
            )?,
        })
    }

    pub fn control_target(&self) -> SocketAddr {
        let ip = match self.control_bind.ip() {
            IpAddr::V4(ip) if ip.is_unspecified() => IpAddr::V4(Ipv4Addr::LOCALHOST),
            IpAddr::V6(ip) if ip.is_unspecified() => IpAddr::V6(std::net::Ipv6Addr::LOCALHOST),
            ip => ip,
        };
        SocketAddr::new(ip, self.control_bind.port())
    }
}

pub fn primary_ip() -> Option<IpAddr> {
    let probe = StdUdpSocket::bind(SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), 0)).ok()?;
    probe.connect(ROUTE_PROBE).ok()?;
    let ip = probe.local_addr().ok()?.ip();
    (!ip.is_unspecified()).then_some(ip)
}

pub fn candidate_address(
    bind: SocketAddr,
    public_addr: Option<&str>,
    public_host: Option<&str>,
    public_port: Option<u16>,
    primary: Option<IpAddr>,
) -> anyhow::Result<SocketAddr> {
    if let Some(public_addr) = public_addr {
        return Ok(public_addr.trim().parse()?);
    }
    let port = public_port.unwrap_or(bind.port());
    let advertised = public_host
        .and_then(|host| host.trim().parse::<IpAddr>().ok())
        .filter(|ip| !ip.is_loopback() && !ip.is_unspecified());
    if let Some(ip) = advertised {
        return Ok(SocketAddr::new(ip, port));
    }
    if !bind.ip().is_unspecified() {
        return Ok(SocketAddr::new(bind.ip(), port));
    }
    let ip = primary.unwrap_or(IpAddr::V4(Ipv4Addr::LOCALHOST));
    Ok(SocketAddr::new(ip, port))
}

pub async fn run(config: SfuConfig) -> anyhow::Result<()> {
    let socket = UdpSocket::bind(config.bind).await?;
    let listener = TcpListener::bind(config.control_bind).await?;
    if config.secret.is_empty() {
        warn!("RCORD_VOICE_TOKEN_SECRET is not set: every control request and voice offer is rejected");
    }
    if config.limits.egress_kbps.is_some() {
        warn!("{EGRESS_CAP_WARNING}");
    }
    info!(
        media = %config.bind,
        control = %config.control_bind,
        candidate = %config.candidate,
        layer_max_kbps = ?config.limits.layer_kbps,
        egress_max_kbps = ?config.limits.egress_kbps,
        "SFU bound"
    );
    let mut engine = Engine::new(config.secret.clone(), config.candidate);
    engine.set_limits(config.limits);
    serve(socket, listener, engine, config.secret).await
}

struct AbortOnDrop(tokio::task::JoinHandle<()>);

impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}

pub async fn serve(
    socket: UdpSocket,
    listener: TcpListener,
    mut engine: Engine,
    secret: String,
) -> anyhow::Result<()> {
    let (jobs_tx, mut jobs) = mpsc::channel::<Job>(CONTROL_QUEUE);
    let (feeds_tx, mut feeds) = mpsc::channel::<FeedInput>(FEED_QUEUE);
    let _control = AbortOnDrop(tokio::spawn(accept_control(
        listener,
        Arc::from(secret),
        Lanes {
            jobs: jobs_tx,
            feeds: feeds_tx,
            heard: Arc::default(),
        },
    )));
    let mut buf = vec![0u8; RECEIVE_BUFFER];
    let mut census = tokio::time::interval(LOAD_LOG_INTERVAL);
    loop {
        let deadline = tokio::time::Instant::from_std(engine.next_deadline(Instant::now()));
        tokio::select! {
            _ = census.tick() => {
                let load = engine.load();
                if !load.idle || load.participants > 0 {
                    info!(
                        participants = load.participants,
                        rooms = load.rooms,
                        audio_routes = load.audio_routes,
                        screen_routes = load.screen_routes,
                        camera_routes = load.camera_routes,
                        screen_audio_routes = load.screen_audio_routes,
                        "SFU load"
                    );
                }
            }
            received = socket.recv_from(&mut buf) => {
                let (len, from) = match received {
                    Ok(datagram) => datagram,
                    Err(failure) if failure.kind() == ErrorKind::ConnectionReset => continue,
                    Err(failure) => return Err(failure.into()),
                };
                let Some(datagram) = buf.get(..len).filter(|_| len <= MAX_DATAGRAM) else {
                    continue;
                };
                engine.receive(Instant::now(), from, datagram, &mut |destination, payload| {
                    let _ = socket.try_send_to(payload, destination);
                });
            }
            Some(job) = jobs.recv() => {
                let reply = engine.execute(job.command, Instant::now(), unix_now_ms(), &mut |destination, payload| {
                    let _ = socket.try_send_to(payload, destination);
                });
                let _ = job.reply.send(reply);
            }
            Some(input) = feeds.recv() => {
                match input {
                    FeedInput::Open { open, reply } => {
                        let opened = engine.open_feed(open.user_id, open.channel_id, open.mute, Instant::now());
                        let _ = reply.send(opened);
                    }
                    FeedInput::Frame { feed, payload } => {
                        engine.inject(feed, &payload, Instant::now(), &mut |destination, bytes| {
                            let _ = socket.try_send_to(bytes, destination);
                        });
                    }
                    FeedInput::End { feed } => {
                        engine.close_feed(feed);
                    }
                }
            }
            _ = tokio::time::sleep_until(deadline) => {
                let removed = engine.tick(Instant::now(), &mut |destination, payload| {
                    let _ = socket.try_send_to(payload, destination);
                });
                if removed > 0 {
                    debug!(removed, "closed silent or failed voice sessions");
                }
            }
        }
    }
}

async fn accept_control(listener: TcpListener, secret: Arc<str>, lanes: Lanes) {
    loop {
        match listener.accept().await {
            Ok((stream, _)) => {
                tokio::spawn(control_connection(stream, secret.clone(), lanes.clone()));
            }
            Err(failure) => {
                warn!(%failure, "control listener accept failed");
                tokio::time::sleep(ACCEPT_BACKOFF).await;
            }
        }
    }
}

fn refusal(reason: &str) -> SfuReply {
    SfuReply::Error {
        reason: reason.to_owned(),
    }
}

async fn dispatch(jobs: &mpsc::Sender<Job>, command: SfuCommand) -> SfuReply {
    let (reply, answer) = oneshot::channel();
    if jobs.send(Job { command, reply }).await.is_err() {
        return refusal("unavailable");
    }
    answer.await.unwrap_or_else(|_| refusal("unavailable"))
}

async fn seal_and_send(
    write: &mut tokio::net::tcp::WriteHalf<'_>,
    secret: &str,
    request: &SfuEnvelope,
    reply: &SfuReply,
) -> bool {
    let sealed = SfuEnvelope::seal_reply(secret, request, unix_now_ms() / 1000, reply);
    let mut encoded = serde_json::to_vec(&sealed).unwrap_or_default();
    encoded.push(b'\n');
    write.write_all(&encoded).await.is_ok()
}

async fn feed_frames<R: tokio::io::AsyncRead + Unpin>(
    reader: &mut R,
    feed: u64,
    feeds: &mpsc::Sender<FeedInput>,
) {
    let mut header = [0u8; 2];
    loop {
        match tokio::time::timeout(FEED_IDLE_READ, reader.read_exact(&mut header)).await {
            Ok(Ok(_)) => {}
            _ => return,
        }
        let length = usize::from(u16::from_be_bytes(header));
        if length == 0 {
            continue;
        }
        if length > BOT_VOICE_PACKET_MAX_BYTES {
            return;
        }
        let mut payload = vec![0u8; length];
        match tokio::time::timeout(CONTROL_READ_TIMEOUT, reader.read_exact(&mut payload)).await {
            Ok(Ok(_)) => {}
            _ => return,
        }
        match feeds.try_send(FeedInput::Frame { feed, payload }) {
            Ok(()) | Err(mpsc::error::TrySendError::Full(_)) => {}
            Err(mpsc::error::TrySendError::Closed(_)) => return,
        }
    }
}

async fn control_connection(mut stream: TcpStream, secret: Arc<str>, lanes: Lanes) {
    let (read, mut write) = stream.split();
    let mut reader = BufReader::new(read.take(SFU_CONTROL_MAX_BYTES as u64));
    let mut line = String::new();
    match tokio::time::timeout(CONTROL_READ_TIMEOUT, reader.read_line(&mut line)).await {
        Ok(Ok(read)) if read > 0 => {}
        _ => return,
    }
    let Ok(request) = serde_json::from_str::<SfuEnvelope>(line.trim_end()) else {
        return;
    };
    let now_secs = unix_now_ms() / 1000;
    if let Some(command) = request.open_request::<SfuCommand>(&secret, now_secs) {
        let reply = if lanes.heard.first_time(&request, now_secs) {
            dispatch(&lanes.jobs, command).await
        } else {
            refusal("repeated")
        };
        seal_and_send(&mut write, &secret, &request, &reply).await;
        let _ = write.shutdown().await;
        return;
    }
    let feed = request
        .open_feed(&secret, now_secs)
        .filter(|_| lanes.heard.first_time(&request, now_secs));
    let Some(open) = feed else {
        seal_and_send(&mut write, &secret, &request, &refusal("unauthorized")).await;
        let _ = write.shutdown().await;
        return;
    };
    let (answer, opened) = oneshot::channel();
    if lanes
        .feeds
        .send(FeedInput::Open {
            open,
            reply: answer,
        })
        .await
        .is_err()
    {
        return;
    }
    let feed = match opened.await.unwrap_or(Err("unavailable")) {
        Ok(feed) => feed,
        Err(reason) => {
            seal_and_send(&mut write, &secret, &request, &refusal(reason)).await;
            let _ = write.shutdown().await;
            return;
        }
    };
    if seal_and_send(
        &mut write,
        &secret,
        &request,
        &SfuReply::Done { applied: true },
    )
    .await
    {
        reader.get_mut().set_limit(u64::MAX);
        feed_frames(&mut reader, feed, &lanes.feeds).await;
    }
    let _ = lanes.feeds.send(FeedInput::End { feed }).await;
    let _ = write.shutdown().await;
}

pub struct FeedStream {
    stream: TcpStream,
}

impl FeedStream {
    pub async fn open(
        addr: SocketAddr,
        secret: &str,
        open: &SfuFeedOpen,
        timeout: Duration,
    ) -> anyhow::Result<Self> {
        let exchange = async {
            let mut stream = TcpStream::connect(addr).await?;
            stream.set_nodelay(true)?;
            let envelope = SfuEnvelope::seal_feed(secret, unix_now_ms() / 1000, open);
            let mut encoded = serde_json::to_vec(&envelope)?;
            encoded.push(b'\n');
            stream.write_all(&encoded).await?;
            let mut line = Vec::new();
            let mut byte = [0u8; 1];
            while line.len() < SFU_CONTROL_MAX_BYTES {
                stream.read_exact(&mut byte).await?;
                if byte[0] == b'\n' {
                    break;
                }
                line.push(byte[0]);
            }
            let sealed: SfuEnvelope = serde_json::from_slice(&line)?;
            let reply = sealed
                .open_reply::<SfuReply>(secret, &envelope, unix_now_ms() / 1000)
                .ok_or_else(|| anyhow::anyhow!("unauthenticated feed reply"))?;
            match reply {
                SfuReply::Done { applied: true } => Ok(Self { stream }),
                SfuReply::Error { reason } => Err(anyhow::anyhow!("feed refused: {reason}")),
                other => Err(anyhow::anyhow!("unexpected feed reply: {other:?}")),
            }
        };
        tokio::time::timeout(timeout, exchange).await?
    }

    pub async fn send(&mut self, payload: &[u8]) -> std::io::Result<()> {
        let length = u16::try_from(payload.len())
            .ok()
            .filter(|length| usize::from(*length) <= BOT_VOICE_PACKET_MAX_BYTES)
            .ok_or_else(|| std::io::Error::new(ErrorKind::InvalidInput, "frame too large"))?;
        let mut framed = Vec::with_capacity(payload.len() + 2);
        framed.extend_from_slice(&length.to_be_bytes());
        framed.extend_from_slice(payload);
        self.stream.write_all(&framed).await
    }

    pub async fn keepalive(&mut self) -> std::io::Result<()> {
        self.stream.write_all(&[0, 0]).await
    }
}

pub async fn request(
    addr: SocketAddr,
    secret: &str,
    command: &SfuCommand,
    timeout: Duration,
) -> anyhow::Result<SfuReply> {
    let exchange = async {
        let mut stream = TcpStream::connect(addr).await?;
        let envelope = SfuEnvelope::seal_request(secret, unix_now_ms() / 1000, command);
        let mut encoded = serde_json::to_vec(&envelope)?;
        encoded.push(b'\n');
        stream.write_all(&encoded).await?;
        let mut reader = BufReader::new(stream.take(SFU_CONTROL_MAX_BYTES as u64));
        let mut line = String::new();
        reader.read_line(&mut line).await?;
        let sealed: SfuEnvelope = serde_json::from_str(line.trim_end())?;
        sealed
            .open_reply::<SfuReply>(secret, &envelope, unix_now_ms() / 1000)
            .ok_or_else(|| anyhow::anyhow!("unauthenticated control reply"))
    };
    tokio::time::timeout(timeout, exchange).await?
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::{voice_token, SfuClient};
    use rcord_proto::ids::{ChannelId, UserId};
    use rcord_proto::voice::SfuOnce;

    const SECRET: &str = "0123456789abcdef0123456789abcdef";
    const CHANNEL: ChannelId = ChannelId::from_u64(5);

    fn loopback(port: u16) -> SocketAddr {
        SocketAddr::from(([127, 0, 0, 1], port))
    }

    #[test]
    fn the_candidate_never_advertises_an_unspecified_address() {
        let any = SocketAddr::from(([0, 0, 0, 0], 50_000));
        let lan: IpAddr = "192.168.1.20".parse().expect("ip");
        assert_eq!(
            candidate_address(any, Some("203.0.113.7:3478"), None, None, Some(lan)).expect("addr"),
            "203.0.113.7:3478".parse().expect("addr")
        );
        assert!(candidate_address(any, Some("nope"), None, None, Some(lan)).is_err());
        assert_eq!(
            candidate_address(any, None, Some("198.51.100.4"), Some(40_000), Some(lan))
                .expect("addr"),
            "198.51.100.4:40000".parse().expect("addr")
        );
        assert_eq!(
            candidate_address(any, None, Some("127.0.0.1"), None, Some(lan)).expect("addr"),
            "192.168.1.20:50000".parse().expect("addr")
        );
        assert_eq!(
            candidate_address(any, None, Some("chat.example.org"), None, None).expect("addr"),
            "127.0.0.1:50000".parse().expect("addr")
        );
        assert_eq!(
            candidate_address(loopback(50_002), None, None, None, Some(lan)).expect("addr"),
            loopback(50_002)
        );
    }

    #[test]
    fn bitrate_caps_are_read_strictly_from_the_environment_values() {
        assert_eq!(parse_limits(None, None).ok(), Some(SfuLimits::default()));
        assert_eq!(
            parse_limits(Some(" 8000 "), Some("40000")).ok(),
            Some(SfuLimits {
                layer_kbps: Some(8_000),
                egress_kbps: Some(40_000),
            })
        );
        assert_eq!(
            parse_limits(Some("0"), Some("")).ok(),
            Some(SfuLimits::default())
        );
        for (layer, egress) in [
            (Some("8 Mbit"), None),
            (Some("-5"), None),
            (Some("99"), None),
            (Some("50001"), None),
            (None, Some("499")),
            (None, Some("10000001")),
            (None, Some("4e4")),
        ] {
            let refused = parse_limits(layer, egress)
                .err()
                .map(|error| error.to_string());
            assert!(
                refused
                    .as_deref()
                    .is_some_and(|message| message.contains("RCORD_VOICE_")),
                "{layer:?} {egress:?} {refused:?}"
            );
        }
    }

    #[test]
    fn the_status_command_reaches_the_control_channel_on_the_loopback() {
        let config = |control_bind: &str| SfuConfig {
            bind: loopback(50_000),
            control_bind: control_bind.parse().expect("control address"),
            candidate: loopback(50_000),
            secret: SECRET.into(),
            limits: SfuLimits::default(),
        };
        assert_eq!(config("0.0.0.0:50001").control_target(), loopback(50_001));
        assert_eq!(
            config("10.0.0.2:50009").control_target(),
            "10.0.0.2:50009".parse().expect("addr")
        );
        assert_eq!(
            config("[::]:50001").control_target(),
            "[::1]:50001".parse().expect("addr")
        );
    }

    async fn pump(socket: &UdpSocket, client: &mut SfuClient) -> bool {
        let started = Instant::now();
        let mut buf = vec![0u8; RECEIVE_BUFFER];
        while started.elapsed() < Duration::from_secs(10) {
            let now = Instant::now();
            if client.next_timeout() <= now {
                client.timeout(now);
            }
            client.drain(&mut |destination, payload| {
                let _ = socket.try_send_to(payload, destination);
            });
            if client.connected() {
                return true;
            }
            if let Ok(Ok((len, source))) =
                tokio::time::timeout(Duration::from_millis(5), socket.recv_from(&mut buf)).await
            {
                client.handle(Instant::now(), source, &buf[..len]);
            }
        }
        client.connected()
    }

    #[tokio::test]
    async fn the_live_loop_negotiates_over_the_control_channel_and_relays_srtp() {
        let media = UdpSocket::bind("127.0.0.1:0").await.expect("media socket");
        let candidate = media.local_addr().expect("media address");
        let control = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("control socket");
        let control_addr = control.local_addr().expect("control address");
        let running = tokio::spawn(serve(
            media,
            control,
            Engine::new(SECRET, candidate),
            SECRET.to_owned(),
        ));

        let wrong = request(
            control_addr,
            "ffffffffffffffffffffffffffffffff",
            &SfuCommand::Status,
            Duration::from_secs(5),
        )
        .await;
        assert!(wrong.is_err());
        let status = request(
            control_addr,
            SECRET,
            &SfuCommand::Status,
            Duration::from_secs(5),
        )
        .await
        .expect("status");
        assert_eq!(
            status,
            SfuReply::Status {
                participants: Vec::new(),
                rooms: Vec::new(),
            }
        );

        let client_socket = UdpSocket::bind("127.0.0.1:0").await.expect("client socket");
        let local = client_socket.local_addr().expect("client address");
        let alice = UserId::from_u64(1);
        let bob = UserId::from_u64(2);
        let mut client = SfuClient::new(alice, local, Instant::now());
        let exp = unix_now_ms() / 1000 + 120;
        let (sdp, subscriptions) = client.offer(&[bob]).expect("offer");
        let reply = request(
            control_addr,
            SECRET,
            &SfuCommand::Offer {
                user_id: alice,
                channel_id: CHANNEL,
                token: Some(voice_token(SECRET, alice, CHANNEL, 11, exp)),
                session: None,
                sdp,
                subscriptions,
                publications: Vec::new(),
                mute: false,
                deaf: false,
                stream: false,
                video: false,
                whisper_targets: Vec::new(),
                silenced: false,
                codecs: None,
                encrypted: false,
            },
            Duration::from_secs(5),
        )
        .await
        .expect("answer");
        let SfuReply::Answer { sdp, session } = reply else {
            panic!("expected an answer, got {reply:?}");
        };
        assert_eq!(session.len(), crate::signaling::SESSION_KEY_BYTES * 2);
        assert!(sdp.contains("a=ice-lite"));
        assert!(sdp.contains(&format!("{} {}", candidate.ip(), candidate.port())));
        assert!(client.accept(&sdp));
        assert!(pump(&client_socket, &mut client).await);

        let status = request(
            control_addr,
            SECRET,
            &SfuCommand::Status,
            Duration::from_secs(5),
        )
        .await
        .expect("status");
        let SfuReply::Status {
            participants,
            rooms,
        } = status
        else {
            panic!("expected a status");
        };
        assert_eq!(rooms.len(), 1);
        assert_eq!(rooms[0].channel_id, CHANNEL);
        assert_eq!(participants.len(), 1);
        assert_eq!(participants[0].user_id, alice);
        assert!(participants[0].connected);

        let dropped = request(
            control_addr,
            SECRET,
            &SfuCommand::Disconnect {
                user_id: alice,
                channel_id: Some(CHANNEL),
                session: None,
            },
            Duration::from_secs(5),
        )
        .await
        .expect("disconnect");
        assert_eq!(dropped, SfuReply::Done { applied: true });
        assert!(!running.is_finished());
        running.abort();
    }

    async fn injected(control_addr: SocketAddr) -> Vec<rcord_proto::voice::SfuParticipantStatus> {
        let status = request(
            control_addr,
            SECRET,
            &SfuCommand::Status,
            Duration::from_secs(5),
        )
        .await
        .expect("status");
        let SfuReply::Status { participants, .. } = status else {
            panic!("expected a status");
        };
        participants
            .into_iter()
            .filter(|participant| participant.injected)
            .collect()
    }

    async fn say(control: SocketAddr, order: &SfuEnvelope) -> Option<SfuReply> {
        let mut stream = TcpStream::connect(control).await.expect("control");
        let mut encoded = serde_json::to_vec(order).expect("an order");
        encoded.push(b'\n');
        stream.write_all(&encoded).await.expect("sent");
        let mut line = String::new();
        BufReader::new(stream)
            .read_line(&mut line)
            .await
            .expect("an answer");
        serde_json::from_str::<SfuEnvelope>(line.trim_end())
            .expect("a sealed answer")
            .open_reply(SECRET, order, unix_now_ms() / 1000)
    }

    #[tokio::test]
    async fn an_order_heard_once_is_refused_the_second_time() {
        let media = UdpSocket::bind("127.0.0.1:0").await.expect("media socket");
        let candidate = media.local_addr().expect("media address");
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("control socket");
        let control = listener.local_addr().expect("control address");
        let engine = Engine::new(SECRET, candidate);
        let running = tokio::spawn(serve(media, listener, engine, SECRET.to_owned()));
        let now = unix_now_ms() / 1000;
        let numbered = |once: &str| {
            let order = SfuOnce {
                message: &SfuCommand::Sessions,
                once: once.to_owned(),
            };
            SfuEnvelope::seal_request(SECRET, now, &order)
        };
        let served = Some(SfuReply::Sessions {
            sessions: Vec::new(),
        });
        let first = numbered("first");
        assert_eq!(say(control, &first).await, served);
        assert_eq!(say(control, &first).await, Some(refusal("repeated")));
        assert_eq!(say(control, &numbered("second")).await, served);
        let from_an_older_server = SfuEnvelope::seal_request(SECRET, now, &SfuCommand::Sessions);
        for _ in 0..2 {
            assert_eq!(say(control, &from_an_older_server).await, served);
        }
        let open = SfuFeedOpen {
            user_id: UserId::from_u64(77),
            channel_id: CHANNEL,
            mute: false,
        };
        let order = SfuOnce {
            message: &open,
            once: "feed".to_owned(),
        };
        let feed = SfuEnvelope::seal_feed(SECRET, now, &order);
        let opened = say(control, &feed).await.expect("an answer");
        assert_ne!(opened, refusal("unauthorized"));
        assert_eq!(say(control, &feed).await, Some(refusal("unauthorized")));
        running.abort();
    }

    #[test]
    fn an_order_is_forgotten_once_it_is_too_old_to_be_accepted() {
        let heard = Heard::default();
        let order = |once: &str, at: u64| {
            let message = &SfuCommand::Status;
            let once = once.to_owned();
            SfuEnvelope::seal_request(SECRET, at, &SfuOnce { message, once })
        };
        assert!(heard.first_time(&order("a", 1_000), 1_000));
        assert!(!heard.first_time(&order("a", 1_000), 1_000 + SFU_CONTROL_SKEW_SECS));
        let later = 1_001 + 2 * SFU_CONTROL_SKEW_SECS;
        assert!(heard.first_time(&order("b", later), later));
        assert_eq!(heard.0.lock().expect("heard").len(), 1);
    }

    #[tokio::test]
    async fn a_bot_feed_opens_only_under_its_own_context_and_closes_with_its_stream() {
        let media = UdpSocket::bind("127.0.0.1:0").await.expect("media socket");
        let candidate = media.local_addr().expect("media address");
        let control = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("control socket");
        let control_addr = control.local_addr().expect("control address");
        let running = tokio::spawn(serve(
            media,
            control,
            Engine::new(SECRET, candidate),
            SECRET.to_owned(),
        ));
        let open = SfuFeedOpen {
            user_id: UserId::from_u64(77),
            channel_id: CHANNEL,
            mute: false,
        };
        assert!(FeedStream::open(
            control_addr,
            "ffffffffffffffffffffffffffffffff",
            &open,
            Duration::from_secs(5)
        )
        .await
        .is_err());
        let mut forged = TcpStream::connect(control_addr).await.expect("connect");
        let envelope = SfuEnvelope::seal_request(SECRET, unix_now_ms() / 1000, &open);
        let mut encoded = serde_json::to_vec(&envelope).expect("json");
        encoded.push(b'\n');
        forged.write_all(&encoded).await.expect("write");
        let mut answer = String::new();
        BufReader::new(forged)
            .read_line(&mut answer)
            .await
            .expect("reply");
        let sealed: SfuEnvelope = serde_json::from_str(answer.trim_end()).expect("envelope");
        assert_eq!(
            sealed.open_reply::<SfuReply>(SECRET, &envelope, unix_now_ms() / 1000),
            Some(SfuReply::Error {
                reason: "unauthorized".into()
            })
        );
        assert!(injected(control_addr).await.is_empty());
        let mut stream = FeedStream::open(control_addr, SECRET, &open, Duration::from_secs(5))
            .await
            .expect("feed");
        for _ in 0..3 {
            stream.send(&[0xF8, 0x01, 0x02]).await.expect("frame");
        }
        stream.keepalive().await.expect("keepalive");
        let mut listed = Vec::new();
        for _ in 0..50 {
            listed = injected(control_addr).await;
            if listed.first().is_some_and(|entry| entry.frames_in == 3) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].user_id, open.user_id);
        assert_eq!(listed[0].frames_in, 3);
        assert!(stream
            .send(&[0u8; BOT_VOICE_PACKET_MAX_BYTES + 1])
            .await
            .is_err());
        drop(stream);
        for _ in 0..50 {
            if injected(control_addr).await.is_empty() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert!(injected(control_addr).await.is_empty());
        running.abort();
    }
}
