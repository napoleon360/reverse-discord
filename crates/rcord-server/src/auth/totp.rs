use hmac::{Hmac, Mac};
use rand::RngCore;
use rcord_proto::security::{BACKUP_CODE_COUNT, TOTP_DIGITS, TOTP_ISSUER, TOTP_PERIOD_SECS};
use rcord_proto::voice::constant_time_eq;
use sha1::Sha1;

const SECRET_BYTES: usize = 20;
const BASE32_ALPHABET: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
const BACKUP_ALPHABET: &[u8; 32] = b"abcdefghijklmnopqrstuvwxyz234567";
const BACKUP_CODE_CHARS: usize = 16;
const BACKUP_GROUP_CHARS: usize = 4;
const ALLOWED_DRIFT_STEPS: u64 = 1;
const SECRET_MAX_CHARS: usize = 128;
const CODE_INPUT_MAX_CHARS: usize = 64;
const CODE_DASHES: [char; 7] = [
    '-', '\u{2010}', '\u{2011}', '\u{2012}', '\u{2013}', '\u{2014}', '\u{2212}',
];

pub fn base32_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(5) * 8);
    let mut buffer: u32 = 0;
    let mut bits = 0u32;
    for &byte in bytes {
        buffer = (buffer << 8) | u32::from(byte);
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            out.push(char::from(
                BASE32_ALPHABET[((buffer >> bits) & 31) as usize],
            ));
        }
    }
    if bits > 0 {
        out.push(char::from(
            BASE32_ALPHABET[((buffer << (5 - bits)) & 31) as usize],
        ));
    }
    out
}

pub fn base32_decode(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() * 5 / 8);
    let mut buffer: u32 = 0;
    let mut bits = 0u32;
    for c in text.chars().filter(|c| !matches!(c, ' ' | '-' | '=')) {
        if !c.is_ascii() {
            return None;
        }
        let upper = c.to_ascii_uppercase() as u8;
        let value = BASE32_ALPHABET.iter().position(|&letter| letter == upper)? as u32;
        buffer = (buffer << 5) | value;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            out.push(((buffer >> bits) & 0xff) as u8);
        }
    }
    Some(out)
}

pub fn generate_secret() -> String {
    let mut bytes = [0u8; SECRET_BYTES];
    rand::thread_rng().fill_bytes(&mut bytes);
    base32_encode(&bytes)
}

pub fn hotp(key: &[u8], counter: u64) -> u32 {
    let mut mac = Hmac::<Sha1>::new_from_slice(key).expect("HMAC accepts keys of any length");
    mac.update(&counter.to_be_bytes());
    let digest = mac.finalize().into_bytes();
    let offset = usize::from(digest[digest.len() - 1] & 0x0f);
    let truncated = u32::from_be_bytes([
        digest[offset] & 0x7f,
        digest[offset + 1],
        digest[offset + 2],
        digest[offset + 3],
    ]);
    truncated % 10u32.pow(TOTP_DIGITS)
}

pub fn step_of(unix_secs: u64) -> u64 {
    unix_secs / TOTP_PERIOD_SECS
}

pub fn code_for_step(key: &[u8], step: u64) -> String {
    format!("{:0width$}", hotp(key, step), width = TOTP_DIGITS as usize)
}

pub fn is_code_separator(c: char) -> bool {
    c.is_whitespace() || CODE_DASHES.contains(&c)
}

fn compact(code: &str) -> Option<String> {
    if code.chars().count() > CODE_INPUT_MAX_CHARS {
        return None;
    }
    Some(code.chars().filter(|c| !is_code_separator(*c)).collect())
}

pub fn normalize_totp_code(code: &str) -> Option<String> {
    let compacted = compact(code)?;
    let valid = compacted.len() == TOTP_DIGITS as usize
        && compacted.bytes().all(|byte| byte.is_ascii_digit());
    valid.then_some(compacted)
}

pub fn is_totp_code(code: &str) -> bool {
    normalize_totp_code(code).is_some()
}

pub fn verify(secret: &str, code: &str, unix_secs: u64) -> Option<u64> {
    if secret.len() > SECRET_MAX_CHARS {
        return None;
    }
    let code = normalize_totp_code(code)?;
    let key = base32_decode(secret).filter(|key| !key.is_empty())?;
    let current = step_of(unix_secs);
    let mut matched = None;
    for step in current.saturating_sub(ALLOWED_DRIFT_STEPS)..=current + ALLOWED_DRIFT_STEPS {
        if constant_time_eq(code_for_step(&key, step).as_bytes(), code.as_bytes()) {
            matched = Some(step);
        }
    }
    matched
}

fn percent_encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

pub fn provisioning_uri(secret: &str, account: &str) -> String {
    let issuer = percent_encode(TOTP_ISSUER);
    format!(
        "otpauth://totp/{issuer}:{account}?secret={secret}&issuer={issuer}&algorithm=SHA1&digits={TOTP_DIGITS}&period={TOTP_PERIOD_SECS}",
        account = percent_encode(account),
    )
}

pub fn generate_backup_codes() -> Vec<String> {
    let mut rng = rand::thread_rng();
    (0..BACKUP_CODE_COUNT)
        .map(|_| {
            let mut raw = [0u8; BACKUP_CODE_CHARS];
            rng.fill_bytes(&mut raw);
            let letters: Vec<char> = raw
                .iter()
                .map(|byte| char::from(BACKUP_ALPHABET[usize::from(byte & 31)]))
                .collect();
            letters
                .chunks(BACKUP_GROUP_CHARS)
                .map(|group| group.iter().collect::<String>())
                .collect::<Vec<_>>()
                .join("-")
        })
        .collect()
}

pub fn normalize_backup_code(code: &str) -> Option<String> {
    let normalized = compact(code)?.to_ascii_lowercase();
    let valid = normalized.len() == BACKUP_CODE_CHARS
        && normalized
            .bytes()
            .all(|byte| BACKUP_ALPHABET.contains(&byte));
    valid.then_some(normalized)
}

#[cfg(test)]
mod tests {
    use super::*;

    const RFC_SECRET: &[u8] = b"12345678901234567890";

    #[test]
    fn hotp_matches_rfc_4226_appendix_d() {
        let expected = [
            755_224, 287_082, 359_152, 969_429, 338_314, 254_676, 287_922, 162_583, 399_871,
            520_489,
        ];
        for (counter, value) in expected.iter().enumerate() {
            assert_eq!(
                hotp(RFC_SECRET, counter as u64),
                *value,
                "counter {counter}"
            );
        }
    }

    #[test]
    fn totp_matches_rfc_6238_appendix_b_for_sha1() {
        let vectors = [
            (59u64, "94287082"),
            (1_111_111_109, "07081804"),
            (1_111_111_111, "14050471"),
            (1_234_567_890, "89005924"),
            (2_000_000_000, "69279037"),
            (20_000_000_000, "65353130"),
        ];
        for (time, eight_digits) in vectors {
            let six = &eight_digits[2..];
            assert_eq!(code_for_step(RFC_SECRET, step_of(time)), six, "time {time}");
        }
        let secret = base32_encode(RFC_SECRET);
        assert_eq!(secret, "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ");
        assert_eq!(verify(&secret, "287082", 59), Some(1));
        assert_eq!(verify(&secret, " 287082 ", 59), Some(1));
        assert_eq!(verify(&secret, "287 082", 59), Some(1));
        assert_eq!(verify(&secret, "287-082", 59), Some(1));
        assert_eq!(verify(&secret, "2 8 7\t0\u{a0}8\u{2013}2", 59), Some(1));
        assert_eq!(verify(&secret, "287 0820", 59), None);
        assert_eq!(verify(&secret, "287.082", 59), None);
        assert_eq!(
            verify(&secret, &format!("287082{}", " ".repeat(80)), 59),
            None
        );
        assert_eq!(verify(&secret, "287082", 89), Some(1));
        assert_eq!(verify(&secret, "287082", 30), Some(1));
        assert_eq!(verify(&secret, "287082", 0), Some(1));
        assert_eq!(verify(&secret, "287082", 90), None);
        assert_eq!(verify(&secret, "287083", 59), None);
        assert_eq!(verify(&secret, "28708", 59), None);
        assert_eq!(verify(&secret, "2870820", 59), None);
        assert_eq!(verify(&secret, "abcdef", 59), None);
        assert_eq!(verify("", "287082", 59), None);
        assert_eq!(verify("not base32!", "287082", 59), None);
    }

    #[test]
    fn base32_round_trips_and_accepts_lowercase_and_padding() {
        assert_eq!(base32_encode(b""), "");
        assert_eq!(base32_encode(b"f"), "MY");
        assert_eq!(base32_encode(b"foobar"), "MZXW6YTBOI");
        assert_eq!(base32_decode("mzxw6ytboi======"), Some(b"foobar".to_vec()));
        assert_eq!(base32_decode("MZXW-6YTB OI"), Some(b"foobar".to_vec()));
        assert_eq!(base32_decode("MZ1"), None);
        assert_eq!(base32_decode("MZŁ"), None);
        let secret = generate_secret();
        assert_eq!(secret.len(), 32);
        assert_eq!(
            base32_decode(&secret).map(|key| key.len()),
            Some(SECRET_BYTES)
        );
        assert_ne!(secret, generate_secret());
    }

    #[test]
    fn provisioning_uris_follow_the_key_uri_format() {
        assert_eq!(
            provisioning_uri("GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ", "alice"),
            "otpauth://totp/rcord:alice?secret=GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ&issuer=rcord&algorithm=SHA1&digits=6&period=30"
        );
        assert_eq!(
            provisioning_uri("AAAA", "zoé l'admin"),
            "otpauth://totp/rcord:zo%C3%A9%20l%27admin?secret=AAAA&issuer=rcord&algorithm=SHA1&digits=6&period=30"
        );
    }

    #[test]
    fn backup_codes_are_random_grouped_and_normalised() {
        let codes = generate_backup_codes();
        assert_eq!(codes.len(), BACKUP_CODE_COUNT);
        for code in &codes {
            assert_eq!(code.len(), 19);
            assert_eq!(code.matches('-').count(), 3);
            let normalized = normalize_backup_code(code).expect("valid code");
            assert_eq!(normalized.len(), 16);
            assert_eq!(
                normalize_backup_code(&code.to_uppercase()),
                Some(normalized.clone())
            );
            assert_eq!(
                normalize_backup_code(&code.replace('-', " ")),
                Some(normalized)
            );
            assert!(!is_totp_code(code));
        }
        let mut unique = codes.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), codes.len());
        assert_eq!(normalize_backup_code("abcd-efgh-ijkl-mno"), None);
        assert_eq!(normalize_backup_code("abcd-efgh-ijkl-mno1"), None);
        assert_eq!(normalize_backup_code("123456"), None);
        assert_eq!(
            normalize_backup_code(" ABCD efgh\u{2013}ijkl\u{a0}mnop "),
            Some("abcdefghijklmnop".to_string())
        );
        assert_eq!(normalize_backup_code("abcd_efgh_ijkl_mnop"), None);
        assert!(is_totp_code("012345"));
        assert!(is_totp_code("012 345"));
        assert!(is_totp_code("01-23-45"));
        assert!(!is_totp_code("01234"));
        assert_eq!(normalize_totp_code(" 12 34 56 ").as_deref(), Some("123456"));
        assert_eq!(normalize_totp_code("12a456"), None);
    }
}
