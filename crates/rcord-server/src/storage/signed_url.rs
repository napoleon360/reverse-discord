use rand::RngCore;
use rcord_proto::ids::{AttachmentId, ChannelId, GuildId};
use rcord_proto::voice::{constant_time_eq, hmac_sha256};
use std::collections::HashMap;
use std::hash::Hash;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};

const CONTEXT: &[u8] = b"rcord.attachment.url.v2";
const SIGNATURE_HEX_LEN: usize = 64;
const BOOT_BYTES: usize = 16;
pub const STAMP_BYTES: usize = BOOT_BYTES + 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Variant {
    Original,
    Thumbnail,
}

impl Variant {
    const fn tag(self) -> u8 {
        match self {
            Self::Original => 0,
            Self::Thumbnail => 1,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UrlScope {
    Guild(GuildId),
    Dm(ChannelId),
    Private,
}

pub type Stamp = [u8; STAMP_BYTES];

pub struct AccessEpochs {
    boot: [u8; BOOT_BYTES],
    global: AtomicU64,
    guilds: Mutex<HashMap<GuildId, u64>>,
    dms: Mutex<HashMap<ChannelId, u64>>,
}

impl Default for AccessEpochs {
    fn default() -> Self {
        let mut boot = [0u8; BOOT_BYTES];
        rand::thread_rng().fill_bytes(&mut boot);
        Self {
            boot,
            global: AtomicU64::new(0),
            guilds: Mutex::new(HashMap::new()),
            dms: Mutex::new(HashMap::new()),
        }
    }
}

fn epoch_of<K: Eq + Hash>(epochs: &Mutex<HashMap<K, u64>>, key: &K) -> u64 {
    let epochs = epochs.lock().unwrap_or_else(PoisonError::into_inner);
    epochs.get(key).copied().unwrap_or(0)
}

fn revoke_in<K: Eq + Hash>(epochs: &Mutex<HashMap<K, u64>>, key: K) {
    let mut epochs = epochs.lock().unwrap_or_else(PoisonError::into_inner);
    let epoch = epochs.entry(key).or_insert(0);
    *epoch = epoch.wrapping_add(1);
}

impl AccessEpochs {
    pub fn stamp(&self, scope: UrlScope) -> Stamp {
        let place = match scope {
            UrlScope::Guild(guild_id) => epoch_of(&self.guilds, &guild_id),
            UrlScope::Dm(dm_id) => epoch_of(&self.dms, &dm_id),
            UrlScope::Private => 0,
        };
        let mut stamp = [0u8; STAMP_BYTES];
        stamp[..BOOT_BYTES].copy_from_slice(&self.boot);
        stamp[BOOT_BYTES..BOOT_BYTES + 8]
            .copy_from_slice(&self.global.load(Ordering::Acquire).to_be_bytes());
        stamp[BOOT_BYTES + 8..].copy_from_slice(&place.to_be_bytes());
        stamp
    }

    pub fn revoke_guild(&self, guild_id: GuildId) {
        revoke_in(&self.guilds, guild_id);
    }

    pub fn revoke_dm(&self, dm_id: ChannelId) {
        revoke_in(&self.dms, dm_id);
    }

    pub fn revoke_all(&self) {
        self.global.fetch_add(1, Ordering::AcqRel);
    }
}

fn mac(secret: &str, id: AttachmentId, variant: Variant, exp: u64, stamp: &Stamp) -> [u8; 32] {
    hmac_sha256(
        secret.as_bytes(),
        &[
            CONTEXT,
            &id.as_u64().to_be_bytes(),
            &[variant.tag()],
            &exp.to_be_bytes(),
            stamp,
        ],
    )
}

pub fn expiry(now_secs: u64, ttl_secs: u64) -> u64 {
    let ttl = ttl_secs.max(1);
    (now_secs / ttl).saturating_add(2).saturating_mul(ttl)
}

pub fn sign(secret: &str, id: AttachmentId, variant: Variant, exp: u64, stamp: &Stamp) -> String {
    hex::encode(mac(secret, id, variant, exp, stamp))
}

pub struct Presented<'a> {
    pub variant: Variant,
    pub exp: u64,
    pub signature: &'a str,
}

pub fn verify(
    secret: &str,
    id: AttachmentId,
    presented: &Presented<'_>,
    stamp: &Stamp,
    now_secs: u64,
) -> bool {
    if secret.is_empty()
        || now_secs >= presented.exp
        || presented.signature.len() != SIGNATURE_HEX_LEN
    {
        return false;
    }
    match hex::decode(presented.signature) {
        Ok(raw) => constant_time_eq(
            &raw,
            &mac(secret, id, presented.variant, presented.exp, stamp),
        ),
        Err(_) => false,
    }
}

pub fn path(secret: &str, id: AttachmentId, variant: Variant, exp: u64, stamp: &Stamp) -> String {
    let signature = sign(secret, id, variant, exp, stamp);
    match variant {
        Variant::Original => {
            format!("/api/v1/attachments/{id}/download?exp={exp}&sig={signature}")
        }
        Variant::Thumbnail => {
            format!("/api/v1/attachments/{id}/download?thumb=1&exp={exp}&sig={signature}")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECRET: &str = "rcord attachment url test secret";
    const ID: AttachmentId = AttachmentId::from_u64(42);
    const GUILD: GuildId = GuildId::from_u64(7);
    const OTHER_GUILD: GuildId = GuildId::from_u64(8);

    fn presented(variant: Variant, exp: u64, signature: &str) -> Presented<'_> {
        Presented {
            variant,
            exp,
            signature,
        }
    }

    #[test]
    fn links_stay_valid_for_one_to_two_periods_and_are_stable_within_one() {
        assert_eq!(expiry(0, 3_600), 7_200);
        assert_eq!(expiry(3_599, 3_600), 7_200);
        assert_eq!(expiry(3_600, 3_600), 10_800);
        for now in [0u64, 1, 3_599, 3_600, 1_790_000_123] {
            let remaining = expiry(now, 3_600) - now;
            assert!((3_601..=7_200).contains(&remaining), "{now}");
        }
        assert_eq!(expiry(10, 0), 12);
        assert_eq!(expiry(u64::MAX, 3_600), u64::MAX);
    }

    #[test]
    fn signatures_bind_the_attachment_the_variant_the_expiry_and_the_stamp() {
        let epochs = AccessEpochs::default();
        let stamp = epochs.stamp(UrlScope::Guild(GUILD));
        let signature = sign(SECRET, ID, Variant::Original, 1_000, &stamp);
        assert_eq!(signature.len(), SIGNATURE_HEX_LEN);
        let original = presented(Variant::Original, 1_000, &signature);
        assert!(verify(SECRET, ID, &original, &stamp, 999));
        assert!(!verify(SECRET, ID, &original, &stamp, 1_000));
        assert!(!verify(
            SECRET,
            ID,
            &presented(Variant::Thumbnail, 1_000, &signature),
            &stamp,
            999
        ));
        assert!(!verify(
            SECRET,
            ID,
            &presented(Variant::Original, 1_001, &signature),
            &stamp,
            999
        ));
        assert!(!verify(
            SECRET,
            AttachmentId::from_u64(43),
            &original,
            &stamp,
            999
        ));
        assert!(!verify(
            "another secret entirely, also long",
            ID,
            &original,
            &stamp,
            999
        ));
        assert!(!verify("", ID, &original, &stamp, 999));
        let truncated = &signature[2..];
        let padded = format!("{signature}00");
        for forged in ["", "zz", truncated, padded.as_str()] {
            assert!(!verify(
                SECRET,
                ID,
                &presented(Variant::Original, 1_000, forged),
                &stamp,
                999
            ));
        }
        let mut flipped = signature.clone().into_bytes();
        flipped[0] = if flipped[0] == b'0' { b'1' } else { b'0' };
        let flipped = String::from_utf8(flipped).expect("hexadecimal signature");
        assert!(!verify(
            SECRET,
            ID,
            &presented(Variant::Original, 1_000, &flipped),
            &stamp,
            999
        ));
    }

    #[test]
    fn an_access_change_in_a_guild_revokes_its_links_and_only_its_links() {
        let epochs = AccessEpochs::default();
        let in_guild = epochs.stamp(UrlScope::Guild(GUILD));
        let elsewhere = epochs.stamp(UrlScope::Guild(OTHER_GUILD));
        let private = epochs.stamp(UrlScope::Private);
        assert_eq!(in_guild, epochs.stamp(UrlScope::Guild(GUILD)));
        epochs.revoke_guild(GUILD);
        assert_ne!(in_guild, epochs.stamp(UrlScope::Guild(GUILD)));
        assert_eq!(elsewhere, epochs.stamp(UrlScope::Guild(OTHER_GUILD)));
        assert_eq!(private, epochs.stamp(UrlScope::Private));
        let signature = sign(SECRET, ID, Variant::Original, 1_000, &in_guild);
        assert!(!verify(
            SECRET,
            ID,
            &presented(Variant::Original, 1_000, &signature),
            &epochs.stamp(UrlScope::Guild(GUILD)),
            999
        ));
        epochs.revoke_all();
        assert_ne!(elsewhere, epochs.stamp(UrlScope::Guild(OTHER_GUILD)));
        assert_ne!(private, epochs.stamp(UrlScope::Private));
    }

    #[test]
    fn a_restart_revokes_every_link() {
        let before = AccessEpochs::default();
        let after = AccessEpochs::default();
        assert_ne!(
            before.stamp(UrlScope::Guild(GUILD)),
            after.stamp(UrlScope::Guild(GUILD))
        );
        assert_ne!(
            before.stamp(UrlScope::Private),
            after.stamp(UrlScope::Private)
        );
    }

    #[test]
    fn paths_carry_the_expiry_and_a_signature_per_variant() {
        let stamp = AccessEpochs::default().stamp(UrlScope::Private);
        let original = path(SECRET, ID, Variant::Original, 1_000, &stamp);
        let thumbnail = path(SECRET, ID, Variant::Thumbnail, 1_000, &stamp);
        assert!(original.starts_with("/api/v1/attachments/42/download?exp=1000&sig="));
        assert!(thumbnail.starts_with("/api/v1/attachments/42/download?thumb=1&exp=1000&sig="));
        let signature = |url: &str| url.rsplit("sig=").next().map(str::to_string);
        assert_ne!(signature(&original), signature(&thumbnail));
        assert_eq!(
            signature(&original),
            Some(sign(SECRET, ID, Variant::Original, 1_000, &stamp))
        );
    }
}
