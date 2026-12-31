use crate::ids::{ApplicationId, ChannelId, GuildId, Snowflake, UserId};
use crate::rest::User;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

pub const ACTIVITY_SESSION_CREATE: &str = "ACTIVITY_SESSION_CREATE";
pub const ACTIVITY_SESSION_UPDATE: &str = "ACTIVITY_SESSION_UPDATE";
pub const ACTIVITY_SESSION_DELETE: &str = "ACTIVITY_SESSION_DELETE";
pub const ACTIVITY_STATE_PATCH: &str = "ACTIVITY_STATE_PATCH";
pub const ACTIVITY_ACTION: &str = "ACTIVITY_ACTION";
pub const ACTIVITY_REJECTED: &str = "ACTIVITY_REJECTED";
pub const ACTIVITY_CHANNEL_UPDATE: &str = "ACTIVITY_CHANNEL_UPDATE";
pub const ACTIVITY_GAME_STATE: &str = "ACTIVITY_GAME_STATE";
pub const GUILD_ACTIVITY_STATS_UPDATE: &str = "GUILD_ACTIVITY_STATS_UPDATE";

pub const ACTIVITY_ACTION_LIMIT: u32 = 20;
pub const ACTIVITY_ACTION_WINDOW_MS: u64 = 1_000;
pub const ACTIVITY_PAYLOAD_MAX_BYTES: usize = 16 * 1024;
pub const ACTIVITY_STATE_MAX_BYTES: usize = 64 * 1024;
pub const ACTIVITY_STATE_KEYS_MAX: usize = 256;
pub const ACTIVITY_STATE_KEY_MAX_CHARS: usize = 64;
pub const ACTIVITY_SETTINGS_MAX_BYTES: usize = 4 * 1024;
pub const ACTIVITY_GRACE_SECS: u64 = 30;
pub const ACTIVITY_IDLE_SECS: u64 = 6 * 3_600;
pub const ACTIVITY_PLAYERS_MIN: u16 = 1;
pub const ACTIVITY_PLAYERS_MAX: u16 = 25;
pub const ACTIVITY_PLAYERS_DEFAULT: u16 = 8;
pub const ACTIVITY_SPECTATORS_MAX: usize = 50;
pub const ACTIVITY_SESSIONS_PER_CHANNEL: usize = 4;
pub const ACTIVITY_SESSIONS_PER_HOST: usize = 3;
pub const ACTIVITY_SESSIONS_PER_USER: usize = 8;
pub const ACTIVITY_DESCRIPTION_MAX_CHARS: usize = 200;
pub const ACTIVITY_ENTRY_URL_MAX_CHARS: usize = 512;
pub const ACTIVITY_CODE_TTL_SECS: u64 = 60;
pub const ACTIVITY_CODE_BYTES: usize = 32;
pub const ACTIVITY_CODES_PER_USER: usize = 8;
pub const ACTIVITY_FRAME_ORIGINS_MAX: usize = 32;
pub const ACTIVITY_LINK_PREFIX: &str = "rcord://activity/";
pub const GAME_RESULT_LINK_PREFIX: &str = "rcord://game/";
pub const GAME_SUMMARY_MAX_BYTES: usize = 48 * 1024;

pub const NATIVE_ACTIVITY_PREFIX: &str = "rcord:";
pub const APP_ACTIVITY_PREFIX: &str = "app:";
pub const WHITEBOARD_ACTIVITY: &str = "rcord:whiteboard";
pub const WATCH_ACTIVITY: &str = "rcord:watch";
pub const CONNECT4_ACTIVITY: &str = "rcord:connect4";
pub const CHESS_ACTIVITY: &str = "rcord:chess";
pub const SKETCH_ACTIVITY: &str = "rcord:sketch";
pub const TRIVIA_ACTIVITY: &str = "rcord:trivia";
pub const POKER_ACTIVITY: &str = "rcord:poker";
pub const CODENAMES_ACTIVITY: &str = "rcord:codenames";
pub const GARTIC_ACTIVITY: &str = "rcord:gartic";
pub const PETITBAC_ACTIVITY: &str = "rcord:petitbac";
pub const CODENAMES_PLAYERS_MAX: u16 = 12;
pub const GARTIC_PLAYERS_MAX: u16 = 12;
pub const PETITBAC_PLAYERS_MAX: u16 = 12;
pub const ACTIVITY_STATS_TOP: u32 = 10;
pub const SKETCH_PLAYERS_MAX: u16 = 12;
pub const TRIVIA_PLAYERS_MAX: u16 = 16;
pub const POKER_SEATS_MAX: u16 = 8;
pub const QUIZ_IMPORT_MAX_BYTES: usize = 256 * 1024;

pub const ACTIVITY_CHANNEL_BUSY_CODE: i32 = 40115;
pub const ACTIVITY_CHANNEL_BUSY: &str =
    "this channel already runs this activity: join it, or replace it as its host or a moderator";
pub const ACTIVITY_FULL_CODE: i32 = 40116;
pub const ACTIVITY_FULL: &str = "this activity has no free seat";
pub const ACTIVITY_NOT_IN_VOICE_CODE: i32 = 40117;
pub const ACTIVITY_NOT_IN_VOICE: &str = "join the voice channel before joining its activity";
pub const ACTIVITY_UNAVAILABLE_CODE: i32 = 40118;
pub const ACTIVITY_UNAVAILABLE: &str = "this activity is not available on this instance";
pub const ACTIVITY_ENTRY_URL_REFUSED_CODE: i32 = 40119;
pub const ACTIVITY_ENTRY_URL_REFUSED: &str =
    "the activity entry url must be a public https:// address on port 443, without credentials or fragment";
pub const ACTIVITY_LIMIT_CODE: i32 = 40120;
pub const ACTIVITY_LIMIT: &str = "too many activities are open here: close one first";
pub const ACTIVITY_CODE_REFUSED_CODE: i32 = 40121;
pub const ACTIVITY_CODE_REFUSED: &str = "this activity code is unknown, expired or already used";
pub const ACTIVITY_GAME_IN_PROGRESS_CODE: i32 = 40122;
pub const ACTIVITY_GAME_IN_PROGRESS: &str =
    "a game is in progress: its players keep their seats and its options change from the game lobby";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ActivityRef {
    Native(String),
    App(ApplicationId),
}

impl ActivityRef {
    pub fn parse(raw: &str) -> Option<Self> {
        if let Some(name) = raw.strip_prefix(NATIVE_ACTIVITY_PREFIX) {
            let valid = !name.is_empty()
                && name.len() <= 32
                && name
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
            return valid.then(|| Self::Native(raw.to_string()));
        }
        let id = raw.strip_prefix(APP_ACTIVITY_PREFIX)?;
        Snowflake::parse_decimal(id).map(Self::App)
    }

    pub fn app(id: ApplicationId) -> String {
        format!("{APP_ACTIVITY_PREFIX}{id}")
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActivityPhase {
    #[default]
    Lobby,
    Playing,
    Finished,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActivityRole {
    #[default]
    Player,
    Spectator,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivityParticipant {
    pub user_id: UserId,
    pub role: ActivityRole,
    #[serde(default)]
    pub ready: bool,
    #[serde(default)]
    pub connected: bool,
    pub joined_at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivitySession {
    pub session_id: Snowflake,
    pub activity_id: String,
    pub name: String,
    pub channel_id: ChannelId,
    #[serde(default)]
    pub guild_id: Option<GuildId>,
    pub host_id: UserId,
    pub state: ActivityPhase,
    pub participants: Vec<ActivityParticipant>,
    pub max_players: u16,
    #[serde(default)]
    pub settings: Value,
    #[serde(default)]
    pub shared_state: Map<String, Value>,
    pub seq: u64,
    pub created_at: i64,
}

impl ActivitySession {
    pub fn players(&self) -> usize {
        self.participants
            .iter()
            .filter(|seat| seat.role == ActivityRole::Player)
            .count()
    }

    pub fn spectators(&self) -> usize {
        self.participants.len() - self.players()
    }

    pub fn summary(&self) -> ActivitySummary {
        ActivitySummary {
            session_id: self.session_id,
            activity_id: self.activity_id.clone(),
            name: self.name.clone(),
            channel_id: self.channel_id,
            guild_id: self.guild_id,
            host_id: self.host_id,
            state: self.state,
            players: u16::try_from(self.players()).unwrap_or(u16::MAX),
            spectators: u16::try_from(self.spectators()).unwrap_or(u16::MAX),
            max_players: self.max_players,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivitySummary {
    pub session_id: Snowflake,
    pub activity_id: String,
    pub name: String,
    pub channel_id: ChannelId,
    #[serde(default)]
    pub guild_id: Option<GuildId>,
    pub host_id: UserId,
    pub state: ActivityPhase,
    pub players: u16,
    pub spectators: u16,
    pub max_players: u16,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivityCard {
    #[serde(default)]
    pub session: Option<ActivitySummary>,
    #[serde(default)]
    pub joined: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActiveActivities {
    #[serde(default)]
    pub sessions: Vec<ActivitySession>,
    #[serde(default)]
    pub channels: Vec<ActivitySummary>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub games: Vec<ActivityGameState>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivityChannelEvent {
    pub channel_id: ChannelId,
    #[serde(default)]
    pub guild_id: Option<GuildId>,
    #[serde(default)]
    pub sessions: Vec<ActivitySummary>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActivityEnd {
    Closed,
    Empty,
    HostLeft,
    Replaced,
    Idle,
    Revoked,
    ChannelClosed,
    Removed,
    Left,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivitySessionDeleteEvent {
    pub session_id: Snowflake,
    pub channel_id: ChannelId,
    #[serde(default)]
    pub guild_id: Option<GuildId>,
    pub reason: ActivityEnd,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActivityKind {
    Game,
    Collaborative,
    Application,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActivityLaunch {
    Session,
    Panel,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivityCatalogEntry {
    pub activity_id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub kind: ActivityKind,
    pub launch: ActivityLaunch,
    pub min_players: u16,
    pub max_players: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_minutes: Option<u16>,
    #[serde(default)]
    pub voice_only: bool,
    #[serde(default)]
    pub spectators: bool,
    #[serde(default)]
    pub single_per_channel: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub application_id: Option<ApplicationId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entry_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon_url: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivityCatalog {
    #[serde(default)]
    pub activities: Vec<ActivityCatalogEntry>,
}

pub fn native_catalog() -> Vec<ActivityCatalogEntry> {
    vec![
        ActivityCatalogEntry {
            activity_id: WHITEBOARD_ACTIVITY.into(),
            name: "Tableau blanc".into(),
            description: "Dessinez, annotez et schématisez ensemble en direct.".into(),
            kind: ActivityKind::Collaborative,
            launch: ActivityLaunch::Session,
            min_players: 1,
            max_players: ACTIVITY_PLAYERS_MAX,
            duration_minutes: None,
            voice_only: false,
            spectators: true,
            single_per_channel: true,
            application_id: None,
            entry_url: None,
            origin: None,
            icon_url: None,
        },
        ActivityCatalogEntry {
            activity_id: WATCH_ACTIVITY.into(),
            name: "Watch Together".into(),
            description: "Regardez des vidéos YouTube synchronisées dans le salon vocal.".into(),
            kind: ActivityKind::Collaborative,
            launch: ActivityLaunch::Panel,
            min_players: 1,
            max_players: ACTIVITY_PLAYERS_MAX,
            duration_minutes: None,
            voice_only: true,
            spectators: false,
            single_per_channel: true,
            application_id: None,
            entry_url: None,
            origin: None,
            icon_url: None,
        },
        ActivityCatalogEntry {
            activity_id: CONNECT4_ACTIVITY.into(),
            name: "Puissance 4".into(),
            description:
                "Alignez quatre jetons avant votre adversaire ou contre un bot, en partie unique ou en série.".into(),
            kind: ActivityKind::Game,
            launch: ActivityLaunch::Session,
            min_players: 1,
            max_players: 2,
            duration_minutes: Some(5),
            voice_only: false,
            spectators: true,
            single_per_channel: false,
            application_id: None,
            entry_url: None,
            origin: None,
            icon_url: None,
        },
        ActivityCatalogEntry {
            activity_id: CHESS_ACTIVITY.into(),
            name: "Échecs".into(),
            description: "Une partie d'échecs complète contre un ami ou un bot : pendules, coups anticipés, historique et export PGN.".into(),
            kind: ActivityKind::Game,
            launch: ActivityLaunch::Session,
            min_players: 1,
            max_players: 2,
            duration_minutes: Some(15),
            voice_only: false,
            spectators: true,
            single_per_channel: false,
            application_id: None,
            entry_url: None,
            origin: None,
            icon_url: None,
        },
        ActivityCatalogEntry {
            activity_id: SKETCH_ACTIVITY.into(),
            name: "Sketch & Guess".into(),
            description: "Dessinez un mot, faites-le deviner, ou entraînez-vous seul contre la montre.".into(),
            kind: ActivityKind::Game,
            launch: ActivityLaunch::Session,
            min_players: 1,
            max_players: SKETCH_PLAYERS_MAX,
            duration_minutes: Some(20),
            voice_only: false,
            spectators: true,
            single_per_channel: false,
            application_id: None,
            entry_url: None,
            origin: None,
            icon_url: None,
        },
        ActivityCatalogEntry {
            activity_id: TRIVIA_ACTIVITY.into(),
            name: "Quiz".into(),
            description: "Questions de culture générale en solo ou à plusieurs, ou votre propre quiz importé.".into(),
            kind: ActivityKind::Game,
            launch: ActivityLaunch::Session,
            min_players: 1,
            max_players: TRIVIA_PLAYERS_MAX,
            duration_minutes: Some(10),
            voice_only: false,
            spectators: true,
            single_per_channel: false,
            application_id: None,
            entry_url: None,
            origin: None,
            icon_url: None,
        },
        ActivityCatalogEntry {
            activity_id: POKER_ACTIVITY.into(),
            name: "Poker".into(),
            description: "Texas Hold'em No Limit de 2 à 8 places, entre amis ou contre des robots. Jetons virtuels uniquement, sans valeur monétaire.".into(),
            kind: ActivityKind::Game,
            launch: ActivityLaunch::Session,
            min_players: 1,
            max_players: POKER_SEATS_MAX,
            duration_minutes: Some(45),
            voice_only: false,
            spectators: true,
            single_per_channel: false,
            application_id: None,
            entry_url: None,
            origin: None,
            icon_url: None,
        },
        ActivityCatalogEntry {
            activity_id: CODENAMES_ACTIVITY.into(),
            name: "Mots Codés".into(),
            description: "Deux équipes, deux Maîtres-Espions et 25 mots : faites deviner vos agents d'un seul mot, sans toucher l'Assassin. Mode coopératif de 1 à 3 joueurs.".into(),
            kind: ActivityKind::Game,
            launch: ActivityLaunch::Session,
            min_players: 1,
            max_players: CODENAMES_PLAYERS_MAX,
            duration_minutes: Some(20),
            voice_only: false,
            spectators: true,
            single_per_channel: false,
            application_id: None,
            entry_url: None,
            origin: None,
            icon_url: None,
        },
        ActivityCatalogEntry {
            activity_id: GARTIC_ACTIVITY.into(),
            name: "Téléphone Arabe Dessiné".into(),
            description: "Une phrase devient un dessin, qui redevient une phrase… puis l'album des carnets se dévoile pour tout le salon.".into(),
            kind: ActivityKind::Game,
            launch: ActivityLaunch::Session,
            min_players: 1,
            max_players: GARTIC_PLAYERS_MAX,
            duration_minutes: Some(15),
            voice_only: false,
            spectators: true,
            single_per_channel: false,
            application_id: None,
            entry_url: None,
            origin: None,
            icon_url: None,
        },
        ActivityCatalogEntry {
            activity_id: PETITBAC_ACTIVITY.into(),
            name: "Petit Bac".into(),
            description: "Une lettre, sept catégories, un chrono : remplissez votre grille avant le « Stop ! », puis validez ensemble les réponses.".into(),
            kind: ActivityKind::Game,
            launch: ActivityLaunch::Session,
            min_players: 1,
            max_players: PETITBAC_PLAYERS_MAX,
            duration_minutes: Some(15),
            voice_only: false,
            spectators: true,
            single_per_channel: false,
            application_id: None,
            entry_url: None,
            origin: None,
            icon_url: None,
        },
    ]
}

pub fn native_game(activity_id: &str) -> bool {
    matches!(
        activity_id,
        CONNECT4_ACTIVITY
            | CHESS_ACTIVITY
            | SKETCH_ACTIVITY
            | TRIVIA_ACTIVITY
            | POKER_ACTIVITY
            | CODENAMES_ACTIVITY
            | GARTIC_ACTIVITY
            | PETITBAC_ACTIVITY
    )
}

pub fn game_result_link(result_id: Snowflake) -> String {
    format!("{GAME_RESULT_LINK_PREFIX}{result_id}")
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LaunchActivityRequest {
    pub activity_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settings: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_players: Option<u16>,
    #[serde(default)]
    pub replace: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LaunchedActivity {
    pub session: ActivitySession,
    #[serde(default)]
    pub message_id: Option<Snowflake>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct JoinActivityRequest {
    #[serde(default)]
    pub role: ActivityRole,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ready: Option<bool>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateActivityRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settings: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_players: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<ActivityPhase>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host_id: Option<UserId>,
}

impl UpdateActivityRequest {
    pub fn is_empty(&self) -> bool {
        self.settings.is_none()
            && self.max_players.is_none()
            && self.state.is_none()
            && self.host_id.is_none()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivityActionRequest {
    pub session_id: Snowflake,
    #[serde(default)]
    pub payload: Value,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivityActionEvent {
    pub session_id: Snowflake,
    pub user_id: UserId,
    pub seq: u64,
    #[serde(default)]
    pub payload: Value,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivityStatePatchRequest {
    pub session_id: Snowflake,
    #[serde(default)]
    pub set: Map<String, Value>,
    #[serde(default)]
    pub unset: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivityStatePatchEvent {
    pub session_id: Snowflake,
    pub user_id: UserId,
    pub seq: u64,
    #[serde(default)]
    pub set: Map<String, Value>,
    #[serde(default)]
    pub unset: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActivityRefusal {
    Invalid,
    UnknownSession,
    NotParticipant,
    Spectator,
    NotHost,
    RateLimited,
    PayloadTooLarge,
    StateFull,
    Game,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GameError {
    Malformed,
    NotAPlayer,
    NotHost,
    WrongPhase,
    NotYourTurn,
    IllegalMove,
    ColumnFull,
    InvalidOptions,
    NeedTwoPlayers,
    NothingPending,
    AlreadyAsked,
    Disabled,
    TooManyPremoves,
    NoClaim,
    InvalidWords,
    BotUnavailable,
    NotDrawer,
    AlreadyAnswered,
    CanvasFull,
    NothingToReview,
    InvalidBet,
    TableFull,
    InvalidClue,
    NotYourTeam,
    TeamsUnbalanced,
    InvalidAnswer,
    InvalidCategories,
    NotReady,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivityRejectedEvent {
    pub session_id: Snowflake,
    pub reason: ActivityRefusal,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<GameError>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivityGameState {
    pub session_id: Snowflake,
    pub rev: u64,
    #[serde(default)]
    pub game: Value,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameResult {
    pub result_id: Snowflake,
    pub session_id: Snowflake,
    pub activity_id: String,
    pub channel_id: ChannelId,
    #[serde(default)]
    pub guild_id: Option<GuildId>,
    #[serde(default)]
    pub summary: Value,
    pub created_at: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameResultCard {
    #[serde(default)]
    pub result: Option<GameResult>,
    #[serde(default)]
    pub live: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivityStatsEntry {
    pub user_id: UserId,
    pub games_played: u32,
    pub wins: u32,
    #[serde(default)]
    pub best_score: Option<i64>,
    pub rank: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivityStatsBoard {
    pub guild_id: GuildId,
    pub game_id: String,
    pub enabled: bool,
    #[serde(default)]
    pub entries: Vec<ActivityStatsEntry>,
    #[serde(default)]
    pub you: Option<ActivityStatsEntry>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivityStatsSettings {
    pub enabled: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivityStatsReset {
    pub removed: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivityStatsUpdateEvent {
    pub guild_id: GuildId,
    #[serde(default)]
    pub game_id: Option<String>,
    pub enabled: bool,
}

pub fn ranked_game(activity_id: &str) -> bool {
    native_game(activity_id)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActivityApproval {
    #[default]
    None,
    Pending,
    Approved,
    Rejected,
}

impl ActivityApproval {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Pending => "pending",
            Self::Approved => "approved",
            Self::Rejected => "rejected",
        }
    }

    pub fn parse(raw: &str) -> Self {
        match raw {
            "pending" => Self::Pending,
            "approved" => Self::Approved,
            "rejected" => Self::Rejected,
            _ => Self::None,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApplicationActivity {
    #[serde(default)]
    pub entry_url: Option<String>,
    #[serde(default)]
    pub origin: Option<String>,
    #[serde(default)]
    pub description: String,
    pub max_players: u16,
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub approval: ActivityApproval,
    #[serde(default)]
    pub reviewed_at: Option<i64>,
}

impl ApplicationActivity {
    pub fn mountable(&self) -> bool {
        self.enabled && self.approval == ActivityApproval::Approved && self.entry_url.is_some()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateApplicationActivityRequest {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::patch::nullable"
    )]
    pub entry_url: Option<Option<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_players: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdminActivityApp {
    pub application_id: ApplicationId,
    pub name: String,
    pub owner: User,
    #[serde(default)]
    pub icon_url: Option<String>,
    pub activity: ApplicationActivity,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdminActivityApps {
    #[serde(default)]
    pub applications: Vec<AdminActivityApp>,
    #[serde(default)]
    pub frame_origins: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewActivityRequest {
    pub approved: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShownActivity {
    pub name: String,
    pub entry_url: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthorizeActivityRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shown: Option<ShownActivity>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivityCode {
    pub code: String,
    pub expires_in: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExchangeActivityCodeRequest {
    pub code: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivityUser {
    pub id: UserId,
    pub username: String,
    #[serde(default)]
    pub display_name: Option<String>,
    #[serde(default)]
    pub avatar_url: Option<String>,
}

impl From<&User> for ActivityUser {
    fn from(user: &User) -> Self {
        Self {
            id: user.id,
            username: user.username.clone(),
            display_name: user.display_name.clone(),
            avatar_url: user.avatar_url.clone(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivityIdentity {
    pub user: ActivityUser,
    pub session_id: Snowflake,
    pub activity_id: String,
    pub channel_id: ChannelId,
    #[serde(default)]
    pub guild_id: Option<GuildId>,
    pub role: ActivityRole,
    pub host: bool,
    pub issued_at: i64,
}

pub fn activity_link(session_id: Snowflake) -> String {
    format!("{ACTIVITY_LINK_PREFIX}{session_id}")
}

pub fn is_activity_card(content: &str) -> bool {
    [ACTIVITY_LINK_PREFIX, GAME_RESULT_LINK_PREFIX]
        .iter()
        .any(|prefix| {
            content
                .strip_prefix(prefix)
                .is_some_and(|id| Snowflake::parse_decimal(id).is_some())
        })
}

pub fn valid_state_key(key: &str) -> bool {
    let length = key.chars().count();
    (1..=ACTIVITY_STATE_KEY_MAX_CHARS).contains(&length)
        && key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | ':'))
}

pub fn within_bytes(value: &Value, limit: usize) -> bool {
    serde_json::to_vec(value).is_ok_and(|encoded| encoded.len() <= limit)
}

pub fn valid_settings(value: &Value) -> bool {
    value.is_object() && within_bytes(value, ACTIVITY_SETTINGS_MAX_BYTES)
}

pub fn clamp_players(requested: u16, ceiling: u16) -> u16 {
    requested.clamp(
        ACTIVITY_PLAYERS_MIN,
        ceiling.clamp(ACTIVITY_PLAYERS_MIN, ACTIVITY_PLAYERS_MAX),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_card_written_by_the_server_is_told_from_what_a_person_writes() {
        let id = Snowflake::from_u64(7);
        assert!(is_activity_card(&activity_link(id)));
        assert!(is_activity_card(&game_result_link(id)));
        for written in [
            String::new(),
            GAME_RESULT_LINK_PREFIX.to_string(),
            format!("{} venez jouer", activity_link(id)),
            format!("Regardez {}", game_result_link(id)),
        ] {
            assert!(!is_activity_card(&written), "{written}");
        }
    }

    #[test]
    fn activity_identifiers_are_native_names_or_application_ids() {
        assert_eq!(
            ActivityRef::parse(WHITEBOARD_ACTIVITY),
            Some(ActivityRef::Native(WHITEBOARD_ACTIVITY.into()))
        );
        assert_eq!(
            ActivityRef::parse("app:42"),
            Some(ActivityRef::App(Snowflake::from_u64(42)))
        );
        assert_eq!(ActivityRef::app(Snowflake::from_u64(42)), "app:42");
        for refused in [
            "",
            "rcord:",
            "rcord:White Board",
            "rcord:../x",
            "app:",
            "app:abc",
            "app:-1",
            "https://evil.example",
            "whiteboard",
        ] {
            assert_eq!(ActivityRef::parse(refused), None, "{refused}");
        }
    }

    #[test]
    fn the_limits_match_the_documented_contract() {
        assert_eq!(ACTIVITY_ACTION_LIMIT, 20);
        assert_eq!(ACTIVITY_ACTION_WINDOW_MS, 1_000);
        assert_eq!(ACTIVITY_PAYLOAD_MAX_BYTES, 16_384);
        assert_eq!(ACTIVITY_GRACE_SECS, 30);
        assert_eq!(ACTIVITY_CODE_BYTES * 8, 256);
        assert!(valid_settings(&json!({ "rounds": 3 })));
        assert!(!valid_settings(&json!([1, 2])));
        assert!(!valid_settings(&json!({
            "blob": "x".repeat(ACTIVITY_SETTINGS_MAX_BYTES)
        })));
        assert!(valid_state_key("board.cell:3_a-b"));
        for refused in ["", "a b", "é", &"k".repeat(65)] {
            assert!(!valid_state_key(refused), "{refused}");
        }
        assert_eq!(clamp_players(0, 8), 1);
        assert_eq!(clamp_players(12, 8), 8);
        assert_eq!(clamp_players(99, 99), ACTIVITY_PLAYERS_MAX);
    }

    #[test]
    fn a_session_serializes_its_phase_roles_and_summary() {
        let session = ActivitySession {
            session_id: Snowflake::from_u64(9),
            activity_id: WHITEBOARD_ACTIVITY.into(),
            name: "Tableau blanc".into(),
            channel_id: Snowflake::from_u64(5),
            guild_id: None,
            host_id: Snowflake::from_u64(1),
            state: ActivityPhase::Lobby,
            participants: vec![
                ActivityParticipant {
                    user_id: Snowflake::from_u64(1),
                    role: ActivityRole::Player,
                    ready: true,
                    connected: true,
                    joined_at: 10,
                },
                ActivityParticipant {
                    user_id: Snowflake::from_u64(2),
                    role: ActivityRole::Spectator,
                    ready: false,
                    connected: true,
                    joined_at: 11,
                },
            ],
            max_players: 4,
            settings: json!({}),
            shared_state: Map::new(),
            seq: 3,
            created_at: 10,
        };
        let encoded = serde_json::to_value(&session).expect("json");
        assert_eq!(encoded["state"], "lobby");
        assert_eq!(encoded["participants"][1]["role"], "spectator");
        assert_eq!(encoded["session_id"], "9");
        let summary = session.summary();
        assert_eq!((summary.players, summary.spectators), (1, 1));
        assert_eq!(activity_link(session.session_id), "rcord://activity/9");
        let decoded: ActivitySession = serde_json::from_value(encoded).expect("session");
        assert_eq!(decoded, session);
    }

    #[test]
    fn the_native_catalog_lists_the_whiteboard_watch_together_and_the_board_games() {
        let catalog = native_catalog();
        let ids: Vec<&str> = catalog
            .iter()
            .map(|entry| entry.activity_id.as_str())
            .collect();
        assert_eq!(
            ids,
            [
                WHITEBOARD_ACTIVITY,
                WATCH_ACTIVITY,
                CONNECT4_ACTIVITY,
                CHESS_ACTIVITY,
                SKETCH_ACTIVITY,
                TRIVIA_ACTIVITY,
                POKER_ACTIVITY,
                CODENAMES_ACTIVITY,
                GARTIC_ACTIVITY,
                PETITBAC_ACTIVITY
            ]
        );
        assert!(catalog
            .iter()
            .all(|entry| ActivityRef::parse(&entry.activity_id).is_some()
                && entry.entry_url.is_none()
                && entry.application_id.is_none()));
        assert_eq!(catalog[1].launch, ActivityLaunch::Panel);
        assert!(catalog[1].voice_only);
        for game in &catalog[2..] {
            assert!(native_game(&game.activity_id), "{}", game.activity_id);
            assert_eq!(game.kind, ActivityKind::Game);
            assert_eq!(game.min_players, 1, "{} opens solo", game.activity_id);
            assert!(game.spectators && !game.voice_only && !game.single_per_channel);
        }
        let ceilings: Vec<u16> = catalog[2..].iter().map(|game| game.max_players).collect();
        assert_eq!(
            ceilings,
            vec![
                2,
                2,
                SKETCH_PLAYERS_MAX,
                TRIVIA_PLAYERS_MAX,
                POKER_SEATS_MAX,
                CODENAMES_PLAYERS_MAX,
                GARTIC_PLAYERS_MAX,
                PETITBAC_PLAYERS_MAX
            ]
        );
        assert!(!native_game(WHITEBOARD_ACTIVITY));
        assert_eq!(game_result_link(Snowflake::from_u64(77)), "rcord://game/77");
    }

    #[test]
    fn a_game_refusal_carries_a_typed_error() {
        let event = ActivityRejectedEvent {
            session_id: Snowflake::from_u64(4),
            reason: ActivityRefusal::Game,
            error: Some(GameError::NotYourTurn),
        };
        let encoded = serde_json::to_value(event).expect("json");
        assert_eq!(encoded["reason"], "game");
        assert_eq!(encoded["error"], "not_your_turn");
        let plain = ActivityRejectedEvent {
            session_id: Snowflake::from_u64(4),
            reason: ActivityRefusal::RateLimited,
            error: None,
        };
        assert!(serde_json::to_value(plain)
            .expect("json")
            .get("error")
            .is_none());
        let decoded: ActivityRejectedEvent =
            serde_json::from_value(json!({ "session_id": "4", "reason": "invalid" })).expect("old");
        assert_eq!(decoded.error, None);
    }

    #[test]
    fn an_activity_patch_tells_an_absent_entry_url_from_a_cleared_one() {
        let absent: UpdateApplicationActivityRequest =
            serde_json::from_value(json!({ "enabled": true })).expect("absent");
        assert_eq!(absent.entry_url, None);
        let cleared: UpdateApplicationActivityRequest =
            serde_json::from_value(json!({ "entry_url": null })).expect("cleared");
        assert_eq!(cleared.entry_url, Some(None));
        let set: UpdateApplicationActivityRequest =
            serde_json::from_value(json!({ "entry_url": "https://games.example/" })).expect("set");
        assert_eq!(set.entry_url, Some(Some("https://games.example/".into())));
        assert_eq!(
            ActivityApproval::parse("approved"),
            ActivityApproval::Approved
        );
        assert_eq!(ActivityApproval::parse("???"), ActivityApproval::None);
    }
}
