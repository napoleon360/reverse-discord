use crate::storage::local_fs;
use crate::storage::media::{
    self, Detected, Fit, MediaError, RenderOptions, RenderTargets, StillFormat,
};
use rand::RngCore;
use rcord_proto::embed::{
    is_theme_color, is_youtube_video_id, youtube_watch_url, EmbedKind, EmbedProvider,
    EMBED_DESCRIPTION_MAX_CHARS, EMBED_NAME_MAX_CHARS, EMBED_THUMB_MAX_HEIGHT,
    EMBED_THUMB_MAX_WIDTH, EMBED_TITLE_MAX_CHARS, YOUTUBE_SITE_NAME, YOUTUBE_THEME_COLOR,
};
use reqwest::dns::{Addrs, Name, Resolve, Resolving};
use reqwest::header::{ACCEPT, CONTENT_TYPE, HOST, LOCATION};
use reqwest::{Client, Response, StatusCode, Url};
use serde::Deserialize;
use std::collections::HashMap;
use std::future::Future;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Semaphore;

pub const MAX_REDIRECTS: usize = 3;
pub const FETCH_TIMEOUT: Duration = Duration::from_secs(4);
pub const HTML_MAX_BYTES: usize = 512 * 1024;
pub const THUMB_MAX_BYTES: usize = 4 * 1024 * 1024;
pub const OEMBED_MAX_BYTES: usize = 64 * 1024;
pub const THUMB_SOURCE_MAX_PIXELS: u64 = 16_000_000;
pub const THUMB_STEM_CHARS: usize = 32;
pub const JPEG_SUFFIX: &str = "_jpg";
pub const STAGING_SUFFIX: &str = crate::maintenance::UPLOAD_SUFFIX;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(3);
const RENDER_QUEUE_TIMEOUT: Duration = Duration::from_secs(10);
const USER_AGENT: &str = "Mozilla/5.0 (compatible; rcord-link-preview/1.0)";
const HTML_ACCEPT: &str = "text/html,application/xhtml+xml;q=0.9,image/*;q=0.8";
const IMAGE_ACCEPT: &str = "image/jpeg,image/png,image/webp,image/gif";
const JSON_ACCEPT: &str = "application/json";
const HTTPS_PORT: u16 = 443;
const YOUTUBE_OEMBED: &str = "https://www.youtube.com/oembed";
const YOUTUBE_THUMB_HOST: &str = "https://i.ytimg.com/vi";
const YOUTUBE_PAGE_HOSTS: [&str; 4] = [
    "www.youtube.com",
    "youtube.com",
    "m.youtube.com",
    "music.youtube.com",
];
const YOUTUBE_SHORT_HOST: &str = "youtu.be";
const YOUTUBE_PATH_KINDS: [&str; 3] = ["shorts", "live", "embed"];
const SKIPPED_ELEMENTS: [&str; 3] = ["script", "style", "noscript"];
const LATIN_CHARSETS: [&str; 4] = ["iso-8859-1", "latin1", "windows-1252", "iso-8859-15"];
const ELLIPSIS: char = '…';
const NAMED_ENTITIES: [(&str, char); 24] = [
    ("amp", '&'),
    ("lt", '<'),
    ("gt", '>'),
    ("quot", '"'),
    ("apos", '\''),
    ("nbsp", ' '),
    ("eacute", 'é'),
    ("egrave", 'è'),
    ("ecirc", 'ê'),
    ("agrave", 'à'),
    ("acirc", 'â'),
    ("ccedil", 'ç'),
    ("ugrave", 'ù'),
    ("ocirc", 'ô'),
    ("icirc", 'î'),
    ("laquo", '«'),
    ("raquo", '»'),
    ("lsquo", '‘'),
    ("rsquo", '’'),
    ("ldquo", '“'),
    ("rdquo", '”'),
    ("hellip", '…'),
    ("ndash", '–'),
    ("mdash", '—'),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Refusal {
    #[error("only https addresses are fetched")]
    Scheme,
    #[error("the address carries credentials")]
    Credentials,
    #[error("the address has no host")]
    Host,
    #[error("only the default https port is fetched")]
    Port,
    #[error("the host is not a public address")]
    Forbidden,
    #[error("too many redirections")]
    Redirects,
    #[error("the redirection has no usable target")]
    Location,
    #[error("the response is too large")]
    TooLarge,
    #[error("the site did not answer in time")]
    Timeout,
    #[error("the site answered {0}")]
    Status(u16),
    #[error("the request failed")]
    Transport,
    #[error("the content is not a page or an image")]
    Content,
    #[error("the image could not be stored")]
    Storage,
    #[error("link previews are unavailable")]
    Unavailable,
}

fn is_public_v4(address: Ipv4Addr) -> bool {
    let [a, b, c, _] = address.octets();
    let shared = a == 100 && (64..=127).contains(&b);
    let protocol_assignments = a == 192 && b == 0 && c == 0;
    let documentation = (a == 192 && b == 0 && c == 2)
        || (a == 198 && b == 51 && c == 100)
        || (a == 203 && b == 0 && c == 113);
    let benchmarking = a == 198 && (18..=19).contains(&b);
    let relay_anycast = a == 192 && b == 88 && c == 99;
    !(a == 0
        || address.is_loopback()
        || address.is_private()
        || address.is_link_local()
        || address.is_multicast()
        || address.is_broadcast()
        || a >= 240
        || shared
        || protocol_assignments
        || documentation
        || benchmarking
        || relay_anycast)
}

fn is_public_v6(address: Ipv6Addr) -> bool {
    let segments = address.segments();
    let global_unicast = segments[0] & 0xe000 == 0x2000;
    let teredo = segments[0] == 0x2001 && segments[1] == 0;
    let documentation = segments[0] == 0x2001 && segments[1] == 0x0db8;
    let six_to_four = segments[0] == 0x2002;
    let orchid =
        segments[0] == 0x2001 && (segments[1] & 0xfff0 == 0x0010 || segments[1] & 0xfff0 == 0x0020);
    global_unicast && !(teredo || documentation || six_to_four || orchid)
}

pub fn is_public_address(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(address) => is_public_v4(address),
        IpAddr::V6(address) => is_public_v6(address),
    }
}

pub fn literal_address(host: &str) -> Option<IpAddr> {
    host.strip_prefix('[')
        .and_then(|inner| inner.strip_suffix(']'))
        .unwrap_or(host)
        .parse()
        .ok()
}

#[derive(Clone, Debug, Default)]
pub enum Network {
    #[default]
    Public,
    Pinned(Arc<HashMap<String, SocketAddr>>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Route {
    target: Url,
    host: Option<String>,
}

impl Network {
    pub fn pinned<I, S>(hosts: I) -> Self
    where
        I: IntoIterator<Item = (S, SocketAddr)>,
        S: Into<String>,
    {
        Self::Pinned(Arc::new(
            hosts
                .into_iter()
                .map(|(host, address)| (host.into().to_ascii_lowercase(), address))
                .collect(),
        ))
    }

    pub fn pin(&self, host: &str) -> Option<SocketAddr> {
        match self {
            Self::Public => None,
            Self::Pinned(hosts) => hosts.get(&host.to_ascii_lowercase()).copied(),
        }
    }

    fn route(&self, url: &Url) -> Result<Route, Refusal> {
        if !matches!(url.scheme(), "https" | "http") {
            return Err(Refusal::Scheme);
        }
        if !url.username().is_empty() || url.password().is_some() {
            return Err(Refusal::Credentials);
        }
        let host = url
            .host_str()
            .filter(|host| !host.is_empty())
            .ok_or(Refusal::Host)?;
        if let Some(address) = self.pin(host) {
            let mut target =
                Url::parse(&format!("http://{address}/")).map_err(|_| Refusal::Host)?;
            target.set_path(url.path());
            target.set_query(url.query());
            return Ok(Route {
                target,
                host: Some(host.to_string()),
            });
        }
        if url.scheme() != "https" {
            return Err(Refusal::Scheme);
        }
        if url.port_or_known_default() != Some(HTTPS_PORT) {
            return Err(Refusal::Port);
        }
        if literal_address(host).is_some_and(|address| !is_public_address(address)) {
            return Err(Refusal::Forbidden);
        }
        let mut target = url.clone();
        target.set_fragment(None);
        Ok(Route { target, host: None })
    }
}

struct Guard;

pub async fn public_addresses(host: &str) -> Result<Vec<SocketAddr>, Refusal> {
    let resolved: Vec<SocketAddr> = tokio::net::lookup_host((host, 0))
        .await
        .map_err(|_| Refusal::Transport)?
        .collect();
    if resolved.is_empty()
        || resolved
            .iter()
            .any(|address| !is_public_address(address.ip()))
    {
        return Err(Refusal::Forbidden);
    }
    Ok(resolved)
}

impl Resolve for Guard {
    fn resolve(&self, name: Name) -> Resolving {
        let host = name.as_str().to_string();
        Box::pin(async move {
            let allowed = public_addresses(&host).await?;
            Ok(Box::new(allowed.into_iter()) as Addrs)
        })
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PageMeta {
    pub title: Option<String>,
    pub description: Option<String>,
    pub site_name: Option<String>,
    pub author_name: Option<String>,
    pub image: Option<String>,
    pub video: bool,
    pub theme_color: Option<String>,
}

fn decode_entity(name: &str) -> Option<char> {
    if let Some(numeric) = name.strip_prefix('#') {
        let code = match numeric.strip_prefix(['x', 'X']) {
            Some(hexadecimal) => u32::from_str_radix(hexadecimal, 16).ok()?,
            None => numeric.parse().ok()?,
        };
        return char::from_u32(code).filter(|decoded| *decoded != '\0');
    }
    NAMED_ENTITIES
        .iter()
        .find(|(known, _)| *known == name)
        .map(|(_, decoded)| *decoded)
}

pub fn decode_entities(raw: &str) -> String {
    let mut decoded = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(at) = rest.find('&') {
        decoded.push_str(&rest[..at]);
        let after = &rest[at + 1..];
        let entity = after
            .find(';')
            .filter(|end| *end <= 10)
            .and_then(|end| decode_entity(&after[..end]).map(|character| (character, end)));
        match entity {
            Some((character, end)) => {
                decoded.push(character);
                rest = &after[end + 1..];
            }
            None => {
                decoded.push('&');
                rest = after;
            }
        }
    }
    decoded.push_str(rest);
    decoded
}

pub fn clean_text(raw: &str, max_chars: usize) -> Option<String> {
    let mut cleaned = String::new();
    let mut kept = 0usize;
    let mut truncated = false;
    for word in raw.split(|character: char| character.is_whitespace() || character.is_control()) {
        if word.is_empty() {
            continue;
        }
        let separator = usize::from(!cleaned.is_empty());
        let length = word.chars().count();
        if kept + separator + length > max_chars {
            let room = max_chars.saturating_sub(kept + separator + 1);
            if separator == 1 && room > 0 {
                cleaned.push(' ');
            }
            if room > 0 {
                cleaned.extend(word.chars().take(room));
            }
            truncated = true;
            break;
        }
        if separator == 1 {
            cleaned.push(' ');
        }
        cleaned.push_str(word);
        kept += separator + length;
    }
    if truncated {
        while cleaned.chars().count() >= max_chars {
            cleaned.pop();
        }
        let trimmed = cleaned.trim_end().len();
        cleaned.truncate(trimmed);
        cleaned.push(ELLIPSIS);
    }
    (!cleaned.is_empty()).then_some(cleaned)
}

fn normalized_color(raw: &str) -> Option<String> {
    let value = raw.trim().to_ascii_lowercase();
    if is_theme_color(&value) {
        return Some(value);
    }
    let short = value.strip_prefix('#')?;
    if short.len() == 3 && short.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        let doubled: String = short.chars().flat_map(|digit| [digit, digit]).collect();
        return Some(format!("#{doubled}"));
    }
    None
}

struct Scanner<'a> {
    source: &'a str,
    at: usize,
}

impl<'a> Scanner<'a> {
    fn rest(&self) -> &'a str {
        &self.source[self.at..]
    }

    fn skip_past(&mut self, needle: &str) -> bool {
        match find_ignoring_case(self.rest(), needle) {
            Some(found) => {
                self.at += found + needle.len();
                true
            }
            None => {
                self.at = self.source.len();
                false
            }
        }
    }

    fn name(&mut self) -> String {
        let rest = self.rest();
        let end = rest
            .find(|character: char| {
                !(character.is_ascii_alphanumeric() || matches!(character, ':' | '-' | '_' | '.'))
            })
            .unwrap_or(rest.len());
        self.at += end;
        rest[..end].to_ascii_lowercase()
    }

    fn skip_blank(&mut self) {
        let rest = self.rest();
        let end = rest
            .find(|character: char| !(character.is_whitespace() || character == '/'))
            .unwrap_or(rest.len());
        self.at += end;
    }

    fn value(&mut self) -> String {
        let rest = self.rest();
        let Some(first) = rest.chars().next() else {
            return String::new();
        };
        if first == '"' || first == '\'' {
            let body = &rest[1..];
            let end = body.find(first).unwrap_or(body.len());
            self.at += (1 + end + 1).min(rest.len());
            return decode_entities(&body[..end]);
        }
        let end = rest
            .find(|character: char| character.is_whitespace() || character == '>')
            .unwrap_or(rest.len());
        self.at += end;
        decode_entities(&rest[..end])
    }

    fn attributes(&mut self) -> Vec<(String, String)> {
        let mut attributes = Vec::new();
        loop {
            self.skip_blank();
            let rest = self.rest();
            if rest.is_empty() {
                break;
            }
            if rest.starts_with('>') {
                self.at += 1;
                break;
            }
            let name = self.name();
            if name.is_empty() {
                self.at += rest.chars().next().map_or(1, char::len_utf8);
                continue;
            }
            self.skip_blank();
            let value = if self.rest().starts_with('=') {
                self.at += 1;
                let rest = self.rest();
                let blank = rest
                    .find(|character: char| !character.is_whitespace())
                    .unwrap_or(rest.len());
                self.at += blank;
                self.value()
            } else {
                String::new()
            };
            attributes.push((name, value));
        }
        attributes
    }
}

fn find_ignoring_case(haystack: &str, needle: &str) -> Option<usize> {
    let (haystack, needle) = (haystack.as_bytes(), needle.as_bytes());
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    (0..=haystack.len() - needle.len())
        .find(|start| haystack[*start..*start + needle.len()].eq_ignore_ascii_case(needle))
}

fn attribute<'a>(attributes: &'a [(String, String)], name: &str) -> Option<&'a str> {
    attributes
        .iter()
        .find(|(known, _)| known == name)
        .map(|(_, value)| value.as_str())
}

pub fn parse_meta(html: &str) -> PageMeta {
    let mut tags: HashMap<String, String> = HashMap::new();
    let mut title: Option<String> = None;
    let mut scanner = Scanner {
        source: html,
        at: 0,
    };
    while let Some(open) = scanner.rest().find('<') {
        scanner.at += open + 1;
        if scanner.rest().starts_with("!--") {
            scanner.skip_past("-->");
            continue;
        }
        let name = scanner.name();
        if name == "body" {
            break;
        }
        if name == "meta" {
            let attributes = scanner.attributes();
            let key = attribute(&attributes, "property").or_else(|| attribute(&attributes, "name"));
            if let (Some(key), Some(content)) = (key, attribute(&attributes, "content")) {
                tags.entry(key.trim().to_ascii_lowercase())
                    .or_insert_with(|| content.to_string());
            }
            continue;
        }
        if name == "title" {
            scanner.attributes();
            let rest = scanner.rest();
            let end = find_ignoring_case(rest, "</title").unwrap_or(rest.len());
            if title.is_none() {
                title = Some(decode_entities(&rest[..end]));
            }
            scanner.at += end;
            continue;
        }
        if SKIPPED_ELEMENTS.contains(&name.as_str()) {
            scanner.attributes();
            scanner.skip_past(&format!("</{name}"));
            continue;
        }
        if !name.is_empty() {
            scanner.attributes();
        }
    }
    let first = |keys: &[&str]| {
        keys.iter()
            .find_map(|key| tags.get(*key))
            .map(String::as_str)
    };
    PageMeta {
        title: first(&["og:title", "twitter:title"])
            .or(title.as_deref())
            .and_then(|raw| clean_text(raw, EMBED_TITLE_MAX_CHARS)),
        description: first(&["og:description", "twitter:description", "description"])
            .and_then(|raw| clean_text(raw, EMBED_DESCRIPTION_MAX_CHARS)),
        site_name: first(&["og:site_name"]).and_then(|raw| clean_text(raw, EMBED_NAME_MAX_CHARS)),
        author_name: first(&["author"])
            .filter(|raw| !raw.contains("://"))
            .and_then(|raw| clean_text(raw, EMBED_NAME_MAX_CHARS)),
        image: first(&[
            "og:image:secure_url",
            "og:image",
            "og:image:url",
            "twitter:image",
            "twitter:image:src",
        ])
        .map(str::trim)
        .filter(|raw| !raw.is_empty())
        .map(str::to_string),
        video: first(&["og:video:secure_url", "og:video:url", "og:video"])
            .is_some_and(|raw| !raw.trim().is_empty()),
        theme_color: first(&["theme-color"]).and_then(normalized_color),
    }
}

pub fn youtube_video_id(url: &Url) -> Option<String> {
    let host = url.host_str()?.to_ascii_lowercase();
    let mut segments = url.path_segments()?;
    let first = segments.next().unwrap_or_default();
    let candidate = if host == YOUTUBE_SHORT_HOST {
        first.to_string()
    } else if !YOUTUBE_PAGE_HOSTS.contains(&host.as_str()) {
        return None;
    } else if first == "watch" {
        url.query_pairs()
            .find(|(key, _)| key == "v")
            .map(|(_, value)| value.into_owned())?
    } else if YOUTUBE_PATH_KINDS.contains(&first) {
        segments.next()?.to_string()
    } else {
        return None;
    };
    is_youtube_video_id(&candidate).then_some(candidate)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ImageSource {
    Remote(Url),
    Inline(Vec<u8>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unfurled {
    pub site_name: Option<String>,
    pub author_name: Option<String>,
    pub title: Option<String>,
    pub description: Option<String>,
    pub theme_color: Option<String>,
    pub kind: EmbedKind,
    pub provider: EmbedProvider,
    pub video_id: Option<String>,
    pub image: Option<ImageSource>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RenderedThumb {
    pub name: String,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Deserialize)]
struct OembedVideo {
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    author_name: Option<String>,
}

fn media_type(response: &Response) -> (String, Option<String>) {
    let raw = response
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let mut parts = raw.split(';').map(str::trim);
    let essence = parts.next().unwrap_or_default().to_string();
    let charset = parts
        .find_map(|part| part.strip_prefix("charset="))
        .map(|charset| charset.trim_matches('"').to_string());
    (essence, charset)
}

fn decode_page(bytes: &[u8], charset: Option<&str>) -> String {
    if charset.is_some_and(|charset| LATIN_CHARSETS.contains(&charset)) {
        bytes.iter().map(|byte| char::from(*byte)).collect()
    } else {
        String::from_utf8_lossy(bytes).into_owned()
    }
}

fn site_of(url: &Url) -> Option<String> {
    let host = url.host_str()?;
    clean_text(
        host.strip_prefix("www.").unwrap_or(host),
        EMBED_NAME_MAX_CHARS,
    )
}

fn transport(error: reqwest::Error) -> Refusal {
    let refused = std::error::Error::source(&error)
        .into_iter()
        .flat_map(|first| std::iter::successors(Some(first), |cause| cause.source()))
        .find_map(|cause| cause.downcast_ref::<Refusal>().copied());
    match refused {
        Some(refusal) => refusal,
        None if error.is_timeout() => Refusal::Timeout,
        None => Refusal::Transport,
    }
}

async fn within<T>(
    deadline: Duration,
    work: impl Future<Output = Result<T, Refusal>>,
) -> Result<T, Refusal> {
    tokio::time::timeout(deadline, work)
        .await
        .unwrap_or(Err(Refusal::Timeout))
}

async fn read_capped(
    mut response: Response,
    cap: usize,
    truncate: bool,
) -> Result<Vec<u8>, Refusal> {
    if !truncate
        && response
            .content_length()
            .is_some_and(|length| length > cap as u64)
    {
        return Err(Refusal::TooLarge);
    }
    let mut body: Vec<u8> = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(transport)? {
        let room = cap - body.len();
        if chunk.len() > room {
            if truncate {
                body.extend_from_slice(&chunk[..room]);
                break;
            }
            return Err(Refusal::TooLarge);
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

pub struct Unfurler {
    client: Option<Client>,
    network: Network,
    timeout: Duration,
}

impl Unfurler {
    pub fn new(network: Network) -> Self {
        Self::with_timeout(network, FETCH_TIMEOUT)
    }

    pub fn with_timeout(network: Network, timeout: Duration) -> Self {
        let client = Client::builder()
            .dns_resolver(Arc::new(Guard))
            .redirect(reqwest::redirect::Policy::none())
            .no_proxy()
            .referer(false)
            .https_only(matches!(network, Network::Public))
            .connect_timeout(CONNECT_TIMEOUT.min(timeout))
            .timeout(timeout)
            .pool_max_idle_per_host(0)
            .user_agent(USER_AGENT)
            .build();
        let client = match client {
            Ok(client) => Some(client),
            Err(error) => {
                tracing::warn!(%error, "link previews are disabled: the HTTP client could not be built");
                None
            }
        };
        Self {
            client,
            network,
            timeout,
        }
    }

    async fn fetch(&self, start: &Url, accept: &'static str) -> Result<(Url, Response), Refusal> {
        let client = self.client.as_ref().ok_or(Refusal::Unavailable)?;
        let mut current = start.clone();
        for _ in 0..=MAX_REDIRECTS {
            let route = self.network.route(&current)?;
            let pinned = route.host.is_some();
            let mut request = client.get(route.target).header(ACCEPT, accept);
            if let Some(host) = route.host {
                request = request.header(HOST, host);
            }
            let response = request.send().await.map_err(transport)?;
            let peer_refused = !pinned
                && response
                    .remote_addr()
                    .is_some_and(|peer| !is_public_address(peer.ip()));
            if peer_refused {
                return Err(Refusal::Forbidden);
            }
            let status = response.status();
            let redirected = matches!(
                status,
                StatusCode::MOVED_PERMANENTLY
                    | StatusCode::FOUND
                    | StatusCode::SEE_OTHER
                    | StatusCode::TEMPORARY_REDIRECT
                    | StatusCode::PERMANENT_REDIRECT
            );
            if redirected {
                let location = response
                    .headers()
                    .get(LOCATION)
                    .and_then(|value| value.to_str().ok())
                    .ok_or(Refusal::Location)?;
                current = current.join(location).map_err(|_| Refusal::Location)?;
                continue;
            }
            if !status.is_success() {
                return Err(Refusal::Status(status.as_u16()));
            }
            return Ok((current, response));
        }
        Err(Refusal::Redirects)
    }

    async fn page(&self, url: &Url) -> Result<Unfurled, Refusal> {
        let (landed, response) = self.fetch(url, HTML_ACCEPT).await?;
        let (essence, charset) = media_type(&response);
        if essence.starts_with("image/") {
            let bytes = read_capped(response, THUMB_MAX_BYTES, false).await?;
            return Ok(Unfurled {
                site_name: site_of(&landed),
                author_name: None,
                title: None,
                description: None,
                theme_color: None,
                kind: EmbedKind::Image,
                provider: EmbedProvider::Generic,
                video_id: None,
                image: Some(ImageSource::Inline(bytes)),
            });
        }
        if essence != "text/html" && essence != "application/xhtml+xml" {
            return Err(Refusal::Content);
        }
        let bytes = read_capped(response, HTML_MAX_BYTES, true).await?;
        let meta = parse_meta(&decode_page(&bytes, charset.as_deref()));
        let image = meta
            .image
            .as_deref()
            .and_then(|raw| landed.join(raw).ok())
            .map(ImageSource::Remote);
        Ok(Unfurled {
            site_name: meta.site_name.or_else(|| site_of(&landed)),
            author_name: meta.author_name,
            title: meta.title,
            description: meta.description,
            theme_color: meta.theme_color,
            kind: if meta.video {
                EmbedKind::Video
            } else {
                EmbedKind::Link
            },
            provider: EmbedProvider::Generic,
            video_id: None,
            image,
        })
    }

    async fn youtube(&self, video_id: &str) -> Result<Unfurled, Refusal> {
        let endpoint = Url::parse_with_params(
            YOUTUBE_OEMBED,
            &[
                ("format", "json"),
                ("url", youtube_watch_url(video_id).as_str()),
            ],
        )
        .map_err(|_| Refusal::Host)?;
        let (_, response) = self.fetch(&endpoint, JSON_ACCEPT).await?;
        let bytes = read_capped(response, OEMBED_MAX_BYTES, false).await?;
        let video: OembedVideo = serde_json::from_slice(&bytes).map_err(|_| Refusal::Content)?;
        let thumbnail = Url::parse(&format!("{YOUTUBE_THUMB_HOST}/{video_id}/hqdefault.jpg"))
            .map_err(|_| Refusal::Host)?;
        Ok(Unfurled {
            site_name: Some(YOUTUBE_SITE_NAME.to_string()),
            author_name: video
                .author_name
                .as_deref()
                .and_then(|raw| clean_text(raw, EMBED_NAME_MAX_CHARS)),
            title: video
                .title
                .as_deref()
                .and_then(|raw| clean_text(raw, EMBED_TITLE_MAX_CHARS)),
            description: None,
            theme_color: Some(YOUTUBE_THEME_COLOR.to_string()),
            kind: EmbedKind::Video,
            provider: EmbedProvider::Youtube,
            video_id: Some(video_id.to_string()),
            image: Some(ImageSource::Remote(thumbnail)),
        })
    }

    pub async fn unfurl(&self, url: &Url) -> Result<Unfurled, Refusal> {
        match youtube_video_id(url) {
            Some(video_id) => within(self.timeout, self.youtube(&video_id)).await,
            None => within(self.timeout, self.page(url)).await,
        }
    }

    pub async fn image(&self, source: ImageSource) -> Result<Vec<u8>, Refusal> {
        match source {
            ImageSource::Inline(bytes) => Ok(bytes),
            ImageSource::Remote(url) => {
                within(self.timeout, async {
                    let (_, response) = self.fetch(&url, IMAGE_ACCEPT).await?;
                    read_capped(response, THUMB_MAX_BYTES, false).await
                })
                .await
            }
        }
    }
}

pub fn thumb_content_type(name: &str) -> &'static str {
    if name.ends_with(JPEG_SUFFIX) {
        StillFormat::Jpeg.content_type()
    } else {
        StillFormat::Png.content_type()
    }
}

pub fn is_thumb_name(name: &str) -> bool {
    let stem = name.strip_suffix(JPEG_SUFFIX).unwrap_or(name);
    stem.len() == THUMB_STEM_CHARS
        && stem
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

pub fn source_within_budget(width: u32, height: u32) -> bool {
    let pixels = u64::from(width) * u64::from(height);
    pixels > 0 && pixels <= THUMB_SOURCE_MAX_PIXELS
}

fn source_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()?
        .into_dimensions()
        .ok()
}

fn staging(directory: &Path, stem: &str, label: &str) -> PathBuf {
    let mut token = [0u8; 6];
    rand::thread_rng().fill_bytes(&mut token);
    directory.join(format!(
        "{stem}_{}{label}{STAGING_SUFFIX}",
        hex::encode(token)
    ))
}

pub async fn render_thumbnail(
    directory: &Path,
    stem: &str,
    bytes: Vec<u8>,
    jobs: Arc<Semaphore>,
) -> Result<RenderedThumb, Refusal> {
    let head = &bytes[..bytes.len().min(media::SNIFF_BYTES)];
    let Detected::Image(kind) = media::sniff(head, None) else {
        return Err(Refusal::Content);
    };
    match source_dimensions(&bytes) {
        Some((width, height)) if source_within_budget(width, height) => {}
        Some(_) => return Err(Refusal::TooLarge),
        None => return Err(Refusal::Content),
    }
    local_fs::ensure(directory)
        .await
        .map_err(|_| Refusal::Storage)?;
    let source = staging(directory, stem, "");
    let still = staging(directory, stem, "_s");
    let animation = staging(directory, stem, "_g");
    let outcome = async {
        tokio::fs::write(&source, &bytes)
            .await
            .map_err(|_| Refusal::Storage)?;
        let permit = tokio::time::timeout(RENDER_QUEUE_TIMEOUT, jobs.acquire_owned())
            .await
            .ok()
            .and_then(Result::ok)
            .ok_or(Refusal::Unavailable)?;
        let (from, to, unused) = (source.clone(), still.clone(), animation.clone());
        let rendered = tokio::task::spawn_blocking(move || {
            let _permit = permit;
            media::render(
                kind,
                &from,
                RenderTargets {
                    still: &to,
                    animation: &unused,
                },
                RenderOptions {
                    fit: Fit::Within(EMBED_THUMB_MAX_WIDTH, EMBED_THUMB_MAX_HEIGHT),
                    jpeg_for_opaque: true,
                    keep_animation: false,
                },
            )
        })
        .await
        .map_err(|_| Refusal::Storage)?
        .map_err(|error| match error {
            MediaError::Io(_) => Refusal::Storage,
            MediaError::TooLarge | MediaError::AnimationTooLarge => Refusal::TooLarge,
            MediaError::Unreadable => Refusal::Content,
        })?;
        let name = match rendered.still {
            StillFormat::Jpeg => format!("{stem}{JPEG_SUFFIX}"),
            StillFormat::Png => stem.to_string(),
        };
        tokio::fs::rename(&still, directory.join(&name))
            .await
            .map_err(|_| Refusal::Storage)?;
        Ok(RenderedThumb {
            name,
            width: rendered.width,
            height: rendered.height,
        })
    }
    .await;
    for leftover in [&source, &still, &animation] {
        let _ = local_fs::remove(leftover).await;
    }
    outcome
}

pub const OUTBOUND_TIMEOUT: Duration = Duration::from_secs(8);
pub const FEED_MAX_BYTES: usize = 512 * 1024;
const FEED_ACCEPT: &str =
    "application/atom+xml, application/rss+xml, application/xml;q=0.9, text/xml;q=0.8, */*;q=0.1";
const OUTBOUND_USER_AGENT: &str = "rcord-outbound/1.0";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Conditional {
    NotModified,
    Fresh {
        body: Vec<u8>,
        etag: Option<String>,
        last_modified: Option<String>,
    },
}

pub struct Outbound {
    client: Option<Client>,
    network: Network,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Answer {
    pub status: u16,
    pub body: Vec<u8>,
}

impl Answer {
    pub fn ok(&self) -> bool {
        (200..300).contains(&self.status)
    }
}

fn header_text(response: &Response, name: reqwest::header::HeaderName) -> Option<String> {
    response
        .headers()
        .get(name)
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|value| !value.is_empty() && value.len() <= 256)
        .map(str::to_string)
}

impl Outbound {
    pub fn new(network: Network) -> Self {
        let client = Client::builder()
            .dns_resolver(Arc::new(Guard))
            .redirect(reqwest::redirect::Policy::none())
            .no_proxy()
            .referer(false)
            .https_only(matches!(network, Network::Public))
            .connect_timeout(CONNECT_TIMEOUT)
            .timeout(OUTBOUND_TIMEOUT)
            .pool_max_idle_per_host(0)
            .user_agent(OUTBOUND_USER_AGENT)
            .build();
        let client = match client {
            Ok(client) => Some(client),
            Err(error) => {
                tracing::warn!(%error, "feeds and push are disabled: the HTTP client could not be built");
                None
            }
        };
        Self { client, network }
    }

    pub fn admits(&self, url: &Url) -> Result<(), Refusal> {
        if url.scheme() != "https" {
            return Err(Refusal::Scheme);
        }
        self.network.route(url).map(|_| ())
    }

    pub async fn admits_resolved(&self, url: &Url) -> Result<(), Refusal> {
        self.admits(url)?;
        let host = url.host_str().ok_or(Refusal::Host)?;
        if self.network.pin(host).is_some() {
            return Ok(());
        }
        if literal_address(host).is_some() {
            return Ok(());
        }
        within(CONNECT_TIMEOUT, public_addresses(host))
            .await
            .map(|_| ())
    }

    pub async fn fetch(
        &self,
        start: &Url,
        accept: &str,
        max_bytes: usize,
    ) -> Result<Vec<u8>, Refusal> {
        within(
            OUTBOUND_TIMEOUT,
            self.fetch_capped(start, accept, max_bytes),
        )
        .await
    }

    async fn fetch_capped(
        &self,
        start: &Url,
        accept: &str,
        max_bytes: usize,
    ) -> Result<Vec<u8>, Refusal> {
        let client = self.client.as_ref().ok_or(Refusal::Unavailable)?;
        self.admits(start)?;
        let mut current = start.clone();
        for _ in 0..=MAX_REDIRECTS {
            let route = self.network.route(&current)?;
            let pinned = route.host.is_some();
            let mut request = client.get(route.target).header(ACCEPT, accept);
            if let Some(host) = route.host {
                request = request.header(HOST, host);
            }
            let response = request.send().await.map_err(transport)?;
            let peer_refused = !pinned
                && response
                    .remote_addr()
                    .is_some_and(|peer| !is_public_address(peer.ip()));
            if peer_refused {
                return Err(Refusal::Forbidden);
            }
            let status = response.status();
            if matches!(
                status,
                StatusCode::MOVED_PERMANENTLY
                    | StatusCode::FOUND
                    | StatusCode::SEE_OTHER
                    | StatusCode::TEMPORARY_REDIRECT
                    | StatusCode::PERMANENT_REDIRECT
            ) {
                let location = response
                    .headers()
                    .get(LOCATION)
                    .and_then(|value| value.to_str().ok())
                    .ok_or(Refusal::Location)?;
                current = current.join(location).map_err(|_| Refusal::Location)?;
                if current.scheme() != "https" {
                    return Err(Refusal::Scheme);
                }
                continue;
            }
            if !status.is_success() {
                return Err(Refusal::Status(status.as_u16()));
            }
            return read_capped(response, max_bytes, false).await;
        }
        Err(Refusal::Redirects)
    }

    pub async fn get_feed(
        &self,
        start: &Url,
        etag: Option<&str>,
        last_modified: Option<&str>,
    ) -> Result<Conditional, Refusal> {
        within(
            OUTBOUND_TIMEOUT,
            self.conditional(start, etag, last_modified),
        )
        .await
    }

    async fn conditional(
        &self,
        start: &Url,
        etag: Option<&str>,
        last_modified: Option<&str>,
    ) -> Result<Conditional, Refusal> {
        let client = self.client.as_ref().ok_or(Refusal::Unavailable)?;
        self.admits(start)?;
        let mut current = start.clone();
        for _ in 0..=MAX_REDIRECTS {
            let route = self.network.route(&current)?;
            let pinned = route.host.is_some();
            let mut request = client.get(route.target).header(ACCEPT, FEED_ACCEPT);
            if let Some(host) = route.host {
                request = request.header(HOST, host);
            }
            if let Some(etag) = etag {
                request = request.header(reqwest::header::IF_NONE_MATCH, etag);
            }
            if let Some(last_modified) = last_modified {
                request = request.header(reqwest::header::IF_MODIFIED_SINCE, last_modified);
            }
            let response = request.send().await.map_err(transport)?;
            let peer_refused = !pinned
                && response
                    .remote_addr()
                    .is_some_and(|peer| !is_public_address(peer.ip()));
            if peer_refused {
                return Err(Refusal::Forbidden);
            }
            let status = response.status();
            if status == StatusCode::NOT_MODIFIED {
                return Ok(Conditional::NotModified);
            }
            if matches!(
                status,
                StatusCode::MOVED_PERMANENTLY
                    | StatusCode::FOUND
                    | StatusCode::SEE_OTHER
                    | StatusCode::TEMPORARY_REDIRECT
                    | StatusCode::PERMANENT_REDIRECT
            ) {
                let location = response
                    .headers()
                    .get(LOCATION)
                    .and_then(|value| value.to_str().ok())
                    .ok_or(Refusal::Location)?;
                current = current.join(location).map_err(|_| Refusal::Location)?;
                if current.scheme() != "https" {
                    return Err(Refusal::Scheme);
                }
                continue;
            }
            if !status.is_success() {
                return Err(Refusal::Status(status.as_u16()));
            }
            let etag = header_text(&response, reqwest::header::ETAG);
            let last_modified = header_text(&response, reqwest::header::LAST_MODIFIED);
            let body = read_capped(response, FEED_MAX_BYTES, false).await?;
            return Ok(Conditional::Fresh {
                body,
                etag,
                last_modified,
            });
        }
        Err(Refusal::Redirects)
    }

    pub async fn call(
        &self,
        method: reqwest::Method,
        url: &Url,
        headers: &[(&'static str, String)],
        body: Option<(&'static str, Vec<u8>)>,
        max_bytes: usize,
    ) -> Result<Answer, Refusal> {
        self.call_reading(method, url, headers, body, max_bytes, None)
            .await
            .map(|(answer, _)| answer)
    }

    pub async fn call_reading(
        &self,
        method: reqwest::Method,
        url: &Url,
        headers: &[(&'static str, String)],
        body: Option<(&'static str, Vec<u8>)>,
        max_bytes: usize,
        read: Option<&'static str>,
    ) -> Result<(Answer, Option<String>), Refusal> {
        within(OUTBOUND_TIMEOUT, async {
            let client = self.client.as_ref().ok_or(Refusal::Unavailable)?;
            self.admits(url)?;
            let route = self.network.route(url)?;
            let pinned = route.host.is_some();
            let mut request = client.request(method, route.target);
            if let Some(host) = route.host {
                request = request.header(HOST, host);
            }
            for (name, value) in headers {
                request = request.header(*name, value.as_str());
            }
            if let Some((content_type, bytes)) = body {
                request = request.header(CONTENT_TYPE, content_type).body(bytes);
            }
            let response = request.send().await.map_err(transport)?;
            if !pinned
                && response
                    .remote_addr()
                    .is_some_and(|peer| !is_public_address(peer.ip()))
            {
                return Err(Refusal::Forbidden);
            }
            let status = response.status().as_u16();
            let header = read.and_then(|name| {
                response
                    .headers()
                    .get(name)
                    .and_then(|value| value.to_str().ok())
                    .map(str::trim)
                    .filter(|value| !value.is_empty() && value.len() <= 512)
                    .map(str::to_string)
            });
            let body = read_capped(response, max_bytes, false).await?;
            Ok((Answer { status, body }, header))
        })
        .await
    }

    pub async fn post(
        &self,
        url: &Url,
        headers: &[(&'static str, String)],
        body: Vec<u8>,
    ) -> Result<u16, Refusal> {
        let client = self.client.as_ref().ok_or(Refusal::Unavailable)?;
        self.admits(url)?;
        let route = self.network.route(url)?;
        let pinned = route.host.is_some();
        let mut request = client.post(route.target).body(body);
        if let Some(host) = route.host {
            request = request.header(HOST, host);
        }
        for (name, value) in headers {
            request = request.header(*name, value.as_str());
        }
        let response = within(OUTBOUND_TIMEOUT, async {
            request.send().await.map_err(transport)
        })
        .await?;
        if !pinned
            && response
                .remote_addr()
                .is_some_and(|peer| !is_public_address(peer.ip()))
        {
            return Err(Refusal::Forbidden);
        }
        Ok(response.status().as_u16())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::extract::{Path as RoutePath, State};
    use axum::http::header::{CONTENT_LENGTH, CONTENT_TYPE as TYPE, LOCATION as TARGET};
    use axum::http::{HeaderMap, StatusCode as Code};
    use axum::response::IntoResponse;
    use axum::routing::get;
    use axum::Router;
    use image::{DynamicImage, ImageFormat, Rgb, RgbImage, Rgba, RgbaImage};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use tokio::net::TcpListener;

    fn address(raw: &str) -> IpAddr {
        raw.parse().expect("address")
    }

    fn url(raw: &str) -> Url {
        Url::parse(raw).expect("url")
    }

    fn encoded(picture: &DynamicImage, format: ImageFormat) -> Vec<u8> {
        let mut cursor = std::io::Cursor::new(Vec::new());
        picture
            .write_to(&mut cursor, format)
            .expect("encoded image");
        cursor.into_inner()
    }

    fn photo(width: u32, height: u32) -> DynamicImage {
        DynamicImage::ImageRgb8(RgbImage::from_fn(width, height, |x, y| {
            Rgb([(x % 256) as u8, (y % 256) as u8, 90])
        }))
    }

    fn scratch(label: &str) -> PathBuf {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|elapsed| elapsed.as_nanos())
            .unwrap_or_default();
        std::env::temp_dir().join(format!(
            "rcord-unfurl-{label}-{}-{stamp}",
            std::process::id()
        ))
    }

    #[test]
    fn loopback_private_link_local_and_shared_addresses_are_refused() {
        for refused in [
            "127.0.0.1",
            "127.255.255.254",
            "10.0.0.1",
            "172.16.0.1",
            "172.31.255.255",
            "192.168.1.1",
            "169.254.169.254",
            "100.64.0.1",
            "100.127.255.255",
            "0.0.0.0",
            "0.1.2.3",
            "224.0.0.1",
            "239.255.255.250",
            "240.0.0.1",
            "255.255.255.255",
            "192.0.0.8",
            "192.0.2.10",
            "198.51.100.7",
            "203.0.113.9",
            "198.18.0.1",
            "192.88.99.1",
            "::1",
            "::",
            "fc00::1",
            "fd7a:115c:a1e0::1",
            "fe80::1",
            "fec0::1",
            "ff02::1",
            "::ffff:127.0.0.1",
            "::ffff:10.0.0.1",
            "::ffff:8.8.8.8",
            "::7f00:1",
            "64:ff9b::7f00:1",
            "2002:7f00:1::1",
            "2001:0:4136:e378:8000:63bf:3fff:fdd2",
            "2001:db8::1",
            "100::1",
        ] {
            assert!(!is_public_address(address(refused)), "{refused}");
        }
        for allowed in [
            "8.8.8.8",
            "1.1.1.1",
            "172.32.0.1",
            "172.15.255.255",
            "100.63.255.255",
            "100.128.0.1",
            "169.253.0.1",
            "192.167.1.1",
            "2606:4700:4700::1111",
            "2a00:1450:4007:80e::200e",
        ] {
            assert!(is_public_address(address(allowed)), "{allowed}");
        }
    }

    #[test]
    fn only_https_addresses_of_public_hosts_on_the_default_port_are_routed() {
        let public = Network::Public;
        let open = public
            .route(&url("https://example.org/a?b=1#frag"))
            .expect("public page");
        assert_eq!(open.target.as_str(), "https://example.org/a?b=1");
        assert_eq!(open.host, None);
        assert!(public.route(&url("https://example.org:443/")).is_ok());
        assert!(public.route(&url("https://8.8.8.8/")).is_ok());
        for (refused, reason) in [
            ("http://example.org/", Refusal::Scheme),
            ("ftp://example.org/", Refusal::Scheme),
            ("file:///etc/passwd", Refusal::Scheme),
            ("https://user:secret@example.org/", Refusal::Credentials),
            ("https://user@example.org/", Refusal::Credentials),
            ("https://example.org:8443/", Refusal::Port),
            ("https://example.org:80/", Refusal::Port),
            ("https://127.0.0.1/", Refusal::Forbidden),
            ("https://10.0.0.1/", Refusal::Forbidden),
            (
                "https://169.254.169.254/latest/meta-data/",
                Refusal::Forbidden,
            ),
            ("https://192.168.1.1/", Refusal::Forbidden),
            ("https://100.64.0.1/", Refusal::Forbidden),
            ("https://[::1]/", Refusal::Forbidden),
            ("https://[fc00::1]/", Refusal::Forbidden),
            ("https://[fe80::1]/", Refusal::Forbidden),
            ("https://[::ffff:10.0.0.1]/", Refusal::Forbidden),
            ("https://2130706433/", Refusal::Forbidden),
            ("https://0x7f.0.0.1/", Refusal::Forbidden),
            ("https://0177.0.0.1/", Refusal::Forbidden),
            ("https://127.1/", Refusal::Forbidden),
        ] {
            assert_eq!(public.route(&url(refused)), Err(reason), "{refused}");
        }
        let fake: SocketAddr = "127.0.0.1:4010".parse().expect("socket address");
        let pinned = Network::pinned([("Fixture.Test", fake)]);
        let routed = pinned
            .route(&url("https://fixture.test/page?x=1#frag"))
            .expect("pinned host");
        assert_eq!(routed.target.as_str(), "http://127.0.0.1:4010/page?x=1");
        assert_eq!(routed.host.as_deref(), Some("fixture.test"));
        assert!(pinned.route(&url("http://fixture.test/")).is_ok());
        assert_eq!(
            pinned.route(&url("http://example.org/")),
            Err(Refusal::Scheme)
        );
        assert_eq!(
            pinned.route(&url("https://10.0.0.1/")),
            Err(Refusal::Forbidden)
        );
        assert_eq!(
            pinned.route(&url("http://127.0.0.1:4010/")),
            Err(Refusal::Scheme)
        );
    }

    #[tokio::test]
    async fn names_that_resolve_to_this_machine_are_refused_before_any_connection() {
        assert_eq!(public_addresses("localhost").await, Err(Refusal::Forbidden));
        let unfurler = Unfurler::new(Network::Public);
        assert_eq!(
            unfurler.unfurl(&url("https://localhost/")).await,
            Err(Refusal::Forbidden)
        );
        assert_eq!(
            unfurler.unfurl(&url("https://127.0.0.1/")).await,
            Err(Refusal::Forbidden)
        );
        assert_eq!(
            unfurler.unfurl(&url("http://example.org/")).await,
            Err(Refusal::Scheme)
        );
    }

    #[test]
    fn open_graph_tags_titles_and_theme_colors_are_extracted() {
        let page = r##"<!doctype html>
            <html lang="fr"><head>
            <!-- <meta property="og:title" content="Commentaire ignoré"> -->
            <script>var decoy = '<meta property="og:title" content="Script ignoré">';</script>
            <style>.x > .y { content: "<title>faux</title>" }</style>
            <title>
               Titre   de la page &amp; plus
            </title>
            <META PROPERTY="og:title" CONTENT="L&#39;article &quot;phare&quot; &eacute;t&#xE9;">
            <meta content='Résumé   sur
               deux lignes &lt;b&gt;' property='og:description'>
            <meta property=og:site_name content=Exemple>
            <meta name="twitter:title" content="Titre Twitter">
            <meta property="og:image" content="/media/vignette.png?w=1200&amp;h=630">
            <meta property="og:video" content="https://example.org/video.mp4">
            <meta name="theme-color" content="#1A2B3C">
            <meta name="author" content="Ada Lovelace">
            <meta property="og:title" content="Doublon ignoré">
            </head><body>
            <meta property="og:description" content="Dans le corps, ignoré">
            </body></html>"##;
        let meta = parse_meta(page);
        assert_eq!(meta.title.as_deref(), Some("L'article \"phare\" été"));
        assert_eq!(
            meta.description.as_deref(),
            Some("Résumé sur deux lignes <b>")
        );
        assert_eq!(meta.site_name.as_deref(), Some("Exemple"));
        assert_eq!(meta.author_name.as_deref(), Some("Ada Lovelace"));
        assert_eq!(
            meta.image.as_deref(),
            Some("/media/vignette.png?w=1200&h=630")
        );
        assert!(meta.video);
        assert_eq!(meta.theme_color.as_deref(), Some("#1a2b3c"));

        let plain = parse_meta("<html><head><title>Seulement un titre</title></head></html>");
        assert_eq!(plain.title.as_deref(), Some("Seulement un titre"));
        assert_eq!(plain.description, None);
        assert_eq!(plain.image, None);
        assert!(!plain.video);
        let named = parse_meta(
            "<meta name=\"description\" content=\"Description classique\"><meta name=\"theme-color\" content=\"#abc\"><meta name=\"author\" content=\"https://example.org/ada\">",
        );
        assert_eq!(named.description.as_deref(), Some("Description classique"));
        assert_eq!(named.theme_color.as_deref(), Some("#aabbcc"));
        assert_eq!(named.author_name, None);
        for refused in ["red", "#12345", "#gggggg", "rgb(1,2,3)", "#ff0000;x"] {
            let tag = format!("<meta name=\"theme-color\" content=\"{refused}\">");
            assert_eq!(parse_meta(&tag).theme_color, None, "{refused}");
        }
        assert_eq!(parse_meta(""), PageMeta::default());
        assert_eq!(parse_meta("<<<>>><meta"), PageMeta::default());
        assert_eq!(
            parse_meta("<title>jamais fermé").title.as_deref(),
            Some("jamais fermé")
        );
        assert_eq!(
            parse_meta("<meta property=\"og:title\" content=\"sans fin")
                .title
                .as_deref(),
            Some("sans fin")
        );
    }

    #[test]
    fn texts_are_decoded_collapsed_and_cut_cleanly() {
        assert_eq!(
            decode_entities("a &amp; b &#233; &#xe9; &bogus; &"),
            "a & b é é &bogus; &"
        );
        assert_eq!(
            decode_entities("&#0;&#x110000;&#99999999999;"),
            "&#0;&#x110000;&#99999999999;"
        );
        assert_eq!(clean_text("  \n\t ", 10), None);
        assert_eq!(
            clean_text("un\u{0}deux\u{7}trois", 20).as_deref(),
            Some("un deux trois")
        );
        assert_eq!(
            clean_text("exactement dix", 14).as_deref(),
            Some("exactement dix")
        );
        let cut = clean_text("un deux trois quatre cinq", 12).expect("cut");
        assert_eq!(cut, "un deux tro…");
        assert_eq!(cut.chars().count(), 12);
        let long = clean_text(&"é".repeat(600), EMBED_DESCRIPTION_MAX_CHARS).expect("long");
        assert_eq!(long.chars().count(), EMBED_DESCRIPTION_MAX_CHARS);
        assert!(long.ends_with(ELLIPSIS));
        assert_eq!(
            decode_page(&[0x63, 0x61, 0x66, 0xE9], Some("iso-8859-1")),
            "café"
        );
        assert_eq!(decode_page("café".as_bytes(), None), "café");
        assert_eq!(decode_page(&[0x63, 0xFF], Some("utf-8")), "c\u{FFFD}");
    }

    #[test]
    fn youtube_addresses_give_a_validated_video_identifier() {
        for known in [
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
            "https://youtube.com/watch?v=dQw4w9WgXcQ&t=42s",
            "https://www.youtube.com/watch?feature=share&v=dQw4w9WgXcQ",
            "https://m.youtube.com/watch?v=dQw4w9WgXcQ",
            "https://music.youtube.com/watch?v=dQw4w9WgXcQ&list=RD",
            "https://youtu.be/dQw4w9WgXcQ",
            "https://youtu.be/dQw4w9WgXcQ?si=abcdef",
            "https://www.youtube.com/shorts/dQw4w9WgXcQ",
            "https://www.youtube.com/live/dQw4w9WgXcQ?feature=share",
            "https://www.youtube.com/embed/dQw4w9WgXcQ",
            "https://WWW.YOUTUBE.COM/watch?v=dQw4w9WgXcQ",
        ] {
            assert_eq!(
                youtube_video_id(&url(known)).as_deref(),
                Some("dQw4w9WgXcQ"),
                "{known}"
            );
        }
        for unknown in [
            "https://www.youtube.com/",
            "https://www.youtube.com/watch",
            "https://www.youtube.com/watch?v=short",
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ%2F..",
            "https://www.youtube.com/watch?v=dQw4w9WgXcQextra",
            "https://www.youtube.com/channel/dQw4w9WgXcQ",
            "https://www.youtube.com/shorts/",
            "https://youtu.be/",
            "https://youtu.be/too-long-identifier",
            "https://youtube.example.org/watch?v=dQw4w9WgXcQ",
            "https://www.youtube.com.evil.example/watch?v=dQw4w9WgXcQ",
            "https://notyoutu.be/dQw4w9WgXcQ",
        ] {
            assert_eq!(youtube_video_id(&url(unknown)), None, "{unknown}");
        }
    }

    #[derive(Clone)]
    struct Fixture {
        hits: Arc<AtomicUsize>,
        port: u16,
    }

    async fn hop(
        State(fixture): State<Fixture>,
        RoutePath(step): RoutePath<u32>,
    ) -> impl IntoResponse {
        fixture.hits.fetch_add(1, Ordering::SeqCst);
        let target = if step == 0 {
            "/page".to_string()
        } else {
            format!("/hop/{}", step - 1)
        };
        (Code::FOUND, [(TARGET, target)])
    }

    async fn away(RoutePath(kind): RoutePath<String>) -> impl IntoResponse {
        let target = match kind.as_str() {
            "private" => "https://10.0.0.1/admin",
            "metadata" => "http://169.254.169.254/latest/meta-data/",
            "loopback" => "https://127.0.0.1/",
            "local-name" => "https://localhost/",
            "mapped" => "https://[::ffff:192.168.1.1]/",
            "port" => "https://example.org:8443/",
            "credentials" => "https://admin:admin@example.org/",
            "other-pinned" => "https://second.test/page",
            _ => "",
        };
        let mut headers = HeaderMap::new();
        if !target.is_empty() {
            headers.insert(TARGET, target.parse().expect("location"));
        }
        (Code::MOVED_PERMANENTLY, headers)
    }

    async fn article(State(fixture): State<Fixture>) -> impl IntoResponse {
        fixture.hits.fetch_add(1, Ordering::SeqCst);
        (
            [(TYPE, "text/html; charset=utf-8")],
            format!(
                "<html><head><title>Article</title><meta property=\"og:title\" content=\"Un article\"><meta property=\"og:image\" content=\"/thumb.png\"><meta name=\"theme-color\" content=\"#123456\"></head><body>port {}</body></html>",
                fixture.port
            ),
        )
    }

    async fn heavy_page() -> impl IntoResponse {
        let filler = "x".repeat(HTML_MAX_BYTES + 4096);
        (
            [(TYPE, "text/html")],
            format!("<html><head><title>Page lourde</title><!-- {filler} --><meta property=\"og:description\" content=\"trop loin\"></head></html>"),
        )
    }

    async fn heavy_image() -> impl IntoResponse {
        ([(TYPE, "image/png")], vec![0u8; THUMB_MAX_BYTES + 1])
    }

    async fn lying_image() -> impl IntoResponse {
        let body = axum::body::Body::from_stream(futures_util::stream::iter(
            (0..(THUMB_MAX_BYTES / 65_536) + 2)
                .map(|_| Ok::<_, std::io::Error>(axum::body::Bytes::from(vec![7u8; 65_536]))),
        ));
        ([(TYPE, "image/png")], body)
    }

    async fn thumb() -> impl IntoResponse {
        (
            [(TYPE, "image/png")],
            encoded(&photo(1_600, 900), ImageFormat::Png),
        )
    }

    async fn document() -> impl IntoResponse {
        ([(TYPE, "application/pdf")], "%PDF-1.7")
    }

    async fn stalled() -> impl IntoResponse {
        tokio::time::sleep(Duration::from_secs(30)).await;
        "late"
    }

    async fn missing() -> impl IntoResponse {
        (Code::NOT_FOUND, [(CONTENT_LENGTH, "0")])
    }

    async fn fixture() -> (Unfurler, Fixture) {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("ephemeral port");
        let address = listener.local_addr().expect("local address");
        let fixture = Fixture {
            hits: Arc::new(AtomicUsize::new(0)),
            port: address.port(),
        };
        let app = Router::new()
            .route("/hop/{step}", get(hop))
            .route("/away/{kind}", get(away))
            .route("/page", get(article))
            .route("/heavy", get(heavy_page))
            .route("/heavy.png", get(heavy_image))
            .route("/stream.png", get(lying_image))
            .route("/thumb.png", get(thumb))
            .route("/file.pdf", get(document))
            .route("/stalled", get(stalled))
            .route("/missing", get(missing))
            .with_state(fixture.clone());
        tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });
        let network = Network::pinned([("first.test", address), ("second.test", address)]);
        (
            Unfurler::with_timeout(network, Duration::from_secs(2)),
            fixture,
        )
    }

    #[tokio::test]
    async fn redirections_are_bounded_and_checked_one_by_one() {
        let (unfurler, fixture) = fixture().await;
        let direct = unfurler
            .unfurl(&url("https://first.test/page"))
            .await
            .expect("page");
        assert_eq!(direct.title.as_deref(), Some("Un article"));
        assert_eq!(direct.theme_color.as_deref(), Some("#123456"));
        assert_eq!(direct.site_name.as_deref(), Some("first.test"));
        assert_eq!(direct.kind, EmbedKind::Link);
        assert_eq!(
            direct.image,
            Some(ImageSource::Remote(url("https://first.test/thumb.png")))
        );
        assert_eq!(fixture.hits.swap(0, Ordering::SeqCst), 1);

        let three = unfurler
            .unfurl(&url("https://first.test/hop/2"))
            .await
            .expect("three redirections");
        assert_eq!(three.title.as_deref(), Some("Un article"));
        assert_eq!(fixture.hits.swap(0, Ordering::SeqCst), 4);
        assert_eq!(
            unfurler.unfurl(&url("https://first.test/hop/3")).await,
            Err(Refusal::Redirects)
        );
        assert_eq!(
            fixture.hits.swap(0, Ordering::SeqCst),
            4,
            "the fifth request is never sent"
        );
        let crossed = unfurler
            .unfurl(&url("https://first.test/away/other-pinned"))
            .await
            .expect("redirection to another allowed host");
        assert_eq!(crossed.site_name.as_deref(), Some("second.test"));
        fixture.hits.store(0, Ordering::SeqCst);

        for (kind, reason) in [
            ("private", Refusal::Forbidden),
            ("metadata", Refusal::Scheme),
            ("loopback", Refusal::Forbidden),
            ("local-name", Refusal::Forbidden),
            ("mapped", Refusal::Forbidden),
            ("port", Refusal::Port),
            ("credentials", Refusal::Credentials),
            ("nowhere", Refusal::Location),
        ] {
            assert_eq!(
                unfurler
                    .unfurl(&url(&format!("https://first.test/away/{kind}")))
                    .await,
                Err(reason),
                "{kind}"
            );
        }
        assert_eq!(
            fixture.hits.load(Ordering::SeqCst),
            0,
            "no refused redirection reaches a page"
        );
    }

    #[tokio::test]
    async fn responses_are_bounded_in_size_time_and_type() {
        let (unfurler, _) = fixture().await;
        let heavy = unfurler
            .unfurl(&url("https://first.test/heavy"))
            .await
            .expect("truncated page");
        assert_eq!(heavy.title.as_deref(), Some("Page lourde"));
        assert_eq!(
            heavy.description, None,
            "what lies beyond the first 512 KiB is never read"
        );
        assert_eq!(
            unfurler.unfurl(&url("https://first.test/heavy.png")).await,
            Err(Refusal::TooLarge)
        );
        assert_eq!(
            unfurler
                .image(ImageSource::Remote(url("https://first.test/heavy.png")))
                .await,
            Err(Refusal::TooLarge)
        );
        assert_eq!(
            unfurler
                .image(ImageSource::Remote(url("https://first.test/stream.png")))
                .await,
            Err(Refusal::TooLarge)
        );
        assert_eq!(
            unfurler.unfurl(&url("https://first.test/file.pdf")).await,
            Err(Refusal::Content)
        );
        assert_eq!(
            unfurler.unfurl(&url("https://first.test/missing")).await,
            Err(Refusal::Status(404))
        );
        let started = std::time::Instant::now();
        assert_eq!(
            unfurler.unfurl(&url("https://first.test/stalled")).await,
            Err(Refusal::Timeout)
        );
        assert!(started.elapsed() < Duration::from_secs(4));
        assert_eq!(FETCH_TIMEOUT, Duration::from_secs(4));
        let inline = unfurler
            .image(ImageSource::Inline(vec![1, 2, 3]))
            .await
            .expect("inline bytes");
        assert_eq!(inline, [1, 2, 3]);
    }

    #[tokio::test]
    async fn thumbnails_are_fetched_reencoded_and_bounded() {
        let (unfurler, _) = fixture().await;
        let directory = scratch("thumbs");
        let jobs = Arc::new(Semaphore::new(1));
        let stem = "0123456789abcdef0123456789abcdef";
        let bytes = unfurler
            .image(ImageSource::Remote(url("https://first.test/thumb.png")))
            .await
            .expect("remote image");
        let rendered = render_thumbnail(&directory, stem, bytes, Arc::clone(&jobs))
            .await
            .expect("thumbnail");
        assert_eq!(rendered.name, format!("{stem}{JPEG_SUFFIX}"));
        assert_eq!((rendered.width, rendered.height), (800, 450));
        assert!(is_thumb_name(&rendered.name));
        assert_eq!(thumb_content_type(&rendered.name), "image/jpeg");
        let stored = std::fs::read(directory.join(&rendered.name)).expect("stored thumbnail");
        assert_eq!(&stored[..3], [0xFF, 0xD8, 0xFF]);
        let reloaded = image::load_from_memory(&stored).expect("decodable thumbnail");
        assert_eq!((reloaded.width(), reloaded.height()), (800, 450));

        let logo = DynamicImage::ImageRgba8(RgbaImage::from_fn(120, 60, |x, _| {
            Rgba([200, 40, 40, if x < 60 { 0 } else { 255 }])
        }));
        let transparent = render_thumbnail(
            &directory,
            "fedcba9876543210fedcba9876543210",
            encoded(&logo, ImageFormat::Png),
            Arc::clone(&jobs),
        )
        .await
        .expect("transparent thumbnail");
        assert_eq!(transparent.name, "fedcba9876543210fedcba9876543210");
        assert_eq!((transparent.width, transparent.height), (120, 60));
        assert_eq!(thumb_content_type(&transparent.name), "image/png");

        let tall = render_thumbnail(
            &directory,
            "00000000000000000000000000000001",
            encoded(&photo(300, 900), ImageFormat::Jpeg),
            Arc::clone(&jobs),
        )
        .await
        .expect("tall thumbnail");
        assert_eq!((tall.width, tall.height), (150, 450));

        for (label, refused) in [
            ("html", b"<html><body>pas une image</body></html>".to_vec()),
            (
                "svg",
                b"<svg xmlns=\"http://www.w3.org/2000/svg\"></svg>".to_vec(),
            ),
            ("empty", Vec::new()),
        ] {
            assert_eq!(
                render_thumbnail(
                    &directory,
                    "00000000000000000000000000000002",
                    refused,
                    Arc::clone(&jobs)
                )
                .await,
                Err(Refusal::Content),
                "{label}"
            );
        }
        let mut broken = encoded(&photo(64, 64), ImageFormat::Png);
        broken.truncate(40);
        assert_eq!(
            render_thumbnail(
                &directory,
                "00000000000000000000000000000003",
                broken,
                Arc::clone(&jobs)
            )
            .await,
            Err(Refusal::Content)
        );
        let left: Vec<String> = std::fs::read_dir(&directory)
            .expect("directory")
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(left.len(), 3, "{left:?}");
        assert!(left.iter().all(|name| is_thumb_name(name)));
        assert!(source_within_budget(3_840, 2_160));
        assert!(source_within_budget(4_000, 4_000));
        assert!(!source_within_budget(5_000, 4_000));
        assert!(!source_within_budget(16_384, 16_384));
        assert!(!source_within_budget(0, 600));
        assert_eq!(
            source_dimensions(&encoded(&photo(321, 123), ImageFormat::Png)),
            Some((321, 123))
        );
        assert_eq!(source_dimensions(b"pas une image"), None);
        assert!(!is_thumb_name("0123456789abcdef0123456789abcdef_upload"));
        assert!(!is_thumb_name("0123456789ABCDEF0123456789ABCDEF"));
        assert!(!is_thumb_name("../0123456789abcdef0123456789abcd"));
        assert!(!is_thumb_name("0123456789abcdef"));
        std::fs::remove_dir_all(&directory).expect("cleanup");
    }
}
