use super::generate_token;
use sha2::{Digest, Sha256};

const CODE_CHARS: usize = 64;

pub struct OneTimeCode {
    pub raw: String,
    pub digest: [u8; 32],
}

impl OneTimeCode {
    pub fn fresh() -> Self {
        let raw = generate_token();
        let digest = Sha256::digest(raw.as_bytes()).into();
        Self { raw, digest }
    }

    pub fn hash(&self) -> String {
        hex::encode(self.digest)
    }
}

pub fn code_digest(raw: &str) -> Option<[u8; 32]> {
    (raw.len() == CODE_CHARS).then(|| Sha256::digest(raw.as_bytes()).into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_code_holds_256_random_bits_and_is_known_by_its_digest_only() {
        let first = OneTimeCode::fresh();
        let second = OneTimeCode::fresh();
        assert_eq!(first.raw.len(), CODE_CHARS);
        assert!(first.raw.bytes().all(|byte| byte.is_ascii_hexdigit()));
        assert_ne!(first.raw, second.raw);
        assert_eq!(code_digest(&first.raw), Some(first.digest));
        assert_eq!(first.hash(), hex::encode(first.digest));
        assert_eq!(code_digest(&first.raw[1..]), None);
        assert_eq!(code_digest(""), None);
    }
}
