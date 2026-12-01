use crate::storage::unfurl::{Outbound, Refusal};
use rcord_proto::chat::clean_gif_title;
use rcord_proto::voice::{constant_time_eq, hmac_sha256};
use reqwest::Url;
use serde_json::Value;

pub const PROVIDER_VAR: &str = "RCORD_GIF_PROVIDER";
pub const API_KEY_VAR: &str = "RCORD_GIF_API_KEY";
pub const GIPHY: &str = "giphy";
pub const JSON: &str = "json";
pub const JSON_URL_VAR: &str = "RCORD_GIF_JSON_URL";
pub const JSON_MEDIA_HOSTS_VAR: &str = "RCORD_GIF_JSON_MEDIA_HOSTS";
pub const JSON_MEDIA_HOSTS_MAX: usize = 8;
pub const GIPHY_SEARCH: &str = "https://api.giphy.com/v1/gifs/search";
pub const GIPHY_MEDIA_SUFFIX: &str = ".giphy.com";
pub const SEARCH_MAX_BYTES: usize = 1024 * 1024;
pub const MEDIA_MAX_BYTES: usize = 8 * 1024 * 1024;
const MEDIA_CONTEXT: &[u8] = b"rcord.gif.media.v1";
const SIGNATURE_BYTES: usize = 16;
const JSON_ACCEPT: &str = "application/json";
const GIF_ACCEPT: &str = "image/gif";
const ANIMATION_ACCEPT: &str = "image/gif, image/webp";
const GIF_TYPE: &str = "image/gif";
const WEBP_TYPE: &str = "image/webp";
const URL_MAX_BYTES: usize = 512;

#[derive(Clone, Debug, PartialEq, Eq)]
struct JsonSource {
    endpoint: Url,
    label: String,
    media_hosts: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub struct GifProvider {
    giphy_key: Option<String>,
    json: Option<JsonSource>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProviderGif {
    pub id: String,
    pub title: String,
    pub url: String,
    pub preview: String,
    pub width: u32,
    pub height: u32,
}

impl GifProvider {
    pub fn disabled() -> Self {
        Self::default()
    }

    pub fn giphy(api_key: impl Into<String>) -> Self {
        let key = api_key.into();
        Self {
            giphy_key: (!key.trim().is_empty()).then(|| key.trim().to_string()),
            json: None,
        }
    }

    pub fn json(endpoint: &str, media_hosts: &str) -> anyhow::Result<Self> {
        let endpoint = Url::parse(endpoint.trim())
            .map_err(|_| anyhow::anyhow!("{JSON_URL_VAR} must be an https:// address"))?;
        let host = endpoint
            .host_str()
            .filter(|_| endpoint.scheme() == "https")
            .filter(|_| endpoint.username().is_empty() && endpoint.password().is_none())
            .filter(|_| endpoint.fragment().is_none())
            .ok_or_else(|| {
                anyhow::anyhow!(
                    "{JSON_URL_VAR} must be an https:// address without credentials or fragment"
                )
            })?
            .to_ascii_lowercase();
        let mut hosts = vec![host.clone()];
        for entry in media_hosts
            .split(',')
            .map(str::trim)
            .filter(|entry| !entry.is_empty())
        {
            let entry = entry.to_ascii_lowercase();
            let valid = entry.len() <= 253
                && entry.contains('.')
                && entry
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-'));
            if !valid {
                anyhow::bail!("{JSON_MEDIA_HOSTS_VAR} lists host names such as media.example.org");
            }
            if !hosts.contains(&entry) {
                hosts.push(entry);
            }
        }
        if hosts.len() > JSON_MEDIA_HOSTS_MAX {
            anyhow::bail!("{JSON_MEDIA_HOSTS_VAR} lists at most {JSON_MEDIA_HOSTS_MAX} hosts");
        }
        Ok(Self {
            giphy_key: None,
            json: Some(JsonSource {
                endpoint,
                label: host,
                media_hosts: hosts,
            }),
        })
    }

    pub fn from_env() -> anyhow::Result<Self> {
        let read = |name: &str| std::env::var(name).unwrap_or_default();
        Self::configure(
            &read(PROVIDER_VAR),
            &read(API_KEY_VAR),
            &read(JSON_URL_VAR),
            &read(JSON_MEDIA_HOSTS_VAR),
        )
    }

    pub fn configure(
        provider: &str,
        api_key: &str,
        json_url: &str,
        json_media_hosts: &str,
    ) -> anyhow::Result<Self> {
        let provider = provider.trim();
        if provider.eq_ignore_ascii_case(GIPHY) {
            Ok(Self::giphy(api_key))
        } else if provider.eq_ignore_ascii_case(JSON) {
            Self::json(json_url, json_media_hosts)
        } else if provider.is_empty() {
            Ok(Self::disabled())
        } else {
            anyhow::bail!("{PROVIDER_VAR} accepts giphy or json")
        }
    }

    pub fn name(&self) -> Option<&str> {
        match (&self.giphy_key, &self.json) {
            (Some(_), _) => Some(GIPHY),
            (None, Some(source)) => Some(source.label.as_str()),
            (None, None) => None,
        }
    }

    pub fn accepts(&self, url: &str) -> bool {
        match (&self.giphy_key, &self.json) {
            (Some(_), _) => is_provider_media(url),
            (None, Some(source)) => {
                media_host(url).is_some_and(|host| source.media_hosts.contains(&host))
            }
            (None, None) => false,
        }
    }

    pub async fn search(
        &self,
        outbound: &Outbound,
        query: &str,
        limit: usize,
    ) -> Result<Vec<ProviderGif>, Refusal> {
        if let Some(source) = &self.json {
            let mut url = source.endpoint.clone();
            url.query_pairs_mut()
                .append_pair("q", query)
                .append_pair("limit", &limit.to_string());
            let body = outbound.fetch(&url, JSON_ACCEPT, SEARCH_MAX_BYTES).await?;
            let parsed: Value = serde_json::from_slice(&body).map_err(|_| Refusal::Transport)?;
            return Ok(parse_json_source(&parsed, |media| self.accepts(media))
                .into_iter()
                .take(limit)
                .collect());
        }
        let Some(key) = &self.giphy_key else {
            return Ok(Vec::new());
        };
        let mut url = Url::parse(GIPHY_SEARCH).map_err(|_| Refusal::Host)?;
        url.query_pairs_mut()
            .append_pair("api_key", key)
            .append_pair("q", query)
            .append_pair("limit", &limit.to_string())
            .append_pair("rating", "pg-13");
        let body = outbound.fetch(&url, JSON_ACCEPT, SEARCH_MAX_BYTES).await?;
        let parsed: Value = serde_json::from_slice(&body).map_err(|_| Refusal::Transport)?;
        Ok(parse_giphy(&parsed).into_iter().take(limit).collect())
    }

    pub async fn media(
        &self,
        outbound: &Outbound,
        url: &str,
    ) -> Result<(Vec<u8>, &'static str), Refusal> {
        if !self.accepts(url) {
            return Err(Refusal::Forbidden);
        }
        let parsed = Url::parse(url).map_err(|_| Refusal::Host)?;
        let accept = if self.json.is_some() {
            ANIMATION_ACCEPT
        } else {
            GIF_ACCEPT
        };
        let bytes = outbound.fetch(&parsed, accept, MEDIA_MAX_BYTES).await?;
        match animation_type(&bytes) {
            Some(GIF_TYPE) => Ok((bytes, GIF_TYPE)),
            Some(kind) if self.json.is_some() => Ok((bytes, kind)),
            _ => Err(Refusal::Transport),
        }
    }
}

fn dimension(value: Option<&Value>) -> Option<u32> {
    match value? {
        Value::String(text) => text.trim().parse().ok(),
        Value::Number(number) => number.as_u64().and_then(|n| u32::try_from(n).ok()),
        _ => None,
    }
    .filter(|edge| (1..=4096).contains(edge))
}

fn rendition(images: &Value, name: &str) -> Option<(String, u32, u32)> {
    let entry = images.get(name)?;
    let url = entry.get("url")?.as_str()?;
    if !is_provider_media(url) {
        return None;
    }
    Some((
        url.to_string(),
        dimension(entry.get("width"))?,
        dimension(entry.get("height"))?,
    ))
}

pub fn parse_giphy(body: &Value) -> Vec<ProviderGif> {
    let Some(data) = body.get("data").and_then(Value::as_array) else {
        return Vec::new();
    };
    data.iter()
        .filter_map(|entry| {
            let id = entry.get("id")?.as_str()?;
            if id.is_empty()
                || id.len() > 64
                || !id.bytes().all(|byte| byte.is_ascii_alphanumeric())
            {
                return None;
            }
            let images = entry.get("images")?;
            let (url, width, height) = rendition(images, "original")?;
            let preview = rendition(images, "fixed_width")
                .map(|(preview, _, _)| preview)
                .unwrap_or_else(|| url.clone());
            Some(ProviderGif {
                id: id.to_string(),
                title: clean_gif_title(entry.get("title").and_then(Value::as_str).unwrap_or("")),
                url,
                preview,
                width,
                height,
            })
        })
        .collect()
}

pub fn animation_type(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some(GIF_TYPE)
    } else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some(WEBP_TYPE)
    } else {
        None
    }
}

fn media_host(url: &str) -> Option<String> {
    if url.len() > URL_MAX_BYTES {
        return None;
    }
    let parsed = Url::parse(url).ok()?;
    (parsed.scheme() == "https"
        && parsed.port().is_none()
        && parsed.username().is_empty()
        && parsed.password().is_none())
    .then(|| parsed.host_str().map(str::to_ascii_lowercase))
    .flatten()
}

fn safe_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

pub fn parse_json_source(body: &Value, accepts: impl Fn(&str) -> bool) -> Vec<ProviderGif> {
    let Some(results) = body.get("results").and_then(Value::as_array) else {
        return Vec::new();
    };
    results
        .iter()
        .filter_map(|entry| {
            let id = entry.get("id")?.as_str()?;
            let url = entry.get("url")?.as_str()?;
            if !safe_id(id) || !accepts(url) {
                return None;
            }
            let preview = entry
                .get("preview_url")
                .and_then(Value::as_str)
                .filter(|preview| accepts(preview))
                .unwrap_or(url);
            Some(ProviderGif {
                id: id.to_string(),
                title: clean_gif_title(entry.get("title").and_then(Value::as_str).unwrap_or("")),
                url: url.to_string(),
                preview: preview.to_string(),
                width: dimension(entry.get("width"))?,
                height: dimension(entry.get("height"))?,
            })
        })
        .collect()
}

pub fn is_provider_media(url: &str) -> bool {
    if url.len() > URL_MAX_BYTES {
        return false;
    }
    let Ok(parsed) = Url::parse(url) else {
        return false;
    };
    parsed.scheme() == "https"
        && parsed.port().is_none()
        && parsed.username().is_empty()
        && parsed.password().is_none()
        && parsed
            .host_str()
            .is_some_and(|host| host.ends_with(GIPHY_MEDIA_SUFFIX) && !host.starts_with('.'))
}

fn mac(secret: &str, url: &str) -> Vec<u8> {
    hmac_sha256(secret.as_bytes(), &[MEDIA_CONTEXT, &[0], url.as_bytes()])[..SIGNATURE_BYTES]
        .to_vec()
}

pub fn media_token(secret: &str, url: &str) -> String {
    format!(
        "{}.{}",
        hex::encode(url.as_bytes()),
        hex::encode(mac(secret, url))
    )
}

pub fn media_path(secret: &str, url: &str) -> String {
    format!("/api/v1/gifs/media/{}", media_token(secret, url))
}

pub fn media_url(secret: &str, token: &str, accepts: impl Fn(&str) -> bool) -> Option<String> {
    if secret.is_empty() || token.len() > URL_MAX_BYTES * 2 + 40 {
        return None;
    }
    let (encoded, signature) = token.split_once('.')?;
    let url = String::from_utf8(hex::decode(encoded).ok()?).ok()?;
    let presented = hex::decode(signature).ok()?;
    (constant_time_eq(&presented, &mac(secret, &url)) && accepts(&url)).then_some(url)
}

pub fn media_digest(url: &str) -> String {
    hex::encode(&hmac_sha256(b"rcord.gif.favorite.v1", &[url.as_bytes()])[..8])
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn giphy_results_keep_only_provider_media_with_sizes() {
        let body = json!({
            "data": [
                {
                    "id": "abc123",
                    "title": "  Chat   qui danse GIF ",
                    "images": {
                        "original": { "url": "https://media0.giphy.com/media/abc123/giphy.gif", "width": "480", "height": "270" },
                        "fixed_width": { "url": "https://media0.giphy.com/media/abc123/200w.gif", "width": 200, "height": 113 }
                    }
                },
                {
                    "id": "evil",
                    "images": { "original": { "url": "https://evil.example/x.gif", "width": "1", "height": "1" } }
                },
                {
                    "id": "nosize",
                    "images": { "original": { "url": "https://i.giphy.com/x.gif" } }
                },
                { "id": "../x", "images": {} }
            ]
        });
        let parsed = parse_giphy(&body);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].id, "abc123");
        assert_eq!(parsed[0].title, "Chat qui danse GIF");
        assert_eq!(
            parsed[0].preview,
            "https://media0.giphy.com/media/abc123/200w.gif"
        );
        assert_eq!((parsed[0].width, parsed[0].height), (480, 270));
        assert!(parse_giphy(&json!({ "meta": {} })).is_empty());
    }

    #[test]
    fn media_tokens_are_signed_and_bound_to_provider_hosts() {
        let url = "https://media2.giphy.com/media/abc123/giphy.gif";
        let token = media_token("secret", url);
        assert_eq!(
            media_url("secret", &token, is_provider_media).as_deref(),
            Some(url)
        );
        assert_eq!(media_url("other", &token, is_provider_media), None);
        assert_eq!(media_url("", &token, is_provider_media), None);
        let forged = media_token("secret", "https://evil.example/x.gif");
        assert_eq!(media_url("secret", &forged, is_provider_media), None);
        assert!(media_path("secret", url).starts_with("/api/v1/gifs/media/"));
        assert!(!is_provider_media("http://media.giphy.com/x.gif"));
        assert!(!is_provider_media("https://giphy.com.evil.example/x.gif"));
        assert!(!is_provider_media("https://media.giphy.com:8443/x.gif"));
        assert_eq!(media_digest(url).len(), 16);
        assert_ne!(
            media_digest(url),
            media_digest("https://media.giphy.com/b.gif")
        );
    }

    #[test]
    fn the_provider_is_off_without_a_key() {
        assert_eq!(GifProvider::disabled().name(), None);
        assert_eq!(GifProvider::giphy("  ").name(), None);
        assert_eq!(GifProvider::giphy("key").name(), Some(GIPHY));
        for blank in ["", "  "] {
            let provider = GifProvider::configure(blank, "", "", "").expect("blank provider");
            assert_eq!(provider.name(), None);
        }
        assert_eq!(
            GifProvider::configure("giphy", "", "", "")
                .expect("giphy without key")
                .name(),
            None
        );
        assert!(GifProvider::configure("tenor", "", "", "").is_err());
        assert!(GifProvider::configure("json", "", "", "").is_err());
    }

    #[test]
    fn a_self_hosted_json_source_is_https_only_and_bound_to_its_media_hosts() {
        let source = GifProvider::json(
            "https://gifs.example.org/api/search?lang=fr",
            "cdn.example.org",
        )
        .expect("json source");
        assert_eq!(source.name(), Some("gifs.example.org"));
        assert!(source.accepts("https://cdn.example.org/a.gif"));
        assert!(source.accepts("https://GIFS.example.org/b.webp"));
        assert!(!source.accepts("https://media.giphy.com/c.gif"));
        assert!(!source.accepts("http://cdn.example.org/a.gif"));
        assert!(!source.accepts("https://cdn.example.org:8443/a.gif"));
        assert!(!source.accepts("https://user@cdn.example.org/a.gif"));
        for refused in [
            "http://gifs.example.org/search",
            "https://user:pass@gifs.example.org/search",
            "https://gifs.example.org/search#x",
            "pas une adresse",
        ] {
            assert!(GifProvider::json(refused, "").is_err(), "{refused}");
        }
        assert!(GifProvider::json("https://gifs.example.org/", "bad host").is_err());
        let body = json!({
            "results": [
                { "id": "chat-1", "title": " Chat  ", "url": "https://cdn.example.org/chat.gif", "preview_url": "https://cdn.example.org/chat-s.gif", "width": 320, "height": "240" },
                { "id": "ailleurs", "url": "https://evil.example/x.gif", "width": 1, "height": 1 },
                { "id": "apercu", "url": "https://cdn.example.org/y.gif", "preview_url": "https://evil.example/y.gif", "width": 10, "height": 10 },
                { "id": "../x", "url": "https://cdn.example.org/z.gif", "width": 1, "height": 1 },
                { "id": "sans-taille", "url": "https://cdn.example.org/w.gif" }
            ]
        });
        let parsed = parse_json_source(&body, |url| source.accepts(url));
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].title, "Chat");
        assert_eq!((parsed[0].width, parsed[0].height), (320, 240));
        assert_eq!(parsed[1].preview, "https://cdn.example.org/y.gif");
        let token = media_token("secret", "https://cdn.example.org/chat.gif");
        assert!(media_url("secret", &token, |url| source.accepts(url)).is_some());
        assert!(media_url("secret", &token, is_provider_media).is_none());
        assert_eq!(animation_type(b"GIF89a...."), Some("image/gif"));
        assert_eq!(
            animation_type(b"RIFF\x10\0\0\0WEBPVP8L"),
            Some("image/webp")
        );
        assert_eq!(animation_type(b"<html>"), None);
    }
}
