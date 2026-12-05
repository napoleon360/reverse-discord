use crate::ids::{ChannelId, MessageId, SessionId};
use serde::{Deserialize, Serialize};

pub const SYSTEM_CARD_UPDATE: &str = "SYSTEM_CARD_UPDATE";
pub const HEALTH_REPORT_DEFAULT_INTERVAL_DAYS: u16 = 7;
pub const HEALTH_REPORT_MAX_INTERVAL_DAYS: u16 = 30;
pub const HEALTH_REPORT_WINDOW_DAYS: i64 = 7;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LoginAlertState {
    #[default]
    Pending,
    Acknowledged,
    Revoked,
}

impl LoginAlertState {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Acknowledged => "acknowledged",
            Self::Revoked => "revoked",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "pending" => Some(Self::Pending),
            "acknowledged" => Some(Self::Acknowledged),
            "revoked" => Some(Self::Revoked),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HealthReport {
    pub generated_at: i64,
    pub window_days: i64,
    #[serde(default)]
    pub since: Option<i64>,
    #[serde(default)]
    pub disk_free_bytes: Option<u64>,
    #[serde(default)]
    pub disk_total_bytes: Option<u64>,
    pub database_bytes: u64,
    pub media_bytes: u64,
    pub new_accounts: i64,
    pub active_sessions: i64,
    pub server_errors: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SystemCard {
    LoginAlert {
        session_id: SessionId,
        state: LoginAlertState,
    },
    HealthReport {
        report: HealthReport,
    },
    Changelog {
        version: String,
        #[serde(default)]
        previous_version: Option<String>,
    },
}

impl SystemCard {
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::LoginAlert { .. } => "login_alert",
            Self::HealthReport { .. } => "health_report",
            Self::Changelog { .. } => "changelog",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SystemCardUpdateEvent {
    pub dm_id: ChannelId,
    pub message_id: MessageId,
    pub card: SystemCard,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SystemCardAction {
    pub dm_id: ChannelId,
    pub message_id: MessageId,
    pub card: SystemCard,
    #[serde(default)]
    pub signed_out: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HealthReportSettings {
    pub enabled: bool,
    pub interval_days: u16,
    #[serde(default)]
    pub last_sent_at: Option<i64>,
}

impl Default for HealthReportSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            interval_days: HEALTH_REPORT_DEFAULT_INTERVAL_DAYS,
            last_sent_at: None,
        }
    }
}

impl HealthReportSettings {
    pub fn due(&self, now: i64) -> bool {
        self.enabled
            && self.last_sent_at.is_some_and(|last| {
                now.saturating_sub(last) >= i64::from(self.interval_days) * 86_400
            })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HealthReportPatch {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interval_days: Option<u16>,
}

impl HealthReportPatch {
    pub fn is_empty(&self) -> bool {
        self.enabled.is_none() && self.interval_days.is_none()
    }

    pub fn apply_to(
        &self,
        current: &HealthReportSettings,
        now: i64,
    ) -> Result<HealthReportSettings, &'static str> {
        let interval_days = self.interval_days.unwrap_or(current.interval_days);
        if !(1..=HEALTH_REPORT_MAX_INTERVAL_DAYS).contains(&interval_days) {
            return Err("interval_days: 1 to 30 days");
        }
        let enabled = self.enabled.unwrap_or(current.enabled);
        let last_sent_at = match (current.last_sent_at, enabled) {
            (None, true) => Some(now),
            (kept, _) => kept,
        };
        Ok(HealthReportSettings {
            enabled,
            interval_days,
            last_sent_at,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HealthReportSent {
    pub recipients: usize,
    pub report: HealthReport,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChangelogEntry {
    pub version: String,
    pub date: String,
    pub highlights: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Changelog {
    pub current_version: String,
    pub entries: Vec<ChangelogEntry>,
}

pub fn parse_version(raw: &str) -> Option<(u64, u64, u64)> {
    let core = raw.trim().trim_start_matches('v');
    let core = core.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next().unwrap_or("0").parse().ok()?;
    let patch = parts.next().unwrap_or("0").parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

pub fn is_newer(current: &str, previous: &str) -> bool {
    match (parse_version(current), parse_version(previous)) {
        (Some(now), Some(before)) => now > before,
        _ => false,
    }
}

pub fn entries_between<'a>(
    entries: &'a [ChangelogEntry],
    after: Option<&str>,
    upto: &str,
) -> Vec<&'a ChangelogEntry> {
    let ceiling = parse_version(upto);
    let floor = after.and_then(parse_version);
    let mut kept: Vec<&ChangelogEntry> = entries
        .iter()
        .filter(|entry| {
            let Some(version) = parse_version(&entry.version) else {
                return false;
            };
            ceiling.is_none_or(|top| version <= top) && floor.is_none_or(|low| version > low)
        })
        .collect();
    kept.sort_by_key(|entry| std::cmp::Reverse(parse_version(&entry.version)));
    kept
}

pub fn changelog_content(version: &str, highlights: &[String]) -> String {
    let mut text = format!(
        "**rcord a été mis à jour vers v{}**\n\nLe serveur de votre instance vient de passer à une nouvelle version.",
        version.trim_start_matches('v')
    );
    if !highlights.is_empty() {
        text.push_str("\n\nEn bref :");
        for line in highlights.iter().take(3) {
            text.push_str("\n- ");
            text.push_str(line);
        }
    }
    text.push_str("\n\nOuvrez **Voir ce qui a changé** pour le détail des nouveautés.");
    text
}

fn readable_bytes(bytes: u64) -> String {
    const MIB: u64 = 1024 * 1024;
    const GIB: u64 = 1024 * MIB;
    if bytes >= GIB {
        format!("{}.{} Gio", bytes / GIB, (bytes % GIB) * 10 / GIB)
    } else {
        format!("{} Mio", bytes / MIB)
    }
}

pub fn health_report_content(report: &HealthReport) -> String {
    let disk = match (report.disk_free_bytes, report.disk_total_bytes) {
        (Some(free), Some(total)) if total > 0 => format!(
            "{} libres sur {} ({} %)",
            readable_bytes(free),
            readable_bytes(total),
            free.saturating_mul(100) / total
        ),
        (Some(free), _) => format!("{} libres", readable_bytes(free)),
        _ => "inconnu".to_string(),
    };
    format!(
        "**Rapport de santé de l’instance**\n\n- Espace disque : {disk}\n- Base SQLite : {}\n- Médias : {}\n- Nouveaux comptes sur {} jours : {}\n- Sessions actives : {}\n- Erreurs critiques 5xx depuis le dernier rapport : {}",
        readable_bytes(report.database_bytes),
        readable_bytes(report.media_bytes),
        report.window_days,
        report.new_accounts,
        report.active_sessions,
        report.server_errors
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::Snowflake;

    #[test]
    fn cards_serialize_with_a_kind_tag_and_states_round_trip() {
        let card = SystemCard::LoginAlert {
            session_id: Snowflake::from_u64(42),
            state: LoginAlertState::Pending,
        };
        let value = serde_json::to_value(&card).expect("json");
        assert_eq!(value["kind"], "login_alert");
        assert_eq!(value["session_id"], "42");
        assert_eq!(value["state"], "pending");
        assert_eq!(
            serde_json::from_value::<SystemCard>(value).expect("card"),
            card
        );
        for state in [
            LoginAlertState::Pending,
            LoginAlertState::Acknowledged,
            LoginAlertState::Revoked,
        ] {
            assert_eq!(LoginAlertState::parse(state.as_str()), Some(state));
        }
        let changelog = SystemCard::Changelog {
            version: "0.2.0".into(),
            previous_version: Some("0.1.0".into()),
        };
        assert_eq!(changelog.kind(), "changelog");
        assert_eq!(
            serde_json::to_value(&changelog).expect("json")["kind"],
            "changelog"
        );
    }

    #[test]
    fn versions_compare_numerically_and_changelog_windows_are_exclusive_below() {
        assert_eq!(parse_version("v1.2.3"), Some((1, 2, 3)));
        assert_eq!(parse_version("0.10"), Some((0, 10, 0)));
        assert_eq!(parse_version("1.0.0-beta+7"), Some((1, 0, 0)));
        assert_eq!(parse_version("abc"), None);
        assert_eq!(parse_version("1.2.3.4"), None);
        assert!(is_newer("0.10.0", "0.9.9"));
        assert!(!is_newer("0.1.0", "0.1.0"));
        assert!(!is_newer("0.1.0", "0.2.0"));
        assert!(!is_newer("x", "0.1.0"));
        let entries: Vec<ChangelogEntry> = ["0.1.0", "0.2.0", "0.3.0"]
            .iter()
            .map(|version| ChangelogEntry {
                version: (*version).into(),
                date: "2026-11-27".into(),
                highlights: vec![format!("point {version}")],
            })
            .collect();
        let shown: Vec<&str> = entries_between(&entries, Some("0.1.0"), "0.3.0")
            .iter()
            .map(|entry| entry.version.as_str())
            .collect();
        assert_eq!(shown, ["0.3.0", "0.2.0"]);
        assert_eq!(entries_between(&entries, None, "0.2.0").len(), 2);
        let text = changelog_content("0.3.0", &entries[2].highlights);
        assert!(text.contains("v0.3.0"));
        assert!(text.contains("point 0.3.0"));
    }

    #[test]
    fn health_settings_start_their_clock_when_enabled_and_reports_read_well() {
        let off = HealthReportSettings::default();
        assert!(!off.due(1_000_000));
        let on = HealthReportPatch {
            enabled: Some(true),
            ..HealthReportPatch::default()
        }
        .apply_to(&off, 1_000)
        .expect("enabled");
        assert_eq!(on.last_sent_at, Some(1_000));
        assert!(!on.due(1_000 + 6 * 86_400));
        assert!(on.due(1_000 + 7 * 86_400));
        assert!(HealthReportPatch {
            interval_days: Some(0),
            ..HealthReportPatch::default()
        }
        .apply_to(&on, 2_000)
        .is_err());
        let report = HealthReport {
            generated_at: 10,
            window_days: 7,
            since: None,
            disk_free_bytes: Some(3 * 1024 * 1024 * 1024),
            disk_total_bytes: Some(12 * 1024 * 1024 * 1024),
            database_bytes: 5 * 1024 * 1024,
            media_bytes: 1536 * 1024 * 1024,
            new_accounts: 4,
            active_sessions: 9,
            server_errors: 2,
        };
        let text = health_report_content(&report);
        assert!(text.contains("3.0 Gio libres sur 12.0 Gio (25 %)"));
        assert!(text.contains("Base SQLite : 5 Mio"));
        assert!(text.contains("Médias : 1.5 Gio"));
        assert!(text.contains("Nouveaux comptes sur 7 jours : 4"));
        assert!(text.contains("depuis le dernier rapport : 2"));
    }
}
