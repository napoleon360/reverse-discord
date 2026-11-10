use crate::config::Config;
use rcord_db::Db;
use rcord_proto::gateway::GatewayFrame;
use rcord_proto::ids::SnowflakeGenerator;
use std::sync::Arc;
use tokio::sync::{broadcast, Mutex};

#[derive(Clone)]
pub struct AppState {
    pub db: Db,
    pub config: Config,
    pub ids: Arc<Mutex<SnowflakeGenerator>>,
    pub events: broadcast::Sender<GatewayFrame>,
}

impl AppState {
    pub fn new(db: Db, config: Config) -> Self {
        let (events, _) = broadcast::channel(1024);
        Self {
            db,
            config,
            ids: Arc::new(Mutex::new(SnowflakeGenerator::new(1))),
            events,
        }
    }

    pub async fn next_id(&self) -> rcord_proto::ids::Snowflake {
        self.ids.lock().await.generate()
    }
}
