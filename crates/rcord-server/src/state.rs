use crate::config::Config;
use crate::error::{AppError, AppResult};
use crate::gateway::dispatcher::GatewayEvent;
use crate::gateway::voice_state::VoiceRegistry;
use crate::middleware::rate_limit::RateLimiter;
use rcord_db::Db;
use rcord_proto::ids::SnowflakeGenerator;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{broadcast, Mutex, Semaphore};

#[derive(Clone)]
pub struct AppState {
    pub db: Db,
    pub config: Config,
    pub ids: Arc<Mutex<SnowflakeGenerator>>,
    pub events: broadcast::Sender<GatewayEvent>,
    pub ws_connections: Arc<Semaphore>,
    pub rate_limiter: Arc<RateLimiter>,
    pub voice: Arc<VoiceRegistry>,
}

impl AppState {
    pub fn new(db: Db, config: Config) -> Self {
        let (events, _) = broadcast::channel(config.gateway_event_buffer.max(1));
        let ws_connections = Arc::new(Semaphore::new(config.max_ws_connections));
        Self {
            db,
            config,
            ids: Arc::new(Mutex::new(SnowflakeGenerator::new(1))),
            events,
            ws_connections,
            rate_limiter: Arc::new(RateLimiter::default()),
            voice: Arc::new(VoiceRegistry::default()),
        }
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
