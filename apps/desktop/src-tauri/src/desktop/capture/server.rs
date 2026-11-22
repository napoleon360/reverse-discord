use super::link::{Link, Outgoing};
use std::io::{ErrorKind, Read};
use std::net::{Ipv4Addr, SocketAddrV4, TcpListener, TcpStream};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use tungstenite::handshake::server::{Callback, ErrorResponse, Request, Response};
use tungstenite::http::StatusCode;
use tungstenite::protocol::WebSocketConfig;
use tungstenite::{Message, WebSocket};
use windows::Win32::Security::Cryptography::{BCryptGenRandom, BCRYPT_USE_SYSTEM_PREFERRED_RNG};

pub const CAPTURE_PATH: &str = "/capture";
const TOKEN_BYTES: usize = 32;
const CONNECT_WINDOW: Duration = Duration::from_secs(20);
const ACCEPT_POLL: Duration = Duration::from_millis(15);
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(3);
const WRITE_TIMEOUT: Duration = Duration::from_secs(3);
const WATCH_TIMEOUT: Duration = Duration::from_millis(100);
const KEEPALIVE: Duration = Duration::from_millis(500);
const MAX_REFUSALS: u32 = 16;
const CLOSE_OPCODE: u8 = 0x8;

pub fn random_token() -> Result<String, String> {
    let mut bytes = [0u8; TOKEN_BYTES];
    let status = unsafe { BCryptGenRandom(None, &mut bytes, BCRYPT_USE_SYSTEM_PREFERRED_RNG) };
    if status.is_err() {
        return Err(format!("BCryptGenRandom failed: {:#x}", status.0));
    }
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

pub fn same_secret(left: &str, right: &str) -> bool {
    let left = left.as_bytes();
    let right = right.as_bytes();
    if left.len() != right.len() {
        return false;
    }
    left.iter()
        .zip(right)
        .fold(0u8, |difference, (a, b)| difference | (a ^ b))
        == 0
}

pub fn presented_token(path_and_query: &str) -> Option<&str> {
    let (path, query) = path_and_query.split_once('?')?;
    if path != CAPTURE_PATH {
        return None;
    }
    query
        .split('&')
        .find_map(|pair| pair.strip_prefix("token="))
}

pub fn admits(path_and_query: &str, token: &str) -> bool {
    presented_token(path_and_query).is_some_and(|presented| same_secret(presented, token))
}

pub struct Endpoint {
    listener: TcpListener,
    pub port: u16,
    pub token: String,
}

pub fn bind() -> Result<Endpoint, String> {
    let listener = TcpListener::bind(SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0))
        .map_err(|error| error.to_string())?;
    listener
        .set_nonblocking(true)
        .map_err(|error| error.to_string())?;
    let port = listener
        .local_addr()
        .map_err(|error| error.to_string())?
        .port();
    Ok(Endpoint {
        listener,
        port,
        token: random_token()?,
    })
}

fn forbidden() -> ErrorResponse {
    let mut response = ErrorResponse::new(Some("forbidden".into()));
    *response.status_mut() = StatusCode::FORBIDDEN;
    response
}

struct TokenCheck<'a> {
    token: &'a str,
}

impl Callback for TokenCheck<'_> {
    fn on_request(self, request: &Request, response: Response) -> Result<Response, ErrorResponse> {
        let target = request
            .uri()
            .path_and_query()
            .map(|value| value.as_str())
            .unwrap_or_default();
        if admits(target, self.token) {
            Ok(response)
        } else {
            Err(forbidden())
        }
    }
}

fn handshake(stream: TcpStream, token: &str) -> Option<WebSocket<TcpStream>> {
    stream.set_nonblocking(false).ok()?;
    stream.set_read_timeout(Some(HANDSHAKE_TIMEOUT)).ok()?;
    stream.set_write_timeout(Some(WRITE_TIMEOUT)).ok()?;
    let _ = stream.set_nodelay(true);
    let check = TokenCheck { token };
    let config = WebSocketConfig::default()
        .max_message_size(Some(64 * 1024))
        .max_frame_size(Some(64 * 1024));
    tungstenite::accept_hdr_with_config(stream, check, Some(config)).ok()
}

fn admit(endpoint: Endpoint, link: &Link) -> Option<WebSocket<TcpStream>> {
    let deadline = Instant::now() + CONNECT_WINDOW;
    let mut refusals = 0u32;
    while !link.halted() && Instant::now() < deadline && refusals < MAX_REFUSALS {
        match endpoint.listener.accept() {
            Ok((stream, peer)) if peer.ip().is_loopback() => {
                match handshake(stream, &endpoint.token) {
                    Some(socket) => return Some(socket),
                    None => refusals += 1,
                }
            }
            Ok(_) => refusals += 1,
            Err(error) if error.kind() == ErrorKind::WouldBlock => {
                if !link.sleep(ACCEPT_POLL) {
                    return None;
                }
            }
            Err(_) => return None,
        }
    }
    None
}

fn watch(mut probe: TcpStream, link: Arc<Link>) {
    let mut buffer = [0u8; 512];
    while !link.halted() {
        match probe.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => {
                if buffer[..read]
                    .first()
                    .is_some_and(|byte| byte & 0x0f == CLOSE_OPCODE)
                {
                    break;
                }
            }
            Err(error) if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
            Err(_) => break,
        }
    }
    link.halt();
}

fn stream_to(mut socket: WebSocket<TcpStream>, link: &Arc<Link>) {
    let watcher = socket
        .get_ref()
        .try_clone()
        .and_then(|probe| probe.set_read_timeout(Some(WATCH_TIMEOUT)).map(|_| probe))
        .ok()
        .and_then(|probe| {
            let watched = Arc::clone(link);
            std::thread::Builder::new()
                .name("rcord-capture-watch".into())
                .spawn(move || watch(probe, watched))
                .ok()
        });
    loop {
        let message = match link.next(KEEPALIVE) {
            Outgoing::Halted => break,
            Outgoing::Idle => Message::Ping(Vec::new().into()),
            Outgoing::Audio(packet) | Outgoing::Video(packet) => Message::binary(packet),
        };
        if socket.send(message).is_err() {
            break;
        }
    }
    link.halt();
    let _ = socket.close(None);
    let _ = socket.flush();
    let _ = socket.get_ref().shutdown(std::net::Shutdown::Both);
    if let Some(watcher) = watcher {
        let _ = watcher.join();
    }
}

pub fn serve(endpoint: Endpoint, link: Arc<Link>) -> Result<JoinHandle<()>, String> {
    std::thread::Builder::new()
        .name("rcord-capture-socket".into())
        .spawn(move || {
            let admitted = admit(endpoint, &link);
            match admitted {
                Some(socket) => stream_to(socket, &link),
                None => link.halt(),
            }
        })
        .map_err(|error| error.to_string())
}
