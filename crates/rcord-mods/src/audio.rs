use crate::{ModError, Refusal};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioContainer {
    OggOpus,
    OggVorbis,
    Webm,
    Mp4,
    Mp3,
    Wav,
}

impl AudioContainer {
    pub fn label(self) -> &'static str {
        match self {
            Self::OggOpus => "ogg-opus",
            Self::OggVorbis => "ogg-vorbis",
            Self::Webm => "webm",
            Self::Mp4 => "mp4",
            Self::Mp3 => "mp3",
            Self::Wav => "wav",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AudioProbe {
    pub container: AudioContainer,
    pub duration: f64,
}

fn format_error(detail: &str) -> Refusal {
    Refusal::new(ModError::AudioFormat, detail)
}

fn ascii(bytes: &[u8], at: usize, length: usize) -> &[u8] {
    bytes.get(at..at + length).unwrap_or(&[])
}

fn le32(bytes: &[u8], at: usize) -> Result<u32, Refusal> {
    bytes
        .get(at..at + 4)
        .map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
        .ok_or_else(|| format_error("lecture hors du fichier"))
}

fn le16(bytes: &[u8], at: usize) -> u32 {
    let low = bytes.get(at).copied().unwrap_or(0);
    let high = bytes.get(at + 1).copied().unwrap_or(0);
    u32::from(low) | (u32::from(high) << 8)
}

fn be32(bytes: &[u8], at: usize) -> Result<u32, Refusal> {
    bytes
        .get(at..at + 4)
        .map(|s| u32::from_be_bytes([s[0], s[1], s[2], s[3]]))
        .ok_or_else(|| format_error("lecture hors du fichier"))
}

fn be64(bytes: &[u8], at: usize) -> Result<f64, Refusal> {
    Ok(f64::from(be32(bytes, at)?) * 4_294_967_296.0 + f64::from(be32(bytes, at + 4)?))
}

fn probe_wav(bytes: &[u8]) -> Result<AudioProbe, Refusal> {
    let riff = le32(bytes, 4)? as usize;
    if riff + 8 != bytes.len() && riff + 9 != bytes.len() {
        return Err(format_error("taille RIFF incohérente"));
    }
    let mut at = 12usize;
    let mut byte_rate = 0u32;
    let mut duration = -1.0f64;
    while at + 8 <= bytes.len() {
        let id = ascii(bytes, at, 4);
        let size = le32(bytes, at + 4)? as usize;
        let body = at + 8;
        if body + size > bytes.len() {
            return Err(format_error("morceau WAV hors du fichier"));
        }
        if id == b"fmt " {
            if size < 16 {
                return Err(format_error("format WAV"));
            }
            let format = le16(bytes, body);
            let channels = le16(bytes, body + 2);
            let rate = le32(bytes, body + 4)?;
            byte_rate = le32(bytes, body + 8)?;
            let align = le16(bytes, body + 12);
            let bits = le16(bytes, body + 14);
            let valid = (format == 1 || format == 3 || format == 0xfffe)
                && (1..=8).contains(&channels)
                && (8000..=192_000).contains(&rate)
                && [8, 16, 24, 32].contains(&bits)
                && align * 8 == channels * bits
                && u64::from(byte_rate) == u64::from(rate) * u64::from(align);
            if !valid {
                return Err(format_error("format WAV"));
            }
        } else if id == b"data" {
            if byte_rate == 0 {
                return Err(format_error("données WAV avant le format"));
            }
            duration = size as f64 / f64::from(byte_rate);
        }
        at = body + size + (size % 2);
    }
    if duration < 0.0 {
        return Err(format_error("données WAV absentes"));
    }
    Ok(AudioProbe {
        container: AudioContainer::Wav,
        duration,
    })
}

fn probe_ogg(bytes: &[u8]) -> Result<AudioProbe, Refusal> {
    let mut at = 0usize;
    let mut serial = 0u32;
    let mut granule = 0f64;
    let mut opus: Option<bool> = None;
    let mut pre_skip = 0u32;
    let mut rate = 0u32;
    let mut pages = 0usize;
    while at < bytes.len() {
        if ascii(bytes, at, 4) != b"OggS" || bytes.get(at + 4) != Some(&0) {
            return Err(format_error("page Ogg illisible"));
        }
        let kind = bytes.get(at + 5).copied().unwrap_or(0);
        let low = le32(bytes, at + 6)?;
        let high = le32(bytes, at + 10)?;
        let page_serial = le32(bytes, at + 14)?;
        let segments = match bytes.get(at + 26) {
            Some(value) => usize::from(*value),
            None => return Err(format_error("page Ogg tronquée")),
        };
        if at + 27 + segments > bytes.len() {
            return Err(format_error("page Ogg tronquée"));
        }
        let body: usize = bytes[at + 27..at + 27 + segments]
            .iter()
            .map(|value| usize::from(*value))
            .sum();
        let start = at + 27 + segments;
        if start + body > bytes.len() {
            return Err(format_error("page Ogg tronquée"));
        }
        if pages == 0 {
            if kind & 0x02 == 0 {
                return Err(format_error("début de flux Ogg absent"));
            }
            serial = page_serial;
            if ascii(bytes, start, 8) == b"OpusHead" {
                opus = Some(true);
                pre_skip = le16(bytes, start + 10);
            } else if bytes.get(start) == Some(&1) && ascii(bytes, start + 1, 6) == b"vorbis" {
                opus = Some(false);
                rate = le32(bytes, start + 12)?;
            } else {
                return Err(format_error("codec Ogg non pris en charge"));
            }
        } else if page_serial != serial {
            return Err(format_error("plusieurs flux Ogg"));
        }
        if !(low == 0xffff_ffff && high == 0xffff_ffff) {
            granule = granule.max(f64::from(high) * 4_294_967_296.0 + f64::from(low));
        }
        pages += 1;
        at = start + body;
    }
    match opus {
        Some(true) => Ok(AudioProbe {
            container: AudioContainer::OggOpus,
            duration: (granule - f64::from(pre_skip)).max(0.0) / 48000.0,
        }),
        Some(false) if rate > 0 => Ok(AudioProbe {
            container: AudioContainer::OggVorbis,
            duration: granule / f64::from(rate),
        }),
        _ => Err(format_error("flux Ogg vide")),
    }
}

struct Vint {
    value: f64,
    length: usize,
    unknown: bool,
}

fn vint(bytes: &[u8], at: usize, keep_marker: bool) -> Result<Vint, Refusal> {
    let first = match bytes.get(at) {
        Some(value) if *value != 0 => *value,
        _ => return Err(format_error("entier EBML illisible")),
    };
    let mut length = 1usize;
    let mut mask = 0x80u8;
    while first & mask == 0 {
        mask >>= 1;
        length += 1;
    }
    if length > 8 || at + length > bytes.len() {
        return Err(format_error("entier EBML illisible"));
    }
    let low_bits = first & mask.wrapping_sub(1);
    let mut value = if keep_marker {
        f64::from(first)
    } else {
        f64::from(low_bits)
    };
    let mut ones = low_bits == mask.wrapping_sub(1);
    for index in 1..length {
        let byte = bytes[at + index];
        value = value * 256.0 + f64::from(byte);
        if byte != 0xff {
            ones = false;
        }
    }
    Ok(Vint {
        value,
        length,
        unknown: !keep_marker && ones,
    })
}

struct Ebml {
    id: f64,
    start: usize,
    end: usize,
    unknown: bool,
}

fn element(bytes: &[u8], at: usize, limit: usize) -> Result<Ebml, Refusal> {
    let id = vint(bytes, at, true)?;
    if id.length > 4 {
        return Err(format_error("identifiant EBML"));
    }
    let size = vint(bytes, at + id.length, false)?;
    let start = at + id.length + size.length;
    if start > limit {
        return Err(format_error("élément EBML hors du fichier"));
    }
    let end = if size.unknown {
        limit as f64
    } else {
        start as f64 + size.value
    };
    if end > limit as f64 {
        return Err(format_error("élément EBML hors du fichier"));
    }
    Ok(Ebml {
        id: id.value,
        start,
        end: end as usize,
        unknown: size.unknown,
    })
}

fn ebml_uint(bytes: &[u8], item: &Ebml) -> Result<f64, Refusal> {
    if item.end - item.start > 8 || item.unknown {
        return Err(format_error("entier EBML"));
    }
    Ok(bytes[item.start..item.end]
        .iter()
        .fold(0.0, |value, byte| value * 256.0 + f64::from(*byte)))
}

fn ebml_float(bytes: &[u8], item: &Ebml) -> Result<f64, Refusal> {
    let slice = &bytes[item.start..item.end];
    match slice.len() {
        4 => Ok(f64::from(f32::from_be_bytes([
            slice[0], slice[1], slice[2], slice[3],
        ]))),
        8 => Ok(f64::from_be_bytes([
            slice[0], slice[1], slice[2], slice[3], slice[4], slice[5], slice[6], slice[7],
        ])),
        _ => Err(format_error("durée EBML")),
    }
}

fn probe_webm(bytes: &[u8]) -> Result<AudioProbe, Refusal> {
    let header = element(bytes, 0, bytes.len())?;
    if header.id != f64::from(0x1a45_dfa3u32) {
        return Err(format_error("en-tête EBML"));
    }
    let mut doc_type = String::new();
    let mut at = header.start;
    while at < header.end {
        let child = element(bytes, at, header.end)?;
        if child.id == f64::from(0x4282u32) {
            doc_type = String::from_utf8_lossy(&bytes[child.start..child.end])
                .trim_end_matches('\0')
                .to_owned();
        }
        at = child.end;
    }
    if doc_type != "webm" {
        return Err(format_error("type de document EBML"));
    }
    let segment = element(bytes, header.end, bytes.len())?;
    if segment.id != f64::from(0x1853_8067u32) {
        return Err(format_error("segment WebM absent"));
    }
    let mut scale = 1_000_000f64;
    let mut duration = -1f64;
    let mut audio = false;
    let mut video = false;
    let mut at = segment.start;
    while at < segment.end {
        let child = element(bytes, at, segment.end)?;
        if child.id == f64::from(0x1f43_b675u32) {
            break;
        }
        if child.unknown {
            return Err(format_error("élément WebM de taille inconnue"));
        }
        if child.id == f64::from(0x1549_a966u32) {
            let mut inner = child.start;
            while inner < child.end {
                let item = element(bytes, inner, child.end)?;
                if item.id == f64::from(0x2a_d7b1u32) {
                    scale = ebml_uint(bytes, &item)?;
                } else if item.id == f64::from(0x4489u32) {
                    duration = ebml_float(bytes, &item)?;
                }
                inner = item.end;
            }
        } else if child.id == f64::from(0x1654_ae6bu32) {
            let mut inner = child.start;
            while inner < child.end {
                let track = element(bytes, inner, child.end)?;
                if track.id == f64::from(0xaeu32) {
                    let mut field = track.start;
                    while field < track.end {
                        let item = element(bytes, field, track.end)?;
                        if item.id == f64::from(0x83u32) {
                            let kind = ebml_uint(bytes, &item)?;
                            audio |= kind == 2.0;
                            video |= kind == 1.0;
                        }
                        field = item.end;
                    }
                }
                inner = track.end;
            }
        }
        at = child.end;
    }
    if !audio || video {
        return Err(format_error("piste audio WebM absente ou vidéo présente"));
    }
    if duration.is_nan() || duration < 0.0 || !duration.is_finite() || scale <= 0.0 {
        return Err(Refusal::new(
            ModError::AudioDuration,
            "durée WebM non déclarée",
        ));
    }
    Ok(AudioProbe {
        container: AudioContainer::Webm,
        duration: duration * scale / 1e9,
    })
}

struct Mp4Box {
    kind: [u8; 4],
    start: usize,
    end: usize,
}

fn mp4_boxes(bytes: &[u8], start: usize, end: usize) -> Result<Vec<Mp4Box>, Refusal> {
    let mut out = Vec::new();
    let mut at = start;
    while at < end {
        if at + 8 > end {
            return Err(format_error("boîte MP4 tronquée"));
        }
        let mut size = f64::from(be32(bytes, at)?);
        let mut kind = [0u8; 4];
        kind.copy_from_slice(&bytes[at + 4..at + 8]);
        let mut header = 8usize;
        if size == 1.0 {
            size = be64(bytes, at + 8)?;
            header = 16;
        } else if size == 0.0 {
            size = (end - at) as f64;
        }
        if size < header as f64 || at as f64 + size > end as f64 {
            return Err(format_error("boîte MP4 hors du fichier"));
        }
        let size = size as usize;
        out.push(Mp4Box {
            kind,
            start: at + header,
            end: at + size,
        });
        at += size;
    }
    Ok(out)
}

fn probe_mp4(bytes: &[u8]) -> Result<AudioProbe, Refusal> {
    let top = mp4_boxes(bytes, 0, bytes.len())?;
    if top.first().map(|item| &item.kind) != Some(b"ftyp") {
        return Err(format_error("boîte ftyp absente"));
    }
    let moov = top
        .iter()
        .find(|item| &item.kind == b"moov")
        .ok_or_else(|| format_error("boîte moov absente"))?;
    let mut duration = -1f64;
    let mut audio = false;
    let mut video = false;
    for item in mp4_boxes(bytes, moov.start, moov.end)? {
        if &item.kind == b"mvhd" {
            let version = bytes.get(item.start).copied().unwrap_or(0);
            let (scale, length) = if version == 1 {
                (be32(bytes, item.start + 20)?, be64(bytes, item.start + 24)?)
            } else {
                (
                    be32(bytes, item.start + 12)?,
                    f64::from(be32(bytes, item.start + 16)?),
                )
            };
            if scale == 0 {
                return Err(format_error("échelle de temps MP4"));
            }
            duration = length / f64::from(scale);
        } else if &item.kind == b"trak" {
            for media in mp4_boxes(bytes, item.start, item.end)? {
                if &media.kind != b"mdia" {
                    continue;
                }
                for part in mp4_boxes(bytes, media.start, media.end)? {
                    if &part.kind == b"hdlr" {
                        let handler = ascii(bytes, part.start + 8, 4);
                        audio |= handler == b"soun";
                        video |= handler == b"vide";
                    }
                }
            }
        }
    }
    if duration < 0.0 {
        return Err(format_error("boîte mvhd absente"));
    }
    if !audio || video {
        return Err(format_error("piste audio MP4 absente ou vidéo présente"));
    }
    Ok(AudioProbe {
        container: AudioContainer::Mp4,
        duration,
    })
}

const MP3_RATES: [[u32; 3]; 4] = [
    [11025, 12000, 8000],
    [0, 0, 0],
    [22050, 24000, 16000],
    [44100, 48000, 32000],
];
const MP3_BITRATES_V1: [u32; 15] = [
    0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320,
];
const MP3_BITRATES_V2: [u32; 15] = [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160];

fn probe_mp3(bytes: &[u8]) -> Result<AudioProbe, Refusal> {
    let mut at = 0usize;
    if ascii(bytes, 0, 3) == b"ID3" {
        if bytes.len() < 10 || bytes[6..10].iter().any(|byte| byte & 0x80 != 0) {
            return Err(format_error("étiquette ID3"));
        }
        let size = (usize::from(bytes[6]) << 21)
            | (usize::from(bytes[7]) << 14)
            | (usize::from(bytes[8]) << 7)
            | usize::from(bytes[9]);
        at = 10 + size + if bytes[5] & 0x10 != 0 { 10 } else { 0 };
    }
    let mut end = bytes.len();
    if end >= at + 128 && ascii(bytes, end - 128, 3) == b"TAG" {
        end -= 128;
    }
    let mut frames = 0usize;
    let mut duration = 0f64;
    while at < end {
        if at + 4 > end || bytes[at] != 0xff || bytes[at + 1] & 0xe0 != 0xe0 {
            return Err(format_error("trame MP3 illisible"));
        }
        let version = usize::from((bytes[at + 1] >> 3) & 3);
        let layer = (bytes[at + 1] >> 1) & 3;
        let bitrate_index = usize::from(bytes[at + 2] >> 4);
        let rate_index = usize::from((bytes[at + 2] >> 2) & 3);
        let padding = usize::from((bytes[at + 2] >> 1) & 1);
        if version == 1
            || layer != 1
            || bitrate_index == 0
            || bitrate_index == 15
            || rate_index == 3
        {
            return Err(format_error("trame MP3 illisible"));
        }
        let rate = MP3_RATES[version][rate_index];
        let bitrate = if version == 3 {
            MP3_BITRATES_V1[bitrate_index]
        } else {
            MP3_BITRATES_V2[bitrate_index]
        } * 1000;
        let factor = if version == 3 { 144 } else { 72 };
        let length = (factor * bitrate / rate) as usize + padding;
        if at + length > end {
            return Err(format_error("trame MP3 tronquée"));
        }
        duration += f64::from(if version == 3 { 1152u32 } else { 576 }) / f64::from(rate);
        frames += 1;
        at += length;
    }
    if frames == 0 {
        return Err(format_error("aucune trame MP3"));
    }
    Ok(AudioProbe {
        container: AudioContainer::Mp3,
        duration,
    })
}

pub fn probe_audio(bytes: &[u8]) -> Result<AudioProbe, Refusal> {
    if ascii(bytes, 0, 4) == b"RIFF" && ascii(bytes, 8, 4) == b"WAVE" {
        return probe_wav(bytes);
    }
    if ascii(bytes, 0, 4) == b"OggS" {
        return probe_ogg(bytes);
    }
    if bytes.starts_with(&[0x1a, 0x45, 0xdf, 0xa3]) {
        return probe_webm(bytes);
    }
    if ascii(bytes, 4, 4) == b"ftyp" {
        return probe_mp4(bytes);
    }
    if ascii(bytes, 0, 3) == b"ID3"
        || (bytes.first() == Some(&0xff) && bytes.get(1).is_some_and(|byte| byte & 0xe0 == 0xe0))
    {
        return probe_mp3(bytes);
    }
    Err(format_error("contenu non audio"))
}
