use crate::ids::{ChannelId, GuildId, MessageId, SessionId, UserId, RCORD_EPOCH_MS};
use serde::{Deserialize, Serialize};

pub const AFK_REASON_MAX_CHARS: usize = 120;
pub const AFK_NOTICE: &str = "AFK_NOTICE";
pub const AFK_RETURN: &str = "AFK_RETURN";
pub const AFK_MIN_DURATION_SECS: u32 = 60;
pub const AFK_MAX_DURATION_SECS: u32 = 7 * 86_400;
pub const AFK_MENTIONS_MAX: i64 = 50;
pub const AFK_MENTION_KEEP_SECS: i64 = 30 * 86_400;
pub const AFK_CLOSED_KEEP_SECS: i64 = 86_400;
pub const AFK_EXCERPT_MAX_CHARS: usize = 140;
pub const AFK_ENCRYPTED_EXCERPT: &str = "Message chiffré de bout en bout";
pub const ECHO_STATS_WINDOW_DAYS: i64 = 30;
pub const ECHO_STATS_WEEK_DAYS: i64 = 7;
pub const ECHO_STATS_TOP: usize = 5;
pub const SYSTEM_CARD_UPDATE: &str = "SYSTEM_CARD_UPDATE";
pub const RECAP_COUNTS: [u16; 2] = [20, 50];
pub const RECAP_DEFAULT_COUNT: u16 = 20;
pub const RECAP_INPUT_MAX_CHARS: usize = 12_000;
pub const RECAP_LINE_MAX_CHARS: usize = 400;
pub const RECAP_ENCRYPTED_CODE: i32 = 40069;
pub const RECAP_ENCRYPTED: &str =
    "end-to-end encrypted conversations are never summarised: the server cannot read them";
pub const STATS_WINDOW_DAYS: i64 = 7;
pub const STATS_TOP_CHANNELS: usize = 3;
pub const STATS_CACHE_SECS: u64 = 60;
pub const HEALTH_REPORT_DEFAULT_INTERVAL_DAYS: u16 = 7;
pub const HEALTH_REPORT_MAX_INTERVAL_DAYS: u16 = 30;
pub const HEALTH_REPORT_WINDOW_DAYS: i64 = 7;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AfkRequest {
    #[serde(default)]
    pub reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_secs: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AfkStatus {
    pub reason: String,
    pub since: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until: Option<i64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AfkIssue {
    TooLong,
    Duration,
}

impl AfkIssue {
    pub fn message(self) -> String {
        match self {
            Self::TooLong => format!("reason: at most {AFK_REASON_MAX_CHARS} characters"),
            Self::Duration => format!(
                "duration_secs: from {AFK_MIN_DURATION_SECS} to {AFK_MAX_DURATION_SECS} seconds"
            ),
        }
    }
}

pub fn afk_until(now: i64, duration_secs: Option<u32>) -> Result<Option<i64>, AfkIssue> {
    match duration_secs {
        None => Ok(None),
        Some(secs) if (AFK_MIN_DURATION_SECS..=AFK_MAX_DURATION_SECS).contains(&secs) => {
            Ok(Some(now.saturating_add(i64::from(secs))))
        }
        Some(_) => Err(AfkIssue::Duration),
    }
}

pub fn afk_excerpt(content: &str) -> String {
    let flat: String = content
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let flat = flat.split_whitespace().collect::<Vec<_>>().join(" ");
    let count = flat.chars().count();
    if count <= AFK_EXCERPT_MAX_CHARS {
        return flat;
    }
    let mut clipped: String = flat.chars().take(AFK_EXCERPT_MAX_CHARS - 1).collect();
    clipped.push('…');
    clipped
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AfkMention {
    pub message_id: MessageId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guild_id: Option<GuildId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel_id: Option<ChannelId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dm_id: Option<ChannelId>,
    pub author_id: UserId,
    pub created_at: i64,
    pub excerpt: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AfkRecap {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub absence: Option<AfkStatus>,
    pub mentions: Vec<AfkMention>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AfkReturnEvent {
    pub reason: String,
    pub since: i64,
    pub returned_at: i64,
    pub mentions: i64,
    pub missed: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guild_id: Option<GuildId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel_id: Option<ChannelId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dm_id: Option<ChannelId>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatsAuthor {
    pub user_id: UserId,
    pub name: String,
    pub messages: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChannelEchoStats {
    pub channel_id: ChannelId,
    pub guild_id: GuildId,
    pub window_days: i64,
    pub messages: i64,
    pub messages_week: i64,
    pub authors: i64,
    pub mine: i64,
    pub pinned: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_message_at: Option<i64>,
    pub top_authors: Vec<StatsAuthor>,
    pub hours_utc: Vec<i64>,
    pub generated_at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuildEchoStats {
    pub guild_id: GuildId,
    pub window_days: i64,
    pub members: i64,
    pub new_members_week: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub joined_at: Option<i64>,
    pub visible_channels: i64,
    pub messages: i64,
    pub messages_week: i64,
    pub authors: i64,
    pub mine: i64,
    pub top_channels: Vec<StatsChannel>,
    pub top_authors: Vec<StatsAuthor>,
    pub hours_utc: Vec<i64>,
    pub generated_at: i64,
}

pub fn hour_buckets(rows: &[(i64, i64)]) -> Vec<i64> {
    let mut buckets = vec![0i64; 24];
    for (hour, count) in rows {
        if let Some(slot) = usize::try_from(*hour)
            .ok()
            .and_then(|at| buckets.get_mut(at))
        {
            *slot = slot.saturating_add(*count);
        }
    }
    buckets
}

pub fn snowflake_unix_secs(id: MessageId) -> i64 {
    i64::try_from(id.timestamp_ms() / 1000).unwrap_or(i64::MAX)
}

pub fn validated_afk_reason(raw: Option<&str>) -> Result<String, AfkIssue> {
    let cleaned: String = raw
        .unwrap_or_default()
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let collapsed = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.chars().count() > AFK_REASON_MAX_CHARS {
        return Err(AfkIssue::TooLong);
    }
    Ok(collapsed)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AfkNoticeUser {
    pub user_id: UserId,
    pub reason: String,
    pub since: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AfkNoticeEvent {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guild_id: Option<GuildId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel_id: Option<ChannelId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dm_id: Option<ChannelId>,
    pub message_id: MessageId,
    pub users: Vec<AfkNoticeUser>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatsChannel {
    pub channel_id: ChannelId,
    pub guild_id: GuildId,
    pub channel_name: String,
    pub guild_name: String,
    pub messages: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserStats {
    pub window_days: i64,
    pub messages_sent: i64,
    pub voice_secs: i64,
    pub top_channels: Vec<StatsChannel>,
    pub generated_at: i64,
}

pub fn snowflake_floor(unix_secs: i64) -> MessageId {
    let millis = u64::try_from(unix_secs.max(0))
        .unwrap_or_default()
        .saturating_mul(1000);
    MessageId::from_u64(millis.saturating_sub(RCORD_EPOCH_MS) << 22)
}

pub fn stats_day(unix_secs: i64) -> i64 {
    unix_secs.div_euclid(86_400)
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecapRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel_id: Option<ChannelId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dm_id: Option<ChannelId>,
    #[serde(default)]
    pub count: Option<u16>,
}

impl RecapRequest {
    pub fn bounded_count(&self) -> Option<u16> {
        match self.count {
            None => Some(RECAP_DEFAULT_COUNT),
            Some(count) if RECAP_COUNTS.contains(&count) => Some(count),
            Some(_) => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecapAnswer {
    pub summary: String,
    pub model: String,
    pub truncated: bool,
    pub message_count: usize,
    pub local: bool,
}

pub fn recap_line(author: &str, content: &str) -> Option<String> {
    let flat: String = content
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let flat = flat.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.is_empty() {
        return None;
    }
    let clipped: String = flat.chars().take(RECAP_LINE_MAX_CHARS).collect();
    let name: String = author
        .chars()
        .filter(|c| !c.is_control())
        .take(64)
        .collect();
    Some(format!("{name} : {clipped}"))
}

pub fn recap_transcript(lines: &[String]) -> String {
    let mut kept: Vec<&str> = Vec::new();
    let mut total = 0usize;
    for line in lines.iter().rev() {
        let size = line.chars().count() + 1;
        if total + size > RECAP_INPUT_MAX_CHARS {
            break;
        }
        total += size;
        kept.push(line);
    }
    kept.reverse();
    kept.join("\n")
}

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
    fn afk_reasons_are_flattened_and_bounded() {
        assert_eq!(validated_afk_reason(None), Ok(String::new()));
        assert_eq!(
            validated_afk_reason(Some("  En\npause\t café  ")),
            Ok("En pause café".to_string())
        );
        assert_eq!(
            validated_afk_reason(Some(&"x".repeat(AFK_REASON_MAX_CHARS))).map(|r| r.len()),
            Ok(AFK_REASON_MAX_CHARS)
        );
        assert_eq!(
            validated_afk_reason(Some(&"é".repeat(AFK_REASON_MAX_CHARS + 1))),
            Err(AfkIssue::TooLong)
        );
    }

    #[test]
    fn afk_durations_excerpts_and_hours_are_bounded() {
        assert_eq!(afk_until(1_000, None), Ok(None));
        assert_eq!(afk_until(1_000, Some(60)), Ok(Some(1_060)));
        assert_eq!(
            afk_until(1_000, Some(AFK_MAX_DURATION_SECS)),
            Ok(Some(1_000 + i64::from(AFK_MAX_DURATION_SECS)))
        );
        assert_eq!(afk_until(1_000, Some(59)), Err(AfkIssue::Duration));
        assert_eq!(
            afk_until(1_000, Some(AFK_MAX_DURATION_SECS + 1)),
            Err(AfkIssue::Duration)
        );
        assert_eq!(afk_until(i64::MAX, Some(600)), Ok(Some(i64::MAX)));
        assert_eq!(afk_excerpt("  salut\n\ttoi  "), "salut toi");
        let long = afk_excerpt(&"é".repeat(500));
        assert_eq!(long.chars().count(), AFK_EXCERPT_MAX_CHARS);
        assert!(long.ends_with('…'));
        assert_eq!(
            afk_excerpt(&"a".repeat(AFK_EXCERPT_MAX_CHARS))
                .chars()
                .count(),
            AFK_EXCERPT_MAX_CHARS
        );
        let buckets = hour_buckets(&[(0, 2), (23, 5), (23, 1), (24, 9), (-1, 9)]);
        assert_eq!(buckets.len(), 24);
        assert_eq!((buckets[0], buckets[23]), (2, 6));
        assert_eq!(buckets.iter().sum::<i64>(), 8);
        let plain = serde_json::to_value(AfkStatus {
            reason: "café".into(),
            since: 5,
            until: None,
        })
        .expect("json");
        assert!(plain.get("until").is_none());
        let request: AfkRequest = serde_json::from_str(r#"{"reason":"x"}"#).expect("request");
        assert_eq!(request.duration_secs, None);
        let at = snowflake_floor(1_800_000_000);
        assert_eq!(snowflake_unix_secs(at), 1_800_000_000);
    }

    #[test]
    fn recap_counts_and_transcripts_are_bounded() {
        assert_eq!(RecapRequest::default().bounded_count(), Some(20));
        for (count, expected) in [(20, Some(20)), (50, Some(50)), (30, None), (0, None)] {
            let request = RecapRequest {
                count: Some(count),
                ..RecapRequest::default()
            };
            assert_eq!(request.bounded_count(), expected, "{count}");
        }
        assert_eq!(recap_line("Alice", "   \n "), None);
        assert_eq!(
            recap_line("Alice", "salut\nà tous").as_deref(),
            Some("Alice : salut à tous")
        );
        let long = recap_line("Bob", &"a".repeat(1000)).expect("line");
        assert_eq!(long.chars().count(), "Bob : ".len() + RECAP_LINE_MAX_CHARS);
        let lines: Vec<String> = (0..100)
            .map(|i| format!("{i}:{}", "b".repeat(300)))
            .collect();
        let transcript = recap_transcript(&lines);
        assert!(transcript.chars().count() <= RECAP_INPUT_MAX_CHARS);
        assert!(transcript.ends_with(&lines[99]));
        assert!(!transcript.starts_with("0:"));
        assert_eq!(transcript.lines().count(), RECAP_INPUT_MAX_CHARS / 304);
    }

    #[test]
    fn snowflake_floors_follow_the_generator_layout() {
        let at = 1_800_000_000;
        let floor = snowflake_floor(at);
        assert_eq!(floor.timestamp_ms(), 1_800_000_000_000);
        assert_eq!(snowflake_floor(0), Snowflake::from_u64(0));
        assert_eq!(stats_day(86_399), 0);
        assert_eq!(stats_day(86_400), 1);
    }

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
