use crate::api::mention_scan::{self, Reference};
use crate::gateway::presence;
use crate::state::AppState;
use aes_gcm::aead::{Aead, KeyInit, Nonce};
use aes_gcm::Aes128Gcm;
use hkdf::Hkdf;
use p256::ecdsa::signature::Signer;
use p256::ecdsa::{Signature, SigningKey};
use p256::elliptic_curve::sec1::ToSec1Point;
use p256::{PublicKey, SecretKey};
use rand::RngCore;
use rcord_db::repos::push::{self as push_repo, StoredSubscription, VapidKeys};
use rcord_db::repos::{
    channels, close_friends, friends, guilds, ignores, message_requests, preferences, roles, users,
};
use rcord_proto::activity::ACTIVITY_LINK_PREFIX;
use rcord_proto::e2ee::{decode_base64url, encode_base64url};
use rcord_proto::ids::{ChannelId, GuildId, MessageId, RoleId, UserId};
use rcord_proto::preferences::StreamerMode;
use rcord_proto::push::{
    clipped, notification_decision, NotifyContext, NotifyDecision, PushPayload, PUSH_AUTH_BYTES,
    PUSH_BODY_MAX_CHARS, PUSH_TITLE_MAX_CHARS, PUSH_TTL_SECS, PUSH_UA_KEY_BYTES,
};
use reqwest::Url;
use sha2::Sha256;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use tokio::sync::{OnceCell, Semaphore};

pub const RECORD_SIZE: u32 = 4096;
pub const VAPID_LIFETIME_SECS: u64 = 12 * 3_600;
const PUBLIC_KEY_BYTES: u8 = 65;
const ACTIVITY_INVITATION: &str = "Invitation à une activité";
pub const SPOILER_MASK: &str = "Spoiler";
pub const VEILED_TITLE: &str = "rcord";
pub const VEILED_MESSAGE: &str = "Nouveau message";
pub const VEILED_FRIEND_ONLINE: &str = "Un de vos amis vient de se connecter.";
const HIDDEN_CHANNEL: &str = "#salon inaccessible";
const REFERENCES_MAX: usize = 32;
const DELIVERY_LANES: usize = 4;
const DROP_AFTER_FAILURES: u32 = 5;
const KEY_INFO: &[u8] = b"WebPush: info\0";
const CEK_INFO: &[u8] = b"Content-Encoding: aes128gcm\0";
const NONCE_INFO: &[u8] = b"Content-Encoding: nonce\0";

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum PushError {
    #[error("the subscription key is not a P-256 point")]
    Key,
    #[error("the payload is too large for one record")]
    TooLarge,
    #[error("the payload could not be encrypted")]
    Cipher,
}

pub fn random_secret() -> SecretKey {
    loop {
        let mut bytes = [0u8; 32];
        rand::thread_rng().fill_bytes(&mut bytes);
        if let Ok(secret) = SecretKey::from_slice(&bytes) {
            return secret;
        }
    }
}

pub fn public_point(secret: &SecretKey) -> Vec<u8> {
    secret.public_key().to_sec1_point(false).as_bytes().to_vec()
}

pub fn valid_subscription_keys(p256dh: &[u8], auth: &[u8]) -> bool {
    p256dh.len() == PUSH_UA_KEY_BYTES
        && p256dh.first() == Some(&0x04)
        && auth.len() == PUSH_AUTH_BYTES
        && PublicKey::from_sec1_bytes(p256dh).is_ok()
}

pub fn encrypt(
    plaintext: &[u8],
    ua_public: &[u8],
    auth_secret: &[u8],
    ephemeral: &SecretKey,
    salt: [u8; 16],
) -> Result<Vec<u8>, PushError> {
    if plaintext.len() + 17 > RECORD_SIZE as usize {
        return Err(PushError::TooLarge);
    }
    let ua = PublicKey::from_sec1_bytes(ua_public).map_err(|_| PushError::Key)?;
    let shared = ephemeral.diffie_hellman(&ua);
    let as_public = public_point(ephemeral);
    let mut key_info = KEY_INFO.to_vec();
    key_info.extend_from_slice(ua_public);
    key_info.extend_from_slice(&as_public);
    let mut ikm = [0u8; 32];
    Hkdf::<Sha256>::new(Some(auth_secret), shared.raw_secret_bytes().as_slice())
        .expand(&key_info, &mut ikm)
        .map_err(|_| PushError::Cipher)?;
    let content = Hkdf::<Sha256>::new(Some(&salt), &ikm);
    let mut cek = [0u8; 16];
    let mut nonce = [0u8; 12];
    content
        .expand(CEK_INFO, &mut cek)
        .map_err(|_| PushError::Cipher)?;
    content
        .expand(NONCE_INFO, &mut nonce)
        .map_err(|_| PushError::Cipher)?;
    let mut record = plaintext.to_vec();
    record.push(2);
    let cipher = Aes128Gcm::new_from_slice(&cek).map_err(|_| PushError::Cipher)?;
    let sealed = cipher
        .encrypt(&Nonce::<Aes128Gcm>::from(nonce), record.as_slice())
        .map_err(|_| PushError::Cipher)?;
    let mut body = Vec::with_capacity(21 + as_public.len() + sealed.len());
    body.extend_from_slice(&salt);
    body.extend_from_slice(&RECORD_SIZE.to_be_bytes());
    body.push(PUBLIC_KEY_BYTES);
    body.extend_from_slice(&as_public);
    body.extend_from_slice(&sealed);
    Ok(body)
}

pub struct VapidKey {
    signing: SigningKey,
    public: Vec<u8>,
}

impl VapidKey {
    pub fn from_keys(keys: &VapidKeys) -> Option<Self> {
        let secret = SecretKey::from_slice(&keys.private_key).ok()?;
        let public = public_point(&secret);
        (public == keys.public_key).then(|| Self {
            signing: SigningKey::from(secret),
            public,
        })
    }

    pub fn public_base64(&self) -> String {
        encode_base64url(&self.public)
    }

    pub fn token(&self, audience: &str, subject: &str, expires_at: u64) -> String {
        let header = encode_base64url(br#"{"typ":"JWT","alg":"ES256"}"#);
        let claims = serde_json::json!({ "aud": audience, "exp": expires_at, "sub": subject });
        let claims = encode_base64url(claims.to_string().as_bytes());
        let signed = format!("{header}.{claims}");
        let signature: Signature = self.signing.sign(signed.as_bytes());
        format!("{signed}.{}", encode_base64url(&signature.to_bytes()))
    }

    pub fn authorization(&self, endpoint: &Url, subject: &str, now: u64) -> Option<String> {
        let audience = endpoint.origin().ascii_serialization();
        if audience == "null" {
            return None;
        }
        let token = self.token(&audience, subject, now + VAPID_LIFETIME_SECS);
        Some(format!("vapid t={token}, k={}", self.public_base64()))
    }
}

pub struct PushService {
    key: OnceCell<Arc<VapidKey>>,
    lanes: Arc<Semaphore>,
}

impl Default for PushService {
    fn default() -> Self {
        Self {
            key: OnceCell::new(),
            lanes: Arc::new(Semaphore::new(DELIVERY_LANES)),
        }
    }
}

fn now_secs() -> i64 {
    i64::try_from(AppState::now_secs()).unwrap_or(i64::MAX)
}

impl PushService {
    pub async fn key(&self, state: &AppState) -> anyhow::Result<Arc<VapidKey>> {
        self.key
            .get_or_try_init(|| async {
                let pool = &state.db.pool;
                let stored = match push_repo::vapid_keys(pool).await? {
                    Some(stored) => stored,
                    None => {
                        let secret = random_secret();
                        let generated = VapidKeys {
                            private_key: secret.to_bytes().to_vec(),
                            public_key: public_point(&secret),
                        };
                        push_repo::store_vapid_keys(pool, &generated, now_secs()).await?
                    }
                };
                VapidKey::from_keys(&stored)
                    .map(Arc::new)
                    .ok_or_else(|| anyhow::anyhow!("the stored VAPID key is unusable"))
            })
            .await
            .cloned()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Origin {
    Channel {
        guild_id: GuildId,
        channel_id: ChannelId,
        channel_name: String,
        mentions: Vec<UserId>,
        roles: Vec<RoleId>,
        everyone: bool,
    },
    Dm {
        dm_id: ChannelId,
        recipients: Vec<UserId>,
        group: bool,
        encrypted: bool,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Delivery {
    pub author_id: UserId,
    pub launched_by: Option<UserId>,
    pub message_id: MessageId,
    pub content: String,
    pub silent: bool,
    pub origin: Origin,
}

impl Delivery {
    fn speakers(&self) -> impl Iterator<Item = UserId> {
        std::iter::once(self.author_id).chain(self.launched_by)
    }
}

pub fn notify(state: &AppState, delivery: Delivery) {
    let state = state.clone();
    tokio::spawn(async move {
        if let Err(error) = deliver(&state, delivery).await {
            tracing::warn!(%error, "push notifications could not be prepared");
        }
    });
}

fn link_of(delivery: &Delivery) -> String {
    match &delivery.origin {
        Origin::Channel {
            guild_id,
            channel_id,
            ..
        } => format!("/channels/{guild_id}/{channel_id}/{}", delivery.message_id),
        Origin::Dm { dm_id, .. } => format!("/channels/@me/{dm_id}/{}", delivery.message_id),
    }
}

pub fn masked(content: &str, spoiler: bool) -> String {
    if spoiler {
        SPOILER_MASK.to_string()
    } else {
        content.to_string()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Names {
    users: HashMap<u64, String>,
    roles: HashMap<u64, String>,
    channels: Vec<(ChannelId, GuildId, String)>,
}

impl Names {
    fn label(&self, reference: Reference, visible: &HashSet<ChannelId>) -> Option<String> {
        match reference {
            Reference::User(id) => self.users.get(&id).cloned(),
            Reference::Role(id) => self.roles.get(&id).cloned(),
            Reference::Channel(id) => Some(
                self.channels
                    .iter()
                    .find(|(channel_id, _, _)| {
                        channel_id.as_u64() == id && visible.contains(channel_id)
                    })
                    .map_or_else(
                        || HIDDEN_CHANNEL.to_string(),
                        |(_, _, name)| format!("#{name}"),
                    ),
            ),
        }
    }
}

fn role_label(name: &str) -> String {
    if name.starts_with('@') {
        name.to_string()
    } else {
        format!("@{name}")
    }
}

async fn names_of(state: &AppState, delivery: &Delivery) -> anyhow::Result<Names> {
    let pool = &state.db.pool;
    let mut names = Names::default();
    let (guild, members) = match &delivery.origin {
        Origin::Channel { guild_id, .. } => (Some(*guild_id), Vec::new()),
        Origin::Dm {
            encrypted: true, ..
        } => return Ok(names),
        Origin::Dm { recipients, .. } => {
            let mut members = recipients.clone();
            members.push(delivery.author_id);
            (None, members)
        }
    };
    let mut guild_roles = None;
    for reference in mention_scan::references(&delivery.content)
        .into_iter()
        .take(REFERENCES_MAX)
    {
        match reference {
            Reference::User(id) => {
                let user_id = UserId::from_u64(id);
                let known = match guild {
                    Some(guild_id) => guilds::is_member(pool, guild_id, user_id).await?,
                    None => members.contains(&user_id),
                };
                if known {
                    if let Some(user) = users::find_by_id(pool, user_id).await? {
                        names
                            .users
                            .insert(id, format!("@{}", author_label(Some(user))));
                    }
                }
            }
            Reference::Role(id) => {
                let Some(guild_id) = guild else {
                    continue;
                };
                if guild_roles.is_none() {
                    guild_roles = Some(roles::list(pool, guild_id).await?);
                }
                if let Some(role) = guild_roles
                    .iter()
                    .flatten()
                    .find(|role| role.id.as_u64() == id)
                {
                    names.roles.insert(id, role_label(&role.name));
                }
            }
            Reference::Channel(id) => {
                if let Some(channel) = channels::get(pool, ChannelId::from_u64(id)).await? {
                    names
                        .channels
                        .push((channel.id, channel.guild_id, channel.name));
                }
            }
        }
    }
    Ok(names)
}

async fn visible_channels(
    state: &AppState,
    names: &Names,
    user_id: UserId,
) -> anyhow::Result<HashSet<ChannelId>> {
    let mut visible = HashSet::new();
    for (channel_id, guild_id, _) in &names.channels {
        let viewers =
            roles::channel_viewers(&state.db.pool, *guild_id, *channel_id, &[user_id]).await?;
        if viewers.contains(&user_id) {
            visible.insert(*channel_id);
        }
    }
    Ok(visible)
}

fn shown(content: &str, names: &Names, visible: &HashSet<ChannelId>) -> String {
    if content.trim_start().starts_with(ACTIVITY_LINK_PREFIX) {
        ACTIVITY_INVITATION.to_string()
    } else {
        mention_scan::readable(content, &|reference| names.label(reference, visible))
    }
}

fn payload_of(
    delivery: &Delivery,
    author: &str,
    decision: NotifyDecision,
    names: &Names,
    visible: &HashSet<ChannelId>,
) -> PushPayload {
    let (title, tag, body) = match &delivery.origin {
        Origin::Channel {
            channel_id,
            channel_name,
            ..
        } => (
            format!("{author} · #{channel_name}"),
            format!("channel-{channel_id}"),
            shown(&delivery.content, names, visible),
        ),
        Origin::Dm {
            dm_id,
            encrypted,
            group,
            ..
        } => (
            if *group {
                format!("{author} · Groupe")
            } else {
                author.to_string()
            },
            format!("dm-{dm_id}"),
            if *encrypted {
                "Message chiffré de bout en bout".to_string()
            } else {
                shown(&delivery.content, names, visible)
            },
        ),
    };
    let body = clipped(&body, PUSH_BODY_MAX_CHARS);
    PushPayload {
        title: clipped(&title, PUSH_TITLE_MAX_CHARS),
        body: if body.is_empty() {
            VEILED_MESSAGE.to_string()
        } else {
            body
        },
        url: link_of(delivery),
        tag,
        vip: decision == NotifyDecision::Vip,
        silent: false,
    }
}

pub fn streamer_view(
    mode: Option<StreamerMode>,
    payload: PushPayload,
    veil: &str,
) -> Option<PushPayload> {
    let Some(mode) = mode else {
        return Some(payload);
    };
    if mode.silences_push() {
        return None;
    }
    let veiled = mode.veils_push();
    Some(PushPayload {
        title: if veiled {
            VEILED_TITLE.to_string()
        } else {
            payload.title
        },
        body: if veiled {
            veil.to_string()
        } else {
            payload.body
        },
        url: payload.url,
        tag: payload.tag,
        vip: payload.vip,
        silent: mode.hushes_push(),
    })
}

async fn candidates(state: &AppState, delivery: &Delivery) -> anyhow::Result<Vec<UserId>> {
    let pool = &state.db.pool;
    let listed = match &delivery.origin {
        Origin::Channel {
            guild_id,
            channel_id,
            ..
        } => {
            let subscribed = push_repo::subscribers_in_guild(pool, *guild_id).await?;
            roles::channel_viewers(pool, *guild_id, *channel_id, &subscribed).await?
        }
        Origin::Dm { recipients, .. } => recipients.clone(),
    };
    Ok(listed
        .into_iter()
        .filter(|user_id| {
            *user_id != delivery.author_id
                && Some(*user_id) != delivery.launched_by
                && !presence::is_connected(*user_id)
        })
        .collect())
}

async fn decision_for(
    state: &AppState,
    delivery: &Delivery,
    user_id: UserId,
) -> anyhow::Result<(NotifyDecision, Option<StreamerMode>)> {
    let pool = &state.db.pool;
    for speaker in delivery.speakers() {
        if friends::blocked_between(pool, user_id, speaker).await?
            || ignores::ignores(pool, user_id, speaker).await?
        {
            return Ok((NotifyDecision::Silent, None));
        }
    }
    let held = match &delivery.origin {
        Origin::Dm { dm_id, .. } => message_requests::is_held(pool, user_id, *dm_id).await?,
        Origin::Channel { .. } => false,
    };
    if held {
        return Ok((NotifyDecision::Silent, None));
    }
    let settings = preferences::settings(pool, user_id).await?;
    let status = users::presence_status(pool, user_id).await?;
    let close_friend = close_friends::list(pool, user_id)
        .await?
        .contains(&delivery.author_id);
    let context = match &delivery.origin {
        Origin::Channel {
            guild_id,
            channel_id,
            mentions,
            roles: mentioned_roles,
            everyone,
            ..
        } => {
            let role = if mentioned_roles.is_empty() {
                false
            } else {
                roles::member_role_ids(pool, *guild_id, user_id)
                    .await?
                    .iter()
                    .any(|role_id| mentioned_roles.contains(role_id))
            };
            NotifyContext::Channel {
                guild_id: Some(*guild_id),
                channel_id: *channel_id,
                personal: mentions.contains(&user_id),
                role,
                everyone: *everyone,
                silent: delivery.silent,
            }
        }
        Origin::Dm { dm_id, .. } => NotifyContext::Dm {
            dm_id: *dm_id,
            silent: delivery.silent,
        },
    };
    Ok((
        notification_decision(&settings, status, &context, now_secs(), close_friend),
        settings.ui.streamer_mode,
    ))
}

fn author_label(user: Option<rcord_proto::rest::User>) -> String {
    user.map(|user| user.display_name.unwrap_or(user.username))
        .unwrap_or_else(|| "rcord".to_string())
}

fn signed(author: String, launcher: Option<rcord_proto::rest::User>) -> String {
    match launcher {
        Some(launcher) => format!(
            "{author} (application), utilisée par {}",
            author_label(Some(launcher))
        ),
        None => author,
    }
}

async fn deliver(state: &AppState, delivery: Delivery) -> anyhow::Result<usize> {
    let recipients = candidates(state, &delivery).await?;
    if recipients.is_empty() {
        return Ok(0);
    }
    let pool = &state.db.pool;
    let launcher = match delivery.launched_by {
        Some(launcher) => users::find_by_id(pool, launcher).await?,
        None => None,
    };
    let author = signed(
        author_label(users::find_by_id(pool, delivery.author_id).await?),
        launcher,
    );
    let names = names_of(state, &delivery).await?;
    let mut sent = 0;
    for user_id in recipients {
        let (decision, streamer) = decision_for(state, &delivery, user_id).await?;
        if !decision.delivers() {
            continue;
        }
        let visible = visible_channels(state, &names, user_id).await?;
        let Some(payload) = streamer_view(
            streamer,
            payload_of(&delivery, &author, decision, &names, &visible),
            VEILED_MESSAGE,
        ) else {
            continue;
        };
        sent += send_to_user(state, user_id, &payload).await?;
    }
    Ok(sent)
}

pub async fn send_to_user(
    state: &AppState,
    user_id: UserId,
    payload: &PushPayload,
) -> anyhow::Result<usize> {
    let pool = &state.db.pool;
    let subscriptions = push_repo::live_for(pool, user_id, now_secs()).await?;
    if subscriptions.is_empty() {
        return Ok(0);
    }
    let key = state.push.key(state).await?;
    let plaintext = serde_json::to_vec(payload)?;
    let mut sent = 0;
    for subscription in subscriptions {
        let _lane = state.push.lanes.acquire().await?;
        match send_one(state, &key, &subscription, &plaintext, payload.vip).await {
            Ok(true) => {
                push_repo::delivered(pool, subscription.id, now_secs()).await?;
                sent += 1;
            }
            Ok(false) => {
                push_repo::remove(pool, subscription.id).await?;
            }
            Err(reason) => {
                tracing::info!(%reason, "a push notification was not accepted");
                push_repo::failed(pool, subscription.id, DROP_AFTER_FAILURES).await?;
            }
        }
    }
    Ok(sent)
}

async fn send_one(
    state: &AppState,
    key: &VapidKey,
    subscription: &StoredSubscription,
    plaintext: &[u8],
    vip: bool,
) -> Result<bool, String> {
    let endpoint = Url::parse(&subscription.endpoint).map_err(|_| "invalid endpoint")?;
    let mut salt = [0u8; 16];
    rand::thread_rng().fill_bytes(&mut salt);
    let body = encrypt(
        plaintext,
        &subscription.p256dh,
        &subscription.auth,
        &random_secret(),
        salt,
    )
    .map_err(|error| error.to_string())?;
    let subject = format!("https://{}", state.config.public_host);
    let authorization = key
        .authorization(&endpoint, &subject, AppState::now_secs())
        .ok_or("the endpoint has no origin")?;
    let headers = [
        ("authorization", authorization),
        ("content-encoding", "aes128gcm".to_string()),
        ("content-type", "application/octet-stream".to_string()),
        ("ttl", PUSH_TTL_SECS.to_string()),
        ("urgency", if vip { "high" } else { "normal" }.to_string()),
    ];
    let status = state
        .outbound
        .post(&endpoint, &headers, body)
        .await
        .map_err(|refusal| refusal.to_string())?;
    match status {
        200..=202 => Ok(true),
        404 | 410 => Ok(false),
        other => Err(format!("the push service answered {other}")),
    }
}

pub fn decoded_key(text: &str) -> Option<Vec<u8>> {
    decode_base64url(text.trim().trim_end_matches('='))
}

#[cfg(test)]
mod tests {
    use super::*;
    use p256::ecdsa::signature::Verifier;
    use p256::ecdsa::VerifyingKey;

    fn bytes(text: &str) -> Vec<u8> {
        decode_base64url(text).expect("base64url")
    }

    #[test]
    fn streamer_mode_silences_veils_or_hushes_a_push() {
        let payload = PushPayload {
            title: "alice · #général".into(),
            body: "Rendez-vous à 20 h chez moi".into(),
            url: "/channels/1/2/3".into(),
            tag: "channel-2".into(),
            vip: true,
            silent: false,
        };
        let mode = StreamerMode {
            enabled: true,
            hide_invites: true,
            hide_personal: true,
            mute_notifications: false,
            mute_sounds: true,
        };
        assert_eq!(
            streamer_view(None, payload.clone(), VEILED_MESSAGE),
            Some(payload.clone())
        );
        let veiled = streamer_view(Some(mode), payload.clone(), VEILED_MESSAGE).expect("veiled");
        assert_eq!(
            (veiled.title.as_str(), veiled.body.as_str()),
            (VEILED_TITLE, VEILED_MESSAGE)
        );
        assert_eq!(
            (veiled.url.as_str(), veiled.tag.as_str()),
            ("/channels/1/2/3", "channel-2")
        );
        assert!(veiled.silent && veiled.vip);
        let shown = StreamerMode {
            hide_personal: false,
            mute_sounds: false,
            ..mode
        };
        assert_eq!(
            streamer_view(Some(shown), payload.clone(), VEILED_MESSAGE),
            Some(payload.clone())
        );
        let muted = StreamerMode {
            mute_notifications: true,
            ..mode
        };
        assert_eq!(
            streamer_view(Some(muted), payload.clone(), VEILED_MESSAGE),
            None
        );
        let off = StreamerMode {
            enabled: false,
            ..muted
        };
        assert_eq!(
            streamer_view(Some(off), payload.clone(), VEILED_FRIEND_ONLINE),
            Some(payload)
        );
    }

    #[test]
    fn encryption_matches_the_rfc_8291_appendix_vector() {
        let plaintext = bytes("V2hlbiBJIGdyb3cgdXAsIEkgd2FudCB0byBiZSBhIHdhdGVybWVsb24");
        let as_private =
            SecretKey::from_slice(&bytes("yfWPiYE-n46HLnH0KqZOF1fJJU3MYrct3AELtAQ-oRw"))
                .expect("as private key");
        assert_eq!(
            encode_base64url(&public_point(&as_private)),
            "BP4z9KsN6nGRTbVYI_c7VJSPQTBtkgcy27mlmlMoZIIgDll6e3vCYLocInmYWAmS6TlzAC8wEqKK6PBru3jl7A8"
        );
        let ua_public = bytes(
            "BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcxaOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4",
        );
        let auth = bytes("BTBZMqHH6r4Tts7J_aSIgg");
        let salt: [u8; 16] = bytes("DGv6ra1nlYgDCS1FRnbzlw")
            .try_into()
            .expect("16-byte salt");
        assert!(valid_subscription_keys(&ua_public, &auth));
        let body = encrypt(&plaintext, &ua_public, &auth, &as_private, salt).expect("encrypted");
        let expected_header = bytes(
            "DGv6ra1nlYgDCS1FRnbzlwAAEABBBP4z9KsN6nGRTbVYI_c7VJSPQTBtkgcy27mlmlMoZIIgDll6e3vCYLocInmYWAmS6TlzAC8wEqKK6PBru3jl7A8",
        );
        let expected_ciphertext =
            bytes("8pfeW0KbunFT06SuDKoJH9Ql87S1QUrdirN6GcG7sFz1y1sqLgVi1VhjVkHsUoEsbI_0LpXMuGvnzQ");
        assert_eq!(expected_header.len(), 86);
        assert_eq!(&body[..86], expected_header.as_slice());
        assert_eq!(&body[86..], expected_ciphertext.as_slice());
    }

    #[test]
    fn keys_and_payloads_outside_the_rules_are_refused() {
        let secret = random_secret();
        let public = public_point(&secret);
        assert_eq!(public.len(), 65);
        assert_eq!(public[0], 0x04);
        assert!(!valid_subscription_keys(&public[..64], &[0; 16]));
        assert!(!valid_subscription_keys(&public, &[0; 15]));
        let mut off_curve = public.clone();
        off_curve[40] ^= 0xff;
        assert!(!valid_subscription_keys(&off_curve, &[0; 16]));
        assert_eq!(
            encrypt(
                &vec![0; 4_080],
                &public,
                &[0; 16],
                &random_secret(),
                [0; 16]
            ),
            Err(PushError::TooLarge)
        );
        assert_eq!(decoded_key("AQID=="), Some(vec![1, 2, 3]));
    }

    #[test]
    fn vapid_tokens_are_es256_signed_for_the_endpoint_origin() {
        let secret = random_secret();
        let keys = VapidKeys {
            private_key: secret.to_bytes().to_vec(),
            public_key: public_point(&secret),
        };
        let key = VapidKey::from_keys(&keys).expect("vapid key");
        assert!(VapidKey::from_keys(&VapidKeys {
            public_key: public_point(&random_secret()),
            ..keys.clone()
        })
        .is_none());
        let endpoint = Url::parse("https://push.example:8443/send/abc").expect("endpoint");
        let header = key
            .authorization(&endpoint, "https://chat.example", 1_000)
            .expect("authorization");
        let (token, public) = header
            .strip_prefix("vapid t=")
            .and_then(|rest| rest.split_once(", k="))
            .expect("vapid header");
        assert_eq!(public, key.public_base64());
        let parts: Vec<&str> = token.split('.').collect();
        assert_eq!(parts.len(), 3);
        let claims: serde_json::Value =
            serde_json::from_slice(&bytes(parts[1])).expect("claims json");
        assert_eq!(claims["aud"], "https://push.example:8443");
        assert_eq!(claims["sub"], "https://chat.example");
        assert_eq!(claims["exp"], 1_000 + VAPID_LIFETIME_SECS);
        let signature_bytes = bytes(parts[2]);
        assert_eq!(signature_bytes.len(), 64);
        let signature = Signature::from_slice(&signature_bytes).expect("raw signature");
        let verifying = VerifyingKey::from_sec1_bytes(&keys.public_key).expect("verifying key");
        assert!(verifying
            .verify(format!("{}.{}", parts[0], parts[1]).as_bytes(), &signature)
            .is_ok());
    }

    #[tokio::test]
    async fn nobody_is_told_of_an_answer_run_by_a_person_they_blocked_or_ignore() {
        let state = AppState::new(
            rcord_db::Db::connect("sqlite::memory:")
                .await
                .expect("a database in memory"),
            crate::config::Config {
                http_bind: std::net::SocketAddr::from(([127, 0, 0, 1], 0)),
                database_url: "sqlite::memory:".into(),
                attachment_dir: std::env::temp_dir(),
                data_dir: std::env::temp_dir(),
                public_host: "127.0.0.1".into(),
                voice_public_port: 50_000,
                session_ttl_secs: 3_600,
                max_ws_connections: 32,
                voice_token_secret: String::new(),
                voice_token_ttl_secs: 120,
                voice_control_addr: None,
                stun_servers: Vec::new(),
                gateway_heartbeat_ms: crate::config::DEFAULT_GATEWAY_HEARTBEAT_MS,
                gateway_event_buffer: 1 << 14,
                attachment_url_secret: crate::config::random_secret(),
                attachment_url_ttl_secs: crate::config::DEFAULT_ATTACHMENT_URL_TTL_SECS,
            },
        );
        let pool = &state.db.pool;
        let person = UserId::from_u64;
        for id in 1..=5 {
            sqlx::query(
                "INSERT INTO users (id, username, username_canonical, password_hash)
                 VALUES (?1, 'compte' || ?1, 'compte' || ?1, 'x')",
            )
            .bind(id)
            .execute(pool)
            .await
            .expect("user");
        }
        let (robot, launcher) = (person(1), person(2));
        let (blocks, blocked, ignores, friend) = (person(3), launcher, person(4), person(5));
        friends::block(pool, blocks, blocked).await.expect("block");
        ignores::add(pool, ignores, launcher, 0)
            .await
            .expect("ignore");
        let delivery = |launched_by| Delivery {
            author_id: robot,
            launched_by,
            message_id: MessageId::from_u64(9),
            content: "C'est l'heure".into(),
            silent: false,
            origin: Origin::Dm {
                dm_id: ChannelId::from_u64(4),
                recipients: vec![blocks, ignores, friend],
                group: true,
                encrypted: false,
            },
        };
        for (reader, told) in [(blocks, false), (ignores, false), (friend, true)] {
            for (launched_by, expected) in [(Some(launcher), told), (None, true)] {
                let (decision, _) = decision_for(&state, &delivery(launched_by), reader)
                    .await
                    .expect("decision");
                assert_eq!(decision.delivers(), expected, "{reader} {launched_by:?}");
            }
        }
    }

    #[test]
    fn the_answer_of_a_personal_application_says_what_it_is_and_who_ran_it() {
        let person = |name: &str| -> rcord_proto::rest::User {
            serde_json::from_value(serde_json::json!({
                "id": "7", "username": "compte", "display_name": name,
            }))
            .expect("user")
        };
        assert_eq!(signed("Rappels".into(), None), "Rappels");
        let author = signed("Rappels".into(), Some(person("Alice")));
        assert_eq!(author, "Rappels (application), utilisée par Alice");
        let delivery = Delivery {
            author_id: UserId::from_u64(1),
            launched_by: Some(UserId::from_u64(7)),
            message_id: MessageId::from_u64(9),
            content: "C'est l'heure".into(),
            silent: false,
            origin: Origin::Dm {
                dm_id: ChannelId::from_u64(4),
                recipients: vec![],
                group: true,
                encrypted: false,
            },
        };
        let title = |author: &str| {
            payload_of(
                &delivery,
                author,
                NotifyDecision::Normal,
                &Names::default(),
                &HashSet::new(),
            )
            .title
        };
        assert_eq!(
            title(&author),
            "Rappels (application), utilisée par Alice · Groupe"
        );
        let long = signed("R".repeat(32), Some(person(&"A".repeat(32))));
        assert!(title(&long).starts_with(&format!(
            "{} (application), utilisée par AAAA",
            "R".repeat(32)
        )));
    }

    #[test]
    fn a_hidden_block_of_a_layout_never_reaches_a_notification() {
        let nodes: Vec<rcord_proto::layout::LayoutComponent> =
            serde_json::from_value(serde_json::json!([
                { "type": "text_display", "content": "*Avant" },
                { "type": "container", "spoiler": true, "components": [
                    { "type": "text_display", "content": "Fin\n## Le jardinier\n> *avoue\n-# hier" }
                ] }
            ]))
            .expect("layout");
        let stored = rcord_proto::layout::readable(&nodes);
        let body = shown(&stored, &Names::default(), &HashSet::new());
        assert!(body.contains("Avant"), "{body}");
        for word in ["Fin", "jardinier", "avoue", "hier"] {
            assert!(!body.contains(word), "{word} is told by {body}");
        }
    }

    #[test]
    fn payloads_name_the_place_and_hide_sealed_content() {
        let channel = Delivery {
            author_id: UserId::from_u64(1),
            launched_by: None,
            message_id: MessageId::from_u64(9),
            content: "Bonjour   à tous".into(),
            silent: false,
            origin: Origin::Channel {
                guild_id: GuildId::from_u64(2),
                channel_id: ChannelId::from_u64(3),
                channel_name: "général".into(),
                mentions: vec![],
                roles: vec![],
                everyone: false,
            },
        };
        let payload = payload_of(
            &channel,
            "Alice",
            NotifyDecision::Normal,
            &Names::default(),
            &HashSet::new(),
        );
        assert_eq!(payload.title, "Alice · #général");
        assert_eq!(payload.body, "Bonjour à tous");
        assert_eq!(payload.url, "/channels/2/3/9");
        assert_eq!(payload.tag, "channel-3");
        assert!(!payload.vip);
        let sealed = Delivery {
            content: "secret".into(),
            origin: Origin::Dm {
                dm_id: ChannelId::from_u64(4),
                recipients: vec![],
                group: false,
                encrypted: true,
            },
            ..channel
        };
        let payload = payload_of(
            &sealed,
            "Alice",
            NotifyDecision::Vip,
            &Names::default(),
            &HashSet::new(),
        );
        assert!(!payload.body.contains("secret"));
        assert_eq!(payload.url, "/channels/@me/4/9");
        assert!(payload.vip);
        let invitation = Delivery {
            content: format!("{ACTIVITY_LINK_PREFIX}123071902611673088"),
            origin: Origin::Dm {
                dm_id: ChannelId::from_u64(4),
                recipients: vec![],
                group: false,
                encrypted: false,
            },
            ..sealed
        };
        let payload = payload_of(
            &invitation,
            "Alice",
            NotifyDecision::Normal,
            &Names::default(),
            &HashSet::new(),
        );
        assert_eq!(payload.body, ACTIVITY_INVITATION);
        let spoiled = Delivery {
            content: masked("Le héros meurt à la fin", true),
            ..invitation
        };
        let payload = payload_of(
            &spoiled,
            "Alice",
            NotifyDecision::Normal,
            &Names::default(),
            &HashSet::new(),
        );
        assert_eq!(payload.body, SPOILER_MASK);
        assert!(!payload.body.contains("héros"));
        assert_eq!(masked("Bonjour", false), "Bonjour");
    }
}
