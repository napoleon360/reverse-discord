use serde::{Deserialize, Serialize};

pub const MAX_EMBEDS_PER_MESSAGE: usize = 3;
pub const EMBED_URL_MAX_CHARS: usize = 2_000;
pub const EMBED_TITLE_MAX_CHARS: usize = 256;
pub const EMBED_DESCRIPTION_MAX_CHARS: usize = 350;
pub const EMBED_NAME_MAX_CHARS: usize = 100;
pub const EMBED_THUMB_MAX_WIDTH: u32 = 800;
pub const EMBED_THUMB_MAX_HEIGHT: u32 = 450;
pub const EMBED_THUMB_ROUTE: &str = "/api/v1/embeds/thumb/";
pub const YOUTUBE_SITE_NAME: &str = "YouTube";
pub const YOUTUBE_THEME_COLOR: &str = "#ff0000";
pub const YOUTUBE_VIDEO_ID_CHARS: usize = 11;
pub const YOUTUBE_EMBED_ORIGIN: &str = "https://www.youtube-nocookie.com";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EmbedKind {
    #[default]
    Link,
    Video,
    Image,
}

impl EmbedKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Link => "link",
            Self::Video => "video",
            Self::Image => "image",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "link" => Some(Self::Link),
            "video" => Some(Self::Video),
            "image" => Some(Self::Image),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EmbedProvider {
    Youtube,
    #[default]
    Generic,
}

impl EmbedProvider {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Youtube => "youtube",
            Self::Generic => "generic",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "youtube" => Some(Self::Youtube),
            "generic" => Some(Self::Generic),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmbedThumbnail {
    pub url: String,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Embed {
    pub url: String,
    #[serde(default)]
    pub kind: EmbedKind,
    #[serde(default)]
    pub provider: EmbedProvider,
    #[serde(default)]
    pub site_name: Option<String>,
    #[serde(default)]
    pub author_name: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub theme_color: Option<String>,
    #[serde(default)]
    pub video_id: Option<String>,
    #[serde(default)]
    pub thumbnail: Option<EmbedThumbnail>,
}

pub fn is_youtube_video_id(candidate: &str) -> bool {
    candidate.len() == YOUTUBE_VIDEO_ID_CHARS
        && candidate
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
}

pub fn is_theme_color(candidate: &str) -> bool {
    let bytes = candidate.as_bytes();
    bytes.len() == 7 && bytes[0] == b'#' && bytes[1..].iter().all(u8::is_ascii_hexdigit)
}

pub fn youtube_watch_url(video_id: &str) -> String {
    format!("https://www.youtube.com/watch?v={video_id}")
}

pub fn youtube_player_url(video_id: &str) -> String {
    format!("{YOUTUBE_EMBED_ORIGIN}/embed/{video_id}?autoplay=1&rel=0")
}

pub(crate) fn is_false(value: &bool) -> bool {
    !*value
}

pub(crate) const fn edited_by_default() -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn video_identifiers_are_eleven_url_safe_characters() {
        assert!(is_youtube_video_id("dQw4w9WgXcQ"));
        assert!(is_youtube_video_id("a-b_c-d_e-f"));
        assert!(!is_youtube_video_id("dQw4w9WgXc"));
        assert!(!is_youtube_video_id("dQw4w9WgXcQ1"));
        assert!(!is_youtube_video_id("dQw4w9WgXc?"));
        assert!(!is_youtube_video_id("dQw4w9WgXc/"));
        assert!(!is_youtube_video_id("éQw4w9WgXc"));
        assert_eq!(
            youtube_player_url("dQw4w9WgXcQ"),
            "https://www.youtube-nocookie.com/embed/dQw4w9WgXcQ?autoplay=1&rel=0"
        );
        assert_eq!(
            youtube_watch_url("dQw4w9WgXcQ"),
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ"
        );
    }

    #[test]
    fn theme_colors_are_six_hexadecimal_digits() {
        assert!(is_theme_color(YOUTUBE_THEME_COLOR));
        assert!(is_theme_color("#1A2b3C"));
        assert!(!is_theme_color("#fff"));
        assert!(!is_theme_color("ff0000"));
        assert!(!is_theme_color("#ff000g"));
        assert!(!is_theme_color("#ff0000;"));
    }

    #[test]
    fn embeds_keep_their_shape_on_the_wire() {
        let embed = Embed {
            url: "https://www.youtube.com/watch?v=dQw4w9WgXcQ".into(),
            kind: EmbedKind::Video,
            provider: EmbedProvider::Youtube,
            site_name: Some(YOUTUBE_SITE_NAME.into()),
            author_name: Some("Rick Astley".into()),
            title: Some("Never Gonna Give You Up".into()),
            description: None,
            theme_color: Some(YOUTUBE_THEME_COLOR.into()),
            video_id: Some("dQw4w9WgXcQ".into()),
            thumbnail: Some(EmbedThumbnail {
                url: format!("{EMBED_THUMB_ROUTE}0123abcd_jpg?sig=ff"),
                width: 480,
                height: 360,
            }),
        };
        let wire = serde_json::to_value(&embed).expect("embed json");
        assert_eq!(wire["kind"], "video");
        assert_eq!(wire["provider"], "youtube");
        assert_eq!(wire["description"], json!(null));
        assert_eq!(wire["thumbnail"]["width"], 480);
        assert_eq!(
            serde_json::from_value::<Embed>(wire).expect("round trip"),
            embed
        );
        let bare: Embed =
            serde_json::from_value(json!({ "url": "https://example.org/" })).expect("bare embed");
        assert_eq!(bare.kind, EmbedKind::Link);
        assert_eq!(bare.provider, EmbedProvider::Generic);
        assert_eq!(bare.thumbnail, None);
        for kind in [EmbedKind::Link, EmbedKind::Video, EmbedKind::Image] {
            assert_eq!(EmbedKind::parse(kind.as_str()), Some(kind));
        }
        for provider in [EmbedProvider::Youtube, EmbedProvider::Generic] {
            assert_eq!(EmbedProvider::parse(provider.as_str()), Some(provider));
        }
        assert_eq!(EmbedKind::parse("rich"), None);
        assert_eq!(EmbedProvider::parse("vimeo"), None);
    }
}
