mod fixture;
mod http;
mod rest;
mod voice;

use anyhow::Context;
use clap::{Parser, Subcommand};
use futures_util::{Sink, SinkExt, StreamExt};
use http::{Http, Tally};
use rcord_common::time::unix_now_ms;
use rcord_proto::gateway::{GatewayFrame, Identify, Opcode};
use rcord_proto::ids::ChannelId;
use rcord_proto::rest::{Channel, ChannelType, Guild, SessionResponse};
use reqwest::Method;
use serde_json::json;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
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

static EPOCH: OnceLock<std::time::Instant> = OnceLock::new();

#[derive(Parser)]
struct Args {
    #[arg(long, global = true, default_value = "ws://127.0.0.1:8080/gateway")]
    url: String,
    #[arg(long, global = true, default_value = "http://127.0.0.1:8080")]
    api: String,
    #[arg(long, default_value_t = 10)]
    clients: usize,
    #[arg(long, default_value_t = 10)]
    messages: usize,
    #[arg(long, default_value_t = 600)]
    interval_ms: u64,
    #[arg(long, default_value_t = 15)]
    connect_timeout_secs: u64,
    #[arg(long)]
    state: Option<PathBuf>,
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    Setup(fixture::SetupArgs),
    Seed(fixture::SeedArgs),
    Rest(rest::RestArgs),
    Voice(voice::VoiceArgs),
}

#[derive(Default)]
struct Stats {
    established: AtomicUsize,
    failed: AtomicUsize,
    throttled: AtomicUsize,
    handshake_us: Mutex<Vec<u64>>,
    delivery_us: Mutex<Vec<u64>>,
}

pub(crate) fn monotonic_us() -> u64 {
    EPOCH
        .get_or_init(std::time::Instant::now)
        .elapsed()
        .as_micros() as u64
}

pub(crate) fn record(samples: &Mutex<Vec<u64>>, value: u64) {
    samples
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push(value);
}

pub(crate) fn sorted(samples: &Mutex<Vec<u64>>) -> Vec<u64> {
    let mut values = samples
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    values.sort_unstable();
    values
}

pub(crate) fn percentile(sorted: &[u64], fraction: f64) -> Option<u64> {
    if sorted.is_empty() {
        return None;
    }
    let rank = (fraction * sorted.len() as f64).ceil() as usize;
    sorted.get(rank.clamp(1, sorted.len()) - 1).copied()
}

pub(crate) fn millis(value: Option<u64>) -> String {
    value.map_or_else(|| "n/a".to_string(), |ms| format!("{ms} ms"))
}

pub(crate) fn precise(micros: Option<u64>) -> String {
    micros.map_or_else(
        || "n/a".to_string(),
        |us| format!("{:.3} ms", us as f64 / 1000.0),
    )
}

pub(crate) fn distribution(label: &str, sorted: &[u64]) -> String {
    format!(
        "{label}: n={}, p50 {}, p95 {}, p99 {}, max {}",
        sorted.len(),
        precise(percentile(sorted, 0.50)),
        precise(percentile(sorted, 0.95)),
        precise(percentile(sorted, 0.99)),
        precise(sorted.last().copied())
    )
}

pub(crate) fn distribution_json(sorted: &[u64]) -> serde_json::Value {
    let mean = if sorted.is_empty() {
        None
    } else {
        Some(sorted.iter().sum::<u64>() / sorted.len() as u64)
    };
    json!({
        "count": sorted.len(),
        "p50_us": percentile(sorted, 0.50),
        "p95_us": percentile(sorted, 0.95),
        "p99_us": percentile(sorted, 0.99),
        "max_us": sorted.last(),
        "mean_us": mean,
    })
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
                                intents: None,
                                shard: None,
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
                                record(&stats.handshake_us, started.elapsed().as_micros() as u64);
                            }
                            Some("MESSAGE_CREATE") => {
                                if let Some(sent_at) = probe_sent_at(&frame) {
                                    let latency = monotonic_us().saturating_sub(sent_at);
                                    record(&stats.delivery_us, latency);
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

pub(crate) struct Fleet {
    stats: Arc<Stats>,
    stop: watch::Sender<bool>,
    handles: Vec<tokio::task::JoinHandle<()>>,
}

impl Fleet {
    pub(crate) fn launch(url: &str, tokens: &[String], clients: usize) -> Self {
        let stats = Arc::new(Stats::default());
        let (stop, stop_rx) = watch::channel(false);
        let mut handles = Vec::with_capacity(clients);
        for index in 0..clients {
            let url = url.to_string();
            let token = tokens[index % tokens.len()].clone();
            let stats = stats.clone();
            let stop = stop_rx.clone();
            handles.push(tokio::spawn(async move {
                if let Err(error) = one_client(&url, &token, &stats, stop).await {
                    stats.failed.fetch_add(1, Ordering::Relaxed);
                    warn!(index, %error, "client failed");
                }
            }));
        }
        Self {
            stats,
            stop,
            handles,
        }
    }

    pub(crate) async fn settle(&self, clients: usize, timeout: Duration) -> usize {
        wait_for_clients(&self.stats, clients, timeout).await;
        self.stats.established.load(Ordering::Relaxed)
    }

    pub(crate) async fn shutdown(self) -> Arc<Stats> {
        let _ = self.stop.send(true);
        for handle in self.handles {
            let _ = tokio::time::timeout(SHUTDOWN_TIMEOUT, handle).await;
        }
        self.stats
    }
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

struct Campaign {
    clients: usize,
    probes_sent: usize,
    ramp_up_ms: u64,
    posts: Tally,
}

fn print_report(stats: &Stats, campaign: &Campaign) {
    let established = stats.established.load(Ordering::Relaxed);
    let failed = stats.failed.load(Ordering::Relaxed);
    let throttled = stats.throttled.load(Ordering::Relaxed);
    let handshake = sorted(&stats.handshake_us);
    let delivery = sorted(&stats.delivery_us);
    let expected = campaign.probes_sent * established;
    let posts = campaign.posts.sorted();
    println!(
        "connections established: {established}/{}",
        campaign.clients
    );
    println!("connections failed: {failed}");
    println!("connection attempts throttled (HTTP 429) and retried: {throttled}");
    println!(
        "ramp-up until every client is identified: {}",
        millis(Some(campaign.ramp_up_ms))
    );
    println!("{}", distribution("handshake latency", &handshake));
    println!(
        "probe messages sent: {}, deliveries received: {}/{expected}",
        campaign.probes_sent,
        delivery.len()
    );
    println!("{}", distribution("delivery latency", &delivery));
    println!(
        "{} (throttled {}, failed {})",
        distribution("probe POST latency", &posts),
        campaign.posts.throttled,
        campaign.posts.failed
    );
    let summary = json!({
        "mode": "gateway",
        "clients": campaign.clients,
        "established": established,
        "failed": failed,
        "throttled_connects": throttled,
        "ramp_up_ms": campaign.ramp_up_ms,
        "probes_sent": campaign.probes_sent,
        "deliveries": delivery.len(),
        "deliveries_expected": expected,
        "handshake": distribution_json(&handshake),
        "delivery": distribution_json(&delivery),
        "post": distribution_json(&posts),
        "post_throttled": campaign.posts.throttled,
        "post_failed": campaign.posts.failed,
    });
    println!("summary {summary}");
}

async fn standalone_target(http: &Http) -> anyhow::Result<(Vec<String>, ChannelId)> {
    let stamp = unix_now_ms();
    let username = format!("loadtest_{stamp}_{}", std::process::id() % 100_000);
    let password = format!("lt-{stamp}-{}-probe", std::process::id());
    let session: SessionResponse = serde_json::from_value(
        http.expect(
            Method::POST,
            "/auth/register",
            None,
            Some(&json!({ "username": username, "password": password })),
        )
        .await
        .context("registering the loadtest user")?,
    )?;
    let guild: Guild = serde_json::from_value(
        http.expect(
            Method::POST,
            "/guilds",
            Some(&session.token),
            Some(&json!({ "name": "loadtest" })),
        )
        .await?,
    )?;
    let channels: Vec<Channel> = serde_json::from_value(
        http.expect(
            Method::GET,
            &format!("/guilds/{}/channels", guild.id),
            Some(&session.token),
            None,
        )
        .await?,
    )?;
    let channel = channels
        .into_iter()
        .find(|channel| channel.kind == ChannelType::Text)
        .context("the loadtest guild has no text channel")?;
    Ok((vec![session.token], channel.id))
}

async fn gateway(args: &Args, http: &Http) -> anyhow::Result<()> {
    let (tokens, channel_id) = match &args.state {
        Some(path) => {
            let fixture = fixture::Fixture::load(path)?;
            (fixture.tokens(), fixture.probe_channel)
        }
        None => standalone_target(http).await?,
    };
    info!(
        clients = args.clients,
        url = %args.url,
        api = %args.api,
        senders = tokens.len(),
        "starting the gateway fan-out run"
    );
    let ramp = Instant::now();
    let fleet = Fleet::launch(&args.url, &tokens, args.clients);
    let established = fleet
        .settle(args.clients, Duration::from_secs(args.connect_timeout_secs))
        .await;
    let ramp_up_ms = ramp.elapsed().as_millis() as u64;
    info!(
        established,
        ramp_up_ms, "clients identified, sending probes"
    );

    let mut posts = Tally::default();
    let mut probes_sent = 0usize;
    let path = format!("/channels/{channel_id}/messages");
    for index in 0..args.messages {
        let token = &tokens[index % tokens.len()];
        let content = format!("{PROBE_PREFIX}{}", monotonic_us());
        let reply = http
            .call(
                Method::POST,
                &path,
                Some(token),
                Some(&json!({ "content": content })),
                &[],
            )
            .await;
        if posts.add(&reply) {
            probes_sent += 1;
        } else if let Err(error) = &reply {
            warn!(%error, "probe message failed");
        }
        tokio::time::sleep(Duration::from_millis(args.interval_ms)).await;
    }

    tokio::time::sleep(DRAIN_DELAY).await;
    let stats = fleet.shutdown().await;
    print_report(
        &stats,
        &Campaign {
            clients: args.clients,
            probes_sent,
            ramp_up_ms,
            posts,
        },
    );
    Ok(())
}

fn secured(args: &Args) -> anyhow::Result<()> {
    rcord_proto::transport::require_secure_socket(&args.url)?;
    rcord_proto::transport::require_secure_base(&args.api)?;
    Ok(())
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    rcord_common::logging::init();
    monotonic_us();
    let args = Args::parse();
    secured(&args)?;
    let http = Http::new(&args.api);
    match &args.command {
        None => gateway(&args, &http).await,
        Some(Command::Setup(setup)) => fixture::setup(&http, setup).await,
        Some(Command::Seed(seed)) => fixture::seed(seed).await,
        Some(Command::Rest(rest)) => rest::run(&http, rest).await,
        Some(Command::Voice(voice)) => voice::run(&http, &args.url, voice).await,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn campaigns_reach_this_machine_in_clear_and_others_only_over_tls() {
        let parsed = |extra: &[&str]| {
            let mut argv = vec!["rcord-loadtest"];
            argv.extend_from_slice(extra);
            Args::try_parse_from(argv).expect("arguments")
        };
        assert!(secured(&parsed(&[])).is_ok());
        assert!(secured(&parsed(&[
            "--url",
            "wss://chat.example.org/gateway",
            "--api",
            "https://chat.example.org"
        ]))
        .is_ok());
        assert!(secured(&parsed(&["--url", "ws://192.168.1.20:8080/gateway"])).is_err());
        assert!(secured(&parsed(&["--api", "http://pi.tailnet.ts.net"])).is_err());
    }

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

    #[test]
    fn distributions_report_microseconds_as_milliseconds() {
        assert_eq!(precise(Some(1_234)), "1.234 ms");
        assert_eq!(precise(None), "n/a");
        let values: Vec<u64> = (1..=200).map(|value| value * 10).collect();
        assert_eq!(
            distribution("x", &values),
            "x: n=200, p50 1.000 ms, p95 1.900 ms, p99 1.980 ms, max 2.000 ms"
        );
        let summary = distribution_json(&values);
        assert_eq!(summary["count"], 200);
        assert_eq!(summary["p99_us"], 1_980);
        assert_eq!(summary["mean_us"], 1_005);
        assert_eq!(distribution_json(&[])["p50_us"], serde_json::Value::Null);
        let first = monotonic_us();
        assert!(monotonic_us() >= first);
    }
}
