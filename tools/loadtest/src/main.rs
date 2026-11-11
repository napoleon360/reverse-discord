use anyhow::Context;
use clap::Parser;
use futures_util::{Sink, SinkExt, StreamExt};
use rcord_client_core::api::RestClient;
use rcord_common::time::unix_now_ms;
use rcord_proto::gateway::{GatewayFrame, Identify, Opcode};
use rcord_proto::rest::ChannelType;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;
use tokio::sync::watch;
use tokio::time::{interval_at, Instant, Interval, MissedTickBehavior};
use tokio_tungstenite::connect_async;
use tokio_tungstenite::tungstenite::{Error as WsError, Message};
use tracing::{info, warn};

const PROBE_PREFIX: &str = "loadtest-probe:";
const CONNECT_RETRY_FLOOR: Duration = Duration::from_millis(250);
const CONNECT_RETRY_CEILING: Duration = Duration::from_secs(5);
const HTTP_TOO_MANY_REQUESTS: u16 = 429;
const DEFAULT_HEARTBEAT_MS: u64 = 45_000;
const MIN_HEARTBEAT_MS: u64 = 1_000;
const POLL_INTERVAL: Duration = Duration::from_millis(50);
const DRAIN_DELAY: Duration = Duration::from_secs(1);
const SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Parser)]
struct Args {
    #[arg(long, default_value = "ws://127.0.0.1:8080/gateway")]
    url: String,
    #[arg(long, default_value = "http://127.0.0.1:8080")]
    api: String,
    #[arg(long, default_value_t = 10)]
    clients: usize,
    #[arg(long, default_value_t = 10)]
    messages: usize,
    #[arg(long, default_value_t = 600)]
    interval_ms: u64,
    #[arg(long, default_value_t = 15)]
    connect_timeout_secs: u64,
}

#[derive(Default)]
struct Stats {
    established: AtomicUsize,
    failed: AtomicUsize,
    throttled: AtomicUsize,
    handshake_ms: Mutex<Vec<u64>>,
    delivery_ms: Mutex<Vec<u64>>,
}

fn record(samples: &Mutex<Vec<u64>>, value: u64) {
    samples
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push(value);
}

fn sorted(samples: &Mutex<Vec<u64>>) -> Vec<u64> {
    let mut values = samples
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    values.sort_unstable();
    values
}

fn percentile(sorted: &[u64], fraction: f64) -> Option<u64> {
    if sorted.is_empty() {
        return None;
    }
    let rank = (fraction * sorted.len() as f64).ceil() as usize;
    sorted.get(rank.clamp(1, sorted.len()) - 1).copied()
}

fn millis(value: Option<u64>) -> String {
    value.map_or_else(|| "n/a".to_string(), |ms| format!("{ms} ms"))
}

fn heartbeat_period(hello: &GatewayFrame) -> Duration {
    let requested = hello
        .d
        .as_ref()
        .and_then(|data| data.get("heartbeat_interval"))
        .and_then(serde_json::Value::as_u64)
        .unwrap_or(DEFAULT_HEARTBEAT_MS);
    Duration::from_millis(requested.max(MIN_HEARTBEAT_MS))
}

fn probe_sent_at(frame: &GatewayFrame) -> Option<u64> {
    frame
        .d
        .as_ref()?
        .get("content")?
        .as_str()?
        .strip_prefix(PROBE_PREFIX)?
        .parse()
        .ok()
}

async fn send<S>(sink: &mut S, frame: &GatewayFrame) -> anyhow::Result<()>
where
    S: Sink<Message> + Unpin,
    S::Error: std::error::Error + Send + Sync + 'static,
{
    sink.send(Message::Text(serde_json::to_string(frame)?.into()))
        .await?;
    Ok(())
}

async fn next_beat(heartbeat: &mut Option<Interval>) {
    match heartbeat {
        Some(timer) => {
            timer.tick().await;
        }
        None => std::future::pending().await,
    }
}

fn throttle_delay(error: &WsError) -> Option<Duration> {
    let WsError::Http(response) = error else {
        return None;
    };
    if response.status().as_u16() != HTTP_TOO_MANY_REQUESTS {
        return None;
    }
    let advised = response
        .headers()
        .get("retry-after")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.trim().parse::<u64>().ok())
        .map(Duration::from_secs)
        .unwrap_or(CONNECT_RETRY_FLOOR);
    Some(advised.clamp(CONNECT_RETRY_FLOOR, CONNECT_RETRY_CEILING))
}

async fn one_client(
    url: &str,
    token: &str,
    stats: &Stats,
    mut stop: watch::Receiver<bool>,
) -> anyhow::Result<()> {
    let (ws, started) = loop {
        let attempt = Instant::now();
        let error = match connect_async(url).await {
            Ok((ws, _)) => break (ws, attempt),
            Err(error) => error,
        };
        let Some(delay) = throttle_delay(&error) else {
            return Err(error.into());
        };
        stats.throttled.fetch_add(1, Ordering::Relaxed);
        tokio::select! {
            _ = tokio::time::sleep(delay) => {}
            changed = stop.changed() => {
                if changed.is_err() || *stop.borrow() {
                    anyhow::bail!("stopped while waiting for a connection slot");
                }
            }
        }
    };
    let (mut sink, mut stream) = ws.split();
    let mut heartbeat: Option<Interval> = None;
    let mut last_seq: Option<u64> = None;

    loop {
        tokio::select! {
            changed = stop.changed() => {
                if changed.is_err() || *stop.borrow() {
                    break;
                }
            }
            _ = next_beat(&mut heartbeat) => {
                send(&mut sink, &GatewayFrame::heartbeat(last_seq)).await?;
            }
            incoming = stream.next() => {
                let Some(message) = incoming else { break };
                let Message::Text(text) = message? else { continue };
                let frame: GatewayFrame = serde_json::from_str(&text)?;
                match frame.op {
                    Opcode::HELLO => {
                        let period = heartbeat_period(&frame);
                        let mut timer = interval_at(Instant::now() + period, period);
                        timer.set_missed_tick_behavior(MissedTickBehavior::Delay);
                        heartbeat = Some(timer);
                        let identify = GatewayFrame {
                            op: Opcode::IDENTIFY,
                            d: Some(serde_json::to_value(Identify {
                                token: token.to_string(),
                                compress: false,
                            })?),
                            s: None,
                            t: None,
                        };
                        send(&mut sink, &identify).await?;
                    }
                    Opcode::HEARTBEAT => {
                        send(&mut sink, &GatewayFrame::heartbeat(last_seq)).await?;
                    }
                    Opcode::INVALID_SESSION => anyhow::bail!("gateway rejected the session"),
                    Opcode::DISPATCH => {
                        last_seq = frame.s.or(last_seq);
                        match frame.t.as_deref() {
                            Some("READY") => {
                                stats.established.fetch_add(1, Ordering::Relaxed);
                                record(&stats.handshake_ms, started.elapsed().as_millis() as u64);
                            }
                            Some("MESSAGE_CREATE") => {
                                if let Some(sent_at) = probe_sent_at(&frame) {
                                    let latency = unix_now_ms().saturating_sub(sent_at);
                                    record(&stats.delivery_ms, latency);
                                }
                            }
                            _ => {}
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    let _ = sink.close().await;
    Ok(())
}

async fn wait_for_clients(stats: &Stats, clients: usize, timeout: Duration) {
    let deadline = Instant::now() + timeout;
    loop {
        let settled =
            stats.established.load(Ordering::Relaxed) + stats.failed.load(Ordering::Relaxed);
        if settled >= clients || Instant::now() >= deadline {
            return;
        }
        tokio::time::sleep(POLL_INTERVAL).await;
    }
}

fn print_report(stats: &Stats, clients: usize, probes_sent: usize) {
    let established = stats.established.load(Ordering::Relaxed);
    let handshake = sorted(&stats.handshake_ms);
    let delivery = sorted(&stats.delivery_ms);
    println!("connections established: {established}/{clients}");
    println!(
        "connections failed: {}",
        stats.failed.load(Ordering::Relaxed)
    );
    println!(
        "connection attempts throttled (HTTP 429) and retried: {}",
        stats.throttled.load(Ordering::Relaxed)
    );
    println!(
        "handshake latency: p50 {}, p95 {}",
        millis(percentile(&handshake, 0.50)),
        millis(percentile(&handshake, 0.95))
    );
    println!(
        "probe messages sent: {probes_sent}, deliveries received: {}/{}",
        delivery.len(),
        probes_sent * established
    );
    println!(
        "delivery latency: p50 {}, p95 {}",
        millis(percentile(&delivery, 0.50)),
        millis(percentile(&delivery, 0.95))
    );
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    rcord_common::logging::init();
    let args = Args::parse();
    info!(clients = args.clients, url = %args.url, api = %args.api, "starting loadtest");

    let stamp = unix_now_ms();
    let username = format!("loadtest_{stamp}_{}", std::process::id() % 100_000);
    let password = format!("lt-{stamp}-{}-probe", std::process::id());
    let mut api = RestClient::new(args.api.clone());
    let session = api
        .register(&username, &password)
        .await
        .context("registering the loadtest user")?;
    let guild = api.create_guild("loadtest").await?;
    let channel = api
        .list_channels(guild.id)
        .await?
        .into_iter()
        .find(|channel| channel.kind == ChannelType::Text)
        .context("the loadtest guild has no text channel")?;

    let stats = Arc::new(Stats::default());
    let (stop_tx, stop_rx) = watch::channel(false);
    let mut handles = Vec::with_capacity(args.clients);
    for index in 0..args.clients {
        let url = args.url.clone();
        let token = session.token.clone();
        let stats = stats.clone();
        let stop = stop_rx.clone();
        handles.push(tokio::spawn(async move {
            if let Err(error) = one_client(&url, &token, &stats, stop).await {
                stats.failed.fetch_add(1, Ordering::Relaxed);
                warn!(index, %error, "client failed");
            }
        }));
    }
    drop(stop_rx);

    let timeout = Duration::from_secs(args.connect_timeout_secs);
    wait_for_clients(&stats, args.clients, timeout).await;
    info!(
        established = stats.established.load(Ordering::Relaxed),
        "clients identified, sending probes"
    );

    let mut probes_sent = 0usize;
    for _ in 0..args.messages {
        let content = format!("{PROBE_PREFIX}{}", unix_now_ms());
        match api.send_message(channel.id, &content).await {
            Ok(_) => probes_sent += 1,
            Err(error) => warn!(%error, "probe message failed"),
        }
        tokio::time::sleep(Duration::from_millis(args.interval_ms)).await;
    }

    tokio::time::sleep(DRAIN_DELAY).await;
    let _ = stop_tx.send(true);
    for handle in handles {
        let _ = tokio::time::timeout(SHUTDOWN_TIMEOUT, handle).await;
    }

    print_report(&stats, args.clients, probes_sent);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percentiles_use_the_nearest_rank() {
        assert_eq!(percentile(&[], 0.5), None);
        assert_eq!(percentile(&[7], 0.5), Some(7));
        assert_eq!(percentile(&[7], 0.95), Some(7));
        let values: Vec<u64> = (1..=100).collect();
        assert_eq!(percentile(&values, 0.50), Some(50));
        assert_eq!(percentile(&values, 0.95), Some(95));
        assert_eq!(percentile(&values, 1.0), Some(100));
        assert_eq!(percentile(&[10, 20, 30, 40], 0.50), Some(20));
        assert_eq!(percentile(&[10, 20, 30, 40], 0.95), Some(40));
    }

    #[test]
    fn only_http_429_refusals_are_retried_within_bounds() {
        let refusal = |status: u16, retry_after: Option<&str>| {
            let mut builder =
                tokio_tungstenite::tungstenite::http::Response::builder().status(status);
            if let Some(value) = retry_after {
                builder = builder.header("retry-after", value);
            }
            WsError::Http(builder.body(None::<Vec<u8>>).expect("response"))
        };
        assert_eq!(
            throttle_delay(&refusal(429, Some("2"))),
            Some(Duration::from_secs(2))
        );
        assert_eq!(
            throttle_delay(&refusal(429, Some("600"))),
            Some(CONNECT_RETRY_CEILING)
        );
        assert_eq!(
            throttle_delay(&refusal(429, Some("0"))),
            Some(CONNECT_RETRY_FLOOR)
        );
        assert_eq!(
            throttle_delay(&refusal(429, None)),
            Some(CONNECT_RETRY_FLOOR)
        );
        assert_eq!(throttle_delay(&refusal(503, Some("2"))), None);
        assert_eq!(throttle_delay(&WsError::ConnectionClosed), None);
    }

    #[test]
    fn samples_are_sorted_before_reporting() {
        let samples = Mutex::new(Vec::new());
        for value in [30, 10, 20] {
            record(&samples, value);
        }
        assert_eq!(sorted(&samples), [10, 20, 30]);
        assert_eq!(millis(Some(12)), "12 ms");
        assert_eq!(millis(None), "n/a");
    }

    #[test]
    fn extracts_probe_timestamps_and_heartbeat_period() {
        let probe = GatewayFrame::dispatch(
            3,
            "MESSAGE_CREATE",
            serde_json::json!({ "content": "loadtest-probe:1700000000123" }),
        );
        assert_eq!(probe_sent_at(&probe), Some(1_700_000_000_123));
        let chat = serde_json::json!({ "content": "hi" });
        let chat = GatewayFrame::dispatch(4, "MESSAGE_CREATE", chat);
        assert_eq!(probe_sent_at(&chat), None);
        let delivered: GatewayFrame = serde_json::from_str(
            r#"{"op":0,"s":5,"t":"MESSAGE_CREATE","d":{"id":"9007199254740993","channel_id":"9007199254740994","guild_id":"9007199254740995","author_id":"9007199254740996","content":"loadtest-probe:1700000000456","reply_to":null}}"#,
        )
        .expect("dispatch with string identifiers");
        assert_eq!(probe_sent_at(&delivered), Some(1_700_000_000_456));
        let event: rcord_proto::gateway::MessageCreate =
            serde_json::from_value(delivered.d.unwrap_or_default()).expect("typed payload");
        assert_eq!(event.id.as_u64(), 9_007_199_254_740_993);
        assert_eq!(event.channel_id.as_u64(), 9_007_199_254_740_994);
        assert_eq!(probe_sent_at(&GatewayFrame::heartbeat_ack()), None);

        assert_eq!(
            heartbeat_period(&GatewayFrame::hello(30_000)),
            Duration::from_millis(30_000)
        );
        assert_eq!(
            heartbeat_period(&GatewayFrame::hello(1)),
            Duration::from_millis(MIN_HEARTBEAT_MS)
        );
    }
}
