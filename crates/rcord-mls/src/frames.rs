use aes_gcm::aead::{Aead, KeyInit, Nonce, Payload};
use aes_gcm::Aes128Gcm;

use crate::{SenderKey, SENDER_KEY_BYTES};

pub const VERSION: u8 = 1;
pub const TAG_BYTES: usize = 8;
const HEAD_BYTES: usize = 8;
const RANGE_BYTES: usize = 6;
const EPOCH_MODULUS: u64 = 1 << 14;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Media {
    Voice = 1,
    ScreenAudio = 2,
    Camera = 3,
    Screen = 4,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sealed {
    pub counter: u32,
    pub epoch: u64,
    pub leaf: u32,
    pub clear: Vec<(usize, usize)>,
}

fn septets(value: u64, count: u32) -> Vec<u8> {
    (0..count)
        .rev()
        .map(|place| 0x80 | (value >> (7 * place) & 0x7f) as u8)
        .collect()
}

fn unseptets(bytes: &[u8]) -> Option<u64> {
    bytes.iter().try_fold(0_u64, |value, byte| {
        (*byte >= 0x80).then(|| value << 7 | u64::from(byte & 0x7f))
    })
}

fn head(counter: u32, epoch: u64, leaf: u32, clear: &[(usize, usize)]) -> Vec<u8> {
    let mut bytes = septets(u64::from(counter), 5);
    bytes.extend(septets(epoch % EPOCH_MODULUS, 2));
    bytes.extend(septets(u64::from(leaf), 1));
    let mut cursor = 0;
    for (at, length) in clear {
        bytes.extend(septets((at - cursor) as u64, 4));
        bytes.extend(septets(*length as u64, 2));
        cursor = at + length;
    }
    bytes
}

fn associated(media: Media, head: &[u8], body: &[u8], clear: &[(usize, usize)]) -> Vec<u8> {
    let mut data = vec![VERSION, media as u8];
    data.extend_from_slice(head);
    for (at, length) in clear {
        data.extend_from_slice(&body[*at..at + length]);
    }
    data
}

fn secret(length: usize, clear: &[(usize, usize)]) -> Vec<(usize, usize)> {
    let mut ranges = Vec::new();
    let mut cursor = 0;
    for (at, range) in clear {
        ranges.push((cursor, at - cursor));
        cursor = at + range;
    }
    ranges.push((cursor, length - cursor));
    ranges
}

fn encrypt(key: &[u8], counter: u32, plain: &[u8], data: &[u8]) -> Vec<u8> {
    let mut nonce = [0_u8; 12];
    nonce[8..].copy_from_slice(&counter.to_be_bytes());
    let key: [u8; SENDER_KEY_BYTES] = key.try_into().expect("a sender key");
    Aes128Gcm::new(&key.into())
        .encrypt(
            &Nonce::<Aes128Gcm>::from(nonce),
            Payload {
                msg: plain,
                aad: data,
            },
        )
        .expect("sealed frame")
}

fn gather(body: &[u8], ranges: &[(usize, usize)]) -> Vec<u8> {
    ranges
        .iter()
        .flat_map(|(at, length)| body[*at..at + length].iter().copied())
        .collect()
}

fn scatter(body: &mut [u8], ranges: &[(usize, usize)], source: &[u8]) {
    let mut cursor = 0;
    for (at, length) in ranges {
        body[*at..at + length].copy_from_slice(&source[cursor..cursor + length]);
        cursor += length;
    }
}

pub fn seal(
    sender: &SenderKey,
    epoch: u64,
    media: Media,
    counter: u32,
    plain: &[u8],
    clear: &[(usize, usize)],
) -> Vec<u8> {
    let head = head(counter, epoch, sender.leaf, clear);
    let ranges = secret(plain.len(), clear);
    let data = associated(media, &head, plain, clear);
    let ciphered = encrypt(&sender.key, counter, &gather(plain, &ranges), &data);
    let mut sealed = plain.to_vec();
    scatter(&mut sealed, &ranges, &ciphered);
    let tag = &ciphered[ciphered.len() - 16..];
    sealed.extend_from_slice(&tag[..TAG_BYTES]);
    let size = TAG_BYTES + head.len() + 3;
    sealed.extend(head);
    sealed.push(0x80 | size as u8);
    sealed.extend(rcord_proto::voice::FRAME_MARKER);
    sealed
}

pub fn read(sealed: &[u8]) -> Option<(Sealed, usize)> {
    if !rcord_proto::voice::is_sealed_frame(sealed) {
        return None;
    }
    let size = usize::from(sealed[sealed.len() - 3] & 0x7f);
    let body = sealed.len().checked_sub(size)?;
    let head = &sealed[body + TAG_BYTES..sealed.len() - 3];
    if !(head.len() - HEAD_BYTES).is_multiple_of(RANGE_BYTES) {
        return None;
    }
    let mut clear = Vec::new();
    let mut cursor = 0;
    for range in head[HEAD_BYTES..].chunks(RANGE_BYTES) {
        let at = cursor + unseptets(&range[..4])? as usize;
        let length = unseptets(&range[4..])? as usize;
        cursor = at + length;
        if length == 0 || cursor > body {
            return None;
        }
        clear.push((at, length));
    }
    let trailer = Sealed {
        counter: u32::try_from(unseptets(&head[..5])?).ok()?,
        epoch: unseptets(&head[5..7])?,
        leaf: unseptets(&head[7..8])? as u32,
        clear,
    };
    Some((trailer, body))
}

pub fn open(sender: &SenderKey, media: Media, sealed: &[u8]) -> Option<Vec<u8>> {
    let (trailer, length) = read(sealed)?;
    if trailer.leaf != sender.leaf {
        return None;
    }
    let mut body = sealed[..length].to_vec();
    let ranges = secret(length, &trailer.clear);
    let head = &sealed[length + TAG_BYTES..sealed.len() - 3];
    let data = associated(media, head, &body, &trailer.clear);
    let ciphered = gather(&body, &ranges);
    let mut plain = encrypt(&sender.key, trailer.counter, &ciphered, &data);
    plain.truncate(ciphered.len());
    let expected = encrypt(&sender.key, trailer.counter, &plain, &data);
    if expected[ciphered.len()..][..TAG_BYTES] != sealed[length..][..TAG_BYTES] {
        return None;
    }
    scatter(&mut body, &ranges, &plain);
    Some(body)
}
