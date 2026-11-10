use anyhow::Context;
use rcord_proto::ids::{ChannelId, GuildId};
use rcord_proto::rest::{
    Channel, CreateGuildRequest, CreateMessageRequest, Guild, LoginRequest, Message,
    RegisterRequest, SessionResponse, User,
};
use reqwest::header::{HeaderMap, HeaderValue, AUTHORIZATION};
use reqwest::Client;

#[derive(Clone)]
pub struct RestClient {
    http: Client,
    base: String,
    token: Option<String>,
}

impl RestClient {
    pub fn new(base: impl Into<String>) -> Self {
        Self {
            http: Client::new(),
            base: base.into().trim_end_matches('/').to_string(),
            token: None,
        }
    }

    pub fn set_token(&mut self, token: String) {
        self.token = Some(token);
    }

    fn headers(&self) -> HeaderMap {
        let mut headers = HeaderMap::new();
        if let Some(token) = &self.token {
            if let Ok(v) = HeaderValue::from_str(&format!("Bearer {token}")) {
                headers.insert(AUTHORIZATION, v);
            }
        }
        headers
    }

    pub async fn register(
        &mut self,
        username: &str,
        password: &str,
    ) -> anyhow::Result<SessionResponse> {
        let resp: SessionResponse = self
            .http
            .post(format!("{}/api/v1/auth/register", self.base))
            .json(&RegisterRequest {
                username: username.into(),
                password: password.into(),
            })
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        self.token = Some(resp.token.clone());
        Ok(resp)
    }

    pub async fn login(
        &mut self,
        username: &str,
        password: &str,
    ) -> anyhow::Result<SessionResponse> {
        let resp: SessionResponse = self
            .http
            .post(format!("{}/api/v1/auth/login", self.base))
            .json(&LoginRequest {
                username: username.into(),
                password: password.into(),
            })
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        self.token = Some(resp.token.clone());
        Ok(resp)
    }

    pub async fn me(&self) -> anyhow::Result<User> {
        self.http
            .get(format!("{}/api/v1/users/me", self.base))
            .headers(self.headers())
            .send()
            .await?
            .error_for_status()?
            .json()
            .await
            .context("me")
    }

    pub async fn create_guild(&self, name: &str) -> anyhow::Result<Guild> {
        self.http
            .post(format!("{}/api/v1/guilds", self.base))
            .headers(self.headers())
            .json(&CreateGuildRequest { name: name.into() })
            .send()
            .await?
            .error_for_status()?
            .json()
            .await
            .context("create_guild")
    }

    pub async fn list_channels(&self, guild_id: GuildId) -> anyhow::Result<Vec<Channel>> {
        self.http
            .get(format!("{}/api/v1/guilds/{guild_id}/channels", self.base))
            .headers(self.headers())
            .send()
            .await?
            .error_for_status()?
            .json()
            .await
            .context("list_channels")
    }

    pub async fn send_message(
        &self,
        channel_id: ChannelId,
        content: &str,
    ) -> anyhow::Result<Message> {
        self.http
            .post(format!(
                "{}/api/v1/channels/{channel_id}/messages",
                self.base
            ))
            .headers(self.headers())
            .json(&CreateMessageRequest {
                content: content.into(),
                reply_to: None,
            })
            .send()
            .await?
            .error_for_status()?
            .json()
            .await
            .context("send_message")
    }
}
