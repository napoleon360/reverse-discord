use crate::api::embeds::EmbedService;
use crate::api::interactions::InteractionHub;
use crate::auth::vault::TotpVault;
use crate::config::{Config, HttpPolicy};
use crate::error::{AppError, AppResult};
use crate::gateway::activities::ActivityHub;
use crate::gateway::bots::BotRegistry;
use crate::gateway::dispatcher::{self, GatewayEvent, Scope};
use crate::gateway::relay::RelayHub;
use crate::gateway::voice_state::VoiceRegistry;
use crate::gateway::whiteboard::WhiteboardHub;
use crate::hardening::{DiskUsage, SecurityPolicy};
use crate::middleware::rate_limit::RateLimiter;
use crate::sfu_link::SfuLink;
use crate::storage::signed_url::AccessEpochs;
use crate::storage::unfurl::Network;
use crate::stream_preview::StreamPreviews;
use rcord_db::Db;
use rcord_proto::calls::CALL_RING_TIMEOUT_SECS;
use rcord_proto::gateway::ATTACHMENT_LINKS_CLOSED;
use rcord_proto::ids::{GuildId, SnowflakeGenerator, UserId};
use std::sync::{Arc, OnceLock, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::sync::broadcast::error::SendError;
use tokio::sync::{broadcast, Mutex, Semaphore};

const IMAGE_JOB_SLOTS: usize = 2;
const ANNOUNCEMENT_PACE: Duration = Duration::from_millis(200);
pub const LINKS_CLOSED_GAP: Duration = Duration::from_secs(5);

#[derive(Clone, Copy, Debug, Default)]
struct LinksTold {
    last: Option<Instant>,
    owed: bool,
}

#[derive(Clone)]
pub struct EventBus {
    sender: broadcast::Sender<GatewayEvent>,
    access: Arc<AccessEpochs>,
    links_told: Arc<std::sync::Mutex<LinksTold>>,
    capacity: usize,
}

fn event_guild(event: &GatewayEvent) -> Option<GuildId> {
    match event.scope {
        Scope::Guild(guild_id) | Scope::Closed(guild_id) => Some(guild_id),
        Scope::Channel { guild_id, .. }
        | Scope::Joined { guild_id, .. }
        | Scope::Left { guild_id, .. } => Some(guild_id),
        Scope::User(_) | Scope::Presence(_) => dispatcher::payload_guild_id(&event.frame),
        Scope::Everyone => None,
    }
}

pub fn revokes_access(event: &GatewayEvent) -> bool {
    matches!(event.scope, Scope::Left { .. } | Scope::Closed(_))
        || dispatcher::changes_permissions(&event.frame)
}

impl EventBus {
    pub fn new(capacity: usize, access: Arc<AccessEpochs>) -> Self {
        let capacity = capacity.max(1).next_power_of_two();
        let (sender, _) = broadcast::channel(capacity);
        Self {
            sender,
            access,
            links_told: Arc::default(),
            capacity,
        }
    }

    pub fn send(&self, event: GatewayEvent) -> Result<usize, SendError<GatewayEvent>> {
        if revokes_access(&event) {
            match event_guild(&event) {
                Some(guild_id) => self.access.revoke_guild(guild_id),
                None => self.close_links(),
            }
        }
        self.sender.send(event)
    }

    pub fn close_links(&self) {
        self.access.revoke_all();
        let Some(wait) = self.next_links_notice() else {
            return;
        };
        if wait.is_zero() {
            self.tell_links_closed();
            return;
        }
        let bus = self.clone();
        tokio::spawn(async move {
            tokio::time::sleep(wait).await;
            *bus.links_told() = LinksTold {
                last: Some(Instant::now()),
                owed: false,
            };
            bus.tell_links_closed();
        });
    }

    fn links_told(&self) -> std::sync::MutexGuard<'_, LinksTold> {
        self.links_told
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn next_links_notice(&self) -> Option<Duration> {
        let now = Instant::now();
        let mut told = self.links_told();
        if told.owed {
            return None;
        }
        let wait = told.last.map_or(Duration::ZERO, |last| {
            LINKS_CLOSED_GAP.saturating_sub(now.saturating_duration_since(last))
        });
        if wait.is_zero() {
            told.last = Some(now);
        } else {
            told.owed = true;
        }
        Some(wait)
    }

    fn tell_links_closed(&self) {
        let _ = self.sender.send(GatewayEvent::everyone(
            ATTACHMENT_LINKS_CLOSED,
            serde_json::json!({}),
        ));
    }

    pub fn subscribe(&self) -> broadcast::Receiver<GatewayEvent> {
        self.sender.subscribe()
    }

    pub fn overran(&self, events: &broadcast::Receiver<GatewayEvent>) -> bool {
        events.len() > self.capacity
    }
}

#[derive(Clone)]
pub struct AppState {
    pub db: Db,
    pub config: Config,
    pub http: Arc<HttpPolicy>,
    pub security: Arc<SecurityPolicy>,
    pub disk: Arc<DiskUsage>,
    pub totp_vault: Arc<TotpVault>,
    pub ids: Arc<Mutex<SnowflakeGenerator>>,
    pub events: EventBus,
    pub access: Arc<AccessEpochs>,
    pub ws_connections: Arc<Semaphore>,
    pub ws_lobby: Arc<crate::gateway::admission::Lobby>,
    pub ws_accounts: Arc<crate::gateway::admission::AccountSockets>,
    pub bot_voice_connections: Arc<Semaphore>,
    pub rate_limiter: Arc<RateLimiter>,
    pub voice: Arc<VoiceRegistry>,
    pub rights: Arc<crate::gateway::voice_rights::RightsDesk>,
    pub voice_mls: Arc<crate::gateway::voice_mls::VoiceMlsHub>,
    pub places: Arc<crate::gateway::voice_places::PlaceBook>,
    pub relay: Arc<RelayHub>,
    pub relay_connections: Arc<Semaphore>,
    pub sfu: Arc<SfuLink>,
    pub image_jobs: Arc<Semaphore>,
    pub searches: Arc<crate::api::search::SearchGate>,
    pub uploads: Arc<crate::api::uploads::UploadLedger>,
    pub chunk_writes: Arc<crate::api::upload_sessions::ChunkGate>,
    pub max_upload_bytes: i64,
    pub embeds: Arc<EmbedService>,
    pub outbound: Arc<crate::storage::unfurl::Outbound>,
    pub gifs: Arc<crate::gifs::GifProvider>,
    pub push: Arc<crate::push::PushService>,
    pub whiteboards: Arc<WhiteboardHub>,
    pub activities: Arc<ActivityHub>,
    pub activity_clock: Arc<crate::activity_time::ActivityClock>,
    pub engines: Arc<crate::activities::games::bots::BotService>,
    pub activity_apps: Arc<crate::api::activity_apps::ActivityApps>,
    pub bots: Arc<BotRegistry>,
    pub interactions: Arc<InteractionHub>,
    pub bot_voice: Arc<crate::gateway::bot_voice::BotVoiceHub>,
    pub call_ring_timeout: Duration,
    pub started_at: Instant,
    pub system_account: Arc<OnceLock<UserId>>,
    pub announcement_pace: Duration,
    pub server_version: Arc<str>,
    pub previews: Arc<StreamPreviews>,
    pub connections: Arc<crate::connections::ConnectionService>,
    pub turn: Arc<crate::turn::TurnService>,
    pub spam: Arc<crate::automod_watch::SpamWatch>,
    pub joins: Arc<crate::automod_watch::JoinWatch>,
    pub gif_library: rcord_proto::chat::GifLibraryMode,
    pub mail: Arc<crate::mail::MailService>,
    pub webauthn: Arc<crate::webauthn::Policy>,
    pub username_cooldown_days: u32,
    pub scheduled_messages_max: u32,
    pub super_reactions_per_hour: u32,
    pub qr_deliveries: Arc<crate::api::qr_login::Deliveries>,
    pub ai: Arc<crate::ai::AiClient>,
    pub engine_watch: Arc<crate::ai_place::EngineWatch>,
    pub automod_ai: Arc<crate::automod_ai::AutomodAi>,
    pub online_alerts: Arc<crate::online_alerts::AlertBook>,
    pub reviews: Arc<crate::chess_review::ReviewService>,
    pub summary_strikes: Arc<crate::summaries::Strikes>,
    pub marketplace: Arc<crate::api::marketplace::Marketplace>,
    pub request_turn: Arc<Mutex<()>>,
    pub boosts: rcord_proto::boosts::BoostPolicy,
    pub public_web: Arc<crate::api::public_web::PublicWeb>,
    pub insights: Arc<crate::insights::Insights>,
}

impl AppState {
    pub fn new(db: Db, config: Config) -> Self {
        let access = Arc::new(AccessEpochs::default());
        let events = EventBus::new(config.gateway_event_buffer, Arc::clone(&access));
        let ws_connections = Arc::new(Semaphore::new(config.max_ws_connections));
        let relay_connections = Arc::new(Semaphore::new(config.max_ws_connections));
        let bot_voice_connections = Arc::new(Semaphore::new(config.max_ws_connections));
        let ws_lobby = Arc::new(crate::gateway::admission::Lobby::new(
            crate::gateway::admission::LOBBY_PER_NETWORK,
            config.max_ws_connections,
        ));
        let sfu = Arc::new(SfuLink::new(
            config.voice_control_addr.clone(),
            &config.voice_token_secret,
        ));
        let public_web = Arc::new(crate::api::public_web::PublicWeb::new(
            false,
            None,
            &config.public_host,
        ));
        let totp_vault = Arc::new(TotpVault::from_sources(&[&config.voice_token_secret]));
        let webauthn = Arc::new(crate::webauthn::Policy::new(
            None,
            &config.public_host,
            false,
        ));
        Self {
            db,
            config,
            http: Arc::new(HttpPolicy::default()),
            security: Arc::new(SecurityPolicy::default()),
            disk: Arc::new(DiskUsage::default()),
            totp_vault,
            ids: Arc::new(Mutex::new(SnowflakeGenerator::new(1))),
            events,
            access,
            ws_connections,
            ws_lobby,
            ws_accounts: Arc::new(crate::gateway::admission::AccountSockets::default()),
            bot_voice_connections,
            rate_limiter: Arc::new(RateLimiter::default()),
            voice: Arc::new(VoiceRegistry::default()),
            rights: Arc::new(crate::gateway::voice_rights::RightsDesk::default()),
            voice_mls: Arc::new(crate::gateway::voice_mls::VoiceMlsHub::default()),
            places: Arc::new(crate::gateway::voice_places::PlaceBook::default()),
            relay: Arc::new(RelayHub::default()),
            relay_connections,
            sfu,
            image_jobs: Arc::new(Semaphore::new(IMAGE_JOB_SLOTS)),
            searches: Arc::default(),
            uploads: Arc::new(crate::api::uploads::UploadLedger::default()),
            chunk_writes: Arc::new(crate::api::upload_sessions::ChunkGate::default()),
            max_upload_bytes: rcord_proto::uploads::ceiling_bytes(
                rcord_proto::uploads::UPLOAD_CEILING_DEFAULT_MB,
            ),
            embeds: Arc::new(EmbedService::new(Network::Public)),
            outbound: Arc::new(crate::storage::unfurl::Outbound::new(Network::Public)),
            gifs: Arc::new(crate::gifs::GifProvider::disabled()),
            push: Arc::new(crate::push::PushService::default()),
            whiteboards: Arc::new(WhiteboardHub::default()),
            activities: Arc::new(ActivityHub::default()),
            activity_clock: Arc::new(crate::activity_time::ActivityClock::default()),
            engines: Arc::new(crate::activities::games::bots::BotService::house_only()),
            activity_apps: Arc::new(crate::api::activity_apps::ActivityApps::default()),
            bots: Arc::new(BotRegistry::default()),
            interactions: Arc::new(InteractionHub::default()),
            bot_voice: Arc::new(crate::gateway::bot_voice::BotVoiceHub::default()),
            call_ring_timeout: Duration::from_secs(CALL_RING_TIMEOUT_SECS),
            started_at: Instant::now(),
            system_account: Arc::new(OnceLock::new()),
            announcement_pace: ANNOUNCEMENT_PACE,
            server_version: Arc::from(env!("CARGO_PKG_VERSION")),
            previews: Arc::new(StreamPreviews::default()),
            connections: Arc::new(crate::connections::ConnectionService::default()),
            turn: Arc::new(crate::turn::TurnService::disabled()),
            spam: Arc::new(crate::automod_watch::SpamWatch::default()),
            joins: Arc::new(crate::automod_watch::JoinWatch::default()),
            gif_library: rcord_proto::chat::GifLibraryMode::Members,
            mail: Arc::new(crate::mail::MailService::disabled()),
            webauthn,
            username_cooldown_days: rcord_proto::account::DEFAULT_USERNAME_COOLDOWN_DAYS,
            scheduled_messages_max: rcord_proto::scheduled::SCHEDULED_MESSAGES_DEFAULT_MAX,
            super_reactions_per_hour:
                rcord_proto::super_reactions::SUPER_REACTIONS_DEFAULT_PER_HOUR,
            qr_deliveries: Arc::new(crate::api::qr_login::Deliveries::default()),
            ai: Arc::new(crate::ai::AiClient::default()),
            engine_watch: Arc::new(crate::ai_place::EngineWatch::default()),
            automod_ai: Arc::new(crate::automod_ai::AutomodAi::default()),
            online_alerts: Arc::new(crate::online_alerts::AlertBook::default()),
            reviews: Arc::new(crate::chess_review::ReviewService::default()),
            summary_strikes: Arc::new(crate::summaries::Strikes::default()),
            marketplace: Arc::new(crate::api::marketplace::Marketplace::default()),
            request_turn: Arc::new(Mutex::new(())),
            boosts: rcord_proto::boosts::BoostPolicy::default(),
            public_web,
            insights: Arc::new(crate::insights::Insights::default()),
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::signed_url::UrlScope;
    use rcord_proto::gateway::{GUILD_MEMBER_UPDATE, MESSAGE_CREATE};
    use rcord_proto::ids::{ChannelId, UserId};
    use serde_json::json;

    const GUILD: GuildId = GuildId::from_u64(7);
    const OTHER: GuildId = GuildId::from_u64(8);

    fn bus() -> (EventBus, Arc<AccessEpochs>) {
        let access = Arc::new(AccessEpochs::default());
        (EventBus::new(16, Arc::clone(&access)), access)
    }

    #[test]
    fn permission_changes_and_departures_revoke_the_links_of_their_guild() {
        let (bus, access) = bus();
        let mut receiver = bus.subscribe();
        let guild = access.stamp(UrlScope::Guild(GUILD));
        let other = access.stamp(UrlScope::Guild(OTHER));
        let private = access.stamp(UrlScope::Private);
        let _ = bus.send(GatewayEvent::channel(
            GUILD,
            ChannelId::from_u64(70),
            MESSAGE_CREATE,
            json!({}),
        ));
        assert_eq!(guild, access.stamp(UrlScope::Guild(GUILD)));
        let _ = bus.send(GatewayEvent::guild(GUILD, GUILD_MEMBER_UPDATE, json!({})));
        let after_roles = access.stamp(UrlScope::Guild(GUILD));
        assert_ne!(guild, after_roles);
        assert_eq!(other, access.stamp(UrlScope::Guild(OTHER)));
        let _ = bus.send(GatewayEvent::left(
            UserId::from_u64(3),
            OTHER,
            "GUILD_DELETE",
            json!({}),
        ));
        assert_ne!(other, access.stamp(UrlScope::Guild(OTHER)));
        assert_eq!(after_roles, access.stamp(UrlScope::Guild(GUILD)));
        assert_eq!(private, access.stamp(UrlScope::Private));
        let _ = bus.send(GatewayEvent::user(
            UserId::from_u64(3),
            GUILD_MEMBER_UPDATE,
            json!({}),
        ));
        assert_ne!(
            private,
            access.stamp(UrlScope::Private),
            "an event without guild revokes everything"
        );
        let mut names = Vec::new();
        while let Ok(event) = receiver.try_recv() {
            names.push(event.frame.t.unwrap_or_default());
        }
        assert_eq!(
            names,
            [
                MESSAGE_CREATE,
                GUILD_MEMBER_UPDATE,
                "GUILD_DELETE",
                ATTACHMENT_LINKS_CLOSED,
                GUILD_MEMBER_UPDATE,
            ],
            "a cut that reaches everyone is told to everyone"
        );
    }

    #[tokio::test]
    async fn many_cuts_in_a_row_all_close_the_links_and_are_told_once_for_now() {
        let (bus, access) = bus();
        let mut receiver = bus.subscribe();
        let mut stamps = vec![access.stamp(UrlScope::Private)];
        for _ in 0..20 {
            bus.close_links();
            stamps.push(access.stamp(UrlScope::Private));
        }
        let cuts = stamps.len();
        stamps.sort_unstable();
        stamps.dedup();
        assert_eq!(stamps.len(), cuts, "no closed link ever opens again");
        assert!(receiver.try_recv().is_ok());
        assert!(receiver.try_recv().is_err(), "the next notice waits");
        assert!(bus.links_told().owed, "and will come");
    }
}
