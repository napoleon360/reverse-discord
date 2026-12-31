use super::link::{Link, Outgoing};
use std::io::{ErrorKind, Read, Write};
use std::net::{Ipv4Addr, SocketAddrV4, TcpListener, TcpStream};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use tungstenite::handshake::server::{Callback, ErrorResponse, Request, Response};
use tungstenite::http::StatusCode;
use tungstenite::protocol::WebSocketConfig;
use tungstenite::WebSocket;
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
const TEXT_OPCODE: u8 = 0x1;
const BINARY_OPCODE: u8 = 0x2;
const CLOSE_OPCODE: u8 = 0x8;
const PING_OPCODE: u8 = 0x9;
const CONTROL_PAYLOAD_MAX: u64 = 125;
const INBOUND_MAX: usize = 4096;
const NORMAL_CLOSURE: [u8; 2] = [0x03, 0xE8];

#[derive(Debug, PartialEq, Eq)]
pub enum ClientFrame {
    Credit(Option<usize>),
    Close,
    Control,
    Invalid,
}

fn slot_of(payload: &[u8]) -> Option<usize> {
    let digits = payload.strip_prefix(b"s")?;
    if digits.is_empty() || digits.len() > 3 || !digits.iter().all(u8::is_ascii_digit) {
        return None;
    }
    std::str::from_utf8(digits).ok()?.parse().ok()
}

pub fn frame_header(opcode: u8, length: usize) -> ([u8; 10], usize) {
    let mut header = [0u8; 10];
    header[0] = 0x80 | opcode;
    let used = if length < 126 {
        header[1] = length as u8;
        2
    } else if let Ok(short) = u16::try_from(length) {
        header[1] = 126;
        header[2..4].copy_from_slice(&short.to_be_bytes());
        4
    } else {
        header[1] = 127;
        header[2..10].copy_from_slice(&(length as u64).to_be_bytes());
        10
    };
    (header, used)
}

pub fn write_frame(stream: &mut impl Write, opcode: u8, payload: &[u8]) -> std::io::Result<()> {
    let (header, used) = frame_header(opcode, payload.len());
    stream.write_all(&header[..used])?;
    stream.write_all(payload)?;
    stream.flush()
}

pub fn client_frames(buffer: &[u8]) -> (Vec<ClientFrame>, usize) {
    let mut frames = Vec::new();
    let mut at = 0;
    while buffer.len() >= at + 2 {
        let first = buffer[at];
        let second = buffer[at + 1];
        let masked = second & 0x80 != 0;
        let (length, extended) = match second & 0x7f {
            126 => match buffer.get(at + 2..at + 4) {
                Some(bytes) => (u64::from(u16::from_be_bytes([bytes[0], bytes[1]])), 2),
                None => break,
            },
            127 => match buffer.get(at + 2..at + 10) {
                Some(bytes) => (u64::from_be_bytes(bytes.try_into().unwrap_or([0xff; 8])), 8),
                None => break,
            },
            short => (u64::from(short), 0),
        };
        if !masked || length > CONTROL_PAYLOAD_MAX {
            frames.push(ClientFrame::Invalid);
            return (frames, buffer.len());
        }
        let total = 2 + extended + 4 + length as usize;
        if buffer.len() < at + total {
            break;
        }
        let mask = &buffer[at + 2 + extended..at + 2 + extended + 4];
        let payload: Vec<u8> = buffer[at + 2 + extended + 4..at + total]
            .iter()
            .enumerate()
            .map(|(index, byte)| byte ^ mask[index % 4])
            .collect();
        frames.push(match first & 0x0f {
            TEXT_OPCODE | BINARY_OPCODE => ClientFrame::Credit(slot_of(&payload)),
            CLOSE_OPCODE => ClientFrame::Close,
            _ => ClientFrame::Control,
        });
        at += total;
    }
    (frames, at)
}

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
    let mut pending: Vec<u8> = Vec::new();
    while !link.halted() {
        match probe.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => {
                pending.extend_from_slice(&buffer[..read]);
                let (frames, consumed) = client_frames(&pending);
                pending.drain(..consumed);
                let mut closing = pending.len() > INBOUND_MAX;
                for frame in frames {
                    match frame {
                        ClientFrame::Credit(slot) => link.acknowledge(slot),
                        ClientFrame::Close | ClientFrame::Invalid => closing = true,
                        ClientFrame::Control => {}
                    }
                }
                if closing {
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
    let stream = socket.get_mut();
    loop {
        let written = match link.next(KEEPALIVE) {
            Outgoing::Halted => break,
            Outgoing::Idle => write_frame(stream, PING_OPCODE, &[]),
            Outgoing::Audio(packet) => write_frame(stream, BINARY_OPCODE, &packet),
            Outgoing::Shared(header) => {
                let started = Instant::now();
                let written = write_frame(stream, BINARY_OPCODE, &header);
                let spent = started.elapsed();
                link.measure(|meters| {
                    meters.send.record(spent);
                    meters.sent += 1;
                });
                written
            }
            Outgoing::Video(frame) => {
                let started = Instant::now();
                let written = write_frame(stream, BINARY_OPCODE, &frame);
                let spent = started.elapsed();
                link.measure(|meters| {
                    meters.send.record(spent);
                    meters.sent += 1;
                });
                link.recycle(frame);
                written
            }
        };
        if written.is_err() {
            break;
        }
    }
    link.halt();
    let _ = write_frame(stream, CLOSE_OPCODE, &NORMAL_CLOSURE);
    let _ = stream.shutdown(std::net::Shutdown::Both);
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
