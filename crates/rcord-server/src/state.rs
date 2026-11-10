use crate::config::Config;
use rcord_db::Db;
use rcord_proto::gateway::GatewayFrame;
use rcord_proto::ids::SnowflakeGenerator;
use std::sync::Arc;
use tokio::sync::{broadcast, Mutex, Semaphore};

#[derive(Clone)]
pub struct AppState {
    pub db: Db,
    pub config: Config,
    pub ids: Arc<Mutex<SnowflakeGenerator>>,
    pub events: broadcast::Sender<GatewayFrame>,
    pub ws_connections: Arc<Semaphore>,
}

impl AppState {
    pub fn new(db: Db, config: Config) -> Self {
        let (events, _) = broadcast::channel(1024);
        let ws_connections = Arc::new(Semaphore::new(config.max_ws_connections));
        Self {
            db,
            config,
            ids: Arc::new(Mutex::new(SnowflakeGenerator::new(1))),
            events,
            ws_connections,
        }
    }

    pub async fn next_id(&self) -> rcord_proto::ids::Snowflake {
        self.ids.lock().await.generate()
    }
}
