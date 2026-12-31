use clap::{Parser, Subcommand, ValueEnum};
use rcord_client_core::api::RestClient;
use rcord_client_core::gateway::{GatewayClient, GatewayError};
use rcord_client_core::state::ClientState;
use rcord_db::repos::{instance, users};
use rcord_db::Db;
use rcord_proto::admin::{InstanceSettingsPatch, RegistrationMode};
use rcord_proto::ids::{
    ChannelId, GuildId, MessageId, SessionId, Snowflake, SnowflakeGenerator, UserId,
};
use rcord_proto::instance_ai::InstanceAiPatch;
use rcord_proto::moderation::{AuditActionType, AuditLogQuery, BanRequest};
use rcord_proto::preferences::{
    NotificationLevel, NotificationScope, NotificationSetting, NotificationTarget, Theme,
    UiPreferencesPatch, UserSettingsPatch,
};
use rcord_proto::rest::ChannelType;
use rcord_proto::system::{AnnouncementSeverity, CreateSystemAnnouncementRequest};
use rcord_server::ai_place::{EngineWatch, Look};
use rcord_server::api::admin::merged_settings;
use rcord_server::api::instance_ai::{planned_instance_ai, shown_instance_ai};
use rcord_server::config::Config;
use rcord_server::maintenance;
use std::io::Write;
use std::path::PathBuf;

const HOST_INVITE_CODE_CHARS: usize = 20;
const HOST_INVITE_MAX_USES: i64 = 10_000;
const HOST_INVITE_MAX_TTL_SECS: i64 = 90 * 24 * 3600;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Mutex;

const RECONNECT_DELAY: Duration = Duration::from_secs(2);
const CLI_SNOWFLAKE_WORKER: u8 = 250;
const SECRET_HELP: &str = "the secret itself, or - to read it from a line of the standard input";

#[derive(Parser)]
#[command(name = "rcord", about = "rcord test CLI")]
pub struct Cli {
    #[arg(long, env = "RCORD_URL", default_value = "http://127.0.0.1:8080")]
    pub url: String,
    #[command(subcommand)]
    pub command: Commands,
}

#[derive(Subcommand)]
pub enum Commands {
    Register {
        username: String,
        #[arg(value_parser = secret, help = SECRET_HELP)]
        password: String,
    },
    Login {
        username: String,
        #[arg(value_parser = secret, help = SECRET_HELP)]
        password: String,
    },
    Guild {
        #[arg(value_parser = secret, help = SECRET_HELP)]
        token: String,
        name: String,
    },
    Guilds {
        #[arg(value_parser = secret, help = SECRET_HELP)]
        token: String,
    },
    Channels {
        #[arg(value_parser = secret, help = SECRET_HELP)]
        token: String,
        guild_id: u64,
    },
    CreateChannel {
        #[arg(value_parser = secret, help = SECRET_HELP)]
        token: String,
        guild_id: u64,
        name: String,
        #[arg(long)]
        voice: bool,
    },
    Invite {
        #[arg(value_parser = secret, help = SECRET_HELP)]
        token: String,
        guild_id: u64,
        #[arg(long)]
        max_uses: Option<i64>,
        #[arg(long)]
        ttl_secs: Option<i64>,
    },
    Join {
        #[arg(value_parser = secret, help = SECRET_HELP)]
        token: String,
        code: String,
    },
    Send {
        #[arg(value_parser = secret, help = SECRET_HELP)]
        token: String,
        channel_id: u64,
        content: String,
    },
    History {
        #[arg(value_parser = secret, help = SECRET_HELP)]
        token: String,
        channel_id: u64,
        #[arg(long, default_value_t = 50)]
        limit: u32,
        #[arg(long)]
        before: Option<u64>,
    },
    Edit {
        #[arg(value_parser = secret, help = SECRET_HELP)]
        token: String,
        channel_id: u64,
        message_id: u64,
        content: String,
    },
    Delete {
        #[arg(value_parser = secret, help = SECRET_HELP)]
        token: String,
        channel_id: u64,
        message_id: u64,
    },
    VoiceJoin {
        #[arg(value_parser = secret, help = SECRET_HELP)]
        token: String,
        guild_id: u64,
        channel_id: u64,
    },
    Listen {
        #[arg(value_parser = secret, help = SECRET_HELP)]
        token: String,
    },
    Admin {
        #[command(subcommand)]
        action: AdminCommand,
    },
    #[command(name = "mod")]
    Moderation {
        #[command(subcommand)]
        action: ModerationCommand,
    },
    Account {
        #[command(subcommand)]
        action: AccountCommand,
    },
    VerifyMod {
        path: std::path::PathBuf,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum RegistrationArg {
    Open,
    InviteOnly,
    Closed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum SeverityArg {
    Info,
    Maintenance,
    Security,
}

impl From<SeverityArg> for AnnouncementSeverity {
    fn from(value: SeverityArg) -> Self {
        match value {
            SeverityArg::Info => Self::Info,
            SeverityArg::Maintenance => Self::Maintenance,
            SeverityArg::Security => Self::Security,
        }
    }
}

impl From<RegistrationArg> for RegistrationMode {
    fn from(value: RegistrationArg) -> Self {
        match value {
            RegistrationArg::Open => Self::Open,
            RegistrationArg::InviteOnly => Self::InviteOnly,
            RegistrationArg::Closed => Self::Closed,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum ThemeArg {
    Dark,
    Light,
    MidnightObsidian,
    AbyssalCyan,
    CrimsonEclipse,
    EmeraldForest,
}

impl From<ThemeArg> for Theme {
    fn from(value: ThemeArg) -> Self {
        match value {
            ThemeArg::Dark => Self::Dark,
            ThemeArg::Light => Self::Light,
            ThemeArg::MidnightObsidian => Self::MidnightObsidian,
            ThemeArg::AbyssalCyan => Self::AbyssalCyan,
            ThemeArg::CrimsonEclipse => Self::CrimsonEclipse,
            ThemeArg::EmeraldForest => Self::EmeraldForest,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Accent(pub Option<u32>);

#[derive(Subcommand)]
pub enum OfficialBotCommand {
    Set { application_id: u64 },
    Show,
    Clear,
    RotateToken,
}

#[derive(serde::Serialize)]
struct OfficialBotState {
    designated: bool,
    application_id: Option<String>,
    bot_user_id: Option<String>,
    username: Option<String>,
    cleared: bool,
    token_file: String,
    token_file_present: bool,
}

#[derive(Subcommand)]
pub enum AdminCommand {
    Promote {
        username: String,
        #[arg(long)]
        yes: bool,
    },
    Demote {
        username: String,
        #[arg(long)]
        yes: bool,
    },
    Backup,
    Restore {
        directory: PathBuf,
        #[arg(long)]
        yes: bool,
    },
    Purge,
    Lookalikes,
    Settings {
        #[arg(long, value_enum)]
        registration_mode: Option<RegistrationArg>,
        #[arg(long)]
        max_file_bytes: Option<i64>,
        #[arg(long, value_parser = optional_count)]
        default_quota_bytes: Option<Limit>,
        #[arg(long, value_parser = optional_count)]
        max_guilds_per_user: Option<Limit>,
        #[arg(long)]
        upload_retention_hours: Option<i64>,
        #[arg(long, value_parser = optional_count)]
        message_retention_days: Option<Limit>,
        #[arg(long, value_parser = optional_count)]
        attachment_retention_days: Option<Limit>,
        #[arg(long, value_parser = optional_count)]
        audit_retention_days: Option<Limit>,
        #[arg(long, value_parser = optional_count)]
        instance_quota_bytes: Option<Limit>,
        #[arg(long)]
        link_previews: Option<bool>,
    },
    Announce {
        #[arg(long)]
        title: String,
        #[arg(long)]
        body: String,
        #[arg(long, value_enum, default_value_t = SeverityArg::Info)]
        severity: SeverityArg,
        #[arg(long)]
        user: Option<u64>,
    },
    Invite {
        #[arg(long)]
        max_uses: Option<i64>,
        #[arg(long)]
        ttl_secs: Option<i64>,
    },
    SecurityLog {
        #[arg(long, default_value_t = 50)]
        limit: i64,
    },
    InstanceAi {
        #[arg(long)]
        enabled: Option<bool>,
        #[arg(long)]
        endpoint: Option<String>,
        #[arg(long)]
        model: Option<String>,
        #[arg(long)]
        summary_window_minutes: Option<u32>,
        #[arg(long)]
        summary_burst_messages: Option<u32>,
        #[arg(long)]
        summary_retention_days: Option<u32>,
        #[arg(long)]
        automod: Option<bool>,
        #[arg(long)]
        external: Option<bool>,
        #[arg(long)]
        confirm_external: bool,
    },
    HealthReport,
    OfficialBot {
        #[command(subcommand)]
        action: OfficialBotCommand,
    },
}

#[derive(Subcommand)]
pub enum ModerationCommand {
    Kick {
        #[arg(value_parser = secret, help = SECRET_HELP)]
        token: String,
        guild_id: u64,
        user_id: u64,
        #[arg(long)]
        reason: Option<String>,
    },
    Ban {
        #[arg(value_parser = secret, help = SECRET_HELP)]
        token: String,
        guild_id: u64,
        user_id: u64,
        #[arg(long, default_value_t = 0)]
        delete_message_seconds: u32,
        #[arg(long)]
        reason: Option<String>,
    },
    Unban {
        #[arg(value_parser = secret, help = SECRET_HELP)]
        token: String,
        guild_id: u64,
        user_id: u64,
        #[arg(long)]
        reason: Option<String>,
    },
    Bans {
        #[arg(value_parser = secret, help = SECRET_HELP)]
        token: String,
        guild_id: u64,
    },
    Timeout {
        #[arg(value_parser = secret, help = SECRET_HELP)]
        token: String,
        guild_id: u64,
        user_id: u64,
        seconds: u64,
        #[arg(long)]
        reason: Option<String>,
    },
    AuditLog {
        #[arg(value_parser = secret, help = SECRET_HELP)]
        token: String,
        guild_id: u64,
        #[arg(long)]
        action: Option<String>,
        #[arg(long)]
        limit: Option<u32>,
    },
}

#[derive(Subcommand)]
pub enum AccountCommand {
    Show {
        #[arg(value_parser = secret, help = SECRET_HELP)]
        token: String,
    },
    Password {
        #[arg(value_parser = secret, help = SECRET_HELP)]
        token: String,
        #[arg(value_parser = secret, help = SECRET_HELP)]
        current: String,
        #[arg(value_parser = secret, help = SECRET_HELP)]
        new: String,
    },
    Delete {
        #[arg(value_parser = secret, help = SECRET_HELP)]
        token: String,
        #[arg(value_parser = secret, help = SECRET_HELP)]
        password: String,
    },
    Sessions {
        #[arg(value_parser = secret, help = SECRET_HELP)]
        token: String,
    },
    Revoke {
        #[arg(value_parser = secret, help = SECRET_HELP)]
        token: String,
        session_id: Option<u64>,
        #[arg(long)]
        others: bool,
    },
    Export {
        #[arg(value_parser = secret, help = SECRET_HELP)]
        token: String,
        #[arg(long)]
        output: Option<PathBuf>,
    },
    Settings {
        #[arg(value_parser = secret, help = SECRET_HELP)]
        token: String,
        #[arg(long, value_enum)]
        theme: Option<ThemeArg>,
        #[arg(long)]
        font_scale: Option<u16>,
        #[arg(long)]
        ptt: Option<bool>,
        #[arg(long)]
        ptt_key: Option<String>,
        #[arg(long)]
        ptt_release_ms: Option<u16>,
        #[arg(long)]
        vad_threshold: Option<f64>,
        #[arg(long, value_parser = accent_color)]
        accent_color: Option<Accent>,
        #[arg(long = "notify", value_parser = notification_setting)]
        notify: Vec<NotificationSetting>,
        #[arg(long, value_parser = notification_target)]
        reset: Vec<NotificationTarget>,
    },
}

fn secret(raw: &str) -> Result<String, String> {
    secret_from(raw, &mut std::io::stdin().lock())
}

fn secret_from(raw: &str, input: &mut dyn std::io::BufRead) -> Result<String, String> {
    if raw != "-" {
        return Ok(raw.to_string());
    }
    let mut line = String::new();
    input
        .read_line(&mut line)
        .map_err(|error| error.to_string())?;
    let given = line.trim_end_matches(['\r', '\n']);
    if given.is_empty() {
        return Err("the standard input holds no secret".into());
    }
    Ok(given.to_string())
}

fn write_private(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        options.mode(0o600);
        if path.is_file() {
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
        }
    }
    options.open(path)?.write_all(bytes)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Limit {
    Unlimited,
    Count(i64),
}

impl Limit {
    fn value(self) -> Option<i64> {
        match self {
            Self::Unlimited => None,
            Self::Count(count) => Some(count),
        }
    }
}

fn optional_count(raw: &str) -> Result<Limit, String> {
    if raw.eq_ignore_ascii_case("none") {
        return Ok(Limit::Unlimited);
    }
    raw.parse::<i64>()
        .map(Limit::Count)
        .map_err(|_| format!("expected a number or none, got {raw}"))
}

fn accent_color(raw: &str) -> Result<Accent, String> {
    if raw.eq_ignore_ascii_case("none") {
        return Ok(Accent(None));
    }
    let digits = raw.strip_prefix('#').unwrap_or(raw);
    if digits.len() != 6 {
        return Err(format!("expected #RRGGBB or none, got {raw}"));
    }
    u32::from_str_radix(digits, 16)
        .map(|value| Accent(Some(value)))
        .map_err(|_| format!("expected #RRGGBB or none, got {raw}"))
}

fn notification_target(raw: &str) -> Result<NotificationTarget, String> {
    let (scope, scope_id) = match raw.split_once(':') {
        Some((scope, id)) => {
            let id = Snowflake::parse_decimal(id).ok_or_else(|| format!("invalid id in {raw}"))?;
            (scope, Some(id))
        }
        None => (raw, None),
    };
    let scope = NotificationScope::parse(scope)
        .ok_or_else(|| format!("scope must be global, guild:<id> or channel:<id>, got {raw}"))?;
    if (scope == NotificationScope::Global) != scope_id.is_none() {
        return Err(format!(
            "global takes no id, guild and channel need one, got {raw}"
        ));
    }
    Ok(NotificationTarget { scope, scope_id })
}

fn notification_setting(raw: &str) -> Result<NotificationSetting, String> {
    let (target, rest) = raw.split_once('=').ok_or_else(|| {
        format!("expected SCOPE=LEVEL[,mute=SECONDS][,suppress-everyone], got {raw}")
    })?;
    let target = notification_target(target)?;
    let mut parts = rest.split(',');
    let level = parts
        .next()
        .and_then(NotificationLevel::parse)
        .ok_or_else(|| format!("level must be all, mentions or nothing, got {raw}"))?;
    let mut setting = NotificationSetting {
        scope: target.scope,
        scope_id: target.scope_id,
        level,
        muted_until: None,
        suppress_everyone: false,
    };
    for option in parts {
        match option.split_once('=') {
            Some(("mute", seconds)) => {
                let seconds: i64 = seconds
                    .parse()
                    .map_err(|_| format!("mute expects seconds, got {option}"))?;
                setting.muted_until = Some(unix_now().saturating_add(seconds));
            }
            None if option == "suppress-everyone" => setting.suppress_everyone = true,
            _ => return Err(format!("unknown option {option}")),
        }
    }
    Ok(setting)
}

fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs() as i64)
        .unwrap_or_default()
}

fn json_line(out: &mut dyn Write, value: &impl serde::Serialize) -> anyhow::Result<()> {
    writeln!(out, "{}", serde_json::to_string_pretty(value)?)?;
    Ok(())
}

fn confirmed(username: &str, granted: bool, yes: bool, out: &mut dyn Write) -> anyhow::Result<()> {
    if yes {
        return Ok(());
    }
    use std::io::IsTerminal;
    let stdin = std::io::stdin();
    anyhow::ensure!(
        stdin.is_terminal(),
        "changing instance administrators needs an explicit confirmation: rerun with --yes on the host"
    );
    writeln!(
        out,
        "{} instance administration for {username}: type the username again to confirm",
        if granted { "Grant" } else { "Revoke" }
    )?;
    out.flush()?;
    let mut answer = String::new();
    stdin.read_line(&mut answer)?;
    anyhow::ensure!(
        answer.trim().eq_ignore_ascii_case(username.trim()),
        "confirmation did not match: nothing changed"
    );
    Ok(())
}

async fn set_admin(
    config: &Config,
    username: &str,
    granted: bool,
    yes: bool,
    out: &mut dyn Write,
) -> anyhow::Result<()> {
    confirmed(username, granted, yes, out)?;
    let db = Db::connect(&config.database_url).await?;
    let user_id = maintenance::set_instance_admin(&db.pool, username, granted)
        .await?
        .ok_or_else(|| anyhow::anyhow!("no account is named {username}"))?;
    writeln!(
        out,
        "{user_id} {}",
        if granted { "admin" } else { "member" }
    )?;
    Ok(())
}

async fn describe_official(db: &Db, config: &Config) -> anyhow::Result<OfficialBotState> {
    use rcord_db::repos::official_bot;
    let pool = &db.pool;
    let current = official_bot::designated(pool).await?;
    let username = match current {
        Some(found) => rcord_db::repos::users::find_by_id(pool, found.bot_user_id)
            .await?
            .map(|user| user.username),
        None => None,
    };
    let token_file = rcord_server::official_bot::token_path(&config.data_dir);
    Ok(OfficialBotState {
        designated: current.is_some(),
        application_id: current.map(|found| found.application_id.to_string()),
        bot_user_id: current.map(|found| found.bot_user_id.to_string()),
        username,
        cleared: official_bot::designation_key(pool).await?.as_deref()
            == Some(official_bot::CLEARED),
        token_file_present: rcord_server::official_bot::read_token(&config.data_dir).is_some(),
        token_file: token_file.display().to_string(),
    })
}

async fn official_bot_admin(
    action: OfficialBotCommand,
    config: &Config,
    out: &mut dyn Write,
) -> anyhow::Result<()> {
    use rcord_db::repos::official_bot;
    let db = Db::connect(&config.database_url).await?;
    let pool = &db.pool;
    match action {
        OfficialBotCommand::Set { application_id } => {
            official_bot::designate(pool, Snowflake::from_u64(application_id))
                .await?
                .ok_or_else(|| {
                    anyhow::anyhow!("no active application has the id {application_id}")
                })?;
        }
        OfficialBotCommand::Clear => {
            official_bot::clear(pool).await?;
        }
        OfficialBotCommand::RotateToken => {
            let current = official_bot::designated(pool)
                .await?
                .ok_or_else(|| anyhow::anyhow!("no official bot is designated"))?;
            rcord_server::official_bot::rotate_token(pool, current, &config.data_dir).await?;
        }
        OfficialBotCommand::Show => {}
    }
    json_line(out, &describe_official(&db, config).await?)
}

async fn administer(
    action: AdminCommand,
    config: Config,
    out: &mut dyn Write,
) -> anyhow::Result<()> {
    match action {
        AdminCommand::OfficialBot { action } => official_bot_admin(action, &config, out).await,
        AdminCommand::Promote { username, yes } => {
            set_admin(&config, &username, true, yes, out).await
        }
        AdminCommand::Demote { username, yes } => {
            set_admin(&config, &username, false, yes, out).await
        }
        AdminCommand::Backup => {
            let db = Db::connect(&config.database_url).await?;
            let report = maintenance::backup(&db.pool, &config).await?;
            writeln!(
                out,
                "{} {} {} {}",
                report.directory, report.database_bytes, report.files, report.archive_bytes
            )?;
            Ok(())
        }
        AdminCommand::Restore { directory, yes } => {
            anyhow::ensure!(
                yes,
                "restore overwrites the database and the stored files: stop rcord-server, then rerun with --yes"
            );
            let report = maintenance::restore(&config, &directory).await?;
            writeln!(
                out,
                "{} {} {}",
                report.database.display(),
                report.files,
                report.schema_version
            )?;
            if report.public_rooms_closed > 0 {
                writeln!(
                    out,
                    "{} public web channels closed: open them again in the settings of their server",
                    report.public_rooms_closed
                )?;
            }
            if report.external_ai_to_confirm {
                writeln!(
                    out,
                    "external AI service paused: agree to it again in the admin panel before it reads anything"
                )?;
            }
            if report.adult_summaries_closed {
                writeln!(
                    out,
                    "summaries of 18+ channels turned off and erased: each server turns them on again if it wants them"
                )?;
            }
            if report.site_accesses_closed > 0 {
                writeln!(
                    out,
                    "{} accesses given to other sites and applications erased: each person signs in there again",
                    report.site_accesses_closed
                )?;
            }
            if report.personal_apps_removed > 0 {
                writeln!(
                    out,
                    "{} applications installed by people for themselves removed: each person installs them again",
                    report.personal_apps_removed
                )?;
            }
            Ok(())
        }
        AdminCommand::Purge => {
            let db = Db::connect(&config.database_url).await?;
            let report = maintenance::purge(&db.pool, &config).await?;
            writeln!(
                out,
                "expired_sessions={} orphan_uploads={} stray_files={} expired_messages={} expired_attachments={} expired_audit_entries={} expired_link_previews={}",
                report.expired_sessions,
                report.orphan_uploads,
                report.stray_files,
                report.expired_messages,
                report.expired_attachments,
                report.expired_audit_entries,
                report.expired_link_previews
            )?;
            Ok(())
        }
        AdminCommand::Lookalikes => {
            let names = Db::read_only(&config.database_url).await?;
            let found = async {
                anyhow::ensure!(
                    users::can_list_twin_names(&names).await?,
                    "cette base est trop ancienne pour cette commande : mettez d’abord le serveur à jour, puis relancez-la ; rien n’a été changé"
                );
                Ok(users::twin_names(&names).await?)
            }
            .await;
            names.close().await;
            let pairs = found?;
            for (first, second) in &pairs {
                let kind = |bearer: &users::NameBearer| {
                    if bearer.robot {
                        "robot"
                    } else {
                        "compte"
                    }
                };
                writeln!(
                    out,
                    "{} {} {} | {} {} {}",
                    kind(first),
                    first.id,
                    first.name.escape_default(),
                    kind(second),
                    second.id,
                    second.name.escape_default()
                )?;
            }
            writeln!(out, "paires={}", pairs.len())?;
            Ok(())
        }
        AdminCommand::Settings {
            registration_mode,
            max_file_bytes,
            default_quota_bytes,
            max_guilds_per_user,
            upload_retention_hours,
            message_retention_days,
            attachment_retention_days,
            audit_retention_days,
            instance_quota_bytes,
            link_previews,
        } => {
            let db = Db::connect(&config.database_url).await?;
            let patch = InstanceSettingsPatch {
                registration_mode: registration_mode.map(RegistrationMode::from),
                default_storage_quota_bytes: default_quota_bytes.map(Limit::value),
                max_file_bytes,
                max_guilds_per_user: max_guilds_per_user.map(Limit::value),
                pending_upload_retention_hours: upload_retention_hours,
                message_retention_days: message_retention_days.map(Limit::value),
                attachment_retention_days: attachment_retention_days.map(Limit::value),
                audit_log_retention_days: audit_retention_days.map(Limit::value),
                instance_storage_quota_bytes: instance_quota_bytes.map(Limit::value),
                link_previews_enabled: link_previews,
            };
            let current = instance::settings(&db.pool).await?;
            if !patch.is_empty() {
                let next = merged_settings(current, patch)?;
                instance::save_settings(&db.pool, &next).await?;
            }
            json_line(out, &instance::settings(&db.pool).await?)
        }
        AdminCommand::Announce {
            title,
            body,
            severity,
            user,
        } => {
            let db = Db::connect(&config.database_url).await?;
            let ids = Mutex::new(SnowflakeGenerator::new(CLI_SNOWFLAKE_WORKER));
            let seed = ids.lock().await.generate();
            rcord_db::repos::system::ensure_account(&db.pool, seed).await?;
            let request = CreateSystemAnnouncementRequest {
                title,
                body,
                severity: severity.into(),
                target_user_id: user.map(UserId::from_u64),
            };
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|elapsed| elapsed.as_secs() as i64)
                .unwrap_or_default();
            let announcement =
                rcord_server::system::publish(&db.pool, &ids, None, &request, now, |_| {}).await?;
            json_line(out, &announcement)
        }
        AdminCommand::Invite { max_uses, ttl_secs } => {
            anyhow::ensure!(
                max_uses.is_none_or(|uses| (1..=HOST_INVITE_MAX_USES).contains(&uses))
                    && ttl_secs.is_none_or(|ttl| (1..=HOST_INVITE_MAX_TTL_SECS).contains(&ttl)),
                "--max-uses must be 1 to {HOST_INVITE_MAX_USES} and --ttl-secs 1 to {HOST_INVITE_MAX_TTL_SECS}"
            );
            let db = Db::connect(&config.database_url).await?;
            let code = rcord_server::auth::generate_token()[..HOST_INVITE_CODE_CHARS].to_string();
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|elapsed| elapsed.as_secs() as i64)
                .unwrap_or_default();
            let invite = instance::create_invite(
                &db.pool,
                &code,
                None,
                max_uses,
                ttl_secs.map(|ttl| now + ttl),
            )
            .await?;
            json_line(out, &invite)
        }
        AdminCommand::SecurityLog { limit } => {
            let db = Db::connect(&config.database_url).await?;
            for entry in rcord_db::repos::security_log::recent(&db.pool, limit).await? {
                json_line(out, &entry)?;
            }
            Ok(())
        }
        AdminCommand::InstanceAi {
            enabled,
            endpoint,
            model,
            summary_window_minutes,
            summary_burst_messages,
            summary_retention_days,
            automod,
            external,
            confirm_external,
        } => {
            let db = Db::connect(&config.database_url).await?;
            let patch = InstanceAiPatch {
                enabled,
                endpoint: endpoint.map(Some),
                model: model.map(Some),
                summary_window_minutes,
                summary_burst_messages,
                summary_retention_days,
                automod,
                external,
                confirm_external,
            };
            let watch = EngineWatch::default();
            let settings = instance::ai_settings(&db.pool).await?;
            let view = if patch.is_empty() {
                let engine = watch.look(&settings, Look::SAVING).await;
                shown_instance_ai(settings, engine)
            } else {
                let view = planned_instance_ai(&watch, &settings, &patch)
                    .await
                    .map_err(|error| anyhow::anyhow!("{error}"))?;
                anyhow::ensure!(
                    instance::change_ai_settings(&db.pool, &settings, &view.settings).await?,
                    "these settings changed meanwhile: read them again"
                );
                view
            };
            json_line(out, &view)
        }
        AdminCommand::HealthReport => {
            let db = Db::connect(&config.database_url).await?;
            let ids = Mutex::new(SnowflakeGenerator::new(CLI_SNOWFLAKE_WORKER));
            let policy = rcord_server::hardening::SecurityPolicy::from_env()?;
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|elapsed| elapsed.as_secs() as i64)
                .unwrap_or_default();
            let (sent, _) =
                rcord_server::health::send_report(&db.pool, &ids, &config, &policy, now).await?;
            json_line(out, &sent)
        }
    }
}

async fn moderate(
    api: &mut RestClient,
    action: ModerationCommand,
    out: &mut dyn Write,
) -> anyhow::Result<()> {
    match action {
        ModerationCommand::Kick {
            token,
            guild_id,
            user_id,
            reason,
        } => {
            api.set_token(token);
            api.kick(
                GuildId::from_u64(guild_id),
                UserId::from_u64(user_id),
                reason.as_deref(),
            )
            .await?;
            writeln!(out, "ok")?;
        }
        ModerationCommand::Ban {
            token,
            guild_id,
            user_id,
            delete_message_seconds,
            reason,
        } => {
            api.set_token(token);
            let ban = api
                .ban(
                    GuildId::from_u64(guild_id),
                    UserId::from_u64(user_id),
                    &BanRequest {
                        reason,
                        delete_message_seconds,
                    },
                )
                .await?;
            writeln!(
                out,
                "{} {} {}",
                ban.user.id,
                ban.user.username,
                ban.reason.as_deref().unwrap_or("-")
            )?;
        }
        ModerationCommand::Unban {
            token,
            guild_id,
            user_id,
            reason,
        } => {
            api.set_token(token);
            api.unban(
                GuildId::from_u64(guild_id),
                UserId::from_u64(user_id),
                reason.as_deref(),
            )
            .await?;
            writeln!(out, "ok")?;
        }
        ModerationCommand::Bans { token, guild_id } => {
            api.set_token(token);
            for ban in api.bans(GuildId::from_u64(guild_id)).await? {
                writeln!(
                    out,
                    "{} {} {}",
                    ban.user.id,
                    ban.user.username,
                    ban.reason.as_deref().unwrap_or("-")
                )?;
            }
        }
        ModerationCommand::Timeout {
            token,
            guild_id,
            user_id,
            seconds,
            reason,
        } => {
            api.set_token(token);
            let until = (seconds > 0)
                .then(|| unix_now().saturating_add(i64::try_from(seconds).unwrap_or(i64::MAX)));
            api.timeout(
                GuildId::from_u64(guild_id),
                UserId::from_u64(user_id),
                until,
                reason.as_deref(),
            )
            .await?;
            match until {
                Some(until) => writeln!(out, "{user_id} {until}")?,
                None => writeln!(out, "{user_id} none")?,
            }
        }
        ModerationCommand::AuditLog {
            token,
            guild_id,
            action,
            limit,
        } => {
            api.set_token(token);
            let action_type = match action.as_deref() {
                Some(name) => Some(
                    AuditActionType::parse(name)
                        .ok_or_else(|| anyhow::anyhow!("unknown audit action {name}"))?,
                ),
                None => None,
            };
            let page = api
                .audit_logs(
                    GuildId::from_u64(guild_id),
                    &AuditLogQuery {
                        action_type,
                        limit,
                        ..AuditLogQuery::default()
                    },
                )
                .await?;
            for entry in page.entries {
                writeln!(
                    out,
                    "{} {} {} {}",
                    entry.id,
                    entry.action_type.as_str(),
                    entry
                        .actor_id
                        .map_or_else(|| "-".to_string(), |id| id.to_string()),
                    entry
                        .target_id
                        .map_or_else(|| "-".to_string(), |id| id.to_string())
                )?;
            }
        }
    }
    Ok(())
}

async fn manage_account(
    api: &mut RestClient,
    action: AccountCommand,
    out: &mut dyn Write,
) -> anyhow::Result<()> {
    match action {
        AccountCommand::Show { token } => {
            api.set_token(token);
            let account = api.account().await?;
            writeln!(
                out,
                "{} {} {}/{} admin={} totp={}",
                account.user.id,
                account.user.username,
                account.storage_used_bytes,
                account
                    .storage_quota_bytes
                    .map_or_else(|| "unlimited".to_string(), |quota| quota.to_string()),
                account.is_instance_admin,
                account.totp_enabled
            )?;
        }
        AccountCommand::Password {
            token,
            current,
            new,
        } => {
            api.set_token(token);
            let revoked = api.change_password(&current, &new).await?;
            writeln!(out, "{}", revoked.revoked_sessions)?;
        }
        AccountCommand::Delete { token, password } => {
            api.set_token(token);
            api.delete_account(&password).await?;
            writeln!(out, "ok")?;
        }
        AccountCommand::Sessions { token } => {
            api.set_token(token);
            for session in api.sessions().await? {
                writeln!(
                    out,
                    "{} {} {} {} {}",
                    session.id,
                    if session.current { "current" } else { "other" },
                    session.ip_addr.as_deref().unwrap_or("-"),
                    session.last_seen_at,
                    session.user_agent.as_deref().unwrap_or("-")
                )?;
            }
        }
        AccountCommand::Revoke {
            token,
            session_id,
            others,
        } => {
            api.set_token(token);
            let revoked = match (session_id, others) {
                (Some(id), false) => api.revoke_session(SessionId::from_u64(id)).await?,
                (None, true) => api.revoke_other_sessions().await?,
                _ => anyhow::bail!("give either a session id or --others"),
            };
            writeln!(out, "{}", revoked.revoked_sessions)?;
        }
        AccountCommand::Export { token, output } => {
            api.set_token(token);
            let export = api.export_data().await?;
            match output {
                Some(path) => {
                    write_private(&path, &serde_json::to_vec_pretty(&export)?)?;
                    writeln!(out, "{}", path.display())?;
                }
                None => json_line(out, &export)?,
            }
        }
        AccountCommand::Settings {
            token,
            theme,
            font_scale,
            ptt,
            ptt_key,
            ptt_release_ms,
            vad_threshold,
            accent_color,
            notify,
            reset,
        } => {
            api.set_token(token);
            let ui = UiPreferencesPatch {
                theme: theme.map(Theme::from),
                font_scale,
                ptt_enabled: ptt,
                ptt_key,
                ptt_release_ms,
                vad_threshold,
                accent_color: accent_color.map(|accent| accent.0),
                ..UiPreferencesPatch::default()
            };
            let patch = UserSettingsPatch {
                ui: (!ui.is_empty()).then_some(ui),
                notifications: notify,
                reset,
            };
            let settings = if patch == UserSettingsPatch::default() {
                api.settings().await?
            } else {
                api.update_settings(&patch).await?
            };
            json_line(out, &settings)?;
        }
    }
    Ok(())
}

pub fn gateway_url(base: &str) -> anyhow::Result<String> {
    Ok(rcord_proto::transport::socket_url(base, "/gateway")?)
}

fn kind_label(kind: ChannelType) -> &'static str {
    match kind {
        ChannelType::Text => "text",
        ChannelType::Voice => "voice",
        ChannelType::Category => "category",
        ChannelType::Forum => "forum",
        ChannelType::Stage => "stage",
        ChannelType::Media => "media",
    }
}

fn is_fatal(error: &anyhow::Error) -> bool {
    error.downcast_ref::<GatewayError>() == Some(&GatewayError::Unauthorized)
}

async fn listen(url: &str, token: String, out: &mut dyn Write) -> anyhow::Result<()> {
    let client = GatewayClient::new(gateway_url(url)?, token)?;
    let state = Arc::new(Mutex::new(ClientState::default()));
    loop {
        let outcome = client
            .run_with_handler(state.clone(), |frame| {
                let event = frame.t.as_deref().unwrap_or("UNKNOWN");
                let seq = frame.s.unwrap_or_default();
                let _ = match &frame.d {
                    Some(data) => writeln!(out, "[{seq}] {event} {data}"),
                    None => writeln!(out, "[{seq}] {event}"),
                };
            })
            .await;
        match outcome {
            Ok(()) => eprintln!("gateway closed, reconnecting"),
            Err(error) if is_fatal(&error) => return Err(error),
            Err(error) => eprintln!("gateway error ({error:#}), reconnecting"),
        }
        tokio::time::sleep(RECONNECT_DELAY).await;
    }
}

pub async fn execute(cli: Cli, config: Option<Config>, out: &mut dyn Write) -> anyhow::Result<()> {
    let mut api = RestClient::new(cli.url.clone())?;
    match cli.command {
        Commands::Register { username, password } => {
            let session = api.register(&username, &password).await?;
            writeln!(out, "{}", session.token)?;
        }
        Commands::Login { username, password } => {
            let session = api.login(&username, &password).await?;
            writeln!(out, "{}", session.token)?;
        }
        Commands::Guild { token, name } => {
            api.set_token(token);
            let guild = api.create_guild(&name).await?;
            writeln!(out, "{} {}", guild.id, guild.name)?;
        }
        Commands::Guilds { token } => {
            api.set_token(token);
            for guild in api.list_guilds().await? {
                writeln!(out, "{} {}", guild.id, guild.name)?;
            }
        }
        Commands::Channels { token, guild_id } => {
            api.set_token(token);
            let guild = api.get_guild(GuildId::from_u64(guild_id)).await?;
            writeln!(out, "# {} {}", guild.id, guild.name)?;
            for channel in api.list_channels(guild.id).await? {
                writeln!(
                    out,
                    "{} {} {}",
                    channel.id,
                    kind_label(channel.kind),
                    channel.name
                )?;
            }
        }
        Commands::CreateChannel {
            token,
            guild_id,
            name,
            voice,
        } => {
            api.set_token(token);
            let kind = if voice {
                ChannelType::Voice
            } else {
                ChannelType::Text
            };
            let channel = api
                .create_channel(GuildId::from_u64(guild_id), &name, kind, None)
                .await?;
            writeln!(
                out,
                "{} {} {}",
                channel.id,
                kind_label(channel.kind),
                channel.name
            )?;
        }
        Commands::Invite {
            token,
            guild_id,
            max_uses,
            ttl_secs,
        } => {
            api.set_token(token);
            let invite = api
                .create_invite(GuildId::from_u64(guild_id), max_uses, ttl_secs)
                .await?;
            writeln!(out, "{}", invite.code)?;
        }
        Commands::Join { token, code } => {
            api.set_token(token);
            let invite = api.join_invite(&code).await?;
            writeln!(out, "{}", invite.guild_id)?;
        }
        Commands::Send {
            token,
            channel_id,
            content,
        } => {
            api.set_token(token);
            let msg = api
                .send_message(ChannelId::from_u64(channel_id), &content)
                .await?;
            writeln!(out, "{}", msg.id)?;
        }
        Commands::History {
            token,
            channel_id,
            limit,
            before,
        } => {
            api.set_token(token);
            let messages = api
                .list_messages(
                    ChannelId::from_u64(channel_id),
                    before.map(MessageId::from_u64),
                    limit,
                )
                .await?;
            for message in messages {
                let edited = if message.edited { " (edited)" } else { "" };
                writeln!(
                    out,
                    "{} {} {}{edited}",
                    message.id, message.author_id, message.content
                )?;
            }
        }
        Commands::Edit {
            token,
            channel_id,
            message_id,
            content,
        } => {
            api.set_token(token);
            api.edit_message(
                ChannelId::from_u64(channel_id),
                MessageId::from_u64(message_id),
                &content,
            )
            .await?;
            writeln!(out, "ok")?;
        }
        Commands::Delete {
            token,
            channel_id,
            message_id,
        } => {
            api.set_token(token);
            api.delete_message(
                ChannelId::from_u64(channel_id),
                MessageId::from_u64(message_id),
            )
            .await?;
            writeln!(out, "ok")?;
        }
        Commands::VoiceJoin {
            token,
            guild_id,
            channel_id,
        } => {
            api.set_token(token);
            let voice = api
                .join_voice(GuildId::from_u64(guild_id), ChannelId::from_u64(channel_id))
                .await?;
            writeln!(
                out,
                "{} {} {}",
                voice.endpoint.as_deref().unwrap_or("-"),
                voice.ssrc,
                voice.token.as_deref().unwrap_or("-")
            )?;
        }
        Commands::Listen { token } => {
            listen(&cli.url, token, out).await?;
        }
        Commands::Admin { action } => {
            let config = match config {
                Some(config) => config,
                None => Config::from_env()?,
            };
            administer(action, config, out).await?;
        }
        Commands::Moderation { action } => moderate(&mut api, action, out).await?,
        Commands::Account { action } => manage_account(&mut api, action, out).await?,
        Commands::VerifyMod { path } => verify_mod(&path, out)?,
    }
    Ok(())
}

pub fn verify_mod(path: &std::path::Path, out: &mut dyn Write) -> anyhow::Result<()> {
    let metadata = std::fs::metadata(path)?;
    if metadata.len() > rcord_mods::ARCHIVE_MAX_BYTES as u64 {
        anyhow::bail!(
            "refusé : archive-size ({} octets, {} au plus)",
            metadata.len(),
            rcord_mods::ARCHIVE_MAX_BYTES
        );
    }
    let bytes = std::fs::read(path)?;
    let verified = rcord_mods::verify_archive(&bytes)
        .map_err(|refusal| anyhow::anyhow!("refusé : {refusal}"))?;
    let manifest = &verified.manifest;
    writeln!(
        out,
        "valide : {} {} ({})",
        manifest.id, manifest.version, manifest.class
    )?;
    writeln!(out, "nom : {}", manifest.name)?;
    writeln!(out, "auteur : {}", manifest.author)?;
    writeln!(out, "sha256 : {}", verified.sha256)?;
    writeln!(
        out,
        "taille : {} octets, {} décompressés",
        verified.bytes, verified.unpacked
    )?;
    for sound in &verified.sounds {
        writeln!(
            out,
            "son : {} <- {} ({}, {:.2} s)",
            sound.id,
            sound.path,
            sound.probe.container.label(),
            sound.probe.duration
        )?;
    }
    for style in &verified.styles {
        writeln!(out, "style : {style}")?;
    }
    if !manifest.permissions.is_empty() {
        writeln!(out, "permissions : {}", manifest.permissions.join(", "))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dash_reads_each_secret_from_its_own_line_and_an_export_is_private() {
        let mut input = std::io::Cursor::new("jeton-secret\r\nmot de passe\n\n");
        for (raw, expected) in [
            ("visible", Ok("visible")),
            ("-", Ok("jeton-secret")),
            ("-", Ok("mot de passe")),
            ("-", Err("the standard input holds no secret")),
            ("-", Err("the standard input holds no secret")),
        ] {
            let given = secret_from(raw, &mut input);
            assert_eq!(given.as_deref().map_err(String::as_str), expected);
        }
        let file = std::env::temp_dir().join(format!("rcord-export-{}.json", std::process::id()));
        for content in ["un premier export", "un autre"] {
            write_private(&file, content.as_bytes()).expect("written");
            assert_eq!(std::fs::read_to_string(&file).expect("read"), content);
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&file).expect("a file").permissions();
            assert_eq!(mode.mode() & 0o777, 0o600);
        }
        std::fs::remove_file(&file).expect("cleanup");
    }

    #[test]
    fn verify_mod_reports_a_valid_pack_and_refuses_a_zip_slip() {
        use base64::Engine;
        let vectors: serde_json::Value =
            serde_json::from_str(include_str!("../../../docs/protocol/rcordmod-vectors.json"))
                .expect("vecteurs");
        let archive = |name: &str| -> Vec<u8> {
            let case = vectors["cases"]
                .as_array()
                .expect("cas")
                .iter()
                .find(|case| case["name"] == name)
                .expect("cas présent");
            base64::engine::general_purpose::STANDARD
                .decode(case["archive"].as_str().expect("archive"))
                .expect("base64")
        };
        let folder = std::env::temp_dir().join(format!("rcord-verify-mod-{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("dossier");
        let good = folder.join("pack.rcordmod");
        let bad = folder.join("slip.rcordmod");
        std::fs::write(&good, archive("soundpack-wav")).expect("écriture");
        std::fs::write(&bad, archive("zip-slip-parent")).expect("écriture");
        let mut out = Vec::new();
        verify_mod(&good, &mut out).expect("pack valide");
        let text = String::from_utf8(out).expect("utf-8");
        assert!(text.starts_with("valide : rcord.test.pack 1.0.0 (soundpack)"));
        assert!(text.contains("son : chat.message <- sounds/ping.wav (wav, 0.25 s)"));
        let refusal = verify_mod(&bad, &mut Vec::new()).expect_err("zip slip refusé");
        assert!(refusal.to_string().starts_with("refusé : path-invalid"));
        std::fs::remove_dir_all(&folder).expect("nettoyage");
    }

    #[test]
    fn derives_the_gateway_url_from_the_rest_url() {
        assert_eq!(
            gateway_url("http://127.0.0.1:8080").ok().as_deref(),
            Some("ws://127.0.0.1:8080/gateway")
        );
        assert_eq!(
            gateway_url("https://chat.example.org/").ok().as_deref(),
            Some("wss://chat.example.org/gateway")
        );
        assert!(gateway_url("http://chat.example.org").is_err());
        assert!(gateway_url("http://192.168.1.20:8080").is_err());
    }

    #[test]
    fn only_a_rejected_token_stops_the_listener() {
        assert!(is_fatal(&anyhow::Error::from(GatewayError::Unauthorized)));
        assert!(!is_fatal(&anyhow::Error::from(
            GatewayError::HeartbeatTimeout
        )));
        assert!(!is_fatal(&anyhow::anyhow!("connection reset by peer")));
    }

    #[test]
    fn identifiers_are_read_as_decimal_arguments_and_printed_as_decimal_text() {
        let args = ["rcord", "send", "tok", "9007199254740993", "salut"];
        let parsed = Cli::try_parse_from(args).map(|cli| cli.command);
        let Ok(Commands::Send { channel_id, .. }) = parsed else {
            panic!("send command expected");
        };
        let channel_id = ChannelId::from_u64(channel_id);
        assert_eq!(channel_id.to_string(), "9007199254740993");
        assert_eq!(
            ChannelId::parse_decimal("9007199254740993"),
            Some(channel_id)
        );
        assert!(Cli::try_parse_from(["rcord", "send", "tok", "abc", "salut"]).is_err());
    }

    #[test]
    fn parses_the_new_subcommands() {
        let args = ["rcord", "create-channel", "tok", "42", "general", "--voice"];
        let parsed = Cli::try_parse_from(args).map(|cli| cli.command);
        assert!(matches!(
            parsed,
            Ok(Commands::CreateChannel {
                voice: true,
                guild_id: 42,
                ..
            })
        ));
        let args = ["rcord", "history", "tok", "7", "--limit", "10"];
        let parsed = Cli::try_parse_from(args).map(|cli| cli.command);
        assert!(matches!(
            parsed,
            Ok(Commands::History {
                limit: 10,
                before: None,
                ..
            })
        ));
        assert!(Cli::try_parse_from(["rcord", "listen", "tok"]).is_ok());
        assert!(Cli::try_parse_from(["rcord", "voice-join", "tok", "1", "2"]).is_ok());
    }

    #[test]
    fn parses_the_administration_subcommands() {
        let parsed =
            Cli::try_parse_from(["rcord", "admin", "promote", "alice"]).map(|cli| cli.command);
        assert!(matches!(
            parsed,
            Ok(Commands::Admin {
                action: AdminCommand::Promote { ref username, yes: false }
            }) if username == "alice"
        ));
        assert!(matches!(
            Cli::try_parse_from(["rcord", "admin", "promote", "alice", "--yes"])
                .map(|cli| cli.command),
            Ok(Commands::Admin {
                action: AdminCommand::Promote { yes: true, .. }
            })
        ));
        let parsed = Cli::try_parse_from(["rcord", "admin", "restore", "data/backups/x", "--yes"])
            .map(|cli| cli.command);
        assert!(matches!(
            parsed,
            Ok(Commands::Admin {
                action: AdminCommand::Restore { yes: true, .. }
            })
        ));
        assert!(matches!(
            Cli::try_parse_from(["rcord", "admin", "official-bot", "set", "42"])
                .map(|cli| cli.command),
            Ok(Commands::Admin {
                action: AdminCommand::OfficialBot {
                    action: OfficialBotCommand::Set { application_id: 42 }
                }
            })
        ));
        for action in ["show", "clear", "rotate-token"] {
            assert!(
                Cli::try_parse_from(["rcord", "admin", "official-bot", action]).is_ok(),
                "{action}"
            );
        }
        assert!(Cli::try_parse_from(["rcord", "admin", "official-bot", "set"]).is_err());
        assert!(Cli::try_parse_from(["rcord", "admin", "official-bot", "set", "nex"]).is_err());
        for args in [
            &["rcord", "admin", "backup"][..],
            &["rcord", "admin", "purge"],
            &["rcord", "admin", "demote", "bob"],
        ] {
            assert!(Cli::try_parse_from(args).is_ok());
        }
        assert!(Cli::try_parse_from(["rcord", "admin", "promote"]).is_err());
    }

    #[test]
    fn parses_instance_settings_moderation_and_account_subcommands() {
        let parsed = Cli::try_parse_from([
            "rcord",
            "admin",
            "settings",
            "--registration-mode",
            "invite-only",
            "--default-quota-bytes",
            "none",
            "--max-guilds-per-user",
            "3",
            "--message-retention-days",
            "365",
            "--audit-retention-days",
            "none",
            "--instance-quota-bytes",
            "1073741824",
            "--link-previews",
            "false",
        ])
        .map(|cli| cli.command);
        assert!(matches!(
            parsed,
            Ok(Commands::Admin {
                action: AdminCommand::Settings {
                    registration_mode: Some(RegistrationArg::InviteOnly),
                    default_quota_bytes: Some(Limit::Unlimited),
                    max_guilds_per_user: Some(Limit::Count(3)),
                    max_file_bytes: None,
                    upload_retention_hours: None,
                    message_retention_days: Some(Limit::Count(365)),
                    attachment_retention_days: None,
                    audit_retention_days: Some(Limit::Unlimited),
                    instance_quota_bytes: Some(Limit::Count(1_073_741_824)),
                    link_previews: Some(false),
                }
            })
        ));
        assert!(Cli::try_parse_from(["rcord", "admin", "settings"]).is_ok());
        assert!(Cli::try_parse_from([
            "rcord",
            "admin",
            "settings",
            "--registration-mode",
            "sometimes"
        ])
        .is_err());
        let parsed = Cli::try_parse_from([
            "rcord",
            "mod",
            "ban",
            "tok",
            "1",
            "2",
            "--delete-message-seconds",
            "3600",
            "--reason",
            "spam",
        ])
        .map(|cli| cli.command);
        assert!(matches!(
            parsed,
            Ok(Commands::Moderation {
                action: ModerationCommand::Ban {
                    guild_id: 1,
                    user_id: 2,
                    delete_message_seconds: 3600,
                    reason: Some(ref reason),
                    ..
                }
            }) if reason == "spam"
        ));
        for args in [
            &["rcord", "mod", "kick", "tok", "1", "2"][..],
            &["rcord", "mod", "unban", "tok", "1", "2"],
            &["rcord", "mod", "bans", "tok", "1"],
            &["rcord", "mod", "timeout", "tok", "1", "2", "600"],
            &[
                "rcord",
                "mod",
                "audit-log",
                "tok",
                "1",
                "--action",
                "member_kick",
            ],
            &["rcord", "account", "show", "tok"],
            &["rcord", "account", "password", "tok", "old", "new"],
            &["rcord", "account", "delete", "tok", "secret"],
            &["rcord", "account", "sessions", "tok"],
            &["rcord", "account", "revoke", "tok", "--others"],
            &["rcord", "account", "export", "tok", "--output", "x.json"],
            &[
                "rcord",
                "account",
                "settings",
                "tok",
                "--theme",
                "crimson-eclipse",
            ],
            &[
                "rcord",
                "account",
                "settings",
                "tok",
                "--accent-color",
                "#7C3AED",
            ],
            &[
                "rcord",
                "account",
                "settings",
                "tok",
                "--accent-color",
                "none",
            ],
        ] {
            assert!(Cli::try_parse_from(args).is_ok(), "{args:?}");
        }
        assert_eq!(accent_color("#7c3aed"), Ok(Accent(Some(0x7C3AED))));
        assert_eq!(accent_color("NONE"), Ok(Accent(None)));
        assert!(accent_color("#12345").is_err());
        assert!(accent_color("#GGGGGG").is_err());
        assert!(Cli::try_parse_from([
            "rcord",
            "account",
            "settings",
            "tok",
            "--accent-color",
            "rouge"
        ])
        .is_err());
        let parsed = Cli::try_parse_from([
            "rcord",
            "account",
            "settings",
            "tok",
            "--theme",
            "light",
            "--font-scale",
            "110",
            "--ptt",
            "true",
            "--notify",
            "guild:42=nothing,mute=3600,suppress-everyone",
            "--notify",
            "global=all",
            "--reset",
            "channel:7",
        ])
        .map(|cli| cli.command);
        let Ok(Commands::Account {
            action:
                AccountCommand::Settings {
                    theme,
                    font_scale,
                    ptt,
                    notify,
                    reset,
                    ..
                },
        }) = parsed
        else {
            panic!("account settings expected");
        };
        assert_eq!(theme, Some(ThemeArg::Light));
        assert_eq!(font_scale, Some(110));
        assert_eq!(ptt, Some(true));
        assert_eq!(notify.len(), 2);
        assert_eq!(notify[0].scope, NotificationScope::Guild);
        assert_eq!(notify[0].scope_id, Some(Snowflake::from_u64(42)));
        assert_eq!(notify[0].level, NotificationLevel::Nothing);
        assert!(notify[0].suppress_everyone);
        assert!(notify[0]
            .muted_until
            .is_some_and(|until| until > unix_now()));
        assert_eq!(notify[1].scope, NotificationScope::Global);
        assert_eq!(notify[1].scope_id, None);
        assert_eq!(
            reset,
            [NotificationTarget {
                scope: NotificationScope::Channel,
                scope_id: Some(Snowflake::from_u64(7)),
            }]
        );
        for wrong in [
            "guild=all",
            "global:3=all",
            "guild:42=loud",
            "server:1=all",
            "guild:42",
            "guild:42=all,mute=soon",
            "guild:42=all,quiet",
        ] {
            assert!(
                Cli::try_parse_from(["rcord", "account", "settings", "tok", "--notify", wrong])
                    .is_err(),
                "{wrong}"
            );
        }
    }
}
