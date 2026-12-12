use crate::ids::{AttachmentId, ChannelId, Snowflake, UserId};
use crate::rest::Attachment;
use crate::thread::Thread;
use serde::{Deserialize, Deserializer, Serialize};

pub type ForumTagId = Snowflake;

pub const FORUM_UPDATE: &str = "FORUM_UPDATE";
pub const FORUM_POST_UPDATE: &str = "FORUM_POST_UPDATE";
pub const FORUM_TAG_NAME_MAX_CHARS: usize = 20;
pub const FORUM_TAG_EMOJI_MAX_CHARS: usize = 32;
pub const FORUM_TAGS_MAX: usize = 20;
pub const FORUM_POST_TAGS_MAX: usize = 5;
pub const FORUM_POST_PREVIEW_CHARS: usize = 200;
pub const FORUM_POSTS_DEFAULT_LIMIT: u32 = 25;
pub const FORUM_POSTS_MAX_LIMIT: u32 = 50;
pub const FORUM_SEARCH_MAX_CHARS: usize = 100;
pub const FORUM_POSTS_PER_CHANNEL_MAX: i64 = 10_000;
pub const AUTO_ARCHIVE_CHOICES: [u32; 3] = [86_400, 259_200, 604_800];
pub const DEFAULT_AUTO_ARCHIVE_SECS: u32 = 259_200;
pub const FORUM_POST_LOCKED_CODE: i32 = 40036;
pub const FORUM_POST_LOCKED: &str = "this post is locked";
pub const MEDIA_REQUIRED_CODE: i32 = 40138;
pub const MEDIA_REQUIRED: &str = "a media channel post needs at least one image or video";
pub const FORUM_TAG_REQUIRED_CODE: i32 = 40139;
pub const FORUM_TAG_REQUIRED: &str = "this channel requires at least one tag on every post";
pub const MEDIA_UNTITLED: &str = "Publication";
pub const FORUM_DIRECT_MESSAGE: &str =
    "a forum channel takes posts: use /channels/{channel_id}/forum/posts";

pub fn is_auto_archive(secs: u32) -> bool {
    AUTO_ARCHIVE_CHOICES.contains(&secs)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ForumTag {
    pub id: ForumTagId,
    pub channel_id: ChannelId,
    pub name: String,
    #[serde(default)]
    pub emoji: Option<String>,
    #[serde(default)]
    pub moderated: bool,
    #[serde(default)]
    pub position: i32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ForumInfo {
    pub channel_id: ChannelId,
    pub auto_archive_secs: u32,
    pub tags: Vec<ForumTag>,
    #[serde(default)]
    pub require_tag: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateForumRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_archive_secs: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub require_tag: Option<bool>,
}

impl UpdateForumRequest {
    pub fn is_empty(&self) -> bool {
        self.auto_archive_secs.is_none() && self.require_tag.is_none()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreateForumTagRequest {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub emoji: Option<String>,
    #[serde(default)]
    pub moderated: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateForumTagRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(
        default,
        deserialize_with = "crate::patch::nullable",
        skip_serializing_if = "Option::is_none"
    )]
    pub emoji: Option<Option<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub moderated: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position: Option<i32>,
}

impl UpdateForumTagRequest {
    pub fn is_empty(&self) -> bool {
        self.name.is_none()
            && self.emoji.is_none()
            && self.moderated.is_none()
            && self.position.is_none()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ForumPost {
    pub thread: Thread,
    #[serde(default)]
    pub tag_ids: Vec<ForumTagId>,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub locked: bool,
    pub last_activity_at: i64,
    #[serde(default)]
    pub preview: String,
    #[serde(default)]
    pub attachment_count: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover: Option<Attachment>,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub media_count: u32,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub spoiler: bool,
}

fn is_zero(value: &u32) -> bool {
    *value == 0
}

pub fn is_media_type(content_type: Option<&str>) -> bool {
    content_type.is_some_and(|kind| {
        let kind = kind.trim().to_ascii_lowercase();
        kind.starts_with("image/") || kind.starts_with("video/")
    })
}

pub fn media_title(content: &str, first_file: Option<&str>) -> String {
    let line = content
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or_default();
    if line.contains("||") {
        return MEDIA_UNTITLED.to_string();
    }
    let base = if line.is_empty() {
        first_file.map(str::trim).unwrap_or_default()
    } else {
        line
    };
    let cleaned: String = base.chars().filter(|c| !c.is_control()).collect();
    let cut: String = cleaned.trim().chars().take(100).collect();
    let cut = cut.trim().to_string();
    if cut.is_empty() {
        MEDIA_UNTITLED.to_string()
    } else {
        cut
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreateForumPostRequest {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub content: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tag_ids: Vec<ForumTagId>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attachment_ids: Vec<AttachmentId>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateForumPostRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tag_ids: Option<Vec<ForumTagId>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pinned: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub locked: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub archived: Option<bool>,
}

impl UpdateForumPostRequest {
    pub fn is_empty(&self) -> bool {
        self.title.is_none()
            && self.tag_ids.is_none()
            && self.pinned.is_none()
            && self.locked.is_none()
            && self.archived.is_none()
    }

    pub fn needs_moderator(&self) -> bool {
        self.pinned.is_some() || self.locked.is_some()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ForumSort {
    #[default]
    Activity,
    Created,
}

fn tag_list<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<ForumTagId>, D::Error> {
    let raw = Option::<String>::deserialize(deserializer)?.unwrap_or_default();
    raw.split(',')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(|part| {
            Snowflake::parse_decimal(part)
                .ok_or_else(|| serde::de::Error::custom("tags must be comma separated ids"))
        })
        .collect()
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ForumPostsQuery {
    #[serde(default, deserialize_with = "tag_list", skip_serializing)]
    pub tags: Vec<ForumTagId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub q: Option<String>,
    #[serde(default)]
    pub sort: ForumSort,
    #[serde(default)]
    pub archived: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offset: Option<u32>,
}

impl ForumPostsQuery {
    pub fn bounded_limit(&self) -> i64 {
        i64::from(
            self.limit
                .unwrap_or(FORUM_POSTS_DEFAULT_LIMIT)
                .clamp(1, FORUM_POSTS_MAX_LIMIT),
        )
    }

    pub fn search(&self) -> Option<String> {
        let trimmed = self.q.as_deref().map(str::trim).unwrap_or_default();
        (!trimmed.is_empty()).then(|| trimmed.chars().take(FORUM_SEARCH_MAX_CHARS).collect())
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ForumPostsPage {
    pub posts: Vec<ForumPost>,
    pub total: u32,
    pub has_more: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ForumPostUpdateEvent {
    pub channel_id: ChannelId,
    pub post: ForumPost,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author_id: Option<UserId>,
}

pub fn post_preview(content: &str) -> String {
    let flat: String = content.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= FORUM_POST_PREVIEW_CHARS {
        flat
    } else {
        let mut cut: String = flat.chars().take(FORUM_POST_PREVIEW_CHARS - 1).collect();
        cut.push('…');
        cut
    }
}

pub fn tag_name(raw: &str) -> Option<String> {
    let name = raw.trim();
    let count = name.chars().count();
    ((1..=FORUM_TAG_NAME_MAX_CHARS).contains(&count) && name.chars().all(|c| !c.is_control()))
        .then(|| name.to_string())
}

pub fn tag_emoji(raw: Option<&str>) -> Result<Option<String>, String> {
    match raw.map(str::trim) {
        None | Some("") => Ok(None),
        Some(emoji)
            if emoji.chars().count() <= FORUM_TAG_EMOJI_MAX_CHARS
                && emoji.chars().all(|c| !c.is_control() && !c.is_whitespace()) =>
        {
            Ok(Some(emoji.to_string()))
        }
        Some(_) => Err(format!(
            "emoji holds at most {FORUM_TAG_EMOJI_MAX_CHARS} characters without spaces"
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::GuildId;
    use serde_json::json;

    #[test]
    fn auto_archive_offers_one_three_or_seven_days() {
        assert!(AUTO_ARCHIVE_CHOICES
            .iter()
            .all(|secs| is_auto_archive(*secs)));
        assert!(is_auto_archive(DEFAULT_AUTO_ARCHIVE_SECS));
        assert!(!is_auto_archive(3_600));
    }

    #[test]
    fn post_queries_read_comma_separated_tags_and_bound_their_window() {
        let query: ForumPostsQuery = serde_urlencoded_like(&[
            ("tags", "12, 15,,"),
            ("q", "  guide débutant  "),
            ("sort", "created"),
            ("limit", "500"),
        ]);
        assert_eq!(
            query.tags,
            vec![Snowflake::from_u64(12), Snowflake::from_u64(15)]
        );
        assert_eq!(query.search().as_deref(), Some("guide débutant"));
        assert_eq!(query.sort, ForumSort::Created);
        assert_eq!(query.bounded_limit(), i64::from(FORUM_POSTS_MAX_LIMIT));
        let bare: ForumPostsQuery = serde_json::from_value(json!({})).expect("bare query");
        assert!(bare.tags.is_empty());
        assert_eq!(bare.sort, ForumSort::Activity);
        assert_eq!(bare.search(), None);
        assert_eq!(bare.bounded_limit(), i64::from(FORUM_POSTS_DEFAULT_LIMIT));
        assert!(serde_json::from_value::<ForumPostsQuery>(json!({ "tags": "a,b" })).is_err());
    }

    fn serde_urlencoded_like(pairs: &[(&str, &str)]) -> ForumPostsQuery {
        let object: serde_json::Map<String, serde_json::Value> = pairs
            .iter()
            .map(|(key, value)| {
                let value = match *key {
                    "limit" | "offset" => json!(value.parse::<u32>().expect("number")),
                    _ => json!(value),
                };
                ((*key).to_string(), value)
            })
            .collect();
        serde_json::from_value(serde_json::Value::Object(object)).expect("query")
    }

    #[test]
    fn tags_and_previews_are_trimmed_and_bounded() {
        assert_eq!(tag_name("  Aide  ").as_deref(), Some("Aide"));
        assert_eq!(tag_name(""), None);
        assert_eq!(tag_name(&"x".repeat(FORUM_TAG_NAME_MAX_CHARS + 1)), None);
        assert_eq!(tag_emoji(Some(" 🐛 ")), Ok(Some("🐛".into())));
        assert_eq!(tag_emoji(Some("  ")), Ok(None));
        assert_eq!(tag_emoji(None), Ok(None));
        assert!(tag_emoji(Some("a b")).is_err());
        assert_eq!(post_preview("Bonjour\n\n  à tous"), "Bonjour à tous");
        let long = post_preview(&"é".repeat(FORUM_POST_PREVIEW_CHARS + 10));
        assert_eq!(long.chars().count(), FORUM_POST_PREVIEW_CHARS);
        assert!(long.ends_with('…'));
    }

    #[test]
    fn posts_and_updates_have_stable_json_shapes() {
        let post = ForumPost {
            thread: Thread {
                id: Snowflake::from_u64(90),
                guild_id: GuildId::from_u64(1),
                parent_channel_id: ChannelId::from_u64(20),
                starter_message_id: Some(Snowflake::from_u64(91)),
                creator_id: UserId::from_u64(7),
                name: "Bienvenue".into(),
                archived: false,
                message_count: 2,
                last_message_id: None,
                created_at: 10,
            },
            tag_ids: vec![Snowflake::from_u64(5)],
            pinned: true,
            locked: false,
            last_activity_at: 12,
            preview: "Lisez les règles".into(),
            attachment_count: 1,
            cover: None,
            media_count: 0,
            spoiler: false,
        };
        let wire = serde_json::to_value(&post).expect("post json");
        assert!(wire.get("cover").is_none() && wire.get("media_count").is_none());
        assert!(wire.get("spoiler").is_none());
        assert_eq!(wire["thread"]["id"], "90");
        assert_eq!(wire["tag_ids"], json!(["5"]));
        assert_eq!(wire["pinned"], true);
        let update: UpdateForumPostRequest =
            serde_json::from_value(json!({ "locked": true })).expect("lock");
        assert!(update.needs_moderator() && !update.is_empty());
        let retitle: UpdateForumPostRequest =
            serde_json::from_value(json!({ "title": "Nouveau titre", "tag_ids": [] }))
                .expect("retitle");
        assert!(!retitle.needs_moderator());
        assert_eq!(retitle.tag_ids, Some(Vec::new()));
        assert!(UpdateForumPostRequest::default().is_empty());
        let tag: UpdateForumTagRequest =
            serde_json::from_value(json!({ "emoji": null })).expect("clear emoji");
        assert_eq!(tag.emoji, Some(None));
        assert!(!tag.is_empty());
        let forum: UpdateForumRequest =
            serde_json::from_value(json!({ "require_tag": true })).expect("require tag");
        assert!(!forum.is_empty() && forum.auto_archive_secs.is_none());
        assert!(UpdateForumRequest::default().is_empty());
    }

    #[test]
    fn media_posts_need_an_image_or_a_video_and_name_themselves() {
        assert!(is_media_type(Some("image/png")));
        assert!(is_media_type(Some("Video/MP4")));
        assert!(!is_media_type(Some("audio/ogg")));
        assert!(!is_media_type(Some("application/pdf")));
        assert!(!is_media_type(None));
        assert_eq!(
            media_title("\n  Coucher de soleil \nà Brest", None),
            "Coucher de soleil"
        );
        assert_eq!(media_title("  ", Some("plage.jpg")), "plage.jpg");
        assert_eq!(media_title("", None), MEDIA_UNTITLED);
        assert_eq!(
            media_title("||Le héros meurt||", Some("plage.jpg")),
            MEDIA_UNTITLED
        );
        assert_eq!(
            media_title("\nVoyez ||la fin|| ici\nsuite", None),
            MEDIA_UNTITLED
        );
        assert_eq!(media_title(&"a".repeat(140), None).chars().count(), 100);
        let request: CreateForumPostRequest =
            serde_json::from_value(json!({ "content": "" })).expect("untitled");
        assert!(request.title.is_empty());
    }
}
