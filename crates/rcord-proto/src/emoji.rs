use crate::ids::{GuildId, Snowflake, UserId};
use serde::{Deserialize, Serialize};

pub type EmojiId = Snowflake;

pub const EMOJI_MAX_BYTES: usize = 2 * 1024 * 1024;
pub const EMOJI_MAX_EDGE: u32 = 128;
pub const EMOJI_NAME_MIN_CHARS: usize = 2;
pub const EMOJI_NAME_MAX_CHARS: usize = 32;
pub const GUILD_EMOJIS_MAX: usize = 200;
pub const GUILD_EMOJIS_UPDATE: &str = "GUILD_EMOJIS_UPDATE";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomEmoji {
    pub id: EmojiId,
    pub guild_id: GuildId,
    pub name: String,
    pub creator_id: UserId,
    pub animated: bool,
    pub created_at: i64,
}

impl CustomEmoji {
    pub fn token(&self) -> EmojiToken {
        EmojiToken {
            animated: self.animated,
            name: self.name.clone(),
            id: self.id,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuildEmojisUpdateEvent {
    pub guild_id: GuildId,
    pub emojis: Vec<CustomEmoji>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct EmojiToken {
    pub animated: bool,
    pub name: String,
    pub id: EmojiId,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EmojiSpan {
    pub start: usize,
    pub end: usize,
    pub token: EmojiToken,
}

pub fn is_emoji_name(raw: &str) -> bool {
    (EMOJI_NAME_MIN_CHARS..=EMOJI_NAME_MAX_CHARS).contains(&raw.len())
        && raw
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

impl EmojiToken {
    pub fn parse(raw: &str) -> Option<Self> {
        let inner = match raw.strip_prefix('<') {
            Some(rest) => {
                let inner = rest.strip_suffix('>')?;
                if !inner.starts_with(':') && !inner.starts_with("a:") {
                    return None;
                }
                inner
            }
            None => raw,
        };
        let (animated, rest) = match inner.strip_prefix("a:") {
            Some(rest) if rest.matches(':').count() == 1 => (true, rest),
            _ => (false, inner.strip_prefix(':').unwrap_or(inner)),
        };
        let (name, id) = rest.split_once(':')?;
        if !is_emoji_name(name) || id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        Some(Self {
            animated,
            name: name.to_string(),
            id: Snowflake::parse_decimal(id)?,
        })
    }

    pub fn canonical(&self) -> String {
        let prefix = if self.animated { "a" } else { "" };
        format!("<{prefix}:{}:{}>", self.name, self.id)
    }

    pub fn shortcode(&self) -> String {
        format!(":{}:", self.name)
    }
}

pub fn find_tokens(content: &str) -> Vec<EmojiSpan> {
    let bytes = content.as_bytes();
    let mut spans = Vec::new();
    let mut index = 0usize;
    while let Some(offset) = content[index..].find('<') {
        let start = index + offset;
        let window_end = (start + EMOJI_NAME_MAX_CHARS + 30).min(bytes.len());
        let closing = bytes[start + 1..window_end]
            .iter()
            .position(|byte| *byte == b'>')
            .map(|at| start + 1 + at);
        match closing.and_then(|end| EmojiToken::parse(&content[start..=end]).map(|t| (end, t))) {
            Some((end, token)) => {
                spans.push(EmojiSpan {
                    start,
                    end: end + 1,
                    token,
                });
                index = end + 1;
            }
            _ => index = start + 1,
        }
    }
    spans
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_parse_in_every_accepted_spelling() {
        let still = EmojiToken::parse("<:party_parrot:42>").expect("still");
        assert_eq!(
            still,
            EmojiToken {
                animated: false,
                name: "party_parrot".into(),
                id: Snowflake::from_u64(42),
            }
        );
        assert_eq!(still.canonical(), "<:party_parrot:42>");
        assert_eq!(still.shortcode(), ":party_parrot:");
        let moving = EmojiToken::parse("<a:blob:7>").expect("animated");
        assert!(moving.animated);
        assert_eq!(moving.canonical(), "<a:blob:7>");
        assert_eq!(EmojiToken::parse("blob:7"), EmojiToken::parse("<:blob:7>"));
        assert_eq!(EmojiToken::parse("a:blob:7"), Some(moving));
        assert_eq!(
            EmojiToken::parse("aa:9").map(|token| token.animated),
            Some(false)
        );
    }

    #[test]
    fn malformed_tokens_are_refused() {
        for raw in [
            "<:x:1>",
            "<:bad name:1>",
            "<:name:>",
            "<:name:12a>",
            "<:name:1",
            "<b:name:1>",
            "😀",
            "<:éclair:5>",
            &format!("<:{}:1>", "n".repeat(33)),
        ] {
            assert_eq!(EmojiToken::parse(raw), None, "{raw}");
        }
        assert!(is_emoji_name("ok_2"));
        assert!(!is_emoji_name("o"));
    }

    #[test]
    fn tokens_are_found_inside_message_text() {
        let content = "salut <:wave:10> et <a:dance:11>, pas <@12> ni <:x:1> ni <:wave:10";
        let spans = find_tokens(content);
        assert_eq!(spans.len(), 2);
        assert_eq!(&content[spans[0].start..spans[0].end], "<:wave:10>");
        assert_eq!(&content[spans[1].start..spans[1].end], "<a:dance:11>");
        assert!(spans[1].token.animated);
        assert!(find_tokens("<<:ok:3>>").len() == 1);
        assert!(find_tokens("aucun jeton < ici >").is_empty());
    }
}
