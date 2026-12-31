use crate::ids::{ChannelId, GuildId, UserId, WebhookId};
use crate::interaction::RichEmbed;
use serde::{Deserialize, Serialize};

pub const WEBHOOK_NAME_MAX_CHARS: usize = 80;
pub const WEBHOOK_USERNAME_MARK: &str = "webhook~";
pub const WEBHOOK_TOKEN_BYTES: usize = 32;
pub const WEBHOOK_EXECUTE_LIMIT: u32 = 5;
pub const WEBHOOK_EXECUTE_WINDOW_SECS: u64 = 5;
pub const MAX_WEBHOOKS_PER_GUILD: usize = 50;
pub const WEBHOOK_ROUTE: &str = "/api/v1/webhooks/";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Webhook {
    pub id: WebhookId,
    pub guild_id: GuildId,
    pub channel_id: ChannelId,
    pub name: String,
    #[serde(default)]
    pub avatar_url: Option<String>,
    #[serde(default)]
    pub created_by: Option<UserId>,
    pub created_at: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreateWebhookRequest {
    pub channel_id: ChannelId,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avatar_url: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExecuteWebhookRequest {
    #[serde(default)]
    pub content: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub username: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avatar_url: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub embeds: Vec<RichEmbed>,
    #[serde(
        default,
        deserialize_with = "crate::layout::any_components",
        skip_serializing_if = "crate::layout::Components::is_empty"
    )]
    pub components: crate::layout::Components,
    #[serde(
        default,
        deserialize_with = "crate::layout::any_flags",
        skip_serializing_if = "crate::layout::no_flags"
    )]
    pub flags: u32,
}

pub fn execute_path(id: WebhookId, token: &str) -> String {
    format!("{WEBHOOK_ROUTE}{id}/{token}")
}

pub fn valid_webhook_name(raw: &str) -> Option<String> {
    let name = raw.trim();
    let length = name.chars().count();
    ((1..=WEBHOOK_NAME_MAX_CHARS).contains(&length) && !name.chars().any(char::is_control))
        .then(|| name.to_string())
}

pub fn webhook_username(id: WebhookId) -> String {
    format!("{WEBHOOK_USERNAME_MARK}{id}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn webhook_names_paths_and_bodies_are_bounded() {
        assert_eq!(
            valid_webhook_name("  Alertes CI ").as_deref(),
            Some("Alertes CI")
        );
        assert_eq!(valid_webhook_name("   "), None);
        assert_eq!(valid_webhook_name(&"é".repeat(81)), None);
        assert_eq!(valid_webhook_name("a\nb"), None);
        assert_eq!(
            execute_path(WebhookId::from_u64(12), "abc"),
            "/api/v1/webhooks/12/abc"
        );
        assert_eq!(webhook_username(WebhookId::from_u64(12)), "webhook~12");
        let body: ExecuteWebhookRequest = serde_json::from_value(json!({
            "content": "build vert",
            "username": "CI",
            "embeds": [{ "title": "Pipeline", "color": 3066993 }]
        }))
        .expect("body");
        assert_eq!(body.embeds[0].color, Some(3_066_993));
        assert_eq!(body.avatar_url, None);
        let hidden = Webhook {
            id: WebhookId::from_u64(1),
            guild_id: GuildId::from_u64(2),
            channel_id: ChannelId::from_u64(3),
            name: "CI".into(),
            avatar_url: None,
            created_by: None,
            created_at: 0,
            token: None,
            url: None,
        };
        let wire = serde_json::to_value(&hidden).expect("json");
        assert!(wire.get("token").is_none());
        assert!(wire.get("url").is_none());
    }
}
