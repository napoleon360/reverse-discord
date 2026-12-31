use crate::embed::is_false;
use crate::ids::{AttachmentId, ChannelId, GuildId, MessageId, RoleId, Snowflake, UserId};
use crate::rest::{Message, User};
use crate::social::DmMessage;
use serde::{Deserialize, Serialize};

pub type StickerId = Snowflake;

pub const STICKER_MAX_BYTES: usize = 512 * 1024;
pub const STICKER_MAX_EDGE: u32 = 1024;
pub const STICKER_NAME_MIN_CHARS: usize = 2;
pub const STICKER_NAME_MAX_CHARS: usize = 30;
pub const STICKER_TAGS_MAX_CHARS: usize = 200;
pub const GUILD_STICKERS_MAX: i64 = 60;
pub const STICKERS_PER_MESSAGE_MAX: usize = 3;
pub const GUILD_STICKERS_UPDATE: &str = "GUILD_STICKERS_UPDATE";
pub const MESSAGE_REACTION_REMOVE_ALL: &str = "MESSAGE_REACTION_REMOVE_ALL";
pub const GIF_FAVORITES_UPDATE: &str = "GIF_FAVORITES_UPDATE";
pub const FORWARD_SEALED_CODE: i32 = 40077;
pub const FORWARD_SEALED: &str =
    "messages of a secret conversation cannot be forwarded, and nothing can be forwarded into one";
pub const STICKER_UNUSABLE_CODE: i32 = 40078;
pub const STICKER_UNUSABLE: &str = "stickers come from a server you belong to";
pub const GIF_FAVORITES_MAX: i64 = 100;
pub const GIF_QUERY_MAX_CHARS: usize = 64;
pub const GIF_RESULTS_MAX: usize = 24;
pub const GIF_TITLE_MAX_CHARS: usize = 100;
pub const GIF_LIBRARY_TAGS_MAX: usize = 8;
pub const GIF_TAG_MAX_CHARS: usize = 24;
pub const GIF_LIBRARY_MAX_BYTES: usize = 8 * 1024 * 1024;
pub const GIF_LIBRARY_PER_USER: i64 = 100;
pub const GIF_LIBRARY_TAGS_SHOWN: usize = 20;
pub const GIF_RECENT_MAX: usize = 24;
pub const GIF_LIBRARY_CLOSED_CODE: i32 = 40104;
pub const GIF_LIBRARY_CLOSED: &str =
    "the instance GIF library does not accept imports from this account";
pub const FREQUENT_REACTIONS: usize = 3;
pub const DEFAULT_QUICK_REACTIONS: [&str; 3] = ["👍", "❤️", "😂"];
pub const FORWARD_TARGETS_MAX: usize = 500;
pub const FORWARD_FILES_MAX: usize = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StickerFormat {
    Png,
    Apng,
    Webp,
    Gif,
}

impl StickerFormat {
    pub const ALL: [Self; 4] = [Self::Png, Self::Apng, Self::Webp, Self::Gif];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Apng => "apng",
            Self::Webp => "webp",
            Self::Gif => "gif",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|format| format.as_str() == raw)
    }

    pub const fn extension(self) -> &'static str {
        match self {
            Self::Png | Self::Apng => "png",
            Self::Webp => "webp",
            Self::Gif => "gif",
        }
    }

    pub const fn content_type(self) -> &'static str {
        match self {
            Self::Png | Self::Apng => "image/png",
            Self::Webp => "image/webp",
            Self::Gif => "image/gif",
        }
    }
}

fn png_is_animated(bytes: &[u8]) -> bool {
    let mut cursor = 8usize;
    while let Some(header) = bytes.get(cursor..cursor + 8) {
        let length = u32::from_be_bytes([header[0], header[1], header[2], header[3]]) as usize;
        match &header[4..8] {
            b"acTL" => return true,
            b"IDAT" | b"IEND" => return false,
            _ => {}
        }
        cursor = match cursor
            .checked_add(12)
            .and_then(|next| next.checked_add(length))
        {
            Some(next) => next,
            None => return false,
        };
    }
    false
}

pub fn detect_sticker_format(bytes: &[u8]) -> Option<StickerFormat> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some(if png_is_animated(bytes) {
            StickerFormat::Apng
        } else {
            StickerFormat::Png
        });
    }
    if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        return Some(StickerFormat::Gif);
    }
    if bytes.len() >= 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP" {
        return Some(StickerFormat::Webp);
    }
    None
}

pub fn sticker_file(id: StickerId, format: StickerFormat) -> String {
    format!("sticker-{id}.{}", format.extension())
}

pub fn sticker_url(id: StickerId, format: StickerFormat) -> String {
    format!("/api/v1/stickers/{id}.{}", format.extension())
}

pub fn parse_sticker_file(name: &str) -> Option<(StickerId, &'static str)> {
    let (id, extension) = name.rsplit_once('.')?;
    let extension = ["png", "webp", "gif"]
        .into_iter()
        .find(|known| *known == extension)?;
    if id.is_empty() || !id.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    Some((Snowflake::parse_decimal(id)?, extension))
}

pub fn clean_sticker_name(raw: &str) -> Option<String> {
    let name = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    let count = name.chars().count();
    let shaped = name
        .chars()
        .all(|character| character.is_alphanumeric() || matches!(character, ' ' | '_' | '-'));
    ((STICKER_NAME_MIN_CHARS..=STICKER_NAME_MAX_CHARS).contains(&count) && shaped).then_some(name)
}

pub fn clean_sticker_tags(raw: &str) -> Option<String> {
    let mut tags: Vec<String> = Vec::new();
    for part in raw.split(',') {
        let tag = part.split_whitespace().collect::<Vec<_>>().join(" ");
        if tag.is_empty() || tags.iter().any(|known| known.eq_ignore_ascii_case(&tag)) {
            continue;
        }
        if tag.chars().any(char::is_control) {
            return None;
        }
        tags.push(tag);
    }
    let joined = tags.join(", ");
    (joined.chars().count() <= STICKER_TAGS_MAX_CHARS).then_some(joined)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sticker {
    pub id: StickerId,
    pub guild_id: GuildId,
    pub name: String,
    #[serde(default)]
    pub tags: String,
    pub format: StickerFormat,
    pub width: u32,
    pub height: u32,
    pub size_bytes: u64,
    #[serde(default)]
    pub creator_id: Option<UserId>,
    pub created_at: i64,
    pub url: String,
}

impl Sticker {
    pub fn item(&self) -> StickerItem {
        StickerItem {
            id: self.id,
            guild_id: self.guild_id,
            name: self.name.clone(),
            format: self.format,
            url: self.url.clone(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StickerItem {
    pub id: StickerId,
    pub guild_id: GuildId,
    pub name: String,
    pub format: StickerFormat,
    pub url: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EditStickerRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tags: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuildStickersUpdateEvent {
    pub guild_id: GuildId,
    pub stickers: Vec<Sticker>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ForwardSourceKind {
    Channel,
    Dm,
}

impl ForwardSourceKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Channel => "channel",
            Self::Dm => "dm",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "channel" => Some(Self::Channel),
            "dm" => Some(Self::Dm),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ForwardedMessage {
    pub kind: ForwardSourceKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guild_id: Option<GuildId>,
    pub channel_id: ChannelId,
    pub message_id: MessageId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author_id: Option<UserId>,
    pub author_name: String,
    #[serde(default, skip_serializing_if = "crate::embed::is_false")]
    pub author_bot: bool,
    #[serde(default)]
    pub content: String,
    #[serde(default)]
    pub attachment_count: u32,
    #[serde(default, skip_serializing_if = "crate::embed::is_false")]
    pub spoiler: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ForwardRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel_id: Option<ChannelId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dm_id: Option<ChannelId>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attachment_ids: Vec<AttachmentId>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ForwardResult {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<Box<Message>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dm_message: Option<Box<DmMessage>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ForwardTarget {
    pub kind: ForwardSourceKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guild_id: Option<GuildId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guild_name: Option<String>,
    pub channel_id: ChannelId,
    pub name: String,
    #[serde(default, skip_serializing_if = "is_false")]
    pub saved_notes: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub attach: bool,
}

fn token_at(rest: &str) -> Option<(char, u64, usize)> {
    let inner = rest.strip_prefix('<')?;
    let (sigil, tail) = if let Some(tail) = inner.strip_prefix("@&") {
        ('&', tail)
    } else if let Some(tail) = inner.strip_prefix("@!") {
        ('@', tail)
    } else if let Some(tail) = inner.strip_prefix('@') {
        ('@', tail)
    } else {
        ('#', inner.strip_prefix('#')?)
    };
    let digits = tail.bytes().take_while(u8::is_ascii_digit).count();
    if digits == 0 || digits > 20 || tail.as_bytes().get(digits) != Some(&b'>') {
        return None;
    }
    let id = tail[..digits].parse().ok()?;
    Some((sigil, id, rest.len() - tail.len() + digits + 1))
}

pub fn clipped_line(content: &str, max: usize) -> String {
    let line = content.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() <= max {
        return line;
    }
    let cut = |room: usize| line.chars().take(room).collect::<String>();
    let whole = cut(max.saturating_sub(1));
    if whole.matches("||").count().is_multiple_of(2) {
        return format!("{whole}…");
    }
    let short = cut(max.saturating_sub(3));
    let short = short.trim_end_matches('|');
    if short.matches("||").count().is_multiple_of(2) {
        format!("{short}…")
    } else {
        format!("{short}…||")
    }
}

pub fn readable_snapshot(content: &str, users: &[User], roles: &[(RoleId, String)]) -> String {
    let mut out = String::with_capacity(content.len());
    let mut rest = content;
    while let Some(index) = rest.find('<') {
        out.push_str(&rest[..index]);
        rest = &rest[index..];
        match token_at(rest) {
            Some((sigil, id, consumed)) => {
                let id = Snowflake::from_u64(id);
                let label = match sigil {
                    '@' => users
                        .iter()
                        .find(|user| user.id == id)
                        .map(|user| {
                            format!(
                                "@{}",
                                user.display_name.as_deref().unwrap_or(&user.username)
                            )
                        })
                        .unwrap_or_else(|| "@utilisateur".to_string()),
                    '&' => roles
                        .iter()
                        .find(|(role, _)| *role == id)
                        .map(|(_, name)| format!("@{name}"))
                        .unwrap_or_else(|| "@rôle".to_string()),
                    _ => rest[..consumed].to_string(),
                };
                out.push_str(&label);
                rest = &rest[consumed..];
            }
            None => {
                out.push('<');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GifSource {
    Instance,
    Provider,
    Library,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GifLibraryMode {
    #[default]
    Members,
    Admins,
    Off,
}

impl GifLibraryMode {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "" | "members" => Some(Self::Members),
            "admins" => Some(Self::Admins),
            "off" => Some(Self::Off),
            _ => None,
        }
    }

    pub const fn admits(self, instance_admin: bool) -> bool {
        match self {
            Self::Members => true,
            Self::Admins => instance_admin,
            Self::Off => false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GifResult {
    pub key: String,
    pub title: String,
    pub url: String,
    pub preview_url: String,
    pub width: u32,
    pub height: u32,
    pub source: GifSource,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attachment_id: Option<AttachmentId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub media: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub library_id: Option<Snowflake>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub removable: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GifSearch {
    #[serde(default)]
    pub provider: Option<String>,
    pub results: Vec<GifResult>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GifFavorite {
    pub key: String,
    pub title: String,
    #[serde(default)]
    pub url: Option<String>,
    pub width: u32,
    pub height: u32,
    pub source: GifSource,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attachment_id: Option<AttachmentId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub media: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub library_id: Option<Snowflake>,
    pub added_at: i64,
    pub available: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GifTag {
    pub tag: String,
    pub count: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GifLibrary {
    pub mode: GifLibraryMode,
    pub can_import: bool,
    pub results: Vec<GifResult>,
    #[serde(default)]
    pub tags: Vec<GifTag>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GifRecent {
    pub results: Vec<GifResult>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AddGifFavorite {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attachment_id: Option<AttachmentId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub media: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub library_id: Option<Snowflake>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GifFavoritesUpdateEvent {
    pub favorites: Vec<GifFavorite>,
}

pub fn gif_favorite_key(attachment_id: Option<AttachmentId>, media_digest: Option<&str>) -> String {
    match (attachment_id, media_digest) {
        (Some(id), _) => format!("a{id}"),
        (None, Some(digest)) => format!("m{digest}"),
        (None, None) => String::new(),
    }
}

pub fn library_favorite_key(library_id: Snowflake) -> String {
    format!("l{library_id}")
}

pub fn library_media_ref(library_id: Snowflake) -> String {
    format!("library:{library_id}")
}

pub fn library_id_of(media_ref: &str) -> Option<Snowflake> {
    media_ref
        .strip_prefix("library:")
        .and_then(Snowflake::parse_decimal)
}

pub fn is_gif_favorite_key(key: &str) -> bool {
    let Some(rest) = key
        .strip_prefix('a')
        .or_else(|| key.strip_prefix('m'))
        .or_else(|| key.strip_prefix('l'))
    else {
        return false;
    };
    (1..=64).contains(&rest.len()) && rest.bytes().all(|byte| byte.is_ascii_alphanumeric())
}

pub fn clean_gif_query(raw: &str) -> Option<String> {
    let query = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    let count = query.chars().count();
    (count <= GIF_QUERY_MAX_CHARS && !query.chars().any(char::is_control)).then_some(query)
}

pub fn clean_gif_tags(raw: &[String]) -> Result<Vec<String>, String> {
    let mut tags: Vec<String> = Vec::new();
    for entry in raw {
        let tag: String = entry.trim().trim_start_matches('#').to_lowercase();
        if tag.is_empty() {
            continue;
        }
        let valid = tag.chars().count() <= GIF_TAG_MAX_CHARS
            && tag
                .chars()
                .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_'));
        if !valid {
            return Err(format!(
                "a tag holds 1 to {GIF_TAG_MAX_CHARS} letters, digits, - or _"
            ));
        }
        if !tags.contains(&tag) {
            tags.push(tag);
        }
    }
    if tags.len() > GIF_LIBRARY_TAGS_MAX {
        return Err(format!("a GIF carries at most {GIF_LIBRARY_TAGS_MAX} tags"));
    }
    Ok(tags)
}

pub fn gif_search_key(raw: &str) -> String {
    clean_gif_title(raw).to_lowercase()
}

pub fn clean_gif_title(raw: &str) -> String {
    raw.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .filter(|character| !character.is_control())
        .take(GIF_TITLE_MAX_CHARS)
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReactionsClearedEvent {
    pub guild_id: GuildId,
    pub channel_id: ChannelId,
    pub message_id: MessageId,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FrequentReactions {
    pub emojis: Vec<String>,
}

pub fn frequent_reactions(ranked: &[String]) -> Vec<String> {
    let mut emojis: Vec<String> = Vec::with_capacity(FREQUENT_REACTIONS);
    for emoji in ranked
        .iter()
        .map(String::as_str)
        .chain(DEFAULT_QUICK_REACTIONS)
    {
        if emojis.len() == FREQUENT_REACTIONS {
            break;
        }
        if !emojis.iter().any(|known| known == emoji) {
            emojis.push(emoji.to_string());
        }
    }
    emojis
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png_with(chunk: &[u8; 4]) -> Vec<u8> {
        let mut bytes = b"\x89PNG\r\n\x1a\n".to_vec();
        for name in [b"IHDR", chunk, b"IDAT"] {
            bytes.extend_from_slice(&4u32.to_be_bytes());
            bytes.extend_from_slice(name);
            bytes.extend_from_slice(&[0; 4]);
            bytes.extend_from_slice(&[0; 4]);
        }
        bytes
    }

    #[test]
    fn sticker_formats_are_told_apart_by_their_bytes() {
        assert_eq!(
            detect_sticker_format(&png_with(b"tEXt")),
            Some(StickerFormat::Png)
        );
        assert_eq!(
            detect_sticker_format(&png_with(b"acTL")),
            Some(StickerFormat::Apng)
        );
        assert_eq!(
            detect_sticker_format(b"GIF89a\x01\x00"),
            Some(StickerFormat::Gif)
        );
        assert_eq!(
            detect_sticker_format(b"RIFF\x10\x00\x00\x00WEBPVP8L"),
            Some(StickerFormat::Webp)
        );
        assert_eq!(detect_sticker_format(&[0xFF, 0xD8, 0xFF, 0xE0]), None);
        assert_eq!(
            detect_sticker_format(b"\x89PNG\r\n\x1a\n\xff\xff\xff\xffacTL"),
            Some(StickerFormat::Apng)
        );
        assert_eq!(
            detect_sticker_format(b"\x89PNG\r\n\x1a\n\xff\xff\xff\xf0tEXt"),
            Some(StickerFormat::Png)
        );
    }

    #[test]
    fn sticker_files_and_urls_follow_the_format() {
        let id = Snowflake::from_u64(42);
        assert_eq!(sticker_file(id, StickerFormat::Apng), "sticker-42.png");
        assert_eq!(
            sticker_url(id, StickerFormat::Webp),
            "/api/v1/stickers/42.webp"
        );
        assert_eq!(parse_sticker_file("42.gif"), Some((id, "gif")));
        assert_eq!(parse_sticker_file("42.jpg"), None);
        assert_eq!(parse_sticker_file("x2.png"), None);
        assert_eq!(StickerFormat::parse("apng"), Some(StickerFormat::Apng));
        assert_eq!(StickerFormat::Apng.content_type(), "image/png");
    }

    #[test]
    fn sticker_names_and_tags_are_cleaned() {
        assert_eq!(
            clean_sticker_name("  chat   content "),
            Some("chat content".into())
        );
        assert_eq!(clean_sticker_name("a"), None);
        assert_eq!(clean_sticker_name("<script>"), None);
        assert_eq!(clean_sticker_name(&"x".repeat(31)), None);
        assert_eq!(
            clean_sticker_tags(" chat, Joie ,joie,, rire "),
            Some("chat, Joie, rire".into())
        );
        assert_eq!(clean_sticker_tags(&"a,".repeat(150)), Some("a".into()));
        assert_eq!(clean_sticker_tags(&format!("{},b", "x".repeat(200))), None);
        assert_eq!(clean_sticker_tags("bip\u{7}"), None);
    }

    #[test]
    fn snapshots_never_keep_live_mention_tokens() {
        let users = [User::named(Snowflake::from_u64(10), "alice")];
        let roles = [(Snowflake::from_u64(20), "Modos".to_string())];
        assert_eq!(
            readable_snapshot(
                "salut <@10> <@!11> <@&20> <@&21> <#30> <#31> <:ok:5> <t:1> <@abc>",
                &users,
                &roles,
            ),
            "salut @alice @utilisateur @Modos @rôle <#30> <#31> <:ok:5> <t:1> <@abc>",
            "each reader names the channels with their own rights"
        );
        assert_eq!(readable_snapshot("a < b", &[], &[]), "a < b");
    }

    #[test]
    fn gif_keys_and_queries_are_bounded() {
        assert_eq!(gif_favorite_key(Some(Snowflake::from_u64(7)), None), "a7");
        assert_eq!(gif_favorite_key(None, Some("abc123")), "mabc123");
        assert!(is_gif_favorite_key("a7"));
        assert!(is_gif_favorite_key("mabc123"));
        assert!(!is_gif_favorite_key("x7"));
        assert!(!is_gif_favorite_key("a"));
        assert!(!is_gif_favorite_key("a7/../"));
        assert_eq!(
            clean_gif_query("  chat   qui danse "),
            Some("chat qui danse".into())
        );
        assert_eq!(clean_gif_query(&"x".repeat(65)), None);
        assert_eq!(
            clean_gif_title(&"y".repeat(150)).chars().count(),
            GIF_TITLE_MAX_CHARS
        );
    }

    #[test]
    fn frequent_reactions_fall_back_to_defaults() {
        assert_eq!(frequent_reactions(&[]), ["👍", "❤️", "😂"]);
        assert_eq!(
            frequent_reactions(&["🔥".into(), "👍".into()]),
            ["🔥", "👍", "❤️"]
        );
        assert_eq!(
            frequent_reactions(&["a".into(), "b".into(), "c".into(), "d".into()]),
            ["a", "b", "c"]
        );
    }

    #[test]
    fn forwarded_snapshots_round_trip() {
        let forwarded = ForwardedMessage {
            kind: ForwardSourceKind::Dm,
            guild_id: None,
            channel_id: Snowflake::from_u64(3),
            message_id: Snowflake::from_u64(4),
            author_id: Some(Snowflake::from_u64(5)),
            author_name: "Bob".into(),
            author_bot: false,
            content: "coucou".into(),
            attachment_count: 1,
            spoiler: false,
        };
        let wire = serde_json::to_value(&forwarded).expect("forwarded json");
        assert_eq!(wire["kind"], "dm");
        assert!(wire.get("guild_id").is_none());
        assert!(wire.get("spoiler").is_none());
        assert!(wire.get("author_bot").is_none());
        let back: ForwardedMessage = serde_json::from_value(wire).expect("forwarded back");
        assert_eq!(back, forwarded);
        let hostile = "# titre\n> ```a``` ||| b |";
        let veiled = ForwardedMessage {
            content: hostile.into(),
            author_bot: true,
            spoiler: true,
            ..forwarded.clone()
        };
        let wire = serde_json::to_value(&veiled).expect("veiled json");
        assert_eq!(wire["spoiler"], true);
        assert_eq!(wire["author_bot"], true);
        assert_eq!(wire["content"], hostile);
        let back: ForwardedMessage = serde_json::from_value(wire).expect("veiled back");
        assert_eq!(back, veiled);
        assert_eq!(
            ForwardSourceKind::parse("channel"),
            Some(ForwardSourceKind::Channel)
        );
    }

    #[test]
    fn a_blank_library_mode_means_members() {
        for blank in ["", "   "] {
            assert_eq!(GifLibraryMode::parse(blank), Some(GifLibraryMode::Members));
        }
        assert_eq!(
            GifLibraryMode::parse(" Admins "),
            Some(GifLibraryMode::Admins)
        );
        assert_eq!(GifLibraryMode::parse("off"), Some(GifLibraryMode::Off));
        assert_eq!(GifLibraryMode::parse("everyone"), None);
    }
}
