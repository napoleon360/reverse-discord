use crate::fixture::Fixture;
use crate::http::Http;
use crate::{distribution, distribution_json, monotonic_us, record, sorted, Fleet};
use anyhow::{bail, ensure, Context};
use rcord_proto::ids::UserId;
use rcord_voice::client::SfuClient;
use reqwest::Method;
use serde_json::json;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::net::UdpSocket;
use tokio::sync::watch;
use tokio::time::Instant;
use tracing::info;

const STAMP_BYTES: usize = 8;
const DATAGRAM_BYTES: usize = 2048;
const LINGER: Duration = Duration::from_millis(500);

#[derive(clap::Args)]
pub struct VoiceArgs {
    #[arg(long)]
    pub state: PathBuf,
    #[arg(long, default_value_t = 10)]
    pub participants: usize,
    #[arg(long)]
    pub speakers: Option<usize>,
    #[arg(long, default_value_t = 30)]
    pub seconds: u64,
    #[arg(long, default_value_t = 20)]
    pub frame_ms: u64,
    #[arg(long, default_value_t = 120)]
    pub frame_bytes: usize,
    #[arg(long, default_value_t = 15)]
    pub connect_timeout_secs: u64,
}

#[derive(Clone, Copy)]
struct Window {
    from: Instant,
    until: Instant,
}

#[derive(Default)]
struct Shared {
    connected: AtomicUsize,
    relay_us: Mutex<Vec<u64>>,
}

struct Seat {
    client: SfuClient,
    socket: UdpSocket,
    peers: Vec<UserId>,
    speaking: bool,
}

#[derive(Default)]
struct Outcome {
    sent: u64,
    received: u64,
}

fn frame(sent_at: u64, bytes: usize) -> Vec<u8> {
    let mut payload = vec![0x5A; bytes.max(STAMP_BYTES)];
    payload[..STAMP_BYTES].copy_from_slice(&sent_at.to_le_bytes());
    payload
}

fn stamp_of(payload: &[u8]) -> Option<u64> {
    let stamp: [u8; STAMP_BYTES] = payload.get(..STAMP_BYTES)?.try_into().ok()?;
    Some(u64::from_le_bytes(stamp))
}

fn harvest(seat: &Seat, seen: &mut [u64], shared: &Shared) {
    for (peer, count) in seat.peers.iter().zip(seen.iter_mut()) {
        let now = seat.client.frames_from(*peer);
        if now > *count {
            *count = now;
            if let Some(stamp) = seat.client.last_payload_from(*peer).and_then(stamp_of) {
                record(&shared.relay_us, monotonic_us().saturating_sub(stamp));
            }
        }
    }
}

async fn attend(
    mut seat: Seat,
    shared: Arc<Shared>,
    mut window: watch::Receiver<Option<Window>>,
    frame_period: Duration,
    frame_bytes: usize,
) -> anyhow::Result<Outcome> {
    let mut buffer = [0u8; DATAGRAM_BYTES];
    let mut seen = vec![0u64; seat.peers.len()];
    let mut outcome = Outcome::default();
    let mut announced = false;
    let mut plan: Option<Window> = None;
    let mut next_frame = Instant::now();
    loop {
        let wake = Instant::from_std(seat.client.next_timeout());
        let stop_at = plan.map(|plan| plan.until + LINGER);
        let speak = plan.filter(|plan| seat.speaking && next_frame < plan.until);
        tokio::select! {
            received = seat.socket.recv_from(&mut buffer) => {
                let (length, source) = received.context("receiving a datagram")?;
                seat.client.handle(std::time::Instant::now(), source, &buffer[..length]);
            }
            _ = tokio::time::sleep_until(wake) => {
                seat.client.timeout(std::time::Instant::now());
            }
            _ = tokio::time::sleep_until(next_frame), if speak.is_some() => {
                let payload = frame(monotonic_us(), frame_bytes);
                if seat.client.send_frame(std::time::Instant::now(), &payload) {
                    outcome.sent += 1;
                }
                next_frame += frame_period;
            }
            changed = window.changed(), if plan.is_none() => {
                if changed.is_err() {
                    bail!("the voice run was abandoned");
                }
                plan = *window.borrow();
                if let Some(plan) = plan {
                    next_frame = plan.from;
                }
            }
            _ = sleep_until_option(stop_at) => break,
        }
        let socket = &seat.socket;
        seat.client.drain(&mut |destination, payload| {
            let _ = socket.try_send_to(payload, destination);
        });
        harvest(&seat, &mut seen, &shared);
        if !announced && seat.client.connected() {
            announced = true;
            shared.connected.fetch_add(1, Ordering::Relaxed);
        }
    }
    outcome.received = seen.iter().sum();
    Ok(outcome)
}

async fn sleep_until_option(deadline: Option<Instant>) {
    match deadline {
        Some(deadline) => tokio::time::sleep_until(deadline).await,
        None => std::future::pending().await,
    }
}

pub async fn run(http: &Http, gateway_url: &str, args: &VoiceArgs) -> anyhow::Result<()> {
    let fixture = Fixture::load(&args.state)?;
    ensure!(
        args.participants >= 2,
        "a voice room needs two participants"
    );
    ensure!(
        fixture.accounts.len() >= args.participants,
        "the fixture holds {} accounts for {} participants",
        fixture.accounts.len(),
        args.participants
    );
    let speakers = args.speakers.unwrap_or(args.participants);
    ensure!(
        speakers <= args.participants,
        "more speakers than participants"
    );
    let accounts = &fixture.accounts[..args.participants];
    let tokens: Vec<String> = accounts
        .iter()
        .map(|account| account.token.clone())
        .collect();
    let fleet = Fleet::launch(gateway_url, &tokens, tokens.len());
    let identified = fleet
        .settle(tokens.len(), Duration::from_secs(args.connect_timeout_secs))
        .await;
    ensure!(
        identified == tokens.len(),
        "{identified} of {} gateway sessions identified",
        tokens.len()
    );

    let mut joined = Vec::with_capacity(accounts.len());
    for account in accounts {
        let answer = http
            .expect(
                Method::POST,
                "/voice/join",
                Some(&account.token),
                Some(&json!({
                    "guild_id": fixture.guild_id,
                    "channel_id": fixture.voice_channel,
                })),
            )
            .await
            .with_context(|| format!("{} joins the voice channel", account.username))?;
        ensure!(answer["mode"] == "sfu", "voice mode is {}", answer["mode"]);
        let token = answer["token"]
            .as_str()
            .context("the join answer carries no voice token")?
            .to_string();
        joined.push(token);
    }

    let everyone: Vec<UserId> = accounts.iter().map(|account| account.id).collect();
    let mut seats = Vec::with_capacity(accounts.len());
    let negotiation = Instant::now();
    for (index, (account, voice_token)) in accounts.iter().zip(&joined).enumerate() {
        let socket = UdpSocket::bind("127.0.0.1:0").await?;
        let local = socket.local_addr()?;
        let mut client = SfuClient::new(account.id, local, std::time::Instant::now());
        let peers: Vec<UserId> = everyone
            .iter()
            .copied()
            .filter(|peer| *peer != account.id)
            .collect();
        let (sdp, subscriptions) = client.offer(&peers).context("building the SDP offer")?;
        let answer = http
            .expect(
                Method::POST,
                "/voice/sfu",
                Some(&account.token),
                Some(&json!({
                    "token": voice_token,
                    "sdp": sdp,
                    "subscriptions": subscriptions,
                })),
            )
            .await
            .with_context(|| format!("{} negotiates with the SFU", account.username))?;
        let answer_sdp = answer["sdp"].as_str().context("the SFU sent no answer")?;
        ensure!(client.accept(answer_sdp), "the SFU answer was refused");
        seats.push(Seat {
            client,
            socket,
            peers,
            speaking: index < speakers,
        });
    }
    let negotiated_ms = negotiation.elapsed().as_millis() as u64;

    let shared = Arc::new(Shared::default());
    let (plan, plan_rx) = watch::channel(None);
    let frame_period = Duration::from_millis(args.frame_ms.max(1));
    let mut tasks = Vec::with_capacity(seats.len());
    for seat in seats {
        tasks.push(tokio::spawn(attend(
            seat,
            shared.clone(),
            plan_rx.clone(),
            frame_period,
            args.frame_bytes,
        )));
    }
    let connect_deadline = Instant::now() + Duration::from_secs(args.connect_timeout_secs);
    while shared.connected.load(Ordering::Relaxed) < args.participants
        && Instant::now() < connect_deadline
    {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let connected = shared.connected.load(Ordering::Relaxed);
    let from = Instant::now() + Duration::from_millis(200);
    let until = from + Duration::from_secs(args.seconds);
    info!(connected, negotiated_ms, "DTLS-SRTP sessions up, speaking");
    let _ = plan.send(Some(Window { from, until }));

    let mut sent = 0u64;
    let mut received = 0u64;
    let mut failures = 0usize;
    for task in tasks {
        match task.await {
            Ok(Ok(outcome)) => {
                sent += outcome.sent;
                received += outcome.received;
            }
            _ => failures += 1,
        }
    }
    for account in accounts {
        let _ = http
            .call(
                Method::POST,
                "/voice/leave",
                Some(&account.token),
                None,
                &[],
            )
            .await;
    }
    fleet.shutdown().await;

    let listeners = args.participants as u64 - 1;
    let expected = sent * listeners;
    let relay = sorted(&shared.relay_us);
    let loss = if expected == 0 {
        0.0
    } else {
        1.0 - received as f64 / expected as f64
    };
    println!(
        "participants: {}, speakers: {speakers}, DTLS-SRTP connected: {connected}, task failures: {failures}",
        args.participants
    );
    println!("negotiation of every participant through POST /voice/sfu: {negotiated_ms} ms");
    println!(
        "frames sent: {sent}, frames received: {received}/{expected}, loss {:.3} %",
        loss * 100.0
    );
    println!("{}", distribution("relay latency through the SFU", &relay));
    let summary = json!({
        "mode": "voice",
        "participants": args.participants,
        "speakers": speakers,
        "seconds": args.seconds,
        "frame_ms": args.frame_ms,
        "frame_bytes": args.frame_bytes,
        "connected": connected,
        "task_failures": failures,
        "negotiated_ms": negotiated_ms,
        "frames_sent": sent,
        "frames_received": received,
        "frames_expected": expected,
        "loss_ratio": loss,
        "relay": distribution_json(&relay),
    });
    println!("summary {summary}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_carry_their_send_stamp() {
        let payload = frame(1_234_567, 120);
        assert_eq!(payload.len(), 120);
        assert_eq!(stamp_of(&payload), Some(1_234_567));
        assert_eq!(frame(9, 2).len(), STAMP_BYTES);
        assert_eq!(stamp_of(&[1, 2, 3]), None);
    }
}
