use crate::ids::{Snowflake, UserId};
use serde::{Deserialize, Serialize};

pub const SYSTEM_USERNAME: &str = "rcord";
pub const SYSTEM_FALLBACK_USERNAME: &str = "rcord~official";
pub const SYSTEM_DISPLAY_NAME: &str = "rcord";
pub const SYSTEM_PASSWORD_HASH: &str = "!system";
pub const RESERVED_NAMES: [&str; 9] = [
    "rcord",
    "echo",
    "system",
    "systeme",
    "officiel",
    "official",
    "admin",
    "moderator",
    "clyde",
];
const BRAND_COMPANIONS: [&str; 14] = [
    "echo",
    "system",
    "systeme",
    "officiel",
    "official",
    "admin",
    "moderator",
    "moderateur",
    "team",
    "staff",
    "support",
    "bot",
    "security",
    "securite",
];

pub const SYSTEM_ACCOUNT_LOCKED_CODE: i32 = 40054;
pub const SYSTEM_ACCOUNT_LOCKED: &str =
    "the official rcord account cannot sign in, be contacted or be changed";
pub const SYSTEM_DM_READ_ONLY_CODE: i32 = 40055;
pub const SYSTEM_DM_READ_ONLY: &str = "the official rcord conversation is read-only";
pub const RESERVED_NAME_CODE: i32 = 40056;
pub const RESERVED_NAME: &str = "this name is reserved by rcord";

pub const ANNOUNCEMENT_TITLE_MAX_CHARS: usize = 120;
pub const ANNOUNCEMENT_BODY_MAX_CHARS: usize = 4000;
pub const ANNOUNCEMENT_BATCH: usize = 100;
pub const ANNOUNCEMENTS_LISTED: i64 = 50;
pub const GLOBAL_ANNOUNCEMENT_INTERVAL_SECS: i64 = 60;
pub const WARNING_REASON_MAX_CHARS: usize = 1000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SystemNoticeKind {
    Security,
    Announcement,
    Moderation,
    Export,
}

impl SystemNoticeKind {
    pub const ALL: [Self; 4] = [
        Self::Security,
        Self::Announcement,
        Self::Moderation,
        Self::Export,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Security => "security",
            Self::Announcement => "announcement",
            Self::Moderation => "moderation",
            Self::Export => "export",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.as_str() == raw)
    }

    pub const fn always_delivered(self) -> bool {
        !matches!(self, Self::Announcement)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnnouncementSeverity {
    #[default]
    Info,
    Maintenance,
    Security,
}

impl AnnouncementSeverity {
    pub const ALL: [Self; 3] = [Self::Info, Self::Maintenance, Self::Security];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Info => "info",
            Self::Maintenance => "maintenance",
            Self::Security => "security",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|level| level.as_str() == raw)
    }

    pub const fn notice_kind(self) -> SystemNoticeKind {
        match self {
            Self::Security => SystemNoticeKind::Security,
            Self::Info | Self::Maintenance => SystemNoticeKind::Announcement,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Info => "Information",
            Self::Maintenance => "Maintenance",
            Self::Security => "Sécurité",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreateSystemAnnouncementRequest {
    pub title: String,
    pub body: String,
    #[serde(default)]
    pub severity: AnnouncementSeverity,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_user_id: Option<UserId>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SystemAnnouncement {
    pub id: Snowflake,
    #[serde(default)]
    pub author_id: Option<UserId>,
    pub severity: AnnouncementSeverity,
    pub title: String,
    pub body: String,
    #[serde(default)]
    pub target_user_id: Option<UserId>,
    pub recipient_count: i64,
    pub created_at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdminWarningRequest {
    pub reason: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnnouncementIssue {
    EmptyTitle,
    LongTitle,
    EmptyBody,
    LongBody,
    ControlCharacters,
    RawHtml,
    ScriptLink,
}

impl AnnouncementIssue {
    pub const fn message(self) -> &'static str {
        match self {
            Self::EmptyTitle => "title is required",
            Self::LongTitle => "title: at most 120 characters",
            Self::EmptyBody => "body is required",
            Self::LongBody => "body: at most 4000 characters of Markdown",
            Self::ControlCharacters => "title and body cannot contain control characters",
            Self::RawHtml => "raw HTML is not allowed, write Markdown",
            Self::ScriptLink => "script links (javascript:, vbscript:, data:text/html) are refused",
        }
    }
}

fn fold_char(c: char) -> &'static str {
    match c {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' | 'а' | 'α' | '4' | '@' => {
            "a"
        }
        'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' | 'с' | 'ϲ' => "c",
        'ď' | 'đ' | 'ԁ' => "d",
        'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' | 'е' | 'ε' | '3' => "e",
        'ĝ' | 'ğ' | 'ġ' | 'ģ' => "g",
        'ĥ' | 'ħ' | 'һ' => "h",
        'ì' | 'í' | 'î' | 'ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' | 'і' | 'ι' | '1' | '!' => {
            "i"
        }
        'ĵ' | 'ј' => "j",
        'ķ' | 'κ' => "k",
        'ĺ' | 'ļ' | 'ľ' | 'ŀ' | 'ł' => "l",
        'ñ' | 'ń' | 'ņ' | 'ň' | 'ŉ' | 'η' => "n",
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' | 'ŏ' | 'ő' | 'о' | 'ο' | '0' => "o",
        'р' | 'ρ' => "p",
        'ŕ' | 'ŗ' | 'ř' => "r",
        'ś' | 'ŝ' | 'ş' | 'š' | 'ſ' | 'ѕ' | '5' | '$' => "s",
        'ţ' | 'ť' | 'ŧ' | 'τ' | '7' => "t",
        'ù' | 'ú' | 'û' | 'ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' | 'υ' => "u",
        'ν' => "v",
        'ŵ' | 'ω' => "w",
        'х' | 'χ' => "x",
        'ý' | 'ÿ' | 'ŷ' | 'у' => "y",
        'ź' | 'ż' | 'ž' => "z",
        'æ' => "ae",
        'œ' => "oe",
        'ß' => "ss",
        _ => "",
    }
}

fn fullwidth(c: char) -> char {
    match u32::from(c) {
        code @ 0xFF01..=0xFF5E => char::from_u32(code - 0xFEE0).unwrap_or(c),
        _ => c,
    }
}

fn alphabet(offset: u32) -> char {
    char::from_u32(u32::from(b'a') + offset % 26).unwrap_or('a')
}

const SMALL_FORMS: [(char, char); 76] = [
    ('ᴀ', 'a'),
    ('ʙ', 'b'),
    ('ᴄ', 'c'),
    ('ᴅ', 'd'),
    ('ᴇ', 'e'),
    ('ꜰ', 'f'),
    ('ɢ', 'g'),
    ('ʜ', 'h'),
    ('ɪ', 'i'),
    ('ᴊ', 'j'),
    ('ᴋ', 'k'),
    ('ʟ', 'l'),
    ('ᴍ', 'm'),
    ('ɴ', 'n'),
    ('ᴏ', 'o'),
    ('ᴘ', 'p'),
    ('ʀ', 'r'),
    ('ꜱ', 's'),
    ('ᴛ', 't'),
    ('ᴜ', 'u'),
    ('ᴠ', 'v'),
    ('ᴡ', 'w'),
    ('ʏ', 'y'),
    ('ᴢ', 'z'),
    ('ᵃ', 'a'),
    ('ᵇ', 'b'),
    ('ᶜ', 'c'),
    ('ᵈ', 'd'),
    ('ᵉ', 'e'),
    ('ᶠ', 'f'),
    ('ᵍ', 'g'),
    ('ʰ', 'h'),
    ('ⁱ', 'i'),
    ('ʲ', 'j'),
    ('ᵏ', 'k'),
    ('ˡ', 'l'),
    ('ᵐ', 'm'),
    ('ⁿ', 'n'),
    ('ᵒ', 'o'),
    ('ᵖ', 'p'),
    ('ʳ', 'r'),
    ('ˢ', 's'),
    ('ᵗ', 't'),
    ('ᵘ', 'u'),
    ('ᵛ', 'v'),
    ('ʷ', 'w'),
    ('ˣ', 'x'),
    ('ʸ', 'y'),
    ('ᶻ', 'z'),
    ('ₐ', 'a'),
    ('ₑ', 'e'),
    ('ₒ', 'o'),
    ('ₓ', 'x'),
    ('ₕ', 'h'),
    ('ₖ', 'k'),
    ('ₗ', 'l'),
    ('ₘ', 'm'),
    ('ₙ', 'n'),
    ('ₚ', 'p'),
    ('ₛ', 's'),
    ('ₜ', 't'),
    ('ᵣ', 'r'),
    ('ᵤ', 'u'),
    ('ᵥ', 'v'),
    ('ᵢ', 'i'),
    ('ⱼ', 'j'),
    ('ɑ', 'a'),
    ('ɡ', 'g'),
    ('ɩ', 'i'),
    ('ɵ', 'o'),
    ('ꮯ', 'c'),
    ('ꭱ', 'r'),
    ('ꮃ', 'w'),
    ('ꮪ', 's'),
    ('ꮻ', 'o'),
    ('ꮄ', 'e'),
];

const LETTERLIKE: [(char, char); 42] = [
    ('ℂ', 'c'),
    ('ℊ', 'g'),
    ('ℋ', 'h'),
    ('ℌ', 'h'),
    ('ℍ', 'h'),
    ('ℎ', 'h'),
    ('ℐ', 'i'),
    ('ℑ', 'i'),
    ('ℒ', 'l'),
    ('ℓ', 'l'),
    ('ℕ', 'n'),
    ('ℙ', 'p'),
    ('ℚ', 'q'),
    ('ℛ', 'r'),
    ('ℜ', 'r'),
    ('ℝ', 'r'),
    ('ℤ', 'z'),
    ('ℬ', 'b'),
    ('ℭ', 'c'),
    ('ℯ', 'e'),
    ('ℰ', 'e'),
    ('ℱ', 'f'),
    ('ℳ', 'm'),
    ('ℴ', 'o'),
    ('ℹ', 'i'),
    ('ⅅ', 'd'),
    ('ⅆ', 'd'),
    ('ⅇ', 'e'),
    ('ⅈ', 'i'),
    ('ⅉ', 'j'),
    ('Ⅰ', 'i'),
    ('Ⅼ', 'l'),
    ('Ⅽ', 'c'),
    ('Ⅾ', 'd'),
    ('Ⅿ', 'm'),
    ('ⅰ', 'i'),
    ('ⅼ', 'l'),
    ('ⅽ', 'c'),
    ('ⅾ', 'd'),
    ('ⅿ', 'm'),
    ('ǀ', 'l'),
    ('|', 'l'),
];

const LOOKALIKES: [(char, char); 26] = [
    ('Η', 'h'),
    ('Н', 'h'),
    ('н', 'h'),
    ('В', 'b'),
    ('в', 'b'),
    ('М', 'm'),
    ('м', 'm'),
    ('Т', 't'),
    ('т', 't'),
    ('К', 'k'),
    ('к', 'k'),
    ('Ꭰ', 'd'),
    ('Ꮢ', 'r'),
    ('Ꮯ', 'c'),
    ('Ꮎ', 'o'),
    ('Ꭼ', 'e'),
    ('Ꮋ', 'h'),
    ('ꓣ', 'r'),
    ('ꓚ', 'c'),
    ('ꓳ', 'o'),
    ('ꓓ', 'd'),
    ('ꓰ', 'e'),
    ('ꓧ', 'h'),
    ('ꓡ', 'l'),
    ('ꓬ', 'y'),
    ('ꓢ', 's'),
];

fn canonical(c: char) -> char {
    let code = u32::from(c);
    let mapped = match code {
        0x1D400..=0x1D6A3 => Some(alphabet((code - 0x1D400) % 52)),
        0x1D7CE..=0x1D7FF => char::from_u32(u32::from(b'0') + (code - 0x1D7CE) % 10),
        0x24B6..=0x24CF => Some(alphabet(code - 0x24B6)),
        0x24D0..=0x24E9 => Some(alphabet(code - 0x24D0)),
        0x249C..=0x24B5 => Some(alphabet(code - 0x249C)),
        0x1F130..=0x1F149 => Some(alphabet(code - 0x1F130)),
        0x1F150..=0x1F169 => Some(alphabet(code - 0x1F150)),
        0x1F170..=0x1F189 => Some(alphabet(code - 0x1F170)),
        0x1F1E6..=0x1F1FF => Some(alphabet(code - 0x1F1E6)),
        0x2460..=0x2468 => char::from_u32(u32::from(b'1') + (code - 0x2460)),
        _ => None,
    };
    mapped
        .or_else(|| {
            SMALL_FORMS
                .iter()
                .chain(LETTERLIKE.iter())
                .chain(LOOKALIKES.iter())
                .find(|(form, _)| *form == c)
                .map(|(_, letter)| *letter)
        })
        .unwrap_or(c)
}

fn skeleton(folded: &str) -> String {
    let unified: String = folded
        .chars()
        .map(|c| if c == 'i' { 'l' } else { c })
        .collect();
    unified
        .replace("rn", "m")
        .replace("vv", "w")
        .replace("cl", "d")
}

pub fn folded_name(raw: &str) -> String {
    let mut folded = String::with_capacity(raw.len());
    for c in raw
        .chars()
        .map(fullwidth)
        .map(canonical)
        .flat_map(char::to_lowercase)
    {
        let mapped = fold_char(c);
        if !mapped.is_empty() {
            folded.push_str(mapped);
        } else if c.is_alphanumeric() {
            folded.push(c);
        }
    }
    folded
}

pub fn is_reserved_name(raw: &str) -> bool {
    let folded = folded_name(raw);
    if folded.is_empty() {
        return false;
    }
    let shape = skeleton(&folded);
    if RESERVED_NAMES
        .iter()
        .any(|reserved| skeleton(reserved) == shape)
    {
        return true;
    }
    let brand = skeleton(SYSTEM_USERNAME);
    let around = shape
        .strip_prefix(brand.as_str())
        .or_else(|| shape.strip_suffix(brand.as_str()));
    around.is_some_and(|rest| {
        BRAND_COMPANIONS
            .iter()
            .any(|companion| skeleton(companion) == rest)
    })
}

fn compact_lowercase(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_whitespace() && !c.is_control())
        .flat_map(char::to_lowercase)
        .collect()
}

fn has_raw_html(text: &str) -> bool {
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '<' {
            if let Some(next) = chars.peek() {
                if next.is_ascii_alphabetic() || matches!(next, '/' | '!' | '?') {
                    return true;
                }
            }
        }
    }
    false
}

fn has_script_link(text: &str) -> bool {
    let compact = compact_lowercase(text);
    [
        "javascript:",
        "javascript&",
        "vbscript:",
        "vbscript&",
        "data:text/html",
    ]
    .iter()
    .any(|needle| compact.contains(needle))
}

fn printable(text: &str, multiline: bool) -> bool {
    text.chars()
        .all(|c| !c.is_control() || (multiline && matches!(c, '\n' | '\t')))
}

pub fn announcement_problem(title: &str, body: &str) -> Option<AnnouncementIssue> {
    let title = title.trim();
    let body = body.trim();
    if title.is_empty() {
        return Some(AnnouncementIssue::EmptyTitle);
    }
    if title.chars().count() > ANNOUNCEMENT_TITLE_MAX_CHARS {
        return Some(AnnouncementIssue::LongTitle);
    }
    if body.is_empty() {
        return Some(AnnouncementIssue::EmptyBody);
    }
    if body.chars().count() > ANNOUNCEMENT_BODY_MAX_CHARS {
        return Some(AnnouncementIssue::LongBody);
    }
    if !printable(title, false) || !printable(body, true) {
        return Some(AnnouncementIssue::ControlCharacters);
    }
    if has_raw_html(title) || has_raw_html(body) {
        return Some(AnnouncementIssue::RawHtml);
    }
    if has_script_link(title) || has_script_link(body) {
        return Some(AnnouncementIssue::ScriptLink);
    }
    None
}

pub fn announcement_content(severity: AnnouncementSeverity, title: &str, body: &str) -> String {
    format!(
        "**[{}] {}**\n\n{}",
        severity.label(),
        title.trim(),
        body.trim()
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reserved_names_resist_case_accents_invisible_characters_and_separators() {
        for name in [
            "rcord",
            "RCORD",
            "Rcord",
            "r.c.o.r.d",
            "r_c-o r d",
            "r\u{200B}cord",
            "\u{FEFF}rcord\u{2060}",
            "r\u{0441}ord",
            "\u{0435}cho",
            "ｒｃｏｒｄ",
            "Écho",
            "ECHO",
            "e\u{301}cho",
            "système",
            "SYSTEME",
            "Sys.tem",
            "Officiel",
            "official",
            "ADMIN",
            "Adm1n",
            "modérator",
            "Moderator",
            "Clyde",
            "c l y d e",
            "rcord_official",
            "rcord.team",
            "support-rcord",
            "\u{1D42B}\u{1D41C}\u{1D428}\u{1D42B}\u{1D41D}",
            "\u{24E1}\u{24D2}\u{24DE}\u{24E1}\u{24D3}",
            "\u{0280}\u{1D04}\u{1D0F}\u{0280}\u{1D05}",
            "\u{1D49}\u{1D9C}\u{02B0}\u{1D52}",
            "\u{1F1F7}\u{1F1E8}\u{1F1F4}\u{1F1F7}\u{1F1E9}",
            "\u{212F}cho",
            "\u{217D}lyde",
            "c1yde",
            "cIyde",
            "rcorcl",
            "rnoderator",
            "R C O R D",
            "e-c-h-o",
            "\u{0395}\u{0421}\u{0397}\u{039F}",
        ] {
            assert!(is_reserved_name(name), "{name:?} must be reserved");
        }
        for name in [
            "alice",
            "administrateur",
            "admins",
            "echolalie",
            "rcordfan",
            "systemd",
            "clydette",
            "moderation",
            "bob",
            "",
            "\u{200B}",
        ] {
            assert!(!is_reserved_name(name), "{name:?} must stay available");
        }
        assert_eq!(folded_name("R\u{200B}C.ó-r d"), "rcord");
    }

    #[test]
    fn notice_kinds_and_severities_round_trip_and_security_is_always_delivered() {
        for kind in SystemNoticeKind::ALL {
            assert_eq!(SystemNoticeKind::parse(kind.as_str()), Some(kind));
            assert_eq!(
                serde_json::to_value(kind).expect("kind"),
                json!(kind.as_str())
            );
        }
        assert_eq!(SystemNoticeKind::parse("html"), None);
        assert!(SystemNoticeKind::Security.always_delivered());
        assert!(!SystemNoticeKind::Announcement.always_delivered());
        for severity in AnnouncementSeverity::ALL {
            assert_eq!(
                AnnouncementSeverity::parse(severity.as_str()),
                Some(severity)
            );
        }
        assert_eq!(
            AnnouncementSeverity::Security.notice_kind(),
            SystemNoticeKind::Security
        );
        assert_eq!(
            AnnouncementSeverity::Maintenance.notice_kind(),
            SystemNoticeKind::Announcement
        );
        let request: CreateSystemAnnouncementRequest =
            serde_json::from_value(json!({ "title": "t", "body": "b" })).expect("request");
        assert_eq!(request.severity, AnnouncementSeverity::Info);
        assert_eq!(request.target_user_id, None);
        assert!(serde_json::from_value::<CreateSystemAnnouncementRequest>(
            json!({ "title": "t", "body": "b", "severity": "critical" })
        )
        .is_err());
    }

    #[test]
    fn announcements_are_bounded_markdown_without_html_or_script_links() {
        assert_eq!(
            announcement_problem("Maintenance", "Redémarrage à **22 h**."),
            None
        );
        assert_eq!(
            announcement_problem("  ", "corps"),
            Some(AnnouncementIssue::EmptyTitle)
        );
        assert_eq!(
            announcement_problem(&"t".repeat(121), "corps"),
            Some(AnnouncementIssue::LongTitle)
        );
        assert_eq!(announcement_problem(&"t".repeat(120), "corps"), None);
        assert_eq!(
            announcement_problem("Titre", &"é".repeat(4001)),
            Some(AnnouncementIssue::LongBody)
        );
        assert_eq!(announcement_problem("Titre", &"é".repeat(4000)), None);
        assert_eq!(
            announcement_problem("Titre", ""),
            Some(AnnouncementIssue::EmptyBody)
        );
        assert_eq!(
            announcement_problem("Titre", "<script>alert(1)</script>"),
            Some(AnnouncementIssue::RawHtml)
        );
        assert_eq!(
            announcement_problem("<b>Titre</b>", "corps"),
            Some(AnnouncementIssue::RawHtml)
        );
        assert_eq!(announcement_problem("Titre", "1 < 2 et 3 > 2"), None);
        assert_eq!(
            announcement_problem("Titre", "[clic](JavaScript :alert(1))"),
            Some(AnnouncementIssue::ScriptLink)
        );
        assert_eq!(
            announcement_problem("Titre", "[x](javascript&#58;alert(1))"),
            Some(AnnouncementIssue::ScriptLink)
        );
        assert_eq!(
            announcement_problem("Titre", "voir data:text/html;base64,AAAA"),
            Some(AnnouncementIssue::ScriptLink)
        );
        assert_eq!(
            announcement_problem("Ti\u{7}tre", "corps"),
            Some(AnnouncementIssue::ControlCharacters)
        );
        assert_eq!(announcement_problem("Titre", "ligne 1\nligne 2\tfin"), None);
        assert_eq!(
            announcement_content(AnnouncementSeverity::Maintenance, " Coupure ", " À 22 h. "),
            "**[Maintenance] Coupure**\n\nÀ 22 h."
        );
    }
}
