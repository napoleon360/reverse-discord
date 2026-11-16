use crate::auth::vault::TotpVault;
use crate::config::{Config, HttpPolicy};
use crate::error::{AppError, AppResult};
use crate::gateway::dispatcher::GatewayEvent;
use crate::gateway::relay::RelayHub;
use crate::gateway::voice_state::VoiceRegistry;
use crate::middleware::rate_limit::RateLimiter;
use crate::sfu_link::SfuLink;
use rcord_db::Db;
use rcord_proto::calls::CALL_RING_TIMEOUT_SECS;
use rcord_proto::ids::SnowflakeGenerator;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::sync::{broadcast, Mutex, Semaphore};

const IMAGE_JOB_SLOTS: usize = 2;

#[derive(Clone)]
pub struct AppState {
    pub db: Db,
    pub config: Config,
    pub http: Arc<HttpPolicy>,
    pub totp_vault: Arc<TotpVault>,
    pub ids: Arc<Mutex<SnowflakeGenerator>>,
    pub events: broadcast::Sender<GatewayEvent>,
    pub ws_connections: Arc<Semaphore>,
    pub rate_limiter: Arc<RateLimiter>,
    pub voice: Arc<VoiceRegistry>,
    pub relay: Arc<RelayHub>,
    pub relay_connections: Arc<Semaphore>,
    pub sfu: Arc<SfuLink>,
    pub image_jobs: Arc<Semaphore>,
    pub call_ring_timeout: Duration,
    pub started_at: Instant,
}

impl AppState {
    pub fn new(db: Db, config: Config) -> Self {
        let (events, _) = broadcast::channel(config.gateway_event_buffer.max(1));
        let ws_connections = Arc::new(Semaphore::new(config.max_ws_connections));
        let relay_connections = Arc::new(Semaphore::new(config.max_ws_connections));
        let sfu = Arc::new(SfuLink::new(
            config.voice_control_addr.clone(),
            &config.voice_token_secret,
        ));
        let totp_vault = Arc::new(TotpVault::from_sources(&[&config.voice_token_secret]));
        Self {
            db,
            config,
            http: Arc::new(HttpPolicy::default()),
            totp_vault,
            ids: Arc::new(Mutex::new(SnowflakeGenerator::new(1))),
            events,
            ws_connections,
            rate_limiter: Arc::new(RateLimiter::default()),
            voice: Arc::new(VoiceRegistry::default()),
            relay: Arc::new(RelayHub::default()),
            relay_connections,
            sfu,
            image_jobs: Arc::new(Semaphore::new(IMAGE_JOB_SLOTS)),
            call_ring_timeout: Duration::from_secs(CALL_RING_TIMEOUT_SECS),
            started_at: Instant::now(),
        }
    }

    pub fn now_secs() -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|elapsed| elapsed.as_secs())
            .unwrap_or_default()
    }

    pub async fn next_id(&self) -> rcord_proto::ids::Snowflake {
        self.ids.lock().await.generate()
    }

    pub fn throttle(&self, key: &str, limit: u32, period: Duration) -> AppResult<()> {
        if self.rate_limiter.allow(key, limit, period) {
            Ok(())
        } else {
            Err(AppError::TooManyRequests)
        }
    }
}
