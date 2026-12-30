use crate::ids::GuildId;
use crate::system::{folded_name, is_reserved_name, SYSTEM_USERNAME};
use serde::{Deserialize, Serialize};

pub const VANITY_MIN_CHARS: usize = 3;
pub const VANITY_MAX_CHARS: usize = 32;
pub const VANITY_HOLD_DAYS: i64 = 30;
pub const VANITY_HELD_MAX: i64 = 5;
pub const INVITE_CODE_CHARS: usize = 16;

pub const VANITY_TAKEN_CODE: i32 = 40179;
pub const VANITY_TAKEN: &str = "this address is already taken";
pub const VANITY_RESERVED_CODE: i32 = 40180;
pub const VANITY_RESERVED: &str = "this address is reserved";
pub const VANITY_HOARDING_CODE: i32 = 40182;
pub const VANITY_HOARDING: &str =
    "this server already holds 5 former addresses: take one back, or claim a new one after";
pub const VANITY_SHAPE: &str =
    "slug holds 3 to 32 lowercase letters, digits or single dashes, without a dash at either end";

pub const RESERVED_SLUGS: &[&str] = &[
    "abuse",
    "accueil",
    "about",
    "account",
    "activities",
    "admin",
    "administrateur",
    "administration",
    "administrator",
    "aide",
    "api",
    "app",
    "app-media",
    "application",
    "applications",
    "assets",
    "attachments",
    "auth",
    "avatars",
    "billing",
    "blog",
    "bot",
    "bot-invite",
    "bots",
    "brand",
    "cdn",
    "channel",
    "channel-follows",
    "channels",
    "compte",
    "conditions",
    "confidentialite",
    "connect",
    "connections",
    "connexion",
    "contact",
    "decorations",
    "decouvrir",
    "developers",
    "discord",
    "discover",
    "dms",
    "docs",
    "download",
    "email",
    "embeds",
    "emojis",
    "everyone",
    "faille",
    "family",
    "famille",
    "faq",
    "favicon",
    "friends",
    "gateway",
    "gifs",
    "guild",
    "guilds",
    "health",
    "help",
    "here",
    "home",
    "icons",
    "index",
    "info",
    "inscription",
    "instance",
    "interactions",
    "invitation",
    "invitations",
    "invite",
    "invites",
    "legal",
    "login",
    "logout",
    "mail",
    "manifest",
    "marketplace",
    "metrics",
    "moderateur",
    "moderation",
    "moderator",
    "new",
    "null",
    "oauth",
    "oauth2",
    "official-bot",
    "offline",
    "opt",
    "parametres",
    "password",
    "plugin-sandbox",
    "premium",
    "privacy",
    "proc",
    "public",
    "push",
    "read-states",
    "register",
    "reset-password",
    "root",
    "rules",
    "scheduled-messages",
    "securite",
    "security",
    "server",
    "serveur",
    "session",
    "settings",
    "signin",
    "signup",
    "staff",
    "static",
    "status",
    "stickers",
    "support",
    "sw",
    "system",
    "systeme",
    "team",
    "terms",
    "threads",
    "undefined",
    "uploads",
    "users",
    "verify-email",
    "voice",
    "webhooks",
    "www",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VanityIssue {
    Shape,
    Reserved,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HeldVanity {
    pub slug: String,
    pub until: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuildVanity {
    pub guild_id: GuildId,
    #[serde(default)]
    pub slug: Option<String>,
    #[serde(default)]
    pub uses: i64,
    #[serde(default)]
    pub held: Vec<HeldVanity>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateVanityRequest {
    pub slug: String,
}

pub fn looks_like_a_code(raw: &str) -> bool {
    raw.len() == INVITE_CODE_CHARS && raw.bytes().all(|byte| byte.is_ascii_hexdigit())
}

pub fn slug_of(raw: &str) -> Option<String> {
    let shaped = (VANITY_MIN_CHARS..=VANITY_MAX_CHARS).contains(&raw.len())
        && raw
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-');
    shaped.then(|| raw.to_ascii_lowercase())
}

fn official_looking(slug: &str) -> bool {
    folded_name(slug).contains(SYSTEM_USERNAME)
        || is_reserved_name(slug)
        || slug.split('-').any(is_reserved_name)
}

pub fn validated_slug(raw: &str) -> Result<String, VanityIssue> {
    let slug = slug_of(raw.trim()).ok_or(VanityIssue::Shape)?;
    if slug.starts_with('-') || slug.ends_with('-') || slug.contains("--") {
        return Err(VanityIssue::Shape);
    }
    if RESERVED_SLUGS.contains(&slug.as_str())
        || looks_like_a_code(&slug)
        || official_looking(&slug)
    {
        return Err(VanityIssue::Reserved);
    }
    Ok(slug)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slug_is_lowercase_bounded_and_tidy() {
        assert_eq!(validated_slug(" Les-Amis2 ").as_deref(), Ok("les-amis2"));
        assert_eq!(validated_slug("abc").as_deref(), Ok("abc"));
        assert_eq!(
            validated_slug(&"a".repeat(VANITY_MAX_CHARS)).as_deref(),
            Ok("a".repeat(VANITY_MAX_CHARS).as_str())
        );
        for shape in [
            "",
            "ab",
            "les amis",
            "les_amis",
            "été",
            "-amis",
            "amis-",
            "les--amis",
            "a/b",
            "аmis",
        ] {
            assert_eq!(validated_slug(shape), Err(VanityIssue::Shape), "{shape}");
        }
        assert_eq!(
            validated_slug(&"a".repeat(VANITY_MAX_CHARS + 1)),
            Err(VanityIssue::Shape)
        );
    }

    #[test]
    fn routes_official_names_and_codes_are_reserved() {
        for reserved in [
            "admin",
            "API",
            "login",
            "invite",
            "channels",
            "public",
            "rcord",
            "rcord-france",
            "le-rcord",
            "rc0rd",
            "support",
            "serveur-officiel",
            "0fficiel",
            "adm1n",
            "0123456789abcdef",
            "ABCDEFabcdef0123",
        ] {
            assert_eq!(
                validated_slug(reserved),
                Err(VanityIssue::Reserved),
                "{reserved}"
            );
        }
        for free in [
            "records",
            "les-robots",
            "0123456789abcde",
            "abcdefabcdefabcdef",
        ] {
            assert!(validated_slug(free).is_ok(), "{free}");
        }
        let mut sorted = RESERVED_SLUGS.to_vec();
        sorted.sort_unstable();
        assert!(sorted.windows(2).all(|pair| pair[0] != pair[1]));
        assert!(RESERVED_SLUGS
            .iter()
            .all(|slug| slug_of(slug).is_some() || slug.len() < 3));
    }
}
