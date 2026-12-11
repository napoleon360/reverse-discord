use super::providers::{
    anilist_identity, battlenet_identity, epic_identity, github_identity, reddit_identity,
    riot_identity, roblox_identity, spotify_identity, tiktok_identity, twitch_identity, x_identity,
    youtube_identity, Failure, Identity,
};
use rcord_proto::connections::ConnectionProvider;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClientAuth {
    Basic,
    Body,
    PublicBody,
    Anonymous,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Challenge {
    S256,
    S256Hex,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lookup {
    Get(&'static str),
    Graphql(&'static str, &'static str),
    RiotAccount,
    EpicAccount,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RevokeToken {
    Refresh,
    Access,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RevokeStyle {
    Form { hint: bool },
    GithubGrant,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Revocation {
    pub url: &'static str,
    pub auth: ClientAuth,
    pub token: RevokeToken,
    pub style: RevokeStyle,
}

#[derive(Clone, Copy)]
pub struct ProviderSpec {
    pub provider: ConnectionProvider,
    pub authorize: &'static str,
    pub token: &'static str,
    pub client_param: &'static str,
    pub id_var: &'static str,
    pub scope: &'static str,
    pub authorize_extra: &'static [(&'static str, &'static str)],
    pub auth: ClientAuth,
    pub challenge: Challenge,
    pub exchange_grant_type: bool,
    pub lookup: Lookup,
    pub lookup_headers: &'static [(&'static str, &'static str)],
    pub client_id_header: bool,
    pub reddit_agent: bool,
    pub no_account_marker: Option<&'static str>,
    pub read: fn(&[u8]) -> Result<Identity, Failure>,
    pub revocation: Option<Revocation>,
    pub secret_required: bool,
}

pub const GITHUB_USER: &str = "https://api.github.com/user";
pub const GITHUB_API_VERSION: &str = "2022-11-28";
pub const GITHUB_GRANT: &str = "https://api.github.com/applications/{client_id}/grant";
pub const SPOTIFY_ME: &str = "https://api.spotify.com/v1/me";
pub const SPOTIFY_PLAYING: &str = "https://api.spotify.com/v1/me/player/currently-playing";
pub const TWITCH_USERS: &str = "https://api.twitch.tv/helix/users";
pub const YOUTUBE_CHANNELS: &str =
    "https://youtube.googleapis.com/youtube/v3/channels?part=snippet,statistics&mine=true";
pub const REDDIT_ME: &str = "https://oauth.reddit.com/api/v1/me";
pub const EPIC_TOKEN_INFO: &str = "https://api.epicgames.dev/epic/oauth/v2/tokenInfo";
pub const EPIC_ACCOUNTS: &str = "https://api.epicgames.dev/epic/id/v2/accounts";
pub const BATTLENET_USERINFO: &str = "https://oauth.battle.net/userinfo";
pub const ROBLOX_USERINFO: &str = "https://apis.roblox.com/oauth/v1/userinfo";
pub const X_ME: &str = "https://api.x.com/2/users/me?user.fields=created_at,public_metrics";
pub const TIKTOK_USER: &str =
    "https://open.tiktokapis.com/v2/user/info/?fields=open_id,display_name";
pub const ANILIST_GRAPHQL: &str = "https://graphql.anilist.co";
pub const ANILIST_VIEWER: &str = "query { Viewer { id name createdAt } }";

const JSON_ACCEPT: &[(&str, &str)] = &[("accept", "application/json")];

pub const SPECS: [ProviderSpec; 12] = [
    ProviderSpec {
        provider: ConnectionProvider::Github,
        authorize: "https://github.com/login/oauth/authorize",
        token: "https://github.com/login/oauth/access_token",
        client_param: "client_id",
        id_var: "CLIENT_ID",
        scope: "",
        authorize_extra: &[("allow_signup", "false"), ("prompt", "select_account")],
        auth: ClientAuth::Body,
        challenge: Challenge::S256,
        exchange_grant_type: false,
        lookup: Lookup::Get(GITHUB_USER),
        lookup_headers: &[
            ("accept", "application/vnd.github+json"),
            ("x-github-api-version", GITHUB_API_VERSION),
        ],
        client_id_header: false,
        reddit_agent: false,
        no_account_marker: None,
        read: github_identity,
        revocation: Some(Revocation {
            url: GITHUB_GRANT,
            auth: ClientAuth::Basic,
            token: RevokeToken::Access,
            style: RevokeStyle::GithubGrant,
        }),
        secret_required: true,
    },
    ProviderSpec {
        provider: ConnectionProvider::Spotify,
        authorize: "https://accounts.spotify.com/authorize",
        token: "https://accounts.spotify.com/api/token",
        client_param: "client_id",
        id_var: "CLIENT_ID",
        scope: "user-read-private user-read-currently-playing",
        authorize_extra: &[("show_dialog", "true")],
        auth: ClientAuth::PublicBody,
        challenge: Challenge::S256,
        exchange_grant_type: true,
        lookup: Lookup::Get(SPOTIFY_ME),
        lookup_headers: JSON_ACCEPT,
        client_id_header: false,
        reddit_agent: false,
        no_account_marker: None,
        read: spotify_identity,
        revocation: None,
        secret_required: false,
    },
    ProviderSpec {
        provider: ConnectionProvider::Twitch,
        authorize: "https://id.twitch.tv/oauth2/authorize",
        token: "https://id.twitch.tv/oauth2/token",
        client_param: "client_id",
        id_var: "CLIENT_ID",
        scope: "",
        authorize_extra: &[("force_verify", "true")],
        auth: ClientAuth::Body,
        challenge: Challenge::S256,
        exchange_grant_type: true,
        lookup: Lookup::Get(TWITCH_USERS),
        lookup_headers: JSON_ACCEPT,
        client_id_header: true,
        reddit_agent: false,
        no_account_marker: None,
        read: twitch_identity,
        revocation: Some(Revocation {
            url: "https://id.twitch.tv/oauth2/revoke",
            auth: ClientAuth::PublicBody,
            token: RevokeToken::Access,
            style: RevokeStyle::Form { hint: false },
        }),
        secret_required: true,
    },
    ProviderSpec {
        provider: ConnectionProvider::Riot,
        authorize: "https://auth.riotgames.com/authorize",
        token: "https://auth.riotgames.com/token",
        client_param: "client_id",
        id_var: "CLIENT_ID",
        scope: "openid offline_access",
        authorize_extra: &[],
        auth: ClientAuth::Basic,
        challenge: Challenge::S256,
        exchange_grant_type: true,
        lookup: Lookup::RiotAccount,
        lookup_headers: JSON_ACCEPT,
        client_id_header: false,
        reddit_agent: false,
        no_account_marker: None,
        read: riot_identity,
        revocation: None,
        secret_required: true,
    },
    ProviderSpec {
        provider: ConnectionProvider::Youtube,
        authorize: "https://accounts.google.com/o/oauth2/v2/auth",
        token: "https://oauth2.googleapis.com/token",
        client_param: "client_id",
        id_var: "CLIENT_ID",
        scope: "https://www.googleapis.com/auth/youtube.readonly",
        authorize_extra: &[("access_type", "offline"), ("prompt", "consent")],
        auth: ClientAuth::Body,
        challenge: Challenge::S256,
        exchange_grant_type: true,
        lookup: Lookup::Get(YOUTUBE_CHANNELS),
        lookup_headers: JSON_ACCEPT,
        client_id_header: false,
        reddit_agent: false,
        no_account_marker: Some("youtubeSignupRequired"),
        read: youtube_identity,
        revocation: Some(Revocation {
            url: "https://oauth2.googleapis.com/revoke",
            auth: ClientAuth::Anonymous,
            token: RevokeToken::Refresh,
            style: RevokeStyle::Form { hint: false },
        }),
        secret_required: true,
    },
    ProviderSpec {
        provider: ConnectionProvider::Reddit,
        authorize: "https://www.reddit.com/api/v1/authorize",
        token: "https://www.reddit.com/api/v1/access_token",
        client_param: "client_id",
        id_var: "CLIENT_ID",
        scope: "identity",
        authorize_extra: &[("duration", "permanent")],
        auth: ClientAuth::Basic,
        challenge: Challenge::S256,
        exchange_grant_type: true,
        lookup: Lookup::Get(REDDIT_ME),
        lookup_headers: JSON_ACCEPT,
        client_id_header: false,
        reddit_agent: true,
        no_account_marker: None,
        read: reddit_identity,
        revocation: Some(Revocation {
            url: "https://www.reddit.com/api/v1/revoke_token",
            auth: ClientAuth::Basic,
            token: RevokeToken::Refresh,
            style: RevokeStyle::Form { hint: true },
        }),
        secret_required: true,
    },
    ProviderSpec {
        provider: ConnectionProvider::Epic,
        authorize: "https://www.epicgames.com/id/authorize",
        token: "https://api.epicgames.dev/epic/oauth/v2/token",
        client_param: "client_id",
        id_var: "CLIENT_ID",
        scope: "basic_profile",
        authorize_extra: &[],
        auth: ClientAuth::Basic,
        challenge: Challenge::S256,
        exchange_grant_type: true,
        lookup: Lookup::EpicAccount,
        lookup_headers: JSON_ACCEPT,
        client_id_header: false,
        reddit_agent: false,
        no_account_marker: None,
        read: epic_identity,
        revocation: Some(Revocation {
            url: "https://api.epicgames.dev/epic/oauth/v2/revoke",
            auth: ClientAuth::Basic,
            token: RevokeToken::Refresh,
            style: RevokeStyle::Form { hint: true },
        }),
        secret_required: true,
    },
    ProviderSpec {
        provider: ConnectionProvider::Battlenet,
        authorize: "https://oauth.battle.net/authorize",
        token: "https://oauth.battle.net/token",
        client_param: "client_id",
        id_var: "CLIENT_ID",
        scope: "openid",
        authorize_extra: &[],
        auth: ClientAuth::Basic,
        challenge: Challenge::S256,
        exchange_grant_type: true,
        lookup: Lookup::Get(BATTLENET_USERINFO),
        lookup_headers: JSON_ACCEPT,
        client_id_header: false,
        reddit_agent: false,
        no_account_marker: None,
        read: battlenet_identity,
        revocation: None,
        secret_required: true,
    },
    ProviderSpec {
        provider: ConnectionProvider::Roblox,
        authorize: "https://apis.roblox.com/oauth/v1/authorize",
        token: "https://apis.roblox.com/oauth/v1/token",
        client_param: "client_id",
        id_var: "CLIENT_ID",
        scope: "openid profile",
        authorize_extra: &[],
        auth: ClientAuth::Basic,
        challenge: Challenge::S256,
        exchange_grant_type: true,
        lookup: Lookup::Get(ROBLOX_USERINFO),
        lookup_headers: JSON_ACCEPT,
        client_id_header: false,
        reddit_agent: false,
        no_account_marker: None,
        read: roblox_identity,
        revocation: Some(Revocation {
            url: "https://apis.roblox.com/oauth/v1/token/revoke",
            auth: ClientAuth::Body,
            token: RevokeToken::Refresh,
            style: RevokeStyle::Form { hint: false },
        }),
        secret_required: true,
    },
    ProviderSpec {
        provider: ConnectionProvider::X,
        authorize: "https://x.com/i/oauth2/authorize",
        token: "https://api.x.com/2/oauth2/token",
        client_param: "client_id",
        id_var: "CLIENT_ID",
        scope: "users.read tweet.read offline.access",
        authorize_extra: &[],
        auth: ClientAuth::Basic,
        challenge: Challenge::S256,
        exchange_grant_type: true,
        lookup: Lookup::Get(X_ME),
        lookup_headers: JSON_ACCEPT,
        client_id_header: false,
        reddit_agent: false,
        no_account_marker: None,
        read: x_identity,
        revocation: Some(Revocation {
            url: "https://api.x.com/2/oauth2/revoke",
            auth: ClientAuth::Basic,
            token: RevokeToken::Refresh,
            style: RevokeStyle::Form { hint: true },
        }),
        secret_required: true,
    },
    ProviderSpec {
        provider: ConnectionProvider::Tiktok,
        authorize: "https://www.tiktok.com/v2/auth/authorize/",
        token: "https://open.tiktokapis.com/v2/oauth/token/",
        client_param: "client_key",
        id_var: "CLIENT_KEY",
        scope: "user.info.basic",
        authorize_extra: &[("disable_auto_auth", "1")],
        auth: ClientAuth::Body,
        challenge: Challenge::S256Hex,
        exchange_grant_type: true,
        lookup: Lookup::Get(TIKTOK_USER),
        lookup_headers: JSON_ACCEPT,
        client_id_header: false,
        reddit_agent: false,
        no_account_marker: None,
        read: tiktok_identity,
        revocation: Some(Revocation {
            url: "https://open.tiktokapis.com/v2/oauth/revoke/",
            auth: ClientAuth::Body,
            token: RevokeToken::Access,
            style: RevokeStyle::Form { hint: false },
        }),
        secret_required: true,
    },
    ProviderSpec {
        provider: ConnectionProvider::Anilist,
        authorize: "https://anilist.co/api/v2/oauth/authorize",
        token: "https://anilist.co/api/v2/oauth/token",
        client_param: "client_id",
        id_var: "CLIENT_ID",
        scope: "",
        authorize_extra: &[],
        auth: ClientAuth::Body,
        challenge: Challenge::S256,
        exchange_grant_type: true,
        lookup: Lookup::Graphql(ANILIST_GRAPHQL, ANILIST_VIEWER),
        lookup_headers: JSON_ACCEPT,
        client_id_header: false,
        reddit_agent: false,
        no_account_marker: None,
        read: anilist_identity,
        revocation: None,
        secret_required: true,
    },
];

pub fn spec(provider: ConnectionProvider) -> Option<&'static ProviderSpec> {
    SPECS.iter().find(|spec| spec.provider == provider)
}

pub fn id_var(provider: ConnectionProvider) -> &'static str {
    spec(provider).map_or("CLIENT_ID", |spec| spec.id_var)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rcord_proto::connections::ProviderMethod;
    use reqwest::Url;

    #[test]
    fn every_oauth_provider_has_exactly_one_public_https_spec() {
        for provider in ConnectionProvider::ALL {
            let found = SPECS
                .iter()
                .filter(|spec| spec.provider == provider)
                .count();
            let expected = usize::from(provider.method() == ProviderMethod::Oauth2);
            assert_eq!(found, expected, "{}", provider.as_str());
        }
        for spec in &SPECS {
            let mut addresses = vec![spec.authorize, spec.token];
            if let Lookup::Get(url) | Lookup::Graphql(url, _) = spec.lookup {
                addresses.push(url);
            }
            if let Some(revocation) = spec.revocation {
                addresses.push(revocation.url);
            }
            for address in addresses {
                let url = Url::parse(&address.replace("{client_id}", "x")).expect(address);
                assert_eq!(url.scheme(), "https", "{address}");
                assert_eq!(url.port(), None, "{address}");
            }
            assert!(spec.provider.pkce());
            assert!(matches!(spec.client_param, "client_id" | "client_key"));
        }
        assert_eq!(id_var(ConnectionProvider::Tiktok), "CLIENT_KEY");
        assert_eq!(id_var(ConnectionProvider::Reddit), "CLIENT_ID");
    }
}
