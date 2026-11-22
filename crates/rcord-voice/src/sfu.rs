use crate::engine::Engine;
use rcord_common::config::env_or;
use rcord_common::time::unix_now_ms;
use rcord_proto::voice::{SfuCommand, SfuEnvelope, SfuReply, SFU_CONTROL_MAX_BYTES};
use std::io::ErrorKind;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket as StdUdpSocket};
use std::sync::Arc;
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

pub struct Job {
    pub command: SfuCommand,
    pub reply: oneshot::Sender<SfuReply>,
}

#[derive(Clone, Debug)]
pub struct SfuConfig {
    pub bind: SocketAddr,
    pub control_bind: SocketAddr,
    pub candidate: SocketAddr,
    pub secret: String,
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
    info!(
        media = %config.bind,
        control = %config.control_bind,
        candidate = %config.candidate,
        "SFU bound"
    );
    let engine = Engine::new(config.secret.clone(), config.candidate);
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
    let _control = AbortOnDrop(tokio::spawn(accept_control(
        listener,
        Arc::from(secret),
        jobs_tx,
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

async fn accept_control(listener: TcpListener, secret: Arc<str>, jobs: mpsc::Sender<Job>) {
    loop {
        match listener.accept().await {
            Ok((stream, _)) => {
                tokio::spawn(control_connection(stream, secret.clone(), jobs.clone()));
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

async fn control_connection(mut stream: TcpStream, secret: Arc<str>, jobs: mpsc::Sender<Job>) {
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
    let reply = match request.open_request::<SfuCommand>(&secret, now_secs) {
        Some(command) => dispatch(&jobs, command).await,
        None => refusal("unauthorized"),
    };
    let sealed = SfuEnvelope::seal_reply(&secret, &request, unix_now_ms() / 1000, &reply);
    let mut encoded = serde_json::to_vec(&sealed).unwrap_or_default();
    encoded.push(b'\n');
    let _ = write.write_all(&encoded).await;
    let _ = write.shutdown().await;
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
    fn the_status_command_reaches_the_control_channel_on_the_loopback() {
        let config = |control_bind: &str| SfuConfig {
            bind: loopback(50_000),
            control_bind: control_bind.parse().expect("control address"),
            candidate: loopback(50_000),
            secret: SECRET.into(),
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
            },
            Duration::from_secs(5),
        )
        .await
        .expect("disconnect");
        assert_eq!(dropped, SfuReply::Done { applied: true });
        assert!(!running.is_finished());
        running.abort();
    }
}
