use rcord_common::time::unix_now_secs;
use rcord_proto::bot_voice::BOT_VOICE_PACKET_MAX_BYTES;
use rcord_proto::voice::{
    SfuCommand, SfuEnvelope, SfuFeedOpen, SfuOnce, SfuReply, SFU_CONTROL_MAX_BYTES,
};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;
use tokio::sync::{mpsc, oneshot};
use tracing::{debug, warn};

const CONNECT_TIMEOUT: Duration = Duration::from_millis(800);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(5);
const HEALTH_TTL: Duration = Duration::from_secs(5);
const UNAVAILABLE: &str = "unavailable";
const FEED_WRITE_TIMEOUT: Duration = Duration::from_millis(250);

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum SfuError {
    #[error("the SFU is not configured")]
    Disabled,
    #[error("the SFU is unreachable")]
    Unreachable,
    #[error("the SFU refused the request: {0}")]
    Refused(String),
}

type Delivery = (SfuCommand, Option<oneshot::Sender<Option<SfuReply>>>);

pub struct SfuLink {
    addr: Option<String>,
    secret: String,
    health: Mutex<Option<(Instant, bool)>>,
    queue: OnceLock<mpsc::UnboundedSender<Delivery>>,
}

impl SfuLink {
    pub fn new(addr: Option<String>, secret: &str) -> Self {
        Self {
            addr: addr.filter(|_| !secret.is_empty()),
            secret: secret.to_owned(),
            health: Mutex::new(None),
            queue: OnceLock::new(),
        }
    }

    pub fn configured(&self) -> bool {
        self.addr.is_some()
    }

    fn remember(&self, reachable: bool) {
        *self.health.lock().unwrap_or_else(PoisonError::into_inner) =
            Some((Instant::now(), reachable));
    }

    fn cached(&self) -> Option<bool> {
        self.health
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .filter(|(checked, _)| checked.elapsed() < HEALTH_TTL)
            .map(|(_, reachable)| reachable)
    }

    pub async fn reachable(&self) -> bool {
        if !self.configured() {
            return false;
        }
        if let Some(known) = self.cached() {
            return known;
        }
        matches!(
            self.request(&SfuCommand::Status).await,
            Ok(SfuReply::Status { .. })
        )
    }

    fn sender(&self, addr: &str) -> &mpsc::UnboundedSender<Delivery> {
        self.queue.get_or_init(|| {
            let (sender, receiver) = mpsc::unbounded_channel();
            tokio::spawn(deliver(addr.to_owned(), self.secret.clone(), receiver));
            sender
        })
    }

    pub async fn request(&self, command: &SfuCommand) -> Result<SfuReply, SfuError> {
        let addr = self.addr.as_deref().ok_or(SfuError::Disabled)?;
        let (reply, answer) = oneshot::channel();
        let queued = self
            .sender(addr)
            .send((command.clone(), Some(reply)))
            .is_ok();
        let outcome = if queued {
            answer.await.ok().flatten()
        } else {
            None
        };
        match outcome {
            Some(SfuReply::Error { reason }) if reason == UNAVAILABLE => {
                self.remember(false);
                Err(SfuError::Unreachable)
            }
            Some(SfuReply::Error { reason }) => {
                self.remember(true);
                Err(SfuError::Refused(reason))
            }
            Some(reply) => {
                self.remember(true);
                Ok(reply)
            }
            None => {
                self.remember(false);
                Err(SfuError::Unreachable)
            }
        }
    }

    pub fn notify(&self, command: SfuCommand) {
        if let Some(addr) = self.addr.as_deref() {
            let _ = self.sender(addr).send((command, None));
        }
    }

    pub async fn open_feed(&self, open: &SfuFeedOpen) -> Result<SfuFeed, SfuError> {
        let addr = self.addr.as_deref().ok_or(SfuError::Disabled)?;
        let mut stream = tokio::time::timeout(CONNECT_TIMEOUT, TcpStream::connect(addr))
            .await
            .ok()
            .and_then(Result::ok)
            .ok_or(SfuError::Unreachable)?;
        let _ = stream.set_nodelay(true);
        let envelope = SfuEnvelope::seal_feed(&self.secret, unix_now_secs(), &numbered(open));
        let mut encoded = serde_json::to_vec(&envelope).map_err(|_| SfuError::Unreachable)?;
        encoded.push(b'\n');
        let secret = self.secret.clone();
        let conversation = async {
            stream.write_all(&encoded).await.ok()?;
            let mut line = Vec::new();
            let mut byte = [0u8; 1];
            while line.len() < SFU_CONTROL_MAX_BYTES {
                stream.read_exact(&mut byte).await.ok()?;
                if byte[0] == b'\n' {
                    break;
                }
                line.push(byte[0]);
            }
            let sealed: SfuEnvelope = serde_json::from_slice(&line).ok()?;
            sealed.open_reply::<SfuReply>(&secret, &envelope, unix_now_secs())
        };
        match tokio::time::timeout(REQUEST_TIMEOUT, conversation).await {
            Ok(Some(SfuReply::Done { applied: true })) => {
                self.remember(true);
                Ok(SfuFeed { stream })
            }
            Ok(Some(SfuReply::Error { reason })) => Err(SfuError::Refused(reason)),
            _ => Err(SfuError::Unreachable),
        }
    }
}

pub struct SfuFeed {
    stream: TcpStream,
}

impl SfuFeed {
    async fn write(&mut self, bytes: &[u8]) -> bool {
        matches!(
            tokio::time::timeout(FEED_WRITE_TIMEOUT, self.stream.write_all(bytes)).await,
            Ok(Ok(()))
        )
    }

    pub async fn send(&mut self, payload: &[u8]) -> bool {
        let Some(length) = u16::try_from(payload.len())
            .ok()
            .filter(|length| *length > 0 && usize::from(*length) <= BOT_VOICE_PACKET_MAX_BYTES)
        else {
            return false;
        };
        let mut framed = Vec::with_capacity(payload.len() + 2);
        framed.extend_from_slice(&length.to_be_bytes());
        framed.extend_from_slice(payload);
        self.write(&framed).await
    }

    pub async fn keepalive(&mut self) -> bool {
        self.write(&[0, 0]).await
    }
}

async fn deliver(addr: String, secret: String, mut queue: mpsc::UnboundedReceiver<Delivery>) {
    while let Some((command, reply)) = queue.recv().await {
        let outcome = exchange(&addr, &secret, &command).await;
        match (reply, outcome) {
            (Some(reply), outcome) => {
                let _ = reply.send(outcome);
            }
            (None, Some(SfuReply::Error { reason })) => {
                warn!(%reason, "SFU refused a notification")
            }
            (None, Some(_)) => debug!("SFU notified"),
            (None, None) => warn!(%addr, "SFU unreachable, notification dropped"),
        }
    }
}

fn numbered<T>(message: &T) -> SfuOnce<'_, T> {
    SfuOnce {
        message,
        once: crate::auth::generate_token(),
    }
}

async fn exchange(addr: &str, secret: &str, command: &SfuCommand) -> Option<SfuReply> {
    let mut stream = tokio::time::timeout(CONNECT_TIMEOUT, TcpStream::connect(addr))
        .await
        .ok()?
        .ok()?;
    let envelope = SfuEnvelope::seal_request(secret, unix_now_secs(), &numbered(command));
    let mut encoded = serde_json::to_vec(&envelope).ok()?;
    encoded.push(b'\n');
    let conversation = async {
        stream.write_all(&encoded).await.ok()?;
        let mut reader = BufReader::new((&mut stream).take(SFU_CONTROL_MAX_BYTES as u64));
        let mut line = String::new();
        reader.read_line(&mut line).await.ok()?;
        let sealed: SfuEnvelope = serde_json::from_str(line.trim_end()).ok()?;
        sealed.open_reply::<SfuReply>(secret, &envelope, unix_now_secs())
    };
    tokio::time::timeout(REQUEST_TIMEOUT, conversation)
        .await
        .ok()
        .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::SocketAddr;
    use tokio::net::TcpListener;

    const SECRET: &str = "0123456789abcdef0123456789abcdef";

    async fn answering(reply: SfuReply, secret: &'static str) -> SocketAddr {
        answering_on("127.0.0.1:0", reply, secret).await
    }

    async fn answering_on(bind: &str, reply: SfuReply, secret: &'static str) -> SocketAddr {
        let listener = TcpListener::bind(bind).await.expect("listener");
        let addr = listener.local_addr().expect("address");
        tokio::spawn(async move {
            while let Ok((mut stream, _)) = listener.accept().await {
                let (read, mut write) = stream.split();
                let mut reader = BufReader::new(read);
                let mut line = String::new();
                if reader.read_line(&mut line).await.is_err() {
                    continue;
                }
                let Ok(request) = serde_json::from_str::<SfuEnvelope>(line.trim_end()) else {
                    continue;
                };
                let sealed = SfuEnvelope::seal_reply(secret, &request, unix_now_secs(), &reply);
                let mut encoded = serde_json::to_vec(&sealed).unwrap_or_default();
                encoded.push(b'\n');
                let _ = write.write_all(&encoded).await;
            }
        });
        addr
    }

    #[tokio::test]
    async fn requests_are_signed_and_replies_authenticated() {
        let addr = answering(SfuReply::Done { applied: true }, SECRET).await;
        let link = SfuLink::new(Some(addr.to_string()), SECRET);
        assert!(link.configured());
        assert_eq!(
            link.request(&SfuCommand::Status).await,
            Ok(SfuReply::Done { applied: true })
        );
        assert_eq!(link.cached(), Some(true));
        assert!(link.reachable().await);

        let forger = answering(
            SfuReply::Done { applied: true },
            "ffffffffffffffffffffffffffffffff",
        )
        .await;
        let fooled = SfuLink::new(Some(forger.to_string()), SECRET);
        assert_eq!(
            fooled.request(&SfuCommand::Status).await,
            Err(SfuError::Unreachable)
        );
        assert!(!fooled.reachable().await);

        let refusing = answering(
            SfuReply::Error {
                reason: "invalid_token".into(),
            },
            SECRET,
        )
        .await;
        assert_eq!(
            SfuLink::new(Some(refusing.to_string()), SECRET)
                .request(&SfuCommand::Status)
                .await,
            Err(SfuError::Refused("invalid_token".into()))
        );
    }

    #[tokio::test]
    async fn an_unconfigured_or_absent_sfu_is_reported_as_such() {
        let disabled = SfuLink::new(Some("127.0.0.1:9".to_string()), "");
        assert!(!disabled.configured());
        assert_eq!(
            disabled.request(&SfuCommand::Status).await,
            Err(SfuError::Disabled)
        );
        assert!(!disabled.reachable().await);
        disabled.notify(SfuCommand::Status);

        let listener = TcpListener::bind("127.0.0.1:0").await.expect("listener");
        let addr = listener.local_addr().expect("address");
        drop(listener);
        let absent = SfuLink::new(Some(addr.to_string()), SECRET);
        assert_eq!(
            absent.request(&SfuCommand::Status).await,
            Err(SfuError::Unreachable)
        );
        assert_eq!(absent.cached(), Some(false));
        assert!(!absent.reachable().await);
    }

    #[tokio::test]
    async fn a_control_address_may_name_a_host_resolved_at_each_connection() {
        let addr = answering_on("localhost:0", SfuReply::Done { applied: true }, SECRET).await;
        let named = SfuLink::new(Some(format!("localhost:{}", addr.port())), SECRET);
        assert!(named.configured());
        assert_eq!(
            named.request(&SfuCommand::Status).await,
            Ok(SfuReply::Done { applied: true })
        );
        let unknown = SfuLink::new(Some("rcord-voice.invalid:50001".to_string()), SECRET);
        assert_eq!(
            unknown.request(&SfuCommand::Status).await,
            Err(SfuError::Unreachable)
        );
    }
}
