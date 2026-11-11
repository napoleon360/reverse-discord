use rcord_proto::ids::AttachmentId;
use rcord_proto::voice::{constant_time_eq, hmac_sha256};

const CONTEXT: &[u8] = b"rcord.attachment.url.v1";
const SIGNATURE_HEX_LEN: usize = 64;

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

fn mac(secret: &str, id: AttachmentId, variant: Variant, exp: u64) -> [u8; 32] {
    hmac_sha256(
        secret.as_bytes(),
        &[
            CONTEXT,
            &id.as_u64().to_be_bytes(),
            &[variant.tag()],
            &exp.to_be_bytes(),
        ],
    )
}

pub fn expiry(now_secs: u64, ttl_secs: u64) -> u64 {
    let ttl = ttl_secs.max(1);
    (now_secs / ttl).saturating_add(2).saturating_mul(ttl)
}

pub fn sign(secret: &str, id: AttachmentId, variant: Variant, exp: u64) -> String {
    hex::encode(mac(secret, id, variant, exp))
}

pub fn verify(
    secret: &str,
    id: AttachmentId,
    variant: Variant,
    exp: u64,
    signature: &str,
    now_secs: u64,
) -> bool {
    if secret.is_empty() || now_secs >= exp || signature.len() != SIGNATURE_HEX_LEN {
        return false;
    }
    match hex::decode(signature) {
        Ok(raw) => constant_time_eq(&raw, &mac(secret, id, variant, exp)),
        Err(_) => false,
    }
}

pub fn path(secret: &str, id: AttachmentId, variant: Variant, exp: u64) -> String {
    let signature = sign(secret, id, variant, exp);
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
    fn signatures_bind_the_attachment_the_variant_and_the_expiry() {
        let signature = sign(SECRET, ID, Variant::Original, 1_000);
        assert_eq!(signature.len(), SIGNATURE_HEX_LEN);
        assert!(verify(
            SECRET,
            ID,
            Variant::Original,
            1_000,
            &signature,
            999
        ));
        assert!(!verify(
            SECRET,
            ID,
            Variant::Original,
            1_000,
            &signature,
            1_000
        ));
        assert!(!verify(
            SECRET,
            ID,
            Variant::Thumbnail,
            1_000,
            &signature,
            999
        ));
        assert!(!verify(
            SECRET,
            ID,
            Variant::Original,
            1_001,
            &signature,
            999
        ));
        assert!(!verify(
            SECRET,
            AttachmentId::from_u64(43),
            Variant::Original,
            1_000,
            &signature,
            999
        ));
        assert!(!verify(
            "another secret entirely, also long",
            ID,
            Variant::Original,
            1_000,
            &signature,
            999
        ));
        assert!(!verify("", ID, Variant::Original, 1_000, &signature, 999));
        for forged in ["", "zz", &signature[2..], &format!("{signature}00")] {
            assert!(!verify(SECRET, ID, Variant::Original, 1_000, forged, 999));
        }
        let mut flipped = signature.clone().into_bytes();
        flipped[0] = if flipped[0] == b'0' { b'1' } else { b'0' };
        let flipped = String::from_utf8(flipped).expect("hexadecimal signature");
        assert!(!verify(SECRET, ID, Variant::Original, 1_000, &flipped, 999));
    }

    #[test]
    fn paths_carry_the_expiry_and_a_signature_per_variant() {
        let original = path(SECRET, ID, Variant::Original, 1_000);
        let thumbnail = path(SECRET, ID, Variant::Thumbnail, 1_000);
        assert!(original.starts_with("/api/v1/attachments/42/download?exp=1000&sig="));
        assert!(thumbnail.starts_with("/api/v1/attachments/42/download?thumb=1&exp=1000&sig="));
        let signature = |url: &str| url.rsplit("sig=").next().map(str::to_string);
        assert_ne!(signature(&original), signature(&thumbnail));
        assert_eq!(
            signature(&original),
            Some(sign(SECRET, ID, Variant::Original, 1_000))
        );
    }
}
