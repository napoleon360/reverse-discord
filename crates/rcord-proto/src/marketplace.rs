use crate::ids::{Snowflake, UserId};
use serde::{Deserialize, Serialize};

pub const MOD_REVOKED: &str = "MOD_REVOKED";
pub const MOD_ARCHIVE_REFUSED_CODE: i32 = 40153;
pub const MARKETPLACE_CLOSED_CODE: i32 = 40154;
pub const MOD_QUOTA_CODE: i32 = 40155;
pub const MOD_CONFLICT_CODE: i32 = 40156;
pub const MOD_REVOKED_CODE: i32 = 40157;
pub const MOD_TEXT_CODE: i32 = 40158;

pub const SHA256_HEADER: &str = "x-rcord-mod-sha256";
pub const SUMMARY_MAX_CHARS: usize = 140;
pub const RELEASE_NOTES_MAX_CHARS: usize = 1000;
pub const REVIEW_MAX_CHARS: usize = 500;
pub const REPORT_REASON_MAX_CHARS: usize = 500;
pub const DECISION_REASON_MAX_CHARS: usize = 500;
pub const QUERY_MAX_CHARS: usize = 64;
pub const CATALOG_PAGE_DEFAULT: u32 = 24;
pub const CATALOG_PAGE_MAX: u32 = 48;
pub const CATALOG_OFFSET_MAX: u32 = 10_000;
pub const RATINGS_PAGE: u32 = 20;
pub const VERSIONS_PER_MOD_MAX: i64 = 20;
pub const SYNC_MODS_MAX: usize = 64;
pub const REVOCATIONS_PAGE_MAX: u32 = 100;
pub const REVOCATION_CURSOR_MAX_BYTES: usize = 40;
pub const FEATURED_MAX: u32 = 8;
pub const MODS_PER_USER_DEFAULT: u32 = 20;
pub const PUBLISH_PER_DAY_DEFAULT: u32 = 10;
pub const SOURCE_TEXT_MAX_BYTES: usize = 256 * 1024;

pub const ENABLED_VAR: &str = "RCORD_MARKETPLACE_ENABLED";
pub const ALLOW_JS_VAR: &str = "RCORD_MARKETPLACE_ALLOW_JS_PLUGINS";
pub const REQUIRE_APPROVAL_VAR: &str = "RCORD_MARKETPLACE_REQUIRE_APPROVAL";
pub const MODS_PER_USER_VAR: &str = "RCORD_MARKETPLACE_MAX_MODS_PER_USER";
pub const PUBLISH_PER_DAY_VAR: &str = "RCORD_MARKETPLACE_PUBLISH_PER_DAY";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ModClass {
    Theme,
    Soundpack,
    Plugin,
}

impl ModClass {
    pub const ALL: [Self; 3] = [Self::Theme, Self::Soundpack, Self::Plugin];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Theme => "theme",
            Self::Soundpack => "soundpack",
            Self::Plugin => "plugin",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|class| class.as_str() == raw)
    }

    pub const fn declarative(self) -> bool {
        !matches!(self, Self::Plugin)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModStatus {
    PendingReview,
    Approved,
    Rejected,
    Revoked,
}

impl ModStatus {
    pub const ALL: [Self; 4] = [
        Self::PendingReview,
        Self::Approved,
        Self::Rejected,
        Self::Revoked,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::PendingReview => "pending_review",
            Self::Approved => "approved",
            Self::Rejected => "rejected",
            Self::Revoked => "revoked",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|status| status.as_str() == raw)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReportStatus {
    Open,
    Resolved,
    Dismissed,
}

impl ReportStatus {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Resolved => "resolved",
            Self::Dismissed => "dismissed",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        [Self::Open, Self::Resolved, Self::Dismissed]
            .into_iter()
            .find(|status| status.as_str() == raw)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CatalogSort {
    #[default]
    Popular,
    Recent,
    Rating,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CatalogQuery {
    #[serde(default)]
    pub q: Option<String>,
    #[serde(default)]
    pub kind: Option<ModClass>,
    #[serde(default)]
    pub verified_only: bool,
    #[serde(default)]
    pub sort: CatalogSort,
    #[serde(default)]
    pub offset: Option<u32>,
    #[serde(default)]
    pub limit: Option<u32>,
}

impl CatalogQuery {
    pub fn bounded_limit(&self) -> u32 {
        self.limit
            .unwrap_or(CATALOG_PAGE_DEFAULT)
            .clamp(1, CATALOG_PAGE_MAX)
    }

    pub fn bounded_offset(&self) -> u32 {
        self.offset.unwrap_or(0).min(CATALOG_OFFSET_MAX)
    }

    pub fn search(&self) -> Option<String> {
        self.q
            .as_deref()
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .map(|text| text.chars().take(QUERY_MAX_CHARS).collect())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MarketplaceStatus {
    pub enabled: bool,
    pub allow_js_plugins: bool,
    pub require_approval: bool,
    pub mods_per_user: u32,
    pub publish_per_day: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModAuthor {
    pub id: UserId,
    pub username: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ModSummary {
    pub id: Snowflake,
    pub slug: String,
    pub manifest_id: String,
    pub name: String,
    pub summary: String,
    pub class: ModClass,
    pub author: ModAuthor,
    pub version: Option<String>,
    pub version_id: Option<Snowflake>,
    pub sha256: Option<String>,
    pub size: Option<i64>,
    pub permissions: Vec<String>,
    pub status: ModStatus,
    pub verified: bool,
    pub featured: bool,
    pub installs: i64,
    pub rating_average: f64,
    pub rating_count: i64,
    pub created_at: i64,
    pub updated_at: i64,
    #[serde(default, skip_serializing_if = "crate::embed::is_false")]
    pub withdrawn: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModVersion {
    pub id: Snowflake,
    pub version: String,
    pub sha256: String,
    pub size: i64,
    pub permissions: Vec<String>,
    pub release_notes: String,
    pub status: ModStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review_reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reviewed_at: Option<i64>,
    pub created_at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModFileKind {
    Manifest,
    Sound,
    Style,
    Code,
    Preview,
    Asset,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModFile {
    pub path: String,
    pub size: u64,
    pub sha256: String,
    pub kind: ModFileKind,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ModSound {
    pub id: String,
    pub path: String,
    pub duration_ms: u64,
    pub container: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModRating {
    pub user: ModAuthor,
    pub stars: u8,
    pub review: String,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ModDetail {
    #[serde(flatten)]
    pub summary: ModSummary,
    pub description: String,
    pub versions: Vec<ModVersion>,
    pub files: Vec<ModFile>,
    pub sounds: Vec<ModSound>,
    pub styles: Vec<String>,
    pub code_path: Option<String>,
    pub preview_path: Option<String>,
    pub ratings: Vec<ModRating>,
    pub my_rating: Option<ModRating>,
    pub reported: bool,
    pub installed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revoked_reason: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CatalogPage {
    pub mods: Vec<ModSummary>,
    pub featured: Vec<ModSummary>,
    pub total: u32,
    pub offset: u32,
    pub limit: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MyMod {
    #[serde(flatten)]
    pub summary: ModSummary,
    pub versions: Vec<ModVersion>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revoked_reason: Option<String>,
    pub open_reports: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RatingRequest {
    pub stars: u8,
    #[serde(default)]
    pub review: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReportRequest {
    pub reason: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InstallRequest {
    pub version_id: Snowflake,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SyncEntry {
    pub id: Snowflake,
    pub sha256: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SyncRequest {
    pub mods: Vec<SyncEntry>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RevokedMod {
    pub id: Snowflake,
    pub manifest_id: String,
    pub class: ModClass,
    pub name: String,
    pub reason: String,
    pub revoked_at: i64,
    pub sha256: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModUpdate {
    pub id: Snowflake,
    pub version_id: Snowflake,
    pub version: String,
    pub sha256: String,
    pub permissions: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SyncReply {
    pub revoked: Vec<RevokedMod>,
    pub updates: Vec<ModUpdate>,
    pub withdrawn: Vec<Snowflake>,
    pub elsewhere: Vec<ModSummary>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revocations_head: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct RevocationCursor {
    pub at: i64,
    pub id: Snowflake,
}

impl RevocationCursor {
    pub fn parse(raw: &str) -> Option<Self> {
        if raw.len() > REVOCATION_CURSOR_MAX_BYTES {
            return None;
        }
        let (at, id) = raw.split_once('-')?;
        if !at.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        Some(Self {
            at: at.parse().ok()?,
            id: Snowflake::parse_decimal(id)?,
        })
    }
}

impl std::fmt::Display for RevocationCursor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}-{}", self.at, self.id.as_u64())
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RevocationsQuery {
    #[serde(default)]
    pub after: Option<String>,
    #[serde(default)]
    pub limit: Option<u32>,
}

impl RevocationsQuery {
    pub fn bounded_limit(&self) -> u32 {
        self.limit
            .unwrap_or(REVOCATIONS_PAGE_MAX)
            .clamp(1, REVOCATIONS_PAGE_MAX)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RevocationsPage {
    pub revoked: Vec<RevokedMod>,
    pub cursor: Option<String>,
    pub more: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReviewEntry {
    #[serde(rename = "mod")]
    pub item: ModSummary,
    pub version: ModVersion,
    pub description: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceFile {
    pub path: String,
    pub size: u64,
    pub sha256: String,
    pub kind: ModFileKind,
    pub text: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReviewSource {
    #[serde(rename = "mod")]
    pub item: ModSummary,
    pub version: ModVersion,
    pub manifest: String,
    pub files: Vec<SourceFile>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DecisionRequest {
    #[serde(default)]
    pub reason: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FeatureRequest {
    pub featured: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResolveReportRequest {
    pub status: ReportStatus,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AdminModReport {
    pub id: Snowflake,
    #[serde(rename = "mod")]
    pub item: ModSummary,
    pub reporter: ModAuthor,
    pub reason: String,
    pub status: ReportStatus,
    pub created_at: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolved_at: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModRevokedEvent {
    pub id: Snowflake,
    pub manifest_id: String,
    pub class: ModClass,
    pub name: String,
    pub reason: String,
    pub revoked_at: i64,
    pub sha256: Vec<String>,
}

pub fn direction_mark(c: char) -> bool {
    matches!(
        c,
        '\u{61c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'
    )
}

pub fn clean_text(raw: &str, max_chars: usize, multiline: bool) -> Option<String> {
    let normalized = raw.replace("\r\n", "\n");
    let trimmed = normalized.trim();
    let refused = trimmed.chars().any(|c| {
        (c.is_control() && !(multiline && c == '\n')) || direction_mark(c) || c == '\u{feff}'
    });
    if refused || trimmed.chars().count() > max_chars {
        return None;
    }
    Some(trimmed.to_string())
}

pub fn version_parts(version: &str) -> Option<[u32; 3]> {
    let mut parts = [0u32; 3];
    let mut count = 0;
    for (index, part) in version.split('.').enumerate() {
        if index >= 3
            || part.is_empty()
            || part.len() > 4
            || !part.bytes().all(|b| b.is_ascii_digit())
        {
            return None;
        }
        parts[index] = part.parse().ok()?;
        count += 1;
    }
    (count == 3).then_some(parts)
}

pub fn version_newer(candidate: &str, current: &str) -> bool {
    match (version_parts(candidate), version_parts(current)) {
        (Some(candidate), Some(current)) => candidate > current,
        _ => false,
    }
}

pub fn valid_sha256(raw: &str) -> bool {
    raw.len() == 64 && raw.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn free_texts_refuse_controls_and_direction_marks() {
        assert_eq!(
            clean_text("  Joli thème  ", 20, false).as_deref(),
            Some("Joli thème")
        );
        assert_eq!(
            clean_text("ligne 1\r\nligne 2", 40, true).as_deref(),
            Some("ligne 1\nligne 2")
        );
        assert_eq!(clean_text("ligne 1\nligne 2", 40, false), None);
        for mark in [
            '\u{202e}', '\u{2066}', '\u{200f}', '\u{61c}', '\u{feff}', '\u{7}',
        ] {
            assert_eq!(clean_text(&format!("a{mark}b"), 40, true), None, "{mark:?}");
        }
        assert_eq!(clean_text(&"é".repeat(141), SUMMARY_MAX_CHARS, false), None);
        assert!(clean_text(&"é".repeat(140), SUMMARY_MAX_CHARS, false).is_some());
        assert_eq!(
            clean_text("<3 merci", 40, false).as_deref(),
            Some("<3 merci")
        );
    }

    #[test]
    fn versions_compare_numerically_and_refuse_other_forms() {
        assert!(version_newer("1.0.10", "1.0.9"));
        assert!(version_newer("2.0.0", "1.99.99"));
        assert!(!version_newer("1.0.0", "1.0.0"));
        assert!(!version_newer("1.0.0", "1.0.1"));
        for bad in ["1.0", "1.0.0.0", "a.b.c", "1..0", "12345.0.0", "-1.0.0", ""] {
            assert_eq!(version_parts(bad), None, "{bad}");
            assert!(!version_newer(bad, "0.0.1"), "{bad}");
        }
    }

    #[test]
    fn catalog_queries_are_bounded_and_strict() {
        let query: CatalogQuery = serde_json::from_value(json!({
            "q": "   ".to_string() + &"x".repeat(100),
            "kind": "soundpack",
            "verified_only": true,
            "sort": "rating",
            "offset": 99_999,
            "limit": 500
        }))
        .expect("query");
        assert_eq!(query.bounded_limit(), CATALOG_PAGE_MAX);
        assert_eq!(query.bounded_offset(), CATALOG_OFFSET_MAX);
        assert_eq!(
            query.search().map(|text| text.chars().count()),
            Some(QUERY_MAX_CHARS)
        );
        assert_eq!(query.kind, Some(ModClass::Soundpack));
        assert!(serde_json::from_value::<CatalogQuery>(json!({ "kind": "script" })).is_err());
        assert!(serde_json::from_value::<CatalogQuery>(json!({ "admin": true })).is_err());
        assert_eq!(
            CatalogQuery::default().bounded_limit(),
            CATALOG_PAGE_DEFAULT
        );
        assert_eq!(CatalogQuery::default().search(), None);
    }

    #[test]
    fn classes_statuses_and_hashes_round_trip() {
        for class in ModClass::ALL {
            assert_eq!(ModClass::parse(class.as_str()), Some(class));
            assert_eq!(
                serde_json::to_value(class).expect("class"),
                json!(class.as_str())
            );
        }
        assert!(ModClass::Theme.declarative() && ModClass::Soundpack.declarative());
        assert!(!ModClass::Plugin.declarative());
        for status in ModStatus::ALL {
            assert_eq!(ModStatus::parse(status.as_str()), Some(status));
        }
        assert_eq!(
            ReportStatus::parse("dismissed"),
            Some(ReportStatus::Dismissed)
        );
        assert!(valid_sha256(&"a".repeat(64)));
        assert!(!valid_sha256(&"A".repeat(64)));
        assert!(!valid_sha256(&"a".repeat(63)));
    }
}
