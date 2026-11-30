use super::providers::{form, Failure, Identity};
use super::ConnectionService;
use crate::state::AppState;
use rcord_proto::connections::{clean_name, is_steam_id, ConnectionMetadata, ConnectionProvider};
use reqwest::{Method, Url};
use serde::Deserialize;

pub const STEAM_LOGIN: &str = "https://steamcommunity.com/openid/login";
pub const STEAM_SUMMARIES: &str = "https://api.steampowered.com/ISteamUser/GetPlayerSummaries/v2/";
const OPENID_NS: &str = "http://specs.openid.net/auth/2.0";
const IDENTIFIER_SELECT: &str = "http://specs.openid.net/auth/2.0/identifier_select";
const CLAIMED_PREFIXES: [&str; 2] = [
    "https://steamcommunity.com/openid/id/",
    "http://steamcommunity.com/openid/id/",
];
const REQUIRED_SIGNED: [&str; 6] = [
    "op_endpoint",
    "claimed_id",
    "identity",
    "return_to",
    "response_nonce",
    "assoc_handle",
];
const ANSWER_MAX_BYTES: usize = 64 * 1024;
const PARAM_MAX_CHARS: usize = 2048;
const PARAMS_MAX: usize = 32;

pub fn return_to(service: &ConnectionService, state: &str) -> Option<String> {
    let redirect = service.redirect_uri(ConnectionProvider::Steam)?;
    let mut url = Url::parse(&redirect).ok()?;
    url.query_pairs_mut().append_pair("state", state);
    Some(url.to_string())
}

pub fn login_url(service: &ConnectionService, state: &str) -> Option<String> {
    let back = return_to(service, state)?;
    let realm = format!("{}/", service.public_url()?);
    Url::parse_with_params(
        STEAM_LOGIN,
        &[
            ("openid.ns", OPENID_NS),
            ("openid.mode", "checkid_setup"),
            ("openid.return_to", back.as_str()),
            ("openid.realm", realm.as_str()),
            ("openid.identity", IDENTIFIER_SELECT),
            ("openid.claimed_id", IDENTIFIER_SELECT),
        ],
    )
    .ok()
    .map(|url| url.to_string())
}

fn value<'a>(params: &'a [(String, String)], name: &str) -> Option<&'a str> {
    let mut found = params.iter().filter(|(key, _)| key == name);
    let first = found.next()?;
    found.next().is_none().then_some(first.1.as_str())
}

pub fn claimed_steam_id(
    params: &[(String, String)],
    expected_return_to: &str,
) -> Result<String, Failure> {
    if params.len() > PARAMS_MAX
        || params
            .iter()
            .any(|(key, value)| key.len() > 64 || value.len() > PARAM_MAX_CHARS)
    {
        return Err(Failure::Malformed);
    }
    if value(params, "openid.mode") != Some("id_res") {
        return Err(Failure::Refused);
    }
    if value(params, "openid.ns") != Some(OPENID_NS)
        || value(params, "openid.op_endpoint") != Some(STEAM_LOGIN)
        || value(params, "openid.return_to") != Some(expected_return_to)
    {
        return Err(Failure::Malformed);
    }
    let claimed = value(params, "openid.claimed_id").ok_or(Failure::Malformed)?;
    if value(params, "openid.identity") != Some(claimed) {
        return Err(Failure::Malformed);
    }
    let signed: Vec<&str> = value(params, "openid.signed")
        .ok_or(Failure::Malformed)?
        .split(',')
        .collect();
    if !REQUIRED_SIGNED.iter().all(|field| signed.contains(field))
        || value(params, "openid.sig").is_none_or(str::is_empty)
        || value(params, "openid.response_nonce").is_none_or(str::is_empty)
    {
        return Err(Failure::Malformed);
    }
    let steam_id = CLAIMED_PREFIXES
        .iter()
        .find_map(|prefix| claimed.strip_prefix(prefix))
        .filter(|id| is_steam_id(id))
        .ok_or(Failure::Malformed)?;
    Ok(steam_id.to_string())
}

pub fn assertion_valid(body: &[u8]) -> bool {
    let text = String::from_utf8_lossy(body);
    let mut namespace = false;
    let mut valid = false;
    for line in text.lines() {
        match line.trim().split_once(':') {
            Some(("ns", value)) => namespace = value == OPENID_NS,
            Some(("is_valid", value)) => valid = value == "true",
            _ => {}
        }
    }
    namespace && valid
}

pub async fn verify(
    state: &AppState,
    params: &[(String, String)],
    expected_return_to: &str,
) -> Result<String, Failure> {
    let steam_id = claimed_steam_id(params, expected_return_to)?;
    let echoed: Vec<(&str, &str)> = params
        .iter()
        .filter(|(key, _)| key.starts_with("openid.") && key != "openid.mode")
        .map(|(key, value)| (key.as_str(), value.as_str()))
        .chain(std::iter::once(("openid.mode", "check_authentication")))
        .collect();
    let url = Url::parse(STEAM_LOGIN).map_err(|_| Failure::Malformed)?;
    let answer = state
        .outbound
        .call(
            Method::POST,
            &url,
            &[],
            Some(("application/x-www-form-urlencoded", form(&echoed))),
            ANSWER_MAX_BYTES,
        )
        .await
        .map_err(|_| Failure::Unreachable)?;
    if !answer.ok() {
        return Err(Failure::Unreachable);
    }
    if !assertion_valid(&answer.body) {
        return Err(Failure::Refused);
    }
    Ok(steam_id)
}

#[derive(Deserialize)]
struct Player {
    steamid: String,
    #[serde(default)]
    personaname: Option<String>,
    #[serde(default)]
    timecreated: Option<i64>,
}

#[derive(Deserialize)]
struct Players {
    players: Vec<Player>,
}

#[derive(Deserialize)]
struct Summaries {
    response: Players,
}

pub fn identity_of(body: &[u8], steam_id: &str) -> Result<Identity, Failure> {
    let summaries: Summaries = serde_json::from_slice(body).map_err(|_| Failure::Malformed)?;
    let player = summaries
        .response
        .players
        .into_iter()
        .find(|player| player.steamid == steam_id)
        .ok_or(Failure::Malformed)?;
    Ok(Identity {
        external_id: steam_id.to_string(),
        name: player
            .personaname
            .as_deref()
            .and_then(clean_name)
            .unwrap_or_else(|| steam_id.to_string()),
        profile_url: ConnectionProvider::Steam.profile_url(steam_id, steam_id),
        metadata: ConnectionMetadata {
            member_since: player.timecreated.filter(|created| *created > 0),
            ..ConnectionMetadata::default()
        },
    })
}

pub async fn identity(state: &AppState, steam_id: &str) -> Result<Identity, Failure> {
    let key = state
        .connections
        .credentials(ConnectionProvider::Steam)
        .map(|credentials| credentials.client_secret.clone())
        .filter(|key| !key.is_empty())
        .ok_or(Failure::Unconfigured)?;
    let url = Url::parse_with_params(
        STEAM_SUMMARIES,
        &[("key", key.as_str()), ("steamids", steam_id)],
    )
    .map_err(|_| Failure::Malformed)?;
    let answer = state
        .outbound
        .call(Method::GET, &url, &[], None, ANSWER_MAX_BYTES)
        .await
        .map_err(|_| Failure::Unreachable)?;
    if matches!(answer.status, 401 | 403) {
        return Err(Failure::Refused);
    }
    if !answer.ok() {
        return Err(Failure::Unreachable);
    }
    identity_of(&answer.body, steam_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    const BACK: &str = "https://chat.example.org/api/v1/connections/steam/callback?state=n.s";

    fn assertion(claimed: &str) -> Vec<(String, String)> {
        [
            ("openid.ns", OPENID_NS),
            ("openid.mode", "id_res"),
            ("openid.op_endpoint", STEAM_LOGIN),
            ("openid.claimed_id", claimed),
            ("openid.identity", claimed),
            ("openid.return_to", BACK),
            ("openid.response_nonce", "2026-11-30T10:00:00Zabc"),
            ("openid.assoc_handle", "1234567890"),
            (
                "openid.signed",
                "signed,op_endpoint,claimed_id,identity,return_to,response_nonce,assoc_handle",
            ),
            ("openid.sig", "c2lnbmF0dXJl"),
        ]
        .into_iter()
        .map(|(key, value)| (key.to_string(), value.to_string()))
        .collect()
    }

    #[test]
    fn assertions_are_bound_to_steam_and_to_our_return_address() {
        let claimed = "https://steamcommunity.com/openid/id/76561197960287930";
        assert_eq!(
            claimed_steam_id(&assertion(claimed), BACK).as_deref(),
            Ok("76561197960287930")
        );
        assert_eq!(
            claimed_steam_id(
                &assertion(claimed),
                "https://chat.example.org/api/v1/connections/steam/callback?state=other.s"
            ),
            Err(Failure::Malformed),
            "another flow's return address"
        );
        let mut forged = assertion(claimed);
        forged[2].1 = "https://evil.example.org/openid/login".into();
        assert_eq!(claimed_steam_id(&forged, BACK), Err(Failure::Malformed));
        let mut unsigned = assertion(claimed);
        unsigned[8].1 = "signed,claimed_id,identity".into();
        assert_eq!(claimed_steam_id(&unsigned, BACK), Err(Failure::Malformed));
        let mut doubled = assertion(claimed);
        doubled.push((
            "openid.claimed_id".into(),
            "https://steamcommunity.com/openid/id/76561197960287931".into(),
        ));
        assert_eq!(claimed_steam_id(&doubled, BACK), Err(Failure::Malformed));
        assert_eq!(
            claimed_steam_id(&assertion("https://steamcommunity.com/openid/id/123"), BACK),
            Err(Failure::Malformed)
        );
        let mut cancelled = assertion(claimed);
        cancelled[1].1 = "cancel".into();
        assert_eq!(claimed_steam_id(&cancelled, BACK), Err(Failure::Refused));
        assert!(assertion_valid(
            b"ns:http://specs.openid.net/auth/2.0\nis_valid:true\n"
        ));
        assert!(!assertion_valid(
            b"ns:http://specs.openid.net/auth/2.0\nis_valid:false\n"
        ));
        assert!(!assertion_valid(b"is_valid:true\n"));
    }

    #[test]
    fn summaries_give_the_persona_and_creation_date() {
        let identity = identity_of(
            br#"{"response":{"players":[{"steamid":"76561197960287930","personaname":"Rabscuttle","timecreated":1063407589}]}}"#,
            "76561197960287930",
        )
        .expect("identity");
        assert_eq!(identity.name, "Rabscuttle");
        assert_eq!(identity.metadata.member_since, Some(1_063_407_589));
        assert_eq!(
            identity.profile_url.as_deref(),
            Some("https://steamcommunity.com/profiles/76561197960287930")
        );
        assert_eq!(
            identity_of(br#"{"response":{"players":[]}}"#, "76561197960287930"),
            Err(Failure::Malformed)
        );
    }
}
