use crate::api::messages::post_as_feed;
use crate::state::AppState;
use crate::storage::unfurl::{clean_text, decode_entities, Conditional, Refusal};
use quick_xml::events::Event;
use quick_xml::Reader;
use rcord_db::repos::automations::{self, Identity};
use rcord_db::repos::{channels, feeds};
use rcord_proto::application::bot_username;
use rcord_proto::automation::AUTOMATION_AUTHOR_NAME;
use rcord_proto::feed::{
    github_feed_url, github_repository, ChannelFeed, FeedCheck, FeedId, FeedKind, GithubFeed,
    FEED_AUTHOR_NAME, FEED_FAILURES_MAX, FEED_ITEMS_PER_POLL, FEED_ITEM_SUMMARY_MAX_CHARS,
    FEED_ITEM_TITLE_MAX_CHARS, FEED_POLL_INTERVAL_SECS, FEED_TITLE_MAX_CHARS, FEED_URL_MAX_CHARS,
    GITHUB_HOST,
};
use rcord_proto::interaction::{AppMessage, EmbedFooter, RichEmbed};
use rcord_proto::rest::ChannelType;
use reqwest::Url;
use std::time::Duration;

pub const FEED_SWEEP_EVERY: Duration = Duration::from_secs(60);
const FEEDS_PER_SWEEP: u32 = 5;
const ITEMS_MAX: usize = 50;
const NODES_MAX: usize = 20_000;
const DEPTH_MAX: usize = 48;
const NODE_TEXT_MAX_BYTES: usize = 32 * 1024;
const ID_MAX_CHARS: usize = 1024;
const FOOTER_PREFIX: &str = "FLUX";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FeedItem {
    pub id: String,
    pub title: Option<String>,
    pub link: Option<String>,
    pub summary: Option<String>,
    pub author: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ParsedFeed {
    pub title: Option<String>,
    pub items: Vec<FeedItem>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParseIssue {
    Malformed,
    Entities,
    TooLarge,
    NotAFeed,
}

impl ParseIssue {
    pub const fn reason(self) -> &'static str {
        match self {
            Self::Malformed => "the feed is not well-formed XML",
            Self::Entities => "the feed declares XML entities, which are refused",
            Self::TooLarge => "the feed holds too many elements",
            Self::NotAFeed => "the document is neither RSS nor Atom",
        }
    }
}

#[derive(Default)]
struct Node {
    name: String,
    attributes: Vec<(String, String)>,
    text: String,
    children: Vec<Node>,
}

impl Node {
    fn child(&self, name: &str) -> Option<&Node> {
        self.children.iter().find(|child| child.name == name)
    }

    fn children_named<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Node> + 'a {
        self.children.iter().filter(move |child| child.name == name)
    }

    fn attribute(&self, name: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    fn text_of(&self, name: &str) -> Option<&str> {
        self.child(name)
            .map(|child| child.text.trim())
            .filter(|text| !text.is_empty())
    }
}

fn local(raw: &str) -> String {
    raw.to_string()
}

fn push_text(node: &mut Node, text: &str) {
    let room = NODE_TEXT_MAX_BYTES.saturating_sub(node.text.len());
    if room == 0 {
        return;
    }
    let mut end = text.len().min(room);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    node.text.push_str(&text[..end]);
}

fn predefined(name: &str) -> Option<char> {
    match name {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        _ => None,
    }
}

fn opened(start: &quick_xml::events::BytesStart<'_>) -> Node {
    let attributes = start
        .attributes()
        .filter_map(Result::ok)
        .filter_map(|attribute| {
            let key = local(attribute.key.local_name().as_ref());
            let value = attribute
                .normalized_value(quick_xml::XmlVersion::Implicit1_0)
                .ok()?
                .into_owned();
            Some((key, value))
        })
        .take(16)
        .collect();
    Node {
        name: local(start.local_name().as_ref()),
        attributes,
        ..Node::default()
    }
}

fn tree(bytes: &[u8]) -> Result<Node, ParseIssue> {
    let text = String::from_utf8_lossy(bytes);
    let mut reader = Reader::from_str(&text);
    let mut stack: Vec<Node> = Vec::new();
    let mut root: Option<Node> = None;
    let mut nodes = 0usize;
    loop {
        let event = reader.read_event().map_err(|_| ParseIssue::Malformed)?;
        match event {
            Event::Eof => break,
            Event::DocType(doctype) => {
                let declared = doctype.into_inner();
                if declared.contains("ENTITY") || declared.contains('[') {
                    return Err(ParseIssue::Entities);
                }
            }
            Event::Start(start) => {
                nodes += 1;
                if nodes > NODES_MAX || stack.len() >= DEPTH_MAX {
                    return Err(ParseIssue::TooLarge);
                }
                stack.push(opened(&start));
            }
            Event::Empty(start) => {
                nodes += 1;
                if nodes > NODES_MAX {
                    return Err(ParseIssue::TooLarge);
                }
                let node = opened(&start);
                match stack.last_mut() {
                    Some(parent) => parent.children.push(node),
                    None => root = Some(node),
                }
            }
            Event::End(_) => {
                let node = stack.pop().ok_or(ParseIssue::Malformed)?;
                match stack.last_mut() {
                    Some(parent) => parent.children.push(node),
                    None => root = Some(node),
                }
            }
            Event::Text(content) => {
                if let Some(node) = stack.last_mut() {
                    push_text(node, &content.xml10_content());
                }
            }
            Event::CData(content) => {
                if let Some(node) = stack.last_mut() {
                    push_text(node, &content.into_inner());
                }
            }
            Event::GeneralRef(reference) => {
                if let Some(node) = stack.last_mut() {
                    let resolved = match reference.resolve_char_ref() {
                        Ok(Some(character)) => Some(character),
                        _ => predefined(&reference.into_inner()),
                    };
                    if let Some(character) = resolved {
                        push_text(node, character.encode_utf8(&mut [0; 4]));
                    }
                }
            }
            _ => {}
        }
    }
    if !stack.is_empty() {
        return Err(ParseIssue::Malformed);
    }
    root.ok_or(ParseIssue::NotAFeed)
}

fn strip_tags(html: &str) -> String {
    let mut plain = String::with_capacity(html.len());
    let mut inside = false;
    for character in html.chars() {
        match character {
            '<' => {
                inside = true;
                plain.push(' ');
            }
            '>' if inside => inside = false,
            _ if !inside => plain.push(character),
            _ => {}
        }
    }
    plain
}

pub fn plain_text(raw: &str, max_chars: usize) -> Option<String> {
    let decoded = decode_entities(&strip_tags(raw));
    clean_text(&strip_tags(&decoded), max_chars)
}

fn bounded_id(raw: &str) -> String {
    raw.trim().chars().take(ID_MAX_CHARS).collect()
}

fn item_of(node: &Node, atom: bool) -> Option<FeedItem> {
    let link = if atom {
        node.children_named("link")
            .find(|link| matches!(link.attribute("rel"), None | Some("alternate")))
            .or_else(|| node.child("link"))
            .and_then(|link| link.attribute("href"))
            .map(str::trim)
            .filter(|href| !href.is_empty())
            .map(str::to_string)
    } else {
        node.text_of("link").map(str::to_string)
    };
    let title = node
        .text_of("title")
        .and_then(|title| plain_text(title, FEED_ITEM_TITLE_MAX_CHARS));
    let summary = node
        .text_of("summary")
        .or_else(|| node.text_of("description"))
        .or_else(|| node.text_of("content"))
        .or_else(|| node.text_of("encoded"))
        .and_then(|summary| plain_text(summary, FEED_ITEM_SUMMARY_MAX_CHARS));
    let author = if atom {
        node.child("author")
            .and_then(|author| author.text_of("name"))
    } else {
        node.text_of("author").or_else(|| node.text_of("creator"))
    }
    .and_then(|author| plain_text(author, 80));
    let id = node
        .text_of(if atom { "id" } else { "guid" })
        .map(bounded_id)
        .or_else(|| link.as_deref().map(bounded_id))
        .or_else(|| title.clone())
        .filter(|id| !id.is_empty())?;
    Some(FeedItem {
        id,
        title,
        link,
        summary,
        author,
    })
}

pub fn parse_feed(bytes: &[u8]) -> Result<ParsedFeed, ParseIssue> {
    let root = tree(bytes)?;
    let (title, entries, atom): (Option<&str>, Vec<&Node>, bool) = match root.name.as_str() {
        "rss" => {
            let channel = root.child("channel").ok_or(ParseIssue::NotAFeed)?;
            (
                channel.text_of("title"),
                channel.children_named("item").collect(),
                false,
            )
        }
        "RDF" => (
            root.child("channel")
                .and_then(|channel| channel.text_of("title")),
            root.children_named("item").collect(),
            false,
        ),
        "feed" => (
            root.text_of("title"),
            root.children_named("entry").collect(),
            true,
        ),
        _ => return Err(ParseIssue::NotAFeed),
    };
    Ok(ParsedFeed {
        title: title.and_then(|title| plain_text(title, FEED_TITLE_MAX_CHARS)),
        items: entries
            .into_iter()
            .filter_map(|entry| item_of(entry, atom))
            .take(ITEMS_MAX)
            .collect(),
    })
}

pub fn fresh_items<'a>(items: &'a [FeedItem], last_item_id: Option<&str>) -> Vec<&'a FeedItem> {
    let Some(last) = last_item_id else {
        return Vec::new();
    };
    let newer = items
        .iter()
        .position(|item| item.id == last)
        .unwrap_or(items.len());
    let mut fresh: Vec<&FeedItem> = items[..newer].iter().take(FEED_ITEMS_PER_POLL).collect();
    fresh.reverse();
    fresh
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UrlIssue {
    TooLong,
    Invalid,
    Refused(Refusal),
}

impl UrlIssue {
    pub fn reason(&self) -> String {
        match self {
            Self::TooLong => format!("the address holds at most {FEED_URL_MAX_CHARS} characters"),
            Self::Invalid => "the address is not a valid URL".into(),
            Self::Refused(refusal) => format!("the address is refused: {refusal}"),
        }
    }
}

pub fn normalized_feed_url(
    raw: &str,
    github: Option<GithubFeed>,
) -> Result<(FeedKind, Url), UrlIssue> {
    let trimmed = raw.trim();
    if trimmed.chars().count() > FEED_URL_MAX_CHARS {
        return Err(UrlIssue::TooLong);
    }
    let mut url = Url::parse(trimmed).map_err(|_| UrlIssue::Invalid)?;
    if url.scheme() != "https" {
        return Err(UrlIssue::Refused(Refusal::Scheme));
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(UrlIssue::Refused(Refusal::Credentials));
    }
    url.set_fragment(None);
    let host = url.host_str().unwrap_or_default().to_ascii_lowercase();
    let github_host = host == GITHUB_HOST || host == "www.github.com";
    let atom_path = url.path().ends_with(".atom");
    if github_host && !atom_path {
        let (owner, repo) = github_repository(url.path()).ok_or(UrlIssue::Invalid)?;
        let mode = github.unwrap_or_default();
        let target =
            Url::parse(&github_feed_url(&owner, &repo, mode)).map_err(|_| UrlIssue::Invalid)?;
        return Ok((mode.kind(), target));
    }
    if github_host {
        let kind = if url.path().ends_with("/commits.atom") {
            FeedKind::GithubCommits
        } else {
            FeedKind::GithubReleases
        };
        return Ok((kind, url));
    }
    Ok((FeedKind::Rss, url))
}

fn https_link(raw: Option<&str>) -> Option<String> {
    let url = Url::parse(raw?.trim()).ok()?;
    (url.scheme() == "https" && url.as_str().len() <= 2048).then(|| url.to_string())
}

pub fn embed_of(feed: &ChannelFeed, item: &FeedItem) -> RichEmbed {
    let source = if feed.title.is_empty() {
        Url::parse(&feed.normalized_url)
            .ok()
            .and_then(|url| url.host_str().map(str::to_string))
            .unwrap_or_else(|| FEED_AUTHOR_NAME.to_string())
    } else {
        feed.title.clone()
    };
    let footer = match &item.author {
        Some(author) => format!("{FOOTER_PREFIX} · {source} · {author}"),
        None => format!("{FOOTER_PREFIX} · {source}"),
    };
    RichEmbed {
        title: Some(
            item.title
                .clone()
                .unwrap_or_else(|| "Nouvel article".to_string()),
        ),
        description: item.summary.clone(),
        url: https_link(item.link.as_deref()),
        color: Some(feed.kind.color()),
        fields: Vec::new(),
        footer: Some(EmbedFooter {
            text: footer.chars().take(200).collect(),
            icon_url: None,
        }),
        ..RichEmbed::default()
    }
}

fn author_name(feed: &ChannelFeed) -> String {
    let name = if feed.title.is_empty() {
        FEED_AUTHOR_NAME.to_string()
    } else {
        feed.title.clone()
    };
    name.chars().take(80).collect()
}

async fn identity(
    state: &AppState,
    feed: &ChannelFeed,
) -> Result<rcord_proto::ids::UserId, String> {
    let candidate = state.next_id().await;
    let username = bot_username(AUTOMATION_AUTHOR_NAME, candidate.as_u64());
    automations::ensure_identity(
        &state.db.pool,
        feed.guild_id,
        Identity {
            user_id: candidate,
            username: &username,
            display_name: AUTOMATION_AUTHOR_NAME,
        },
    )
    .await
    .map_err(|error| error.to_string())
}

async fn publish(
    state: &AppState,
    feed: &ChannelFeed,
    item: &FeedItem,
) -> Result<Result<(), String>, String> {
    let channel = channels::get(&state.db.pool, feed.channel_id)
        .await
        .map_err(|error| error.to_string())?
        .filter(|channel| channel.guild_id == feed.guild_id && channel.kind == ChannelType::Text)
        .ok_or_else(|| "the target channel no longer exists".to_string())?;
    let author = identity(state, feed).await?;
    let app = AppMessage {
        feed_id: Some(feed.id),
        author_name: Some(author_name(feed)),
        embeds: vec![embed_of(feed, item)],
        ..AppMessage::default()
    };
    Ok(post_as_feed(state, &channel, author, app)
        .await
        .map(|_| ())
        .map_err(|error| error.to_string()))
}

fn now_secs() -> i64 {
    i64::try_from(AppState::now_secs()).unwrap_or(i64::MAX)
}

pub async fn check(state: &AppState, feed_id: FeedId) -> Result<FeedCheck, String> {
    let pool = &state.db.pool;
    let poll = feeds::poll_state(pool, feed_id)
        .await
        .map_err(|error| error.to_string())?
        .ok_or_else(|| "unknown feed".to_string())?;
    let now = now_secs();
    let outcome = fetch_and_publish(state, &poll).await;
    match outcome {
        Ok((check, success)) => {
            feeds::record_success(
                pool,
                feed_id,
                &feeds::Success {
                    title: success.title.as_deref(),
                    last_item_id: success.last_item_id.as_deref(),
                    etag: success.etag.as_deref(),
                    last_modified: success.last_modified.as_deref(),
                    now,
                },
            )
            .await
            .map_err(|error| error.to_string())?;
            Ok(check)
        }
        Err(reason) => {
            let failures = feeds::record_failure(pool, feed_id, &reason, now)
                .await
                .map_err(|error| error.to_string())?;
            if failures >= FEED_FAILURES_MAX {
                tracing::warn!(feed = %feed_id, %reason, "feed disabled after repeated failures");
            }
            Err(reason)
        }
    }
}

#[derive(Default)]
struct Seen {
    title: Option<String>,
    last_item_id: Option<String>,
    etag: Option<String>,
    last_modified: Option<String>,
}

async fn fetch_and_publish(
    state: &AppState,
    poll: &feeds::PollState,
) -> Result<(FeedCheck, Seen), String> {
    let url = Url::parse(&poll.feed.normalized_url).map_err(|_| "invalid stored address")?;
    let fetched = state
        .outbound
        .get_feed(&url, poll.etag.as_deref(), poll.last_modified.as_deref())
        .await
        .map_err(|refusal| refusal.to_string())?;
    let Conditional::Fresh {
        body,
        etag,
        last_modified,
    } = fetched
    else {
        return Ok((
            FeedCheck {
                posted: 0,
                not_modified: true,
            },
            Seen::default(),
        ));
    };
    let parsed = parse_feed(&body).map_err(|issue| issue.reason().to_string())?;
    let mut feed = poll.feed.clone();
    if let Some(title) = &parsed.title {
        feed.title = title.clone();
    }
    let mut posted = 0;
    for item in fresh_items(&parsed.items, poll.last_item_id.as_deref()) {
        match publish(state, &feed, item).await? {
            Ok(()) => posted += 1,
            Err(reason) => {
                tracing::info!(feed = %feed.id, item = %item.id, %reason, "a feed item was refused and skipped");
            }
        }
        feeds::advance(&state.db.pool, feed.id, &item.id)
            .await
            .map_err(|error| error.to_string())?;
    }
    let newest = parsed.items.first().map(|item| item.id.clone());
    Ok((
        FeedCheck {
            posted,
            not_modified: false,
        },
        Seen {
            title: parsed.title,
            last_item_id: newest,
            etag,
            last_modified,
        },
    ))
}

pub struct FirstLook {
    pub title: String,
    pub newest: Option<String>,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
}

pub async fn first_look(state: &AppState, url: &Url) -> Result<FirstLook, String> {
    state
        .outbound
        .admits_resolved(url)
        .await
        .map_err(|refusal| refusal.to_string())?;
    let fetched = state
        .outbound
        .get_feed(url, None, None)
        .await
        .map_err(|refusal| refusal.to_string())?;
    let Conditional::Fresh {
        body,
        etag,
        last_modified,
    } = fetched
    else {
        return Err("the site answered 304 without a cache".into());
    };
    let parsed = parse_feed(&body).map_err(|issue| issue.reason().to_string())?;
    Ok(FirstLook {
        title: parsed.title.unwrap_or_default(),
        newest: Some(
            parsed
                .items
                .first()
                .map(|item| item.id.clone())
                .unwrap_or_default(),
        ),
        etag,
        last_modified,
    })
}

pub async fn run(state: AppState) {
    let mut ticker = tokio::time::interval(FEED_SWEEP_EVERY);
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        ticker.tick().await;
        sweep(&state).await;
    }
}

pub async fn sweep(state: &AppState) {
    let cutoff = now_secs().saturating_sub(FEED_POLL_INTERVAL_SECS);
    let due = match feeds::due(&state.db.pool, cutoff, FEEDS_PER_SWEEP).await {
        Ok(due) => due,
        Err(error) => {
            tracing::warn!(%error, "due feeds could not be listed");
            return;
        }
    };
    for feed_id in due {
        if let Err(reason) = check(state, feed_id).await {
            tracing::info!(feed = %feed_id, %reason, "feed check failed");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RSS: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<rss version="2.0" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:content="http://purl.org/rss/1.0/modules/content/">
  <channel>
    <title>Blog &amp; Co</title>
    <item>
      <title>Second &#233;pisode</title>
      <link>https://blog.example/2</link>
      <guid isPermaLink="false">post-2</guid>
      <description><![CDATA[<p>Hello <b>world</b> &amp; friends</p>]]></description>
      <dc:creator>Alice</dc:creator>
    </item>
    <item>
      <title>Premier</title>
      <link>https://blog.example/1</link>
      <guid>post-1</guid>
      <description>&lt;p&gt;Escaped &amp;eacute;t&amp;eacute;&lt;/p&gt;</description>
    </item>
  </channel>
</rss>"#;

    const ATOM: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<feed xmlns="http://www.w3.org/2005/Atom">
  <title>Release notes from rcord</title>
  <entry>
    <id>tag:github.com,2008:Repository/1/v1.2.0</id>
    <title>v1.2.0</title>
    <link rel="alternate" type="text/html" href="https://github.com/o/r/releases/tag/v1.2.0"/>
    <content type="html">&lt;h1&gt;Nouveautés&lt;/h1&gt;</content>
    <author><name>octocat</name><uri>https://github.com/octocat</uri></author>
  </entry>
</feed>"#;

    #[test]
    fn rss_and_atom_items_are_read_with_their_text_cleaned() {
        let rss = parse_feed(RSS.as_bytes()).expect("rss");
        assert_eq!(rss.title.as_deref(), Some("Blog & Co"));
        assert_eq!(rss.items.len(), 2);
        assert_eq!(rss.items[0].id, "post-2");
        assert_eq!(rss.items[0].title.as_deref(), Some("Second épisode"));
        assert_eq!(
            rss.items[0].summary.as_deref(),
            Some("Hello world & friends")
        );
        assert_eq!(rss.items[0].author.as_deref(), Some("Alice"));
        assert_eq!(rss.items[1].summary.as_deref(), Some("Escaped été"));
        let atom = parse_feed(ATOM.as_bytes()).expect("atom");
        assert_eq!(atom.items[0].title.as_deref(), Some("v1.2.0"));
        assert_eq!(
            atom.items[0].link.as_deref(),
            Some("https://github.com/o/r/releases/tag/v1.2.0")
        );
        assert_eq!(atom.items[0].summary.as_deref(), Some("Nouveautés"));
        assert_eq!(atom.items[0].author.as_deref(), Some("octocat"));
    }

    #[test]
    fn entity_declarations_and_broken_documents_are_refused() {
        let xxe = r#"<?xml version="1.0"?>
<!DOCTYPE rss [<!ENTITY xxe SYSTEM "file:///etc/passwd">]>
<rss><channel><title>&xxe;</title></channel></rss>"#;
        assert_eq!(parse_feed(xxe.as_bytes()), Err(ParseIssue::Entities));
        let laughs = r#"<!DOCTYPE lolz [<!ENTITY lol "lol"><!ENTITY lol2 "&lol;&lol;">]><rss/>"#;
        assert_eq!(parse_feed(laughs.as_bytes()), Err(ParseIssue::Entities));
        let undeclared = "<rss><channel><title>a &unknown; b</title></channel></rss>";
        assert_eq!(
            parse_feed(undeclared.as_bytes())
                .expect("unknown entities are dropped")
                .title
                .as_deref(),
            Some("a b")
        );
        assert_eq!(
            parse_feed(b"<html><body/></html>"),
            Err(ParseIssue::NotAFeed)
        );
        assert_eq!(parse_feed(b"<rss><channel>"), Err(ParseIssue::Malformed));
        let deep = format!("<rss>{}</rss>", "<a>".repeat(60) + &"</a>".repeat(60));
        assert_eq!(parse_feed(deep.as_bytes()), Err(ParseIssue::TooLarge));
    }

    #[test]
    fn only_items_newer_than_the_last_one_are_posted_oldest_first() {
        let item = |id: &str| FeedItem {
            id: id.into(),
            ..FeedItem::default()
        };
        let items = vec![item("d"), item("c"), item("b"), item("a")];
        assert!(fresh_items(&items, None).is_empty());
        let fresh: Vec<&str> = fresh_items(&items, Some("b"))
            .iter()
            .map(|item| item.id.as_str())
            .collect();
        assert_eq!(fresh, ["c", "d"]);
        assert!(fresh_items(&items, Some("d")).is_empty());
        let seeded_empty: Vec<&str> = fresh_items(&items, Some(""))
            .iter()
            .map(|item| item.id.as_str())
            .collect();
        assert_eq!(
            seeded_empty,
            ["b", "c", "d"],
            "a feed added while empty posts its first items"
        );
        let unknown: Vec<&str> = fresh_items(&items, Some("zz"))
            .iter()
            .map(|item| item.id.as_str())
            .collect();
        assert_eq!(unknown, ["b", "c", "d"]);
    }

    #[test]
    fn github_repositories_become_their_official_atom_feeds() {
        let (kind, url) =
            normalized_feed_url("https://github.com/rust-lang/rust", None).expect("github");
        assert_eq!(kind, FeedKind::GithubReleases);
        assert_eq!(
            url.as_str(),
            "https://github.com/rust-lang/rust/releases.atom"
        );
        let (kind, url) = normalized_feed_url(
            "https://github.com/rust-lang/rust/tree/master#readme",
            Some(GithubFeed::Commits),
        )
        .expect("commits");
        assert_eq!(kind, FeedKind::GithubCommits);
        assert_eq!(
            url.as_str(),
            "https://github.com/rust-lang/rust/commits.atom"
        );
        assert_eq!(
            normalized_feed_url("https://blog.example/feed.xml", None)
                .expect("rss")
                .0,
            FeedKind::Rss
        );
        assert_eq!(
            normalized_feed_url("http://127.0.0.1/feed", None),
            Err(UrlIssue::Refused(Refusal::Scheme))
        );
        assert_eq!(
            normalized_feed_url("https://user:pw@blog.example/feed", None),
            Err(UrlIssue::Refused(Refusal::Credentials))
        );
        assert_eq!(
            normalized_feed_url("https://github.com/only-owner", None),
            Err(UrlIssue::Invalid)
        );
        assert_eq!(
            normalized_feed_url(&format!("https://a.example/{}", "x".repeat(2100)), None),
            Err(UrlIssue::TooLong)
        );
    }

    #[test]
    fn items_become_flux_embeds_with_https_links_only() {
        let feed = ChannelFeed {
            id: rcord_proto::ids::Snowflake::from_u64(1),
            guild_id: rcord_proto::ids::Snowflake::from_u64(2),
            channel_id: rcord_proto::ids::Snowflake::from_u64(3),
            kind: FeedKind::Rss,
            source_url: "https://blog.example/feed".into(),
            normalized_url: "https://blog.example/feed".into(),
            title: "Blog".into(),
            last_checked_at: None,
            last_error: None,
            error_count: 0,
            disabled: false,
            created_by: None,
            created_at: 0,
        };
        let embed = embed_of(
            &feed,
            &FeedItem {
                id: "1".into(),
                title: Some("Titre".into()),
                link: Some("javascript:alert(1)".into()),
                summary: Some("Résumé".into()),
                author: Some("Alice".into()),
            },
        );
        assert!(embed.url.is_none());
        assert_eq!(embed.footer.expect("footer").text, "FLUX · Blog · Alice");
        assert!(
            rcord_proto::interaction::embeds_problem(std::slice::from_ref(&embed_of(
                &feed,
                &FeedItem {
                    id: "2".into(),
                    title: None,
                    link: Some("https://blog.example/2".into()),
                    summary: None,
                    author: None,
                }
            )))
            .is_none()
        );
    }
}
