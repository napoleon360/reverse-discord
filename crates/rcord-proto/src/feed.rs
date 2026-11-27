use crate::ids::{ChannelId, GuildId, Snowflake, UserId};
use serde::{Deserialize, Serialize};

pub type FeedId = Snowflake;

pub const FEEDS_PER_GUILD_MAX: usize = 10;
pub const FEED_FAILURES_MAX: u32 = 10;
pub const FEED_POLL_INTERVAL_SECS: i64 = 900;
pub const FEED_URL_MAX_CHARS: usize = 2048;
pub const FEED_ITEMS_PER_POLL: usize = 3;
pub const FEED_TITLE_MAX_CHARS: usize = 256;
pub const FEED_ITEM_TITLE_MAX_CHARS: usize = 256;
pub const FEED_ITEM_SUMMARY_MAX_CHARS: usize = 600;
pub const FEED_EMBED_COLOR: u32 = 0x00f2_6522;
pub const FEED_GITHUB_COLOR: u32 = 0x0024_292f;
pub const FEED_URL_REFUSED_CODE: i32 = 40072;
pub const FEED_LIMIT_CODE: i32 = 40073;
pub const FEED_UNREADABLE_CODE: i32 = 40074;
pub const FEED_AUTHOR_NAME: &str = "Flux";
pub const GITHUB_HOST: &str = "github.com";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FeedKind {
    Rss,
    GithubReleases,
    GithubCommits,
}

impl FeedKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Rss => "rss",
            Self::GithubReleases => "github_releases",
            Self::GithubCommits => "github_commits",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        [Self::Rss, Self::GithubReleases, Self::GithubCommits]
            .into_iter()
            .find(|kind| kind.as_str() == raw)
    }

    pub const fn is_github(self) -> bool {
        matches!(self, Self::GithubReleases | Self::GithubCommits)
    }

    pub const fn color(self) -> u32 {
        if self.is_github() {
            FEED_GITHUB_COLOR
        } else {
            FEED_EMBED_COLOR
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GithubFeed {
    #[default]
    Releases,
    Commits,
}

impl GithubFeed {
    pub const fn kind(self) -> FeedKind {
        match self {
            Self::Releases => FeedKind::GithubReleases,
            Self::Commits => FeedKind::GithubCommits,
        }
    }

    pub const fn suffix(self) -> &'static str {
        match self {
            Self::Releases => "releases.atom",
            Self::Commits => "commits.atom",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChannelFeed {
    pub id: FeedId,
    pub guild_id: GuildId,
    pub channel_id: ChannelId,
    pub kind: FeedKind,
    pub source_url: String,
    pub normalized_url: String,
    pub title: String,
    #[serde(default)]
    pub last_checked_at: Option<i64>,
    #[serde(default)]
    pub last_error: Option<String>,
    pub error_count: u32,
    pub disabled: bool,
    #[serde(default)]
    pub created_by: Option<UserId>,
    pub created_at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateFeedRequest {
    pub channel_id: ChannelId,
    pub url: String,
    #[serde(default)]
    pub github: Option<GithubFeed>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateFeedRequest {
    #[serde(default)]
    pub channel_id: Option<ChannelId>,
    #[serde(default)]
    pub enabled: Option<bool>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FeedCheck {
    pub posted: usize,
    pub not_modified: bool,
}

pub fn github_repository(path: &str) -> Option<(String, String)> {
    let mut segments = path.trim_matches('/').split('/');
    let owner = segments.next()?.trim();
    let repo = segments.next()?.trim().trim_end_matches(".git");
    let valid = |segment: &str| {
        (1..=100).contains(&segment.len())
            && segment
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
            && segment != "."
            && segment != ".."
    };
    (valid(owner) && valid(repo)).then(|| (owner.to_string(), repo.to_string()))
}

pub fn github_feed_url(owner: &str, repo: &str, mode: GithubFeed) -> String {
    format!("https://{GITHUB_HOST}/{owner}/{repo}/{}", mode.suffix())
}

pub fn disabled_after(error_count: u32) -> bool {
    error_count >= FEED_FAILURES_MAX
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn github_repositories_are_read_from_their_path() {
        assert_eq!(
            github_repository("/rust-lang/rust"),
            Some(("rust-lang".into(), "rust".into()))
        );
        assert_eq!(
            github_repository("/owner/repo.git/"),
            Some(("owner".into(), "repo".into()))
        );
        assert_eq!(
            github_repository("/owner/repo/releases"),
            Some(("owner".into(), "repo".into()))
        );
        assert!(github_repository("/owner").is_none());
        assert!(github_repository("/../etc").is_none());
        assert!(github_repository("/ow ner/repo").is_none());
        assert_eq!(
            github_feed_url("owner", "repo", GithubFeed::Commits),
            "https://github.com/owner/repo/commits.atom"
        );
    }

    #[test]
    fn kinds_round_trip_and_failures_disable() {
        for kind in [
            FeedKind::Rss,
            FeedKind::GithubReleases,
            FeedKind::GithubCommits,
        ] {
            assert_eq!(FeedKind::parse(kind.as_str()), Some(kind));
        }
        assert_eq!(GithubFeed::default().kind(), FeedKind::GithubReleases);
        assert!(!disabled_after(FEED_FAILURES_MAX - 1));
        assert!(disabled_after(FEED_FAILURES_MAX));
        assert!(serde_json::from_str::<CreateFeedRequest>(
            r#"{"channel_id":"1","url":"https://a","secret":true}"#
        )
        .is_err());
    }
}
