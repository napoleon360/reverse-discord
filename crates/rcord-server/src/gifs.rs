use crate::storage::unfurl::{Outbound, Refusal};
use rcord_proto::chat::clean_gif_title;
use rcord_proto::voice::{constant_time_eq, hmac_sha256};
use reqwest::Url;
use serde_json::Value;

pub const PROVIDER_VAR: &str = "RCORD_GIF_PROVIDER";
pub const API_KEY_VAR: &str = "RCORD_GIF_API_KEY";
pub const GIPHY: &str = "giphy";
pub const GIPHY_SEARCH: &str = "https://api.giphy.com/v1/gifs/search";
pub const GIPHY_MEDIA_SUFFIX: &str = ".giphy.com";
pub const SEARCH_MAX_BYTES: usize = 1024 * 1024;
pub const MEDIA_MAX_BYTES: usize = 8 * 1024 * 1024;
const MEDIA_CONTEXT: &[u8] = b"rcord.gif.media.v1";
const SIGNATURE_BYTES: usize = 16;
const JSON_ACCEPT: &str = "application/json";
const GIF_ACCEPT: &str = "image/gif";
const URL_MAX_BYTES: usize = 512;

#[derive(Clone, Debug, Default)]
pub struct GifProvider {
    giphy_key: Option<String>,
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
        }
    }

    pub fn from_env() -> Self {
        let provider = std::env::var(PROVIDER_VAR).unwrap_or_default();
        let key = std::env::var(API_KEY_VAR).unwrap_or_default();
        if provider.trim().eq_ignore_ascii_case(GIPHY) {
            Self::giphy(key)
        } else {
            Self::disabled()
        }
    }

    pub fn name(&self) -> Option<&'static str> {
        self.giphy_key.as_ref().map(|_| GIPHY)
    }

    pub async fn search(
        &self,
        outbound: &Outbound,
        query: &str,
        limit: usize,
    ) -> Result<Vec<ProviderGif>, Refusal> {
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

    pub async fn media(&self, outbound: &Outbound, url: &str) -> Result<Vec<u8>, Refusal> {
        if self.giphy_key.is_none() || !is_provider_media(url) {
            return Err(Refusal::Forbidden);
        }
        let parsed = Url::parse(url).map_err(|_| Refusal::Host)?;
        let bytes = outbound.fetch(&parsed, GIF_ACCEPT, MEDIA_MAX_BYTES).await?;
        if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
            Ok(bytes)
        } else {
            Err(Refusal::Transport)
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

pub fn media_url(secret: &str, token: &str) -> Option<String> {
    if secret.is_empty() || token.len() > URL_MAX_BYTES * 2 + 40 {
        return None;
    }
    let (encoded, signature) = token.split_once('.')?;
    let url = String::from_utf8(hex::decode(encoded).ok()?).ok()?;
    let presented = hex::decode(signature).ok()?;
    (constant_time_eq(&presented, &mac(secret, &url)) && is_provider_media(&url)).then_some(url)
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
        assert_eq!(media_url("secret", &token).as_deref(), Some(url));
        assert_eq!(media_url("other", &token), None);
        assert_eq!(media_url("", &token), None);
        let forged = media_token("secret", "https://evil.example/x.gif");
        assert_eq!(media_url("secret", &forged), None);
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
    }
}
