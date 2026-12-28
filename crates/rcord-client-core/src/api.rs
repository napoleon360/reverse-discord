use anyhow::Context;
use rcord_proto::admin::{Account, ChangePasswordRequest, DeleteAccountRequest, RevokedSessions};
use rcord_proto::ids::{ChannelId, GuildId, MessageId, SessionId, UserId};
use rcord_proto::moderation::{
    AuditLogPage, AuditLogQuery, BanRequest, GuildBan, ModerationReason, UpdateMemberRequest,
};
use rcord_proto::preferences::{UserSettings, UserSettingsPatch};
use rcord_proto::rest::{
    Channel, ChannelType, CreateChannelRequest, CreateGuildRequest, CreateInviteRequest,
    CreateMessageRequest, Guild, Invite, LoginRequest, Message, RegisterRequest, SessionResponse,
    User,
};
use rcord_proto::security::{DataExport, SessionInfo};
use rcord_proto::voice::{VoiceJoinRequest, VoiceServerUpdate};
use reqwest::header::{HeaderMap, HeaderValue, AUTHORIZATION};
use reqwest::{Client, Method, RequestBuilder, Response};
use serde::de::DeserializeOwned;
use std::fmt;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ApiError {
    pub action: &'static str,
    pub status: u16,
    pub message: String,
}

impl fmt::Display for ApiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.message.is_empty() {
            write!(f, "{} failed with HTTP {}", self.action, self.status)
        } else {
            write!(
                f,
                "{} failed with HTTP {}: {}",
                self.action, self.status, self.message
            )
        }
    }
}

impl std::error::Error for ApiError {}

fn error_message(body: &str) -> String {
    serde_json::from_str::<serde_json::Value>(body)
        .ok()
        .and_then(|value| {
            value
                .get("message")
                .and_then(|m| m.as_str())
                .map(String::from)
        })
        .unwrap_or_else(|| body.trim().chars().take(200).collect())
}

async fn checked(request: RequestBuilder, action: &'static str) -> anyhow::Result<Response> {
    let response = request.send().await.context(action)?;
    let status = response.status();
    if status.is_client_error() || status.is_server_error() {
        let body = response.text().await.unwrap_or_default();
        return Err(ApiError {
            action,
            status: status.as_u16(),
            message: error_message(&body),
        }
        .into());
    }
    Ok(response)
}

#[derive(Clone)]
pub struct RestClient {
    http: Client,
    base: String,
    token: Option<String>,
}

impl fmt::Debug for RestClient {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RestClient")
            .field("base", &self.base)
            .field("token", &self.token.as_ref().map(|_| "<redacted>"))
            .finish_non_exhaustive()
    }
}

async fn fetch<T: DeserializeOwned>(
    request: RequestBuilder,
    action: &'static str,
) -> anyhow::Result<T> {
    checked(request, action).await?.json().await.context(action)
}

async fn execute(request: RequestBuilder, action: &'static str) -> anyhow::Result<()> {
    checked(request, action).await?;
    Ok(())
}

impl RestClient {
    pub fn new(base: impl Into<String>) -> anyhow::Result<Self> {
        let base = rcord_proto::transport::require_secure_base(&base.into())?;
        Ok(Self {
            http: Client::new(),
            base,
            token: None,
        })
    }

    pub fn set_token(&mut self, token: String) {
        self.token = Some(token);
    }

    pub fn token(&self) -> Option<&str> {
        self.token.as_deref()
    }

    fn headers(&self) -> HeaderMap {
        let mut headers = HeaderMap::new();
        if let Some(token) = &self.token {
            if let Ok(mut value) = HeaderValue::from_str(&format!("Bearer {token}")) {
                value.set_sensitive(true);
                headers.insert(AUTHORIZATION, value);
            }
        }
        headers
    }

    fn url(&self, path: &str) -> String {
        format!("{}/api/v1{path}", self.base)
    }

    fn request(&self, method: Method, path: &str) -> RequestBuilder {
        self.http
            .request(method, self.url(path))
            .headers(self.headers())
    }

    pub async fn register(
        &mut self,
        username: &str,
        password: &str,
    ) -> anyhow::Result<SessionResponse> {
        let request = self
            .http
            .post(self.url("/auth/register"))
            .json(&RegisterRequest {
                username: username.into(),
                password: password.into(),
                invite_code: None,
                protected: false,
            });
        let session: SessionResponse = fetch(request, "register").await?;
        self.token = Some(session.token.clone());
        Ok(session)
    }

    pub async fn login(
        &mut self,
        username: &str,
        password: &str,
    ) -> anyhow::Result<SessionResponse> {
        let request = self.http.post(self.url("/auth/login")).json(&LoginRequest {
            username: username.into(),
            password: password.into(),
            totp_code: None,
            device_token: None,
        });
        let session: SessionResponse = fetch(request, "login").await?;
        self.token = Some(session.token.clone());
        Ok(session)
    }

    pub async fn logout(&mut self) -> anyhow::Result<()> {
        execute(self.request(Method::POST, "/auth/logout"), "logout").await?;
        self.token = None;
        Ok(())
    }

    pub async fn me(&self) -> anyhow::Result<User> {
        fetch(self.request(Method::GET, "/users/me"), "me").await
    }

    pub async fn list_guilds(&self) -> anyhow::Result<Vec<Guild>> {
        fetch(self.request(Method::GET, "/guilds"), "list_guilds").await
    }

    pub async fn create_guild(&self, name: &str) -> anyhow::Result<Guild> {
        let request = self
            .request(Method::POST, "/guilds")
            .json(&CreateGuildRequest {
                name: name.into(),
                template: None,
            });
        fetch(request, "create_guild").await
    }

    pub async fn get_guild(&self, guild_id: GuildId) -> anyhow::Result<Guild> {
        let path = format!("/guilds/{guild_id}");
        fetch(self.request(Method::GET, &path), "get_guild").await
    }

    pub async fn list_channels(&self, guild_id: GuildId) -> anyhow::Result<Vec<Channel>> {
        let path = format!("/guilds/{guild_id}/channels");
        fetch(self.request(Method::GET, &path), "list_channels").await
    }

    pub async fn create_channel(
        &self,
        guild_id: GuildId,
        name: &str,
        kind: ChannelType,
        parent_id: Option<ChannelId>,
    ) -> anyhow::Result<Channel> {
        let path = format!("/guilds/{guild_id}/channels");
        let request = self
            .request(Method::POST, &path)
            .json(&CreateChannelRequest {
                name: name.into(),
                kind,
                parent_id,
            });
        fetch(request, "create_channel").await
    }

    pub async fn create_invite(
        &self,
        guild_id: GuildId,
        max_uses: Option<i64>,
        ttl_secs: Option<i64>,
    ) -> anyhow::Result<Invite> {
        let path = format!("/guilds/{guild_id}/invites");
        let request = self
            .request(Method::POST, &path)
            .json(&CreateInviteRequest { max_uses, ttl_secs });
        fetch(request, "create_invite").await
    }

    pub async fn join_invite(&self, code: &str) -> anyhow::Result<Invite> {
        let well_formed = !code.is_empty()
            && code
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
        anyhow::ensure!(well_formed, "invalid invite code");
        let path = format!("/invites/{code}");
        fetch(self.request(Method::POST, &path), "join_invite").await
    }

    pub async fn list_messages(
        &self,
        channel_id: ChannelId,
        before: Option<MessageId>,
        limit: u32,
    ) -> anyhow::Result<Vec<Message>> {
        let path = format!("/channels/{channel_id}/messages");
        let mut query = vec![("limit", limit.to_string())];
        if let Some(before) = before {
            query.push(("before", before.to_string()));
        }
        let request = self.request(Method::GET, &path).query(&query);
        fetch(request, "list_messages").await
    }

    pub async fn send_message(
        &self,
        channel_id: ChannelId,
        content: &str,
    ) -> anyhow::Result<Message> {
        let path = format!("/channels/{channel_id}/messages");
        let request = self
            .request(Method::POST, &path)
            .json(&CreateMessageRequest {
                content: content.into(),
                ..CreateMessageRequest::default()
            });
        fetch(request, "send_message").await
    }

    pub async fn edit_message(
        &self,
        channel_id: ChannelId,
        message_id: MessageId,
        content: &str,
    ) -> anyhow::Result<()> {
        let path = format!("/channels/{channel_id}/messages/{message_id}");
        let request = self
            .request(Method::PATCH, &path)
            .json(&CreateMessageRequest {
                content: content.into(),
                ..CreateMessageRequest::default()
            });
        execute(request, "edit_message").await
    }

    pub async fn delete_message(
        &self,
        channel_id: ChannelId,
        message_id: MessageId,
    ) -> anyhow::Result<()> {
        let path = format!("/channels/{channel_id}/messages/{message_id}");
        execute(self.request(Method::DELETE, &path), "delete_message").await
    }

    pub async fn join_voice(
        &self,
        guild_id: GuildId,
        channel_id: ChannelId,
    ) -> anyhow::Result<VoiceServerUpdate> {
        let request = self
            .request(Method::POST, "/voice/join")
            .json(&VoiceJoinRequest::guild(guild_id, channel_id));
        fetch(request, "join_voice").await
    }

    pub async fn settings(&self) -> anyhow::Result<UserSettings> {
        fetch(self.request(Method::GET, "/users/@me/settings"), "settings").await
    }

    pub async fn update_settings(&self, patch: &UserSettingsPatch) -> anyhow::Result<UserSettings> {
        let request = self
            .request(Method::PATCH, "/users/@me/settings")
            .json(patch);
        fetch(request, "update_settings").await
    }

    pub async fn account(&self) -> anyhow::Result<Account> {
        fetch(self.request(Method::GET, "/users/@me/account"), "account").await
    }

    pub async fn change_password(
        &self,
        current_password: &str,
        new_password: &str,
    ) -> anyhow::Result<RevokedSessions> {
        let request = self
            .request(Method::POST, "/auth/password")
            .json(&ChangePasswordRequest {
                current_password: current_password.into(),
                new_password: new_password.into(),
            });
        fetch(request, "change_password").await
    }

    pub async fn delete_account(&mut self, password: &str) -> anyhow::Result<()> {
        let request = self
            .request(Method::DELETE, "/users/@me")
            .json(&DeleteAccountRequest {
                password: password.into(),
            });
        execute(request, "delete_account").await?;
        self.token = None;
        Ok(())
    }

    pub async fn sessions(&self) -> anyhow::Result<Vec<SessionInfo>> {
        fetch(self.request(Method::GET, "/auth/sessions"), "sessions").await
    }

    pub async fn revoke_session(&self, session_id: SessionId) -> anyhow::Result<RevokedSessions> {
        let path = format!("/auth/sessions/{session_id}");
        fetch(self.request(Method::DELETE, &path), "revoke_session").await
    }

    pub async fn revoke_other_sessions(&self) -> anyhow::Result<RevokedSessions> {
        fetch(
            self.request(Method::DELETE, "/auth/sessions"),
            "revoke_other_sessions",
        )
        .await
    }

    pub async fn export_data(&self) -> anyhow::Result<DataExport> {
        fetch(
            self.request(Method::GET, "/users/@me/export"),
            "export_data",
        )
        .await
    }

    pub async fn kick(
        &self,
        guild_id: GuildId,
        user_id: UserId,
        reason: Option<&str>,
    ) -> anyhow::Result<()> {
        let path = format!("/guilds/{guild_id}/members/{user_id}");
        let request = self.request(Method::DELETE, &path).json(&ModerationReason {
            reason: reason.map(String::from),
        });
        execute(request, "kick").await
    }

    pub async fn ban(
        &self,
        guild_id: GuildId,
        user_id: UserId,
        request: &BanRequest,
    ) -> anyhow::Result<GuildBan> {
        let path = format!("/guilds/{guild_id}/bans/{user_id}");
        fetch(self.request(Method::PUT, &path).json(request), "ban").await
    }

    pub async fn unban(
        &self,
        guild_id: GuildId,
        user_id: UserId,
        reason: Option<&str>,
    ) -> anyhow::Result<()> {
        let path = format!("/guilds/{guild_id}/bans/{user_id}");
        let request = self.request(Method::DELETE, &path).json(&ModerationReason {
            reason: reason.map(String::from),
        });
        execute(request, "unban").await
    }

    pub async fn bans(&self, guild_id: GuildId) -> anyhow::Result<Vec<GuildBan>> {
        let path = format!("/guilds/{guild_id}/bans");
        fetch(self.request(Method::GET, &path), "bans").await
    }

    pub async fn timeout(
        &self,
        guild_id: GuildId,
        user_id: UserId,
        until: Option<i64>,
        reason: Option<&str>,
    ) -> anyhow::Result<serde_json::Value> {
        let path = format!("/guilds/{guild_id}/members/{user_id}");
        let request = self
            .request(Method::PATCH, &path)
            .json(&UpdateMemberRequest {
                communication_disabled_until: Some(until),
                reason: reason.map(String::from),
            });
        fetch(request, "timeout").await
    }

    pub async fn audit_logs(
        &self,
        guild_id: GuildId,
        query: &AuditLogQuery,
    ) -> anyhow::Result<AuditLogPage> {
        let path = format!("/guilds/{guild_id}/audit-logs");
        let mut pairs: Vec<(&str, String)> = Vec::new();
        if let Some(action) = query.action_type {
            pairs.push(("action_type", action.as_str().to_string()));
        }
        if let Some(actor) = query.actor_id {
            pairs.push(("actor_id", actor.to_string()));
        }
        if let Some(before) = query.before {
            pairs.push(("before", before.to_string()));
        }
        if let Some(limit) = query.limit {
            pairs.push(("limit", limit.to_string()));
        }
        let request = self.request(Method::GET, &path).query(&pairs);
        fetch(request, "audit_logs").await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headers_inject_bearer_token() {
        let mut client = RestClient::new("http://localhost:8080/").expect("local client");
        assert!(client.headers().get(AUTHORIZATION).is_none());
        client.set_token("secret-token".into());
        let headers = client.headers();
        let value = headers.get(AUTHORIZATION).and_then(|v| v.to_str().ok());
        assert_eq!(value, Some("Bearer secret-token"));
        assert_eq!(client.token(), Some("secret-token"));
    }

    #[test]
    fn debug_hides_the_token() {
        let mut client = RestClient::new("http://localhost:8080").expect("local client");
        client.set_token("secret-token".into());
        let printed = format!("{client:?}");
        assert!(!printed.contains("secret-token"));
        assert!(printed.contains("redacted"));
        assert!(printed.contains("http://localhost:8080"));
        assert!(!format!("{:?}", client.headers()).contains("secret-token"));
    }

    #[test]
    fn base_url_is_normalized() {
        let client = RestClient::new("http://localhost:8080///").expect("local client");
        assert_eq!(client.url("/guilds"), "http://localhost:8080/api/v1/guilds");
        let remote = RestClient::new("https://chat.example.org/").expect("https client");
        assert_eq!(
            remote.url("/guilds"),
            "https://chat.example.org/api/v1/guilds"
        );
    }

    #[test]
    fn clear_text_servers_other_than_this_machine_are_refused() {
        for refused in [
            "http://192.168.1.20:8080",
            "http://pi.tailnet.ts.net",
            "http://127.0.0.1:8080@evil.example",
            "ftp://chat.example.org",
        ] {
            assert!(RestClient::new(refused).is_err(), "{refused}");
        }
    }
}
