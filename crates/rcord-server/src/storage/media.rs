use image::codecs::gif::{GifDecoder, GifEncoder, Repeat};
use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::PngEncoder;
use image::codecs::webp::{WebPDecoder, WebPEncoder};
use image::metadata::{LoopCount, Orientation};
use image::{
    AnimationDecoder, DynamicImage, ImageDecoder, ImageError, ImageFormat, ImageReader, Limits,
};
use rcord_proto::profile::ImageCrop;
use std::fs::File;
use std::io::{BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::num::NonZeroU64;
use std::path::Path;

pub const SNIFF_BYTES: usize = 512;
pub const THUMBNAIL_MAX_EDGE: u32 = 400;
pub const TEXT_PLAIN: &str = "text/plain; charset=utf-8";
pub const OCTET_STREAM: &str = "application/octet-stream";

const MAX_EDGE: u32 = 16_384;
const MAX_PIXELS: u64 = 40_000_000;
const MAX_ALLOC_BYTES: u64 = 320 * 1024 * 1024;
const JPEG_QUALITY: u8 = 90;
const THUMBNAIL_JPEG_QUALITY: u8 = 80;
const GIF_MAX_FRAMES: usize = 2_000;
const GIF_MAX_TOTAL_PIXELS: u64 = 400_000_000;
const GIF_FRAME_BYTES: u64 = 64 * 1024 * 1024;
const ANIMATION_OUTPUT_PIXELS: u64 = 60_000_000;
const ANIMATION_STRIDE_MAX: u64 = 4;
const ANIMATION_SPEED: i32 = 10;
const WEBP_KEPT_FLAGS: u8 = 0x12;
const WEBP_ANIMATION_FLAG: u8 = 0x02;
const WEBP_FRAME_HEADER_BYTES: u32 = 16;
const JPEG_THUMBNAIL_SUFFIX: &str = "_tj";
const PNG_THUMBNAIL_SUFFIX: &str = "_tp";
const INLINE_TYPES: [&str; 14] = [
    "image/png",
    "image/jpeg",
    "image/gif",
    "image/webp",
    "audio/mpeg",
    "audio/ogg",
    "audio/wav",
    "audio/flac",
    "audio/mp4",
    "audio/aac",
    "audio/webm",
    "video/mp4",
    "video/webm",
    "video/ogg",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageKind {
    Png,
    Jpeg,
    Gif,
    WebP,
}

impl ImageKind {
    pub const fn content_type(self) -> &'static str {
        match self {
            Self::Png => "image/png",
            Self::Jpeg => "image/jpeg",
            Self::Gif => "image/gif",
            Self::WebP => "image/webp",
        }
    }

    const fn format(self) -> ImageFormat {
        match self {
            Self::Png => ImageFormat::Png,
            Self::Jpeg => ImageFormat::Jpeg,
            Self::Gif => ImageFormat::Gif,
            Self::WebP => ImageFormat::WebP,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Detected {
    Image(ImageKind),
    Other(&'static str),
}

impl Detected {
    pub const fn content_type(self) -> &'static str {
        match self {
            Self::Image(kind) => kind.content_type(),
            Self::Other(content_type) => content_type,
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum MediaError {
    #[error("the image could not be decoded")]
    Unreadable,
    #[error("the image exceeds the processing limits")]
    TooLarge,
    #[error("the animation holds too many frames or pixels to be processed")]
    AnimationTooLarge,
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

impl From<ImageError> for MediaError {
    fn from(error: ImageError) -> Self {
        match error {
            ImageError::Limits(_) => Self::TooLarge,
            _ => Self::Unreadable,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Processed {
    pub width: u32,
    pub height: u32,
    pub size_bytes: u64,
    pub thumb_name: String,
    pub animated: bool,
}

fn container(head: &[u8], declared: Option<&str>) -> Option<Detected> {
    let brand = head.get(8..12)?;
    let audio = declared.is_some_and(|kind| kind.starts_with("audio/"));
    if head.starts_with(b"RIFF") {
        return Some(match brand {
            b"WEBP" => Detected::Image(ImageKind::WebP),
            b"WAVE" => Detected::Other("audio/wav"),
            b"AVI " => Detected::Other("video/x-msvideo"),
            _ => Detected::Other(OCTET_STREAM),
        });
    }
    if head.get(4..8) != Some(b"ftyp".as_slice()) {
        return None;
    }
    Some(Detected::Other(match brand {
        b"M4A " | b"M4B " | b"M4P " => "audio/mp4",
        b"qt  " => "video/quicktime",
        b"avif" | b"avis" => "image/avif",
        b"heic" | b"heix" | b"hevc" | b"mif1" | b"msf1" => "image/heic",
        _ if brand.starts_with(b"3g") => "video/3gpp",
        _ if audio => "audio/mp4",
        _ => "video/mp4",
    }))
}

fn mpeg_audio(head: &[u8]) -> Option<&'static str> {
    let (&first, &second) = (head.first()?, head.get(1)?);
    if first != 0xFF {
        return None;
    }
    if second & 0xF6 == 0xF0 {
        return Some("audio/aac");
    }
    let third = *head.get(2)?;
    let framed = second & 0xE0 == 0xE0 && second & 0x18 != 0x08 && second & 0x06 != 0;
    let plausible = third & 0xF0 != 0xF0 && third & 0x0C != 0x0C;
    (framed && plausible).then_some("audio/mpeg")
}

fn looks_like_text(head: &[u8]) -> bool {
    let printable = head
        .iter()
        .all(|byte| *byte >= 0x20 || matches!(*byte, b'\t' | b'\n' | b'\r' | 0x0C));
    let utf8 = match std::str::from_utf8(head) {
        Ok(_) => true,
        Err(error) => error.error_len().is_none(),
    };
    !head.is_empty() && printable && utf8
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle)
}

pub fn sniff(head: &[u8], declared: Option<&str>) -> Detected {
    if head.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Detected::Image(ImageKind::Png);
    }
    if head.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Detected::Image(ImageKind::Jpeg);
    }
    if head.starts_with(b"GIF87a") || head.starts_with(b"GIF89a") {
        return Detected::Image(ImageKind::Gif);
    }
    if let Some(found) = container(head, declared) {
        return found;
    }
    if head.starts_with(b"OggS") {
        let video = declared == Some("video/ogg");
        return Detected::Other(if video { "video/ogg" } else { "audio/ogg" });
    }
    if head.starts_with(b"fLaC") {
        return Detected::Other("audio/flac");
    }
    if head.starts_with(b"ID3") {
        return Detected::Other("audio/mpeg");
    }
    if head.starts_with(&[0x1A, 0x45, 0xDF, 0xA3]) {
        let audio = declared == Some("audio/webm");
        return Detected::Other(match (contains(head, b"webm"), audio) {
            (true, true) => "audio/webm",
            (true, false) => "video/webm",
            (false, _) => "video/x-matroska",
        });
    }
    if head.starts_with(b"%PDF-") {
        return Detected::Other("application/pdf");
    }
    if head.starts_with(b"PK\x03\x04") || head.starts_with(b"PK\x05\x06") {
        return Detected::Other("application/zip");
    }
    if head.starts_with(&[0x1F, 0x8B]) {
        return Detected::Other("application/gzip");
    }
    if let Some(audio) = mpeg_audio(head) {
        return Detected::Other(audio);
    }
    if looks_like_text(head) {
        return Detected::Other(TEXT_PLAIN);
    }
    Detected::Other(OCTET_STREAM)
}

pub fn is_inline(content_type: &str) -> bool {
    INLINE_TYPES.contains(&content_type)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SoundKind {
    Wav,
    Ogg,
    Mp3,
}

impl SoundKind {
    pub const ALL: [SoundKind; 3] = [SoundKind::Wav, SoundKind::Ogg, SoundKind::Mp3];

    pub const fn content_type(self) -> &'static str {
        match self {
            Self::Wav => "audio/wav",
            Self::Ogg => "audio/ogg",
            Self::Mp3 => "audio/mpeg",
        }
    }

    pub const fn extension(self) -> &'static str {
        match self {
            Self::Wav => "wav",
            Self::Ogg => "ogg",
            Self::Mp3 => "mp3",
        }
    }

    pub fn stored_name(self, id: impl std::fmt::Display) -> String {
        format!("{id}_{}", self.extension())
    }

    pub fn of_stored_name(name: &str) -> Option<SoundKind> {
        let (_, extension) = name.rsplit_once('_')?;
        Self::ALL
            .into_iter()
            .find(|kind| kind.extension() == extension)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SoundClip {
    pub kind: SoundKind,
    pub duration_ms: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum SoundError {
    #[error("a sound must be a WAV, MP3 or OGG (Opus or Vorbis) file")]
    Unsupported,
    #[error("the sound could not be read")]
    Unreadable,
    #[error("a sound must last at most {0} ms")]
    TooLong(u32),
}

fn le_u16(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
}

fn le_u32(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

fn le_i64(bytes: &[u8], at: usize) -> Option<i64> {
    Some(i64::from_le_bytes(bytes.get(at..at + 8)?.try_into().ok()?))
}

fn wav_duration_ms(bytes: &[u8]) -> Option<u64> {
    if bytes.get(0..4)? != b"RIFF" || bytes.get(8..12)? != b"WAVE" {
        return None;
    }
    let mut offset = 12usize;
    let mut byte_rate = None;
    while let Some(id) = bytes.get(offset..offset.checked_add(4)?) {
        let size = usize::try_from(le_u32(bytes, offset + 4)?).ok()?;
        let body = offset + 8;
        let available = bytes.len().saturating_sub(body);
        match id {
            b"fmt " => {
                let format = le_u16(bytes, body)?;
                let channels = le_u16(bytes, body + 2)?;
                let sample_rate = le_u32(bytes, body + 4)?;
                let rate = le_u32(bytes, body + 8)?;
                if size < 16 || !matches!(format, 1 | 3 | 0xFFFE) {
                    return None;
                }
                if channels == 0 || sample_rate == 0 || rate == 0 {
                    return None;
                }
                byte_rate = Some(u64::from(rate));
            }
            b"data" => {
                let rate = byte_rate?;
                let length = u64::try_from(size.min(available)).ok()?;
                return Some(length * 1000 / rate);
            }
            _ => {}
        }
        offset = body.checked_add(size)?.checked_add(size & 1)?;
    }
    None
}

#[derive(Clone, Copy)]
enum OggCodec {
    Opus { pre_skip: u64 },
    Vorbis { rate: u64 },
}

fn ogg_codec(packet: &[u8]) -> Option<OggCodec> {
    if packet.starts_with(b"OpusHead") {
        let channels = *packet.get(9)?;
        let pre_skip = le_u16(packet, 10)?;
        return (channels > 0).then_some(OggCodec::Opus {
            pre_skip: u64::from(pre_skip),
        });
    }
    if packet.starts_with(b"\x01vorbis") {
        let channels = *packet.get(11)?;
        let rate = le_u32(packet, 12)?;
        return (channels > 0 && rate > 0).then_some(OggCodec::Vorbis {
            rate: u64::from(rate),
        });
    }
    None
}

fn ogg_duration_ms(bytes: &[u8]) -> Option<u64> {
    let mut offset = 0usize;
    let mut stream: Option<(u32, OggCodec)> = None;
    let mut last_granule: Option<u64> = None;
    while let Some(page) = bytes.get(offset..offset + 27) {
        if &page[0..4] != b"OggS" || page[4] != 0 {
            break;
        }
        let header_type = page[5];
        let granule = le_i64(page, 6)?;
        let serial = le_u32(page, 14)?;
        let segments = usize::from(page[26]);
        let Some(table) = bytes.get(offset + 27..offset + 27 + segments) else {
            break;
        };
        let body_len: usize = table.iter().map(|lace| usize::from(*lace)).sum();
        let body_start = offset + 27 + segments;
        let Some(body) = bytes.get(body_start..body_start + body_len) else {
            break;
        };
        match stream {
            None => {
                if header_type & 0x02 == 0 {
                    return None;
                }
                stream = Some((serial, ogg_codec(body)?));
            }
            Some((known, _)) if known == serial => {
                if let Ok(granule) = u64::try_from(granule) {
                    last_granule = Some(granule);
                }
            }
            Some(_) => {}
        }
        offset = body_start + body_len;
    }
    let (_, codec) = stream?;
    let granule = last_granule?;
    Some(match codec {
        OggCodec::Opus { pre_skip } => granule.saturating_sub(pre_skip) * 1000 / 48_000,
        OggCodec::Vorbis { rate } => granule * 1000 / rate,
    })
}

struct MpegFrame {
    length: usize,
    samples: u64,
    sample_rate: u64,
}

const MPEG1_LAYER1_KBPS: [u32; 15] = [
    0, 32, 64, 96, 128, 160, 192, 224, 256, 288, 320, 352, 384, 416, 448,
];
const MPEG1_LAYER2_KBPS: [u32; 15] = [
    0, 32, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 384,
];
const MPEG1_LAYER3_KBPS: [u32; 15] = [
    0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320,
];
const MPEG2_LAYER1_KBPS: [u32; 15] = [
    0, 32, 48, 56, 64, 80, 96, 112, 128, 144, 160, 176, 192, 224, 256,
];
const MPEG2_LAYER23_KBPS: [u32; 15] =
    [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160];
const MPEG_RATES: [u32; 3] = [44_100, 48_000, 32_000];

fn mpeg_frame(header: &[u8]) -> Option<MpegFrame> {
    let (first, second, third) = (*header.first()?, *header.get(1)?, *header.get(2)?);
    if first != 0xFF || second & 0xE0 != 0xE0 {
        return None;
    }
    let version = (second >> 3) & 0x03;
    let layer = (second >> 1) & 0x03;
    let bitrate_index = usize::from(third >> 4);
    let rate_index = usize::from((third >> 2) & 0x03);
    let padding = u32::from((third >> 1) & 0x01);
    if version == 1 || layer == 0 || bitrate_index == 0 || bitrate_index == 15 || rate_index == 3 {
        return None;
    }
    let mpeg1 = version == 3;
    let table = match (mpeg1, layer) {
        (true, 3) => &MPEG1_LAYER1_KBPS,
        (true, 2) => &MPEG1_LAYER2_KBPS,
        (true, _) => &MPEG1_LAYER3_KBPS,
        (false, 3) => &MPEG2_LAYER1_KBPS,
        (false, _) => &MPEG2_LAYER23_KBPS,
    };
    let bitrate = table[bitrate_index] * 1000;
    let base = MPEG_RATES[rate_index];
    let sample_rate = match version {
        3 => base,
        2 => base / 2,
        _ => base / 4,
    };
    let (samples, length) = match layer {
        3 => (384, (12 * bitrate / sample_rate + padding) * 4),
        2 => (1152, 144 * bitrate / sample_rate + padding),
        _ if mpeg1 => (1152, 144 * bitrate / sample_rate + padding),
        _ => (576, 72 * bitrate / sample_rate + padding),
    };
    let length = usize::try_from(length).ok()?;
    (length >= 4).then_some(MpegFrame {
        length,
        samples,
        sample_rate: u64::from(sample_rate),
    })
}

fn mp3_duration_ms(bytes: &[u8]) -> Option<u64> {
    let mut offset = 0usize;
    if bytes.starts_with(b"ID3") {
        let flags = *bytes.get(5)?;
        let size = bytes
            .get(6..10)?
            .iter()
            .fold(0usize, |size, byte| (size << 7) | usize::from(byte & 0x7F));
        let footer = if flags & 0x10 != 0 { 10 } else { 0 };
        offset = 10usize.checked_add(size)?.checked_add(footer)?;
    }
    let mut samples = 0u64;
    let mut rate: Option<u64> = None;
    while let Some(header) = bytes.get(offset..offset + 4) {
        if header.starts_with(b"TAG") {
            break;
        }
        let Some(frame) = mpeg_frame(header) else {
            rate?;
            break;
        };
        if rate.is_some_and(|known| known != frame.sample_rate) {
            break;
        }
        if offset + frame.length > bytes.len() {
            break;
        }
        rate = Some(frame.sample_rate);
        samples += frame.samples;
        offset += frame.length;
    }
    Some(samples * 1000 / rate?)
}

pub fn sound_clip(bytes: &[u8], max_duration_ms: u32) -> Result<SoundClip, SoundError> {
    let head = &bytes[..bytes.len().min(SNIFF_BYTES)];
    let kind = match sniff(head, None) {
        Detected::Other("audio/wav") => SoundKind::Wav,
        Detected::Other("audio/ogg") => SoundKind::Ogg,
        Detected::Other("audio/mpeg") => SoundKind::Mp3,
        _ => return Err(SoundError::Unsupported),
    };
    let measured = match kind {
        SoundKind::Wav => wav_duration_ms(bytes),
        SoundKind::Ogg => ogg_duration_ms(bytes),
        SoundKind::Mp3 => mp3_duration_ms(bytes),
    }
    .ok_or(SoundError::Unreadable)?;
    if measured == 0 {
        return Err(SoundError::Unreadable);
    }
    if measured > u64::from(max_duration_ms) {
        return Err(SoundError::TooLong(max_duration_ms));
    }
    Ok(SoundClip {
        kind,
        duration_ms: u32::try_from(measured).map_err(|_| SoundError::TooLong(max_duration_ms))?,
    })
}

pub fn thumbnail_name(stored_name: &str, alpha: bool) -> String {
    let suffix = if alpha {
        PNG_THUMBNAIL_SUFFIX
    } else {
        JPEG_THUMBNAIL_SUFFIX
    };
    format!("{stored_name}{suffix}")
}

pub fn thumbnail_content_type(thumb_name: &str) -> &'static str {
    if thumb_name.ends_with(PNG_THUMBNAIL_SUFFIX) {
        "image/png"
    } else {
        "image/jpeg"
    }
}

fn limits() -> Limits {
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_EDGE);
    limits.max_image_height = Some(MAX_EDGE);
    limits.max_alloc = Some(MAX_ALLOC_BYTES);
    limits
}

fn within_budget(width: u32, height: u32) -> Result<(), MediaError> {
    let pixels = u64::from(width) * u64::from(height);
    if pixels == 0 {
        Err(MediaError::Unreadable)
    } else if pixels > MAX_PIXELS || width > MAX_EDGE || height > MAX_EDGE {
        Err(MediaError::TooLarge)
    } else {
        Ok(())
    }
}

fn decode(kind: ImageKind, source: &Path) -> Result<DynamicImage, MediaError> {
    let mut reader = ImageReader::with_format(BufReader::new(File::open(source)?), kind.format());
    reader.limits(limits());
    let mut decoder = reader.into_decoder()?;
    let (width, height) = decoder.dimensions();
    within_budget(width, height)?;
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let mut decoded = DynamicImage::from_decoder(decoder)?;
    decoded.apply_orientation(orientation);
    Ok(decoded)
}

fn opaque(picture: &DynamicImage) -> DynamicImage {
    DynamicImage::ImageRgb8(picture.to_rgb8())
}

fn flattened(picture: &DynamicImage) -> DynamicImage {
    if picture.color().has_alpha() {
        DynamicImage::ImageRgba8(picture.to_rgba8())
    } else {
        opaque(picture)
    }
}

fn encode(picture: &DynamicImage, kind: ImageKind, target: &Path) -> Result<(), MediaError> {
    let mut out = BufWriter::new(File::create(target)?);
    match kind {
        ImageKind::Jpeg => opaque(picture)
            .write_with_encoder(JpegEncoder::new_with_quality(&mut out, JPEG_QUALITY))?,
        ImageKind::WebP => {
            flattened(picture).write_with_encoder(WebPEncoder::new_lossless(&mut out))?
        }
        ImageKind::Png | ImageKind::Gif => picture.write_with_encoder(PngEncoder::new(&mut out))?,
    }
    out.flush()?;
    Ok(())
}

fn write_thumbnail(
    picture: &DynamicImage,
    directory: &Path,
    stored_name: &str,
) -> Result<String, MediaError> {
    let oversized = picture.width() > THUMBNAIL_MAX_EDGE || picture.height() > THUMBNAIL_MAX_EDGE;
    let small = if oversized {
        picture.thumbnail(THUMBNAIL_MAX_EDGE, THUMBNAIL_MAX_EDGE)
    } else {
        picture.clone()
    };
    let alpha = small.color().has_alpha();
    let name = thumbnail_name(stored_name, alpha);
    let mut out = BufWriter::new(File::create(directory.join(&name))?);
    if alpha {
        DynamicImage::ImageRgba8(small.to_rgba8()).write_with_encoder(PngEncoder::new(&mut out))?;
    } else {
        opaque(&small).write_with_encoder(JpegEncoder::new_with_quality(
            &mut out,
            THUMBNAIL_JPEG_QUALITY,
        ))?;
    }
    out.flush()?;
    Ok(name)
}

fn unreadable<E>(_: E) -> MediaError {
    MediaError::Unreadable
}

fn copy_animation(source: &Path, target: &Path) -> Result<(), MediaError> {
    let mut options = gif::DecodeOptions::new();
    options.set_color_output(gif::ColorOutput::Indexed);
    if let Some(bytes) = NonZeroU64::new(GIF_FRAME_BYTES) {
        options.set_memory_limit(gif::MemoryLimit::Bytes(bytes));
    }
    let mut decoder = options
        .read_info(BufReader::new(File::open(source)?))
        .map_err(unreadable)?;
    let (width, height) = (decoder.width(), decoder.height());
    within_budget(u32::from(width), u32::from(height))?;
    let palette = decoder
        .global_palette()
        .map(<[u8]>::to_vec)
        .unwrap_or_default();
    let Some(first) = decoder.read_next_frame().map_err(unreadable)?.cloned() else {
        return Err(MediaError::Unreadable);
    };
    let out = BufWriter::new(File::create(target)?);
    let mut encoder = gif::Encoder::new(out, width, height, &palette).map_err(unreadable)?;
    let repeat = decoder.repeat();
    if !matches!(repeat, gif::Repeat::Finite(0)) {
        encoder.set_repeat(repeat).map_err(unreadable)?;
    }
    let mut frames = 0usize;
    let mut pixels = 0u64;
    let mut pending = Some(first);
    while let Some(mut frame) = pending.take() {
        frames += 1;
        pixels += u64::from(frame.width) * u64::from(frame.height);
        if frames > GIF_MAX_FRAMES || pixels > GIF_MAX_TOTAL_PIXELS {
            return Err(MediaError::TooLarge);
        }
        frame.interlaced = false;
        encoder.write_frame(&frame).map_err(unreadable)?;
        pending = decoder.read_next_frame().map_err(unreadable)?.cloned();
    }
    let mut out = encoder.into_inner().map_err(unreadable)?;
    out.flush()?;
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fit {
    Square(u32),
    Within(u32, u32),
}

impl Fit {
    fn crop(self, width: u32, height: u32) -> (u32, u32, u32, u32) {
        match self {
            Self::Square(_) => {
                let side = width.min(height);
                ((width - side) / 2, (height - side) / 2, side, side)
            }
            Self::Within(_, _) => (0, 0, width, height),
        }
    }

    fn target(self, width: u32, height: u32) -> (u32, u32) {
        match self {
            Self::Square(edge) => {
                let side = width.min(edge.max(1));
                (side, side)
            }
            Self::Within(max_width, max_height) => {
                let (max_width, max_height) = (max_width.max(1), max_height.max(1));
                if width <= max_width && height <= max_height {
                    return (width, height);
                }
                let scale = (f64::from(max_width) / f64::from(width))
                    .min(f64::from(max_height) / f64::from(height));
                let scaled = |side: u32, bound: u32| {
                    ((f64::from(side) * scale).round() as u32).clamp(1, bound)
                };
                (scaled(width, max_width), scaled(height, max_height))
            }
        }
    }

    fn keeps(self, width: u32, height: u32) -> bool {
        let (left, top, cropped_width, cropped_height) = self.crop(width, height);
        (left, top, cropped_width, cropped_height) == (0, 0, width, height)
            && self.target(width, height) == (width, height)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StillFormat {
    Png,
    Jpeg,
}

impl StillFormat {
    pub const fn content_type(self) -> &'static str {
        match self {
            Self::Png => "image/png",
            Self::Jpeg => "image/jpeg",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RenderOptions {
    pub fit: Fit,
    pub jpeg_for_opaque: bool,
    pub keep_animation: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Framing {
    pub crop: Option<ImageCrop>,
    pub animation_fit: Option<Fit>,
}

fn base_size(width: u32, height: u32, crop: Option<ImageCrop>) -> (u32, u32) {
    match crop {
        Some(crop) => {
            let region = crop.region(width, height);
            (region.crop_width, region.crop_height)
        }
        None => (width, height),
    }
}

fn framed_target(width: u32, height: u32, fit: Fit, crop: Option<ImageCrop>) -> (u32, u32) {
    let (base_width, base_height) = base_size(width, height, crop);
    let (_, _, cropped_width, cropped_height) = fit.crop(base_width, base_height);
    fit.target(cropped_width, cropped_height)
}

fn cut(picture: DynamicImage, crop: ImageCrop) -> DynamicImage {
    let region = crop.region(picture.width(), picture.height());
    let turned = match crop.rotation {
        90 => picture.rotate90(),
        180 => picture.rotate180(),
        270 => picture.rotate270(),
        _ => picture,
    };
    if (
        region.left,
        region.top,
        region.crop_width,
        region.crop_height,
    ) == (0, 0, turned.width(), turned.height())
    {
        turned
    } else {
        turned.crop_imm(
            region.left,
            region.top,
            region.crop_width,
            region.crop_height,
        )
    }
}

fn turn(buffer: image::RgbaImage, rotation: u16) -> image::RgbaImage {
    match rotation {
        90 => image::imageops::rotate90(&buffer),
        180 => image::imageops::rotate180(&buffer),
        270 => image::imageops::rotate270(&buffer),
        _ => buffer,
    }
}

#[derive(Clone, Copy, Debug)]
pub struct RenderTargets<'a> {
    pub still: &'a Path,
    pub animation: &'a Path,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rendered {
    pub width: u32,
    pub height: u32,
    pub still: StillFormat,
    pub animated: bool,
}

fn fitted(picture: &DynamicImage, fit: Fit) -> DynamicImage {
    let (left, top, width, height) = fit.crop(picture.width(), picture.height());
    let cropped = if (width, height) == (picture.width(), picture.height()) {
        picture.clone()
    } else {
        picture.crop_imm(left, top, width, height)
    };
    let (target_width, target_height) = fit.target(width, height);
    if (target_width, target_height) == (width, height) {
        cropped
    } else {
        cropped.resize_exact(
            target_width,
            target_height,
            image::imageops::FilterType::Lanczos3,
        )
    }
}

fn write_still(
    picture: &DynamicImage,
    target: &Path,
    jpeg: bool,
) -> Result<StillFormat, MediaError> {
    let mut out = BufWriter::new(File::create(target)?);
    let format = if picture.color().has_alpha() {
        DynamicImage::ImageRgba8(picture.to_rgba8())
            .write_with_encoder(PngEncoder::new(&mut out))?;
        StillFormat::Png
    } else if jpeg {
        opaque(picture)
            .write_with_encoder(JpegEncoder::new_with_quality(&mut out, JPEG_QUALITY))?;
        StillFormat::Jpeg
    } else {
        opaque(picture).write_with_encoder(PngEncoder::new(&mut out))?;
        StillFormat::Png
    };
    out.flush()?;
    Ok(format)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GifSurvey {
    pub width: u32,
    pub height: u32,
    pub frames: usize,
    pub stride: usize,
    pub copied: bool,
}

fn output_stride(target_pixels: u64, frames: usize) -> Result<usize, MediaError> {
    let frames = u64::try_from(frames).unwrap_or(u64::MAX);
    (1..=ANIMATION_STRIDE_MAX)
        .find(|stride| {
            frames.div_ceil(*stride).saturating_mul(target_pixels) <= ANIMATION_OUTPUT_PIXELS
        })
        .map(|stride| usize::try_from(stride).unwrap_or(1))
        .ok_or(MediaError::AnimationTooLarge)
}

pub fn survey_gif(source: &Path, fit: Fit) -> Result<GifSurvey, MediaError> {
    survey_framed_gif(source, fit, None)
}

pub fn survey_framed_gif(
    source: &Path,
    fit: Fit,
    crop: Option<ImageCrop>,
) -> Result<GifSurvey, MediaError> {
    let mut options = gif::DecodeOptions::new();
    options.set_color_output(gif::ColorOutput::Indexed);
    options.skip_frame_decoding(true);
    if let Some(bytes) = NonZeroU64::new(GIF_FRAME_BYTES) {
        options.set_memory_limit(gif::MemoryLimit::Bytes(bytes));
    }
    let mut decoder = options
        .read_info(BufReader::new(File::open(source)?))
        .map_err(unreadable)?;
    let (width, height) = (u32::from(decoder.width()), u32::from(decoder.height()));
    within_budget(width, height)?;
    let copied = crop.is_none() && fit.keeps(width, height);
    let canvas = u64::from(width) * u64::from(height);
    let mut frames = 0usize;
    let mut drawn = 0u64;
    while let Some(frame) = decoder.next_frame_info().map_err(unreadable)? {
        frames += 1;
        drawn = drawn.saturating_add(u64::from(frame.width) * u64::from(frame.height));
        let composited = canvas.saturating_mul(u64::try_from(frames).unwrap_or(u64::MAX));
        if frames > GIF_MAX_FRAMES
            || drawn > GIF_MAX_TOTAL_PIXELS
            || (!copied && composited > GIF_MAX_TOTAL_PIXELS)
        {
            return Err(MediaError::AnimationTooLarge);
        }
    }
    if frames == 0 {
        return Err(MediaError::Unreadable);
    }
    let stride = if copied || frames < 2 {
        1
    } else {
        let (target_width, target_height) = framed_target(width, height, fit, crop);
        output_stride(u64::from(target_width) * u64::from(target_height), frames)?
    };
    Ok(GifSurvey {
        width,
        height,
        frames,
        stride,
        copied,
    })
}

fn composited_budget(width: u32, height: u32, frames: usize) -> Result<(), MediaError> {
    let canvas = u64::from(width) * u64::from(height);
    let frames = u64::try_from(frames).unwrap_or(u64::MAX);
    if frames > GIF_MAX_FRAMES as u64 || canvas.saturating_mul(frames) > GIF_MAX_TOTAL_PIXELS {
        Err(MediaError::TooLarge)
    } else {
        Ok(())
    }
}

fn repeat_of(count: LoopCount) -> Repeat {
    match count {
        LoopCount::Infinite => Repeat::Infinite,
        LoopCount::Finite(count) => Repeat::Finite(u16::try_from(count.get()).unwrap_or(u16::MAX)),
    }
}

struct Canvas {
    width: u32,
    height: u32,
    fit: Fit,
    repeat: Repeat,
    crop: Option<ImageCrop>,
}

fn resize_animation(
    source: &Path,
    target: &Path,
    fit: Fit,
    survey: &GifSurvey,
    crop: Option<ImageCrop>,
) -> Result<(), MediaError> {
    let mut decoder = GifDecoder::new(BufReader::new(File::open(source)?))?;
    decoder.set_limits(limits())?;
    let (width, height) = decoder.dimensions();
    within_budget(width, height)?;
    composited_budget(width, height, survey.frames)?;
    let canvas = Canvas {
        width,
        height,
        fit,
        repeat: repeat_of(decoder.loop_count()),
        crop,
    };
    write_frames(decoder.into_frames(), target, &canvas, survey.stride).map(|_| ())
}

fn webp_chunks(source: &Path) -> Result<Option<(u32, u32, usize)>, MediaError> {
    let mut reader = BufReader::new(File::open(source)?);
    let mut header = [0u8; 12];
    reader.read_exact(&mut header).map_err(unreadable)?;
    if &header[0..4] != b"RIFF" || &header[8..12] != b"WEBP" {
        return Err(MediaError::Unreadable);
    }
    let mut canvas = None;
    let mut frames = 0usize;
    loop {
        let mut chunk = [0u8; 8];
        match reader.read_exact(&mut chunk) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(error) => return Err(error.into()),
        }
        let size = u64::from(u32::from_le_bytes([chunk[4], chunk[5], chunk[6], chunk[7]]));
        let mut remaining = size + (size & 1);
        match &chunk[0..4] {
            b"VP8X" => {
                let mut fields = [0u8; 10];
                reader.read_exact(&mut fields).map_err(unreadable)?;
                remaining = remaining.saturating_sub(10);
                let side =
                    |bytes: [u8; 3]| u32::from_le_bytes([bytes[0], bytes[1], bytes[2], 0]) + 1;
                canvas = Some((
                    side([fields[4], fields[5], fields[6]]),
                    side([fields[7], fields[8], fields[9]]),
                ));
            }
            b"ANMF" => {
                frames += 1;
                if frames > GIF_MAX_FRAMES {
                    return Err(MediaError::AnimationTooLarge);
                }
            }
            _ => {}
        }
        reader
            .seek_relative(i64::try_from(remaining).map_err(unreadable)?)
            .map_err(unreadable)?;
    }
    Ok(canvas
        .filter(|_| frames > 0)
        .map(|(width, height)| (width, height, frames)))
}

pub fn webp_stride(source: &Path, fit: Fit) -> Result<usize, MediaError> {
    webp_framed_stride(source, fit, None)
}

pub fn webp_framed_stride(
    source: &Path,
    fit: Fit,
    crop: Option<ImageCrop>,
) -> Result<usize, MediaError> {
    let Some((width, height, frames)) = webp_chunks(source)? else {
        return Ok(1);
    };
    within_budget(width, height)?;
    let canvas = u64::from(width) * u64::from(height);
    if canvas.saturating_mul(u64::try_from(frames).unwrap_or(u64::MAX)) > GIF_MAX_TOTAL_PIXELS {
        return Err(MediaError::AnimationTooLarge);
    }
    let (target_width, target_height) = framed_target(width, height, fit, crop);
    output_stride(u64::from(target_width) * u64::from(target_height), frames)
}

fn webp_animation(
    source: &Path,
    target: &Path,
    fit: Fit,
    stride: usize,
    crop: Option<ImageCrop>,
) -> Result<bool, MediaError> {
    let mut decoder = WebPDecoder::new(BufReader::new(File::open(source)?))?;
    if !decoder.has_animation() {
        return Ok(false);
    }
    decoder.set_limits(limits())?;
    let (width, height) = decoder.dimensions();
    within_budget(width, height)?;
    composited_budget(width, height, 1)?;
    let canvas = Canvas {
        width,
        height,
        fit,
        repeat: repeat_of(decoder.loop_count()),
        crop,
    };
    Ok(write_frames(decoder.into_frames(), target, &canvas, stride)? > 1)
}

fn delay_ms(delay: image::Delay) -> u32 {
    let (numer, denom) = delay.numer_denom_ms();
    numer.checked_div(denom.max(1)).unwrap_or(numer)
}

fn write_frames(
    frames: image::Frames<'_>,
    target: &Path,
    canvas: &Canvas,
    stride: usize,
) -> Result<usize, MediaError> {
    let (width, height) = (canvas.width, canvas.height);
    let (base_left, base_top, base_width, base_height) = match canvas.crop {
        Some(crop) => {
            let region = crop.region(width, height);
            (
                region.left,
                region.top,
                region.crop_width,
                region.crop_height,
            )
        }
        None => (0, 0, width, height),
    };
    let (inner_left, inner_top, cropped_width, cropped_height) =
        canvas.fit.crop(base_width, base_height);
    let (left, top) = (base_left + inner_left, base_top + inner_top);
    let (target_width, target_height) = canvas.fit.target(cropped_width, cropped_height);
    let rotation = canvas.crop.map_or(0, |crop| crop.rotation);
    let stride = stride.max(1);
    let mut written = Vec::new();
    let count = {
        let mut encoder = GifEncoder::new_with_speed(&mut written, ANIMATION_SPEED);
        encoder.set_repeat(canvas.repeat)?;
        let mut frames_seen = 0usize;
        let mut pixels = 0u64;
        let mut pending: Option<(image::RgbaImage, u32)> = None;
        for frame in frames {
            frames_seen += 1;
            if frames_seen > GIF_MAX_FRAMES {
                return Err(MediaError::AnimationTooLarge);
            }
            composited_budget(width, height, frames_seen)
                .map_err(|_| MediaError::AnimationTooLarge)?;
            let frame = frame?;
            let shown = delay_ms(frame.delay());
            if !(frames_seen - 1).is_multiple_of(stride) {
                if let Some((_, delay)) = pending.as_mut() {
                    *delay = delay.saturating_add(shown);
                }
                continue;
            }
            if let Some((image, delay)) = pending.take() {
                encoder.encode_frame(image::Frame::from_parts(
                    image,
                    0,
                    0,
                    image::Delay::from_numer_denom_ms(delay, 1),
                ))?;
            }
            pixels += u64::from(target_width) * u64::from(target_height);
            if pixels > ANIMATION_OUTPUT_PIXELS {
                return Err(MediaError::AnimationTooLarge);
            }
            let canvas = turn(frame.into_buffer(), rotation);
            let cropped =
                image::imageops::crop_imm(&canvas, left, top, cropped_width, cropped_height)
                    .to_image();
            let resized = if (target_width, target_height) == (cropped_width, cropped_height) {
                cropped
            } else {
                image::imageops::resize(
                    &cropped,
                    target_width,
                    target_height,
                    image::imageops::FilterType::Triangle,
                )
            };
            pending = Some((resized, shown));
        }
        if let Some((image, delay)) = pending.take() {
            encoder.encode_frame(image::Frame::from_parts(
                image,
                0,
                0,
                image::Delay::from_numer_denom_ms(delay, 1),
            ))?;
        }
        if frames_seen == 0 {
            return Err(MediaError::Unreadable);
        }
        frames_seen
    };
    std::fs::write(target, written)?;
    Ok(count)
}

pub fn render(
    kind: ImageKind,
    source: &Path,
    targets: RenderTargets<'_>,
    options: RenderOptions,
) -> Result<Rendered, MediaError> {
    render_framed(kind, source, targets, options, Framing::default())
}

pub fn render_framed(
    kind: ImageKind,
    source: &Path,
    targets: RenderTargets<'_>,
    options: RenderOptions,
    framing: Framing,
) -> Result<Rendered, MediaError> {
    let crop = framing.crop.filter(|crop| crop.is_valid());
    if framing.crop.is_some() && crop.is_none() {
        return Err(MediaError::Unreadable);
    }
    let motion = framing.animation_fit.unwrap_or(options.fit);
    let survey = match kind {
        ImageKind::Gif if options.keep_animation => Some(survey_framed_gif(source, motion, crop)?),
        _ => None,
    };
    let webp_step = match kind {
        ImageKind::WebP if options.keep_animation => webp_framed_stride(source, motion, crop)?,
        _ => 1,
    };
    let decoded = decode(kind, source)?;
    let framed = match crop {
        Some(crop) => cut(decoded, crop),
        None => decoded,
    };
    let still = fitted(&framed, options.fit);
    let format = write_still(&still, targets.still, options.jpeg_for_opaque)?;
    let animated = match (kind, survey) {
        (ImageKind::Gif, Some(survey)) => {
            if survey.frames > 1 {
                if survey.copied {
                    copy_animation(source, targets.animation)?;
                } else {
                    resize_animation(source, targets.animation, motion, &survey, crop)?;
                }
            }
            survey.frames > 1
        }
        (ImageKind::WebP, _) if options.keep_animation => {
            webp_animation(source, targets.animation, motion, webp_step, crop)?
        }
        _ => false,
    };
    Ok(Rendered {
        width: still.width(),
        height: still.height(),
        still: format,
        animated,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct KeptChunk {
    tag: [u8; 4],
    offset: u64,
    size: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WebpLayout {
    pub width: u32,
    pub height: u32,
    pub frames: usize,
    kept: Vec<KeptChunk>,
}

fn read_tag(reader: &mut BufReader<File>) -> Result<([u8; 4], u32), MediaError> {
    let mut header = [0u8; 8];
    reader.read_exact(&mut header).map_err(unreadable)?;
    let tag = [header[0], header[1], header[2], header[3]];
    Ok((
        tag,
        u32::from_le_bytes([header[4], header[5], header[6], header[7]]),
    ))
}

fn padded(size: u32) -> u64 {
    u64::from(size) + u64::from(size & 1)
}

fn le24(bytes: &[u8]) -> u32 {
    u32::from_le_bytes([bytes[0], bytes[1], bytes[2], 0])
}

fn frame_payload(
    reader: &mut BufReader<File>,
    start: u64,
    size: u32,
    canvas: (u32, u32),
) -> Result<(), MediaError> {
    if size < WEBP_FRAME_HEADER_BYTES + 8 {
        return Err(MediaError::Unreadable);
    }
    reader.seek(SeekFrom::Start(start))?;
    let mut header = [0u8; WEBP_FRAME_HEADER_BYTES as usize];
    reader.read_exact(&mut header).map_err(unreadable)?;
    let left = u64::from(le24(&header[0..3])) * 2;
    let top = u64::from(le24(&header[3..6])) * 2;
    let width = u64::from(le24(&header[6..9])) + 1;
    let height = u64::from(le24(&header[9..12])) + 1;
    if left + width > u64::from(canvas.0) || top + height > u64::from(canvas.1) {
        return Err(MediaError::Unreadable);
    }
    let end = start + u64::from(size);
    let mut position = start + u64::from(WEBP_FRAME_HEADER_BYTES);
    let mut pictures = 0usize;
    while position < end {
        if position + 8 > end {
            return Err(MediaError::Unreadable);
        }
        reader.seek(SeekFrom::Start(position))?;
        let (tag, inner) = read_tag(reader)?;
        match &tag {
            b"VP8 " | b"VP8L" => pictures += 1,
            b"ALPH" => {}
            _ => return Err(MediaError::Unreadable),
        }
        position = position + 8 + padded(inner);
        if position > end + 1 {
            return Err(MediaError::Unreadable);
        }
    }
    if pictures == 1 {
        Ok(())
    } else {
        Err(MediaError::Unreadable)
    }
}

pub fn webp_layout(source: &Path) -> Result<Option<WebpLayout>, MediaError> {
    let length = std::fs::metadata(source)?.len();
    let mut reader = BufReader::new(File::open(source)?);
    let mut header = [0u8; 12];
    reader.read_exact(&mut header).map_err(unreadable)?;
    if &header[0..4] != b"RIFF" || &header[8..12] != b"WEBP" {
        return Err(MediaError::Unreadable);
    }
    let declared = u64::from(u32::from_le_bytes([
        header[4], header[5], header[6], header[7],
    ]));
    let end = (declared + 8).min(length);
    let mut position = 12u64;
    let mut canvas: Option<(u32, u32)> = None;
    let mut animated = false;
    let mut anim = false;
    let mut frames = 0usize;
    let mut kept = Vec::new();
    while position + 8 <= end {
        reader.seek(SeekFrom::Start(position))?;
        let (tag, size) = read_tag(&mut reader)?;
        let start = position + 8;
        if start + u64::from(size) > end {
            return Err(MediaError::Unreadable);
        }
        match &tag {
            b"VP8X" => {
                if position != 12 || size < 10 {
                    return Err(MediaError::Unreadable);
                }
                let mut fields = [0u8; 10];
                reader.read_exact(&mut fields).map_err(unreadable)?;
                animated = fields[0] & WEBP_ANIMATION_FLAG != 0;
                let area = (le24(&fields[4..7]) + 1, le24(&fields[7..10]) + 1);
                if animated {
                    within_budget(area.0, area.1)?;
                }
                canvas = Some(area);
                kept.push(KeptChunk {
                    tag,
                    offset: start,
                    size: 10,
                });
            }
            b"ANIM" => {
                if size != 6 {
                    return Err(MediaError::Unreadable);
                }
                anim = true;
                kept.push(KeptChunk {
                    tag,
                    offset: start,
                    size,
                });
            }
            b"ANMF" => {
                let Some(area) = canvas else {
                    return Err(MediaError::Unreadable);
                };
                frames += 1;
                let drawn = u64::from(area.0)
                    .saturating_mul(u64::from(area.1))
                    .saturating_mul(u64::try_from(frames).unwrap_or(u64::MAX));
                if frames > GIF_MAX_FRAMES || drawn > GIF_MAX_TOTAL_PIXELS {
                    return Err(MediaError::AnimationTooLarge);
                }
                frame_payload(&mut reader, start, size, area)?;
                kept.push(KeptChunk {
                    tag,
                    offset: start,
                    size,
                });
            }
            b"VP8 " | b"VP8L" | b"ALPH" if animated => return Err(MediaError::Unreadable),
            _ => {}
        }
        position = start + padded(size);
    }
    let Some((width, height)) = canvas else {
        return Ok(None);
    };
    if !animated {
        return Ok(None);
    }
    if !anim || frames == 0 {
        return Err(MediaError::Unreadable);
    }
    within_budget(width, height)?;
    let total = u64::from(width)
        .saturating_mul(u64::from(height))
        .saturating_mul(u64::try_from(frames).unwrap_or(u64::MAX));
    if total > GIF_MAX_TOTAL_PIXELS {
        return Err(MediaError::AnimationTooLarge);
    }
    Ok(Some(WebpLayout {
        width,
        height,
        frames,
        kept,
    }))
}

fn write_webp(source: &Path, target: &Path, layout: &WebpLayout) -> Result<(), MediaError> {
    let body: u64 = 4 + layout
        .kept
        .iter()
        .map(|chunk| 8 + padded(chunk.size))
        .sum::<u64>();
    let riff = u32::try_from(body).map_err(|_| MediaError::TooLarge)?;
    let mut reader = BufReader::new(File::open(source)?);
    let mut out = BufWriter::new(File::create(target)?);
    out.write_all(b"RIFF")?;
    out.write_all(&riff.to_le_bytes())?;
    out.write_all(b"WEBP")?;
    for chunk in &layout.kept {
        out.write_all(&chunk.tag)?;
        out.write_all(&chunk.size.to_le_bytes())?;
        reader.seek(SeekFrom::Start(chunk.offset))?;
        if &chunk.tag == b"VP8X" {
            let mut fields = [0u8; 10];
            reader.read_exact(&mut fields).map_err(unreadable)?;
            fields[0] &= WEBP_KEPT_FLAGS;
            fields[1..4].fill(0);
            out.write_all(&fields)?;
        } else {
            let copied = std::io::copy(&mut (&mut reader).take(u64::from(chunk.size)), &mut out)?;
            if copied != u64::from(chunk.size) {
                return Err(MediaError::Unreadable);
            }
        }
        if chunk.size & 1 == 1 {
            out.write_all(&[0])?;
        }
    }
    out.flush()?;
    Ok(())
}

fn validated_webp(target: &Path) -> Result<(DynamicImage, usize), MediaError> {
    let mut decoder = WebPDecoder::new(BufReader::new(File::open(target)?))?;
    decoder.set_limits(limits())?;
    let (width, height) = decoder.dimensions();
    within_budget(width, height)?;
    let mut first: Option<DynamicImage> = None;
    let mut frames = 0usize;
    for frame in decoder.into_frames() {
        let frame = frame?;
        frames += 1;
        if frames > GIF_MAX_FRAMES {
            return Err(MediaError::AnimationTooLarge);
        }
        composited_budget(width, height, frames).map_err(|_| MediaError::AnimationTooLarge)?;
        if first.is_none() {
            first = Some(DynamicImage::ImageRgba8(frame.into_buffer()));
        }
    }
    first
        .map(|picture| (picture, frames))
        .ok_or(MediaError::Unreadable)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LibraryMedia {
    pub width: u32,
    pub height: u32,
    pub animated: bool,
}

pub fn library_media(
    kind: ImageKind,
    source: &Path,
    target: &Path,
) -> Result<LibraryMedia, MediaError> {
    match kind {
        ImageKind::Gif => {
            let survey = survey_gif(source, Fit::Within(u32::MAX, u32::MAX))?;
            copy_animation(source, target)?;
            Ok(LibraryMedia {
                width: survey.width,
                height: survey.height,
                animated: survey.frames > 1,
            })
        }
        ImageKind::WebP => {
            let layout = webp_layout(source)?.ok_or(MediaError::Unreadable)?;
            write_webp(source, target, &layout)?;
            let (still, frames) = validated_webp(target)?;
            if frames != layout.frames {
                return Err(MediaError::Unreadable);
            }
            Ok(LibraryMedia {
                width: still.width(),
                height: still.height(),
                animated: frames > 1,
            })
        }
        ImageKind::Png | ImageKind::Jpeg => Err(MediaError::Unreadable),
    }
}

pub fn process(
    kind: ImageKind,
    source: &Path,
    directory: &Path,
    stored_name: &str,
) -> Result<Processed, MediaError> {
    let target = directory.join(stored_name);
    let layout = match kind {
        ImageKind::WebP => webp_layout(source)?,
        _ => None,
    };
    let (picture, animated) = if kind == ImageKind::Gif {
        let survey = survey_gif(source, Fit::Within(u32::MAX, u32::MAX))?;
        copy_animation(source, &target)?;
        (decode(kind, &target)?, survey.frames > 1)
    } else if let Some(layout) = layout {
        write_webp(source, &target, &layout)?;
        let (still, frames) = validated_webp(&target)?;
        if frames != layout.frames {
            return Err(MediaError::Unreadable);
        }
        (still, frames > 1)
    } else {
        let decoded = decode(kind, source)?;
        encode(&decoded, kind, &target)?;
        (decoded, false)
    };
    let thumb_name = write_thumbnail(&picture, directory, stored_name)?;
    Ok(Processed {
        width: picture.width(),
        height: picture.height(),
        size_bytes: std::fs::metadata(&target)?.len(),
        thumb_name,
        animated,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgb, RgbImage, Rgba, RgbaImage};
    use std::path::PathBuf;

    const SECRET: &[u8] = b"SECRET-GPS-POSITION";

    fn workspace(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("rcord-media-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temporary directory");
        dir
    }

    fn gradient(width: u32, height: u32) -> DynamicImage {
        DynamicImage::ImageRgb8(RgbImage::from_fn(width, height, |x, y| {
            Rgb([(x % 256) as u8, (y % 256) as u8, 128])
        }))
    }

    fn bytes_of(picture: &DynamicImage, format: ImageFormat) -> Vec<u8> {
        let mut cursor = std::io::Cursor::new(Vec::new());
        picture
            .write_to(&mut cursor, format)
            .expect("encoded image");
        cursor.into_inner()
    }

    fn reload(path: &Path) -> DynamicImage {
        ImageReader::open(path)
            .expect("stored file")
            .with_guessed_format()
            .expect("guessed format")
            .decode()
            .expect("decodable image")
    }

    fn rotated_exif() -> Vec<u8> {
        let mut segment = vec![0xFF, 0xE1];
        let mut payload = b"Exif\0\0II*\0".to_vec();
        payload.extend_from_slice(&8u32.to_le_bytes());
        payload.extend_from_slice(&1u16.to_le_bytes());
        payload.extend_from_slice(&0x0112u16.to_le_bytes());
        payload.extend_from_slice(&3u16.to_le_bytes());
        payload.extend_from_slice(&1u32.to_le_bytes());
        payload.extend_from_slice(&6u16.to_le_bytes());
        payload.extend_from_slice(&0u16.to_le_bytes());
        payload.extend_from_slice(&0u32.to_le_bytes());
        payload.extend_from_slice(SECRET);
        segment.extend_from_slice(&((payload.len() + 2) as u16).to_be_bytes());
        segment.extend_from_slice(&payload);
        segment
    }

    #[test]
    fn content_types_come_from_the_leading_bytes_not_from_the_client() {
        let png = bytes_of(&gradient(2, 2), ImageFormat::Png);
        assert_eq!(
            sniff(&png, Some("text/html")),
            Detected::Image(ImageKind::Png)
        );
        let jpeg = bytes_of(&gradient(2, 2), ImageFormat::Jpeg);
        assert_eq!(sniff(&jpeg, None), Detected::Image(ImageKind::Jpeg));
        assert_eq!(sniff(b"GIF89a....", None), Detected::Image(ImageKind::Gif));
        assert_eq!(
            sniff(b"RIFF\x10\0\0\0WEBPVP8L", None),
            Detected::Image(ImageKind::WebP)
        );
        let other = |head: &[u8], declared: Option<&str>| sniff(head, declared).content_type();
        assert_eq!(other(b"RIFF\x10\0\0\0WAVEfmt ", None), "audio/wav");
        assert_eq!(other(b"RIFF\x10\0\0\0AVI LIST", None), "video/x-msvideo");
        assert_eq!(other(b"OggS\0\x02", None), "audio/ogg");
        assert_eq!(other(b"OggS\0\x02", Some("video/ogg")), "video/ogg");
        assert_eq!(other(b"fLaC\0\0\0\x22", None), "audio/flac");
        assert_eq!(other(b"ID3\x04\0\0\0\0\0\0", None), "audio/mpeg");
        assert_eq!(other(&[0xFF, 0xFB, 0x90, 0x64], None), "audio/mpeg");
        assert_eq!(other(&[0xFF, 0xF1, 0x50, 0x80], None), "audio/aac");
        assert_eq!(other(b"\0\0\0\x20ftypisom\0\0\x02\0", None), "video/mp4");
        assert_eq!(
            other(b"\0\0\0\x20ftypisom\0\0\x02\0", Some("audio/mp4")),
            "audio/mp4"
        );
        assert_eq!(other(b"\0\0\0\x20ftypM4A \0\0\0\0", None), "audio/mp4");
        assert_eq!(
            other(b"\0\0\0\x14ftypqt  \0\0\0\0", None),
            "video/quicktime"
        );
        assert_eq!(
            other(
                b"\x1A\x45\xDF\xA3\x9F\x42\x86\x81\x01\x42\x82\x84webm",
                None
            ),
            "video/webm"
        );
        assert_eq!(
            other(
                b"\x1A\x45\xDF\xA3\x9F\x42\x86\x81\x01\x42\x82\x84webm",
                Some("audio/webm")
            ),
            "audio/webm"
        );
        assert_eq!(
            other(b"\x1A\x45\xDF\xA3\x9F\x42\x82\x88matroska", None),
            "video/x-matroska"
        );
        assert_eq!(other(b"%PDF-1.7\n", None), "application/pdf");
        assert_eq!(other(b"PK\x03\x04\x14\0", None), "application/zip");
        assert_eq!(other(&[0x1F, 0x8B, 0x08], None), "application/gzip");
        assert_eq!(
            other("<script>alert(1)</script> é".as_bytes(), Some("text/html")),
            TEXT_PLAIN
        );
        assert_eq!(
            other(
                b"<svg xmlns=\"http://www.w3.org/2000/svg\"/>",
                Some("image/svg+xml")
            ),
            TEXT_PLAIN
        );
        assert_eq!(
            other(&[0x00, 0x01, 0x02, 0x03], Some("image/png")),
            OCTET_STREAM
        );
        assert_eq!(other(&[], Some("image/png")), OCTET_STREAM);
        assert_eq!(other(&[0xC3], None), TEXT_PLAIN);
        assert_eq!(other(&[0xC3, 0x28], None), OCTET_STREAM);
    }

    #[test]
    fn only_verified_media_types_are_served_inline() {
        for kind in [
            ImageKind::Png,
            ImageKind::Jpeg,
            ImageKind::Gif,
            ImageKind::WebP,
        ] {
            assert!(is_inline(kind.content_type()));
        }
        for playable in ["audio/mpeg", "audio/ogg", "video/mp4", "video/webm"] {
            assert!(is_inline(playable));
        }
        for download in [
            "text/html",
            "image/svg+xml",
            "application/pdf",
            TEXT_PLAIN,
            OCTET_STREAM,
            "video/x-matroska",
            "image/avif",
        ] {
            assert!(!is_inline(download), "{download}");
        }
        assert_eq!(thumbnail_name("42", false), "42_tj");
        assert_eq!(thumbnail_name("42", true), "42_tp");
        assert_eq!(thumbnail_content_type("42_tj"), "image/jpeg");
        assert_eq!(thumbnail_content_type("42_tp"), "image/png");
        assert!(crate::storage::local_fs::is_plain_name(&thumbnail_name(
            "42", true
        )));
    }

    #[test]
    fn jpeg_files_lose_their_exif_block_and_keep_their_orientation() {
        let dir = workspace("jpeg");
        let plain = bytes_of(&gradient(40, 20), ImageFormat::Jpeg);
        let mut tagged = plain[..2].to_vec();
        tagged.extend_from_slice(&rotated_exif());
        tagged.extend_from_slice(&plain[2..]);
        assert!(contains(&tagged, SECRET));
        let source = dir.join("upload");
        std::fs::write(&source, &tagged).expect("source file");

        let processed = process(ImageKind::Jpeg, &source, &dir, "1").expect("processed jpeg");
        assert_eq!((processed.width, processed.height), (20, 40));
        assert_eq!(processed.thumb_name, "1_tj");
        let stored = std::fs::read(dir.join("1")).expect("stored file");
        assert_eq!(processed.size_bytes, stored.len() as u64);
        assert_eq!(sniff(&stored, None), Detected::Image(ImageKind::Jpeg));
        assert!(!contains(&stored, SECRET));
        assert!(!contains(&stored, b"Exif"));
        let reloaded = reload(&dir.join("1"));
        assert_eq!((reloaded.width(), reloaded.height()), (20, 40));
        let thumbnail = std::fs::read(dir.join("1_tj")).expect("thumbnail");
        assert_eq!(sniff(&thumbnail, None), Detected::Image(ImageKind::Jpeg));
        assert!(!contains(&thumbnail, SECRET));
        std::fs::remove_dir_all(&dir).expect("cleanup");
    }

    fn png_chunk(tag: &[u8; 4], payload: &[u8]) -> Vec<u8> {
        let mut body = tag.to_vec();
        body.extend_from_slice(payload);
        let sum = !body.iter().fold(u32::MAX, |sum, byte| {
            (0..8).fold(sum ^ u32::from(*byte), |sum, _| {
                (sum >> 1) ^ (0xEDB8_8320 * (sum & 1))
            })
        });
        let mut chunk = (payload.len() as u32).to_be_bytes().to_vec();
        chunk.extend_from_slice(&body);
        chunk.extend_from_slice(&sum.to_be_bytes());
        chunk
    }

    #[test]
    fn every_format_shown_on_a_public_page_loses_the_place_where_it_was_taken() {
        let dir = workspace("places");
        let picture = gradient(12, 8);
        let mut jpeg = bytes_of(&picture, ImageFormat::Jpeg);
        let mut comment = vec![0xFF, 0xFE];
        comment.extend_from_slice(&((SECRET.len() + 2) as u16).to_be_bytes());
        comment.extend_from_slice(SECRET);
        let mut head = rotated_exif();
        head.extend_from_slice(&comment);
        jpeg.splice(2..2, head);
        let mut png = bytes_of(&picture, ImageFormat::Png);
        let mut chunks = png_chunk(b"eXIf", &[b"II*\0", SECRET].concat());
        chunks.extend(png_chunk(b"tEXt", &[b"Comment\0", SECRET].concat()));
        png.splice(33..33, chunks);
        let mut body = b"WEBP".to_vec();
        body.extend(webp_chunk(b"VP8X", &[0x0C, 0, 0, 0, 11, 0, 0, 7, 0, 0]));
        body.extend_from_slice(&bytes_of(&picture, ImageFormat::WebP)[12..]);
        body.extend(webp_chunk(b"EXIF", SECRET));
        body.extend(webp_chunk(b"XMP ", SECRET));
        let mut webp = b"RIFF".to_vec();
        webp.extend_from_slice(&(body.len() as u32).to_le_bytes());
        webp.extend(body);
        let mut gif = bytes_of(&picture, ImageFormat::Gif);
        let mut extension = vec![0x21, 0xFE, SECRET.len() as u8];
        extension.extend_from_slice(SECRET);
        extension.push(0);
        let last = gif.len() - 1;
        gif.splice(last..last, extension);
        for (kind, bytes) in [
            (ImageKind::Jpeg, jpeg),
            (ImageKind::Png, png),
            (ImageKind::WebP, webp),
            (ImageKind::Gif, gif),
        ] {
            assert!(contains(&bytes, SECRET), "{kind:?} carries the place");
            let source = dir.join("source");
            std::fs::write(&source, &bytes).expect("source file");
            process(kind, &source, &dir, "stored").expect("cleaned file");
            let stored = std::fs::read(dir.join("stored")).expect("stored file");
            assert!(!contains(&stored, SECRET), "{kind:?} keeps the place");
            assert!(
                !contains(&stored, b"Exif") && !contains(&stored, b"eXIf"),
                "{kind:?} keeps a metadata block"
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn png_files_are_rewritten_without_trailing_data_and_get_a_bounded_thumbnail() {
        let dir = workspace("png");
        let mut tagged = bytes_of(&gradient(1_000, 500), ImageFormat::Png);
        tagged.extend_from_slice(SECRET);
        let source = dir.join("upload");
        std::fs::write(&source, &tagged).expect("source file");

        let processed = process(ImageKind::Png, &source, &dir, "2").expect("processed png");
        assert_eq!((processed.width, processed.height), (1_000, 500));
        assert_eq!(processed.thumb_name, "2_tj");
        let stored = std::fs::read(dir.join("2")).expect("stored file");
        assert_eq!(sniff(&stored, None), Detected::Image(ImageKind::Png));
        assert!(!contains(&stored, SECRET));
        let thumbnail = reload(&dir.join("2_tj"));
        assert_eq!((thumbnail.width(), thumbnail.height()), (400, 200));

        let translucent = DynamicImage::ImageRgba8(RgbaImage::from_fn(10, 30, |x, _| {
            Rgba([200, 10, 10, (x * 25) as u8])
        }));
        std::fs::write(&source, bytes_of(&translucent, ImageFormat::Png)).expect("source file");
        let processed = process(ImageKind::Png, &source, &dir, "3").expect("translucent png");
        assert_eq!(processed.thumb_name, "3_tp");
        let thumbnail = reload(&dir.join("3_tp"));
        assert_eq!((thumbnail.width(), thumbnail.height()), (10, 30));
        assert!(thumbnail.color().has_alpha());
        assert_eq!(reload(&dir.join("3")).to_rgba8(), translucent.to_rgba8());
        std::fs::remove_dir_all(&dir).expect("cleanup");
    }

    #[test]
    fn webp_files_are_decoded_and_written_again() {
        let dir = workspace("webp");
        let original = gradient(64, 48);
        let source = dir.join("upload");
        std::fs::write(&source, bytes_of(&original, ImageFormat::WebP)).expect("source file");
        let processed = process(ImageKind::WebP, &source, &dir, "4").expect("processed webp");
        assert_eq!((processed.width, processed.height), (64, 48));
        let stored = std::fs::read(dir.join("4")).expect("stored file");
        assert_eq!(sniff(&stored, None), Detected::Image(ImageKind::WebP));
        assert_eq!(reload(&dir.join("4")).to_rgb8(), original.to_rgb8());
        assert!(dir.join("4_tj").exists());
        std::fs::remove_dir_all(&dir).expect("cleanup");
    }

    #[test]
    fn gif_animations_keep_their_frames_and_lose_their_comments() {
        let dir = workspace("gif");
        let source = dir.join("upload");
        {
            let palette = [0u8, 0, 0, 255, 255, 255, 255, 0, 0, 0, 0, 255];
            let mut encoder =
                gif::Encoder::new(File::create(&source).expect("source file"), 4, 2, &palette)
                    .expect("gif encoder");
            encoder
                .set_repeat(gif::Repeat::Infinite)
                .expect("loop extension");
            encoder
                .write_raw_extension(gif::AnyExtension(0xFE), &[SECRET])
                .expect("comment extension");
            for pixels in [[0u8, 1, 2, 3, 3, 2, 1, 0], [3, 3, 3, 3, 0, 0, 0, 0]] {
                let frame = gif::Frame {
                    width: 4,
                    height: 2,
                    delay: 7,
                    buffer: std::borrow::Cow::Owned(pixels.to_vec()),
                    ..gif::Frame::default()
                };
                encoder.write_frame(&frame).expect("frame");
            }
        }
        assert!(contains(&std::fs::read(&source).expect("source"), SECRET));

        let processed = process(ImageKind::Gif, &source, &dir, "5").expect("processed gif");
        assert_eq!((processed.width, processed.height), (4, 2));
        let stored = std::fs::read(dir.join("5")).expect("stored file");
        assert_eq!(sniff(&stored, None), Detected::Image(ImageKind::Gif));
        assert!(!contains(&stored, SECRET));
        let mut options = gif::DecodeOptions::new();
        options.set_color_output(gif::ColorOutput::Indexed);
        let mut decoder = options
            .read_info(std::io::Cursor::new(stored))
            .expect("stored gif");
        let mut frames = Vec::new();
        while let Some(frame) = decoder.read_next_frame().expect("frame") {
            frames.push((frame.delay, frame.buffer.to_vec()));
        }
        assert_eq!(
            frames,
            [
                (7, vec![0u8, 1, 2, 3, 3, 2, 1, 0]),
                (7, vec![3u8, 3, 3, 3, 0, 0, 0, 0])
            ]
        );
        assert!(matches!(decoder.repeat(), gif::Repeat::Infinite));
        assert!(dir.join(&processed.thumb_name).exists());
        std::fs::remove_dir_all(&dir).expect("cleanup");
    }

    #[test]
    fn broken_or_oversized_images_are_refused() {
        let dir = workspace("broken");
        let source = dir.join("upload");
        let mut truncated = bytes_of(&gradient(64, 64), ImageFormat::Png);
        truncated.truncate(truncated.len() / 2);
        std::fs::write(&source, &truncated).expect("source file");
        assert!(matches!(
            process(ImageKind::Png, &source, &dir, "6"),
            Err(MediaError::Unreadable)
        ));
        std::fs::write(&source, b"GIF89a").expect("source file");
        assert!(matches!(
            process(ImageKind::Gif, &source, &dir, "7"),
            Err(MediaError::Unreadable)
        ));
        assert!(matches!(
            process(ImageKind::Jpeg, &dir.join("missing"), &dir, "8"),
            Err(MediaError::Io(_))
        ));
        assert!(matches!(within_budget(0, 10), Err(MediaError::Unreadable)));
        assert!(matches!(
            within_budget(8_000, 6_000),
            Err(MediaError::TooLarge)
        ));
        assert!(matches!(
            within_budget(MAX_EDGE + 1, 1),
            Err(MediaError::TooLarge)
        ));
        assert!(within_budget(6_000, 4_000).is_ok());
        std::fs::remove_dir_all(&dir).expect("cleanup");
    }

    #[test]
    fn avatars_are_cropped_to_a_square_and_shrunk_to_the_edge() {
        let dir = workspace("avatar");
        let source = dir.join("wide.jpg");
        std::fs::write(&source, bytes_of(&gradient(900, 300), ImageFormat::Jpeg))
            .expect("source file");
        let still = dir.join("avatar");
        let animation = dir.join("avatar_gif");
        let targets = RenderTargets {
            still: &still,
            animation: &animation,
        };
        let square = RenderOptions {
            fit: Fit::Square(256),
            jpeg_for_opaque: false,
            keep_animation: true,
        };
        assert_eq!(
            render(ImageKind::Jpeg, &source, targets, square).expect("avatar"),
            Rendered {
                width: 256,
                height: 256,
                still: StillFormat::Png,
                animated: false,
            }
        );
        let written = std::fs::read(&still).expect("avatar bytes");
        assert!(written.starts_with(b"\x89PNG\r\n\x1a\n"));
        assert!(!animation.exists());
        let small = dir.join("small.png");
        std::fs::write(&small, bytes_of(&gradient(40, 64), ImageFormat::Png)).expect("small file");
        let rendered = render(ImageKind::Png, &small, targets, square).expect("small avatar");
        assert_eq!((rendered.width, rendered.height), (40, 40));
        std::fs::write(&source, b"not an image").expect("broken file");
        assert!(matches!(
            render(ImageKind::Png, &source, targets, square),
            Err(MediaError::Unreadable)
        ));
        std::fs::remove_dir_all(&dir).expect("cleanup");
    }

    fn webp_chunk(tag: &[u8; 4], payload: &[u8]) -> Vec<u8> {
        let mut chunk = tag.to_vec();
        chunk.extend_from_slice(&u32::try_from(payload.len()).expect("size").to_le_bytes());
        chunk.extend_from_slice(payload);
        if payload.len() % 2 == 1 {
            chunk.push(0);
        }
        chunk
    }

    fn u24(value: u32) -> [u8; 3] {
        let bytes = value.to_le_bytes();
        [bytes[0], bytes[1], bytes[2]]
    }

    fn animated_webp(width: u32, height: u32, shades: &[u8], delay_ms: u32) -> Vec<u8> {
        let mut vp8x = vec![0x12, 0, 0, 0];
        vp8x.extend_from_slice(&u24(width - 1));
        vp8x.extend_from_slice(&u24(height - 1));
        let mut body = b"WEBP".to_vec();
        body.extend(webp_chunk(b"VP8X", &vp8x));
        body.extend(webp_chunk(b"ANIM", &[0, 0, 0, 0, 0, 0]));
        for shade in shades {
            let frame = DynamicImage::ImageRgba8(RgbaImage::from_fn(width, height, |x, _| {
                Rgba([*shade, (x % 256) as u8, 40, 255])
            }));
            let still = bytes_of(&frame, ImageFormat::WebP);
            assert_eq!(&still[12..16], b"VP8L", "lossless still");
            let mut anmf = Vec::new();
            anmf.extend_from_slice(&u24(0));
            anmf.extend_from_slice(&u24(0));
            anmf.extend_from_slice(&u24(width - 1));
            anmf.extend_from_slice(&u24(height - 1));
            anmf.extend_from_slice(&u24(delay_ms));
            anmf.push(0x02);
            anmf.extend_from_slice(&still[12..]);
            body.extend(webp_chunk(b"ANMF", &anmf));
        }
        let mut file = b"RIFF".to_vec();
        file.extend_from_slice(&u32::try_from(body.len()).expect("riff").to_le_bytes());
        file.extend(body);
        file
    }

    fn gif_frames_of(path: &Path) -> Vec<(u16, u16, u16)> {
        let mut options = gif::DecodeOptions::new();
        options.set_color_output(gif::ColorOutput::Indexed);
        let mut decoder = options
            .read_info(BufReader::new(File::open(path).expect("animation")))
            .expect("gif decoder");
        let mut frames = Vec::new();
        while let Some(frame) = decoder.read_next_frame().expect("frame") {
            frames.push((frame.width, frame.height, frame.delay));
        }
        frames
    }

    #[test]
    fn animated_webp_avatars_and_banners_keep_every_frame() {
        let dir = workspace("animated-webp");
        let source = dir.join("dance.webp");
        std::fs::write(&source, animated_webp(320, 200, &[20, 120, 220], 120))
            .expect("source file");
        assert_eq!(
            sniff(&std::fs::read(&source).expect("bytes"), None),
            Detected::Image(ImageKind::WebP)
        );
        let still = dir.join("avatar");
        let animation = dir.join("avatar_gif");
        let targets = RenderTargets {
            still: &still,
            animation: &animation,
        };
        let avatar = RenderOptions {
            fit: Fit::Square(256),
            jpeg_for_opaque: false,
            keep_animation: true,
        };
        let rendered = render(ImageKind::WebP, &source, targets, avatar).expect("avatar");
        assert!(rendered.animated);
        assert_eq!((rendered.width, rendered.height), (200, 200));
        assert_eq!(gif_frames_of(&animation), vec![(200, 200, 12); 3]);
        let banner = RenderOptions {
            fit: Fit::Within(960, 540),
            jpeg_for_opaque: true,
            keep_animation: true,
        };
        std::fs::remove_file(&animation).expect("reset");
        let rendered = render(ImageKind::WebP, &source, targets, banner).expect("banner");
        assert!(rendered.animated);
        assert_eq!((rendered.width, rendered.height), (320, 200));
        assert_eq!(gif_frames_of(&animation), vec![(320, 200, 12); 3]);
        std::fs::remove_file(&animation).expect("reset");
        let lone = dir.join("lone.webp");
        std::fs::write(&lone, animated_webp(64, 64, &[90], 100)).expect("lone file");
        assert!(
            !render(ImageKind::WebP, &lone, targets, avatar)
                .expect("lone")
                .animated
        );
        let flat = dir.join("flat.webp");
        std::fs::write(&flat, bytes_of(&gradient(64, 64), ImageFormat::WebP)).expect("flat file");
        assert!(
            !render(ImageKind::WebP, &flat, targets, avatar)
                .expect("flat")
                .animated
        );
        let frozen = RenderOptions {
            keep_animation: false,
            ..avatar
        };
        assert!(
            !render(ImageKind::WebP, &source, targets, frozen)
                .expect("frozen")
                .animated
        );
        std::fs::remove_dir_all(&dir).expect("cleanup");
    }

    #[test]
    fn banners_keep_their_ratio_and_opaque_ones_become_jpeg() {
        let dir = workspace("banner");
        let source = dir.join("photo.png");
        std::fs::write(&source, bytes_of(&gradient(1920, 600), ImageFormat::Png))
            .expect("source file");
        let still = dir.join("banner");
        let animation = dir.join("banner_gif");
        let options = RenderOptions {
            fit: Fit::Within(960, 540),
            jpeg_for_opaque: true,
            keep_animation: true,
        };
        let rendered = render(
            ImageKind::Png,
            &source,
            RenderTargets {
                still: &still,
                animation: &animation,
            },
            options,
        )
        .expect("banner");
        assert_eq!(
            rendered,
            Rendered {
                width: 960,
                height: 300,
                still: StillFormat::Jpeg,
                animated: false,
            }
        );
        assert_eq!(
            sniff(&std::fs::read(&still).expect("still"), None),
            Detected::Image(ImageKind::Jpeg)
        );
        assert_eq!(Fit::Within(960, 540).target(400, 1200), (180, 540));
        assert_eq!(Fit::Within(960, 540).target(10, 10), (10, 10));
        assert_eq!(Fit::Square(128).target(64, 64), (64, 64));
        assert!(Fit::Within(128, 128).keeps(100, 20));
        assert!(!Fit::Square(128).keeps(100, 20));
        std::fs::remove_dir_all(&dir).expect("cleanup");
    }

    fn animated_gif(path: &Path, width: u32, height: u32, frames: usize) {
        let mut out = Vec::new();
        {
            let mut encoder = GifEncoder::new_with_speed(&mut out, 30);
            encoder.set_repeat(Repeat::Infinite).expect("repeat");
            for index in 0..frames {
                let shade = u8::try_from(index * 60 % 256).expect("shade");
                let canvas = RgbaImage::from_fn(width, height, |x, _| {
                    Rgba([shade, (x % 256) as u8, 40, 255])
                });
                encoder
                    .encode_frame(image::Frame::from_parts(
                        canvas,
                        0,
                        0,
                        image::Delay::from_numer_denom_ms(80, 1),
                    ))
                    .expect("frame");
            }
        }
        std::fs::write(path, out).expect("gif file");
    }

    fn frames_of(path: &Path) -> Vec<(u16, u16, u16)> {
        let mut options = gif::DecodeOptions::new();
        options.set_color_output(gif::ColorOutput::Indexed);
        let mut decoder = options
            .read_info(BufReader::new(File::open(path).expect("animation")))
            .expect("decoder");
        let mut frames = Vec::new();
        while let Some(frame) = decoder.read_next_frame().expect("frame") {
            frames.push((frame.width, frame.height, frame.delay));
        }
        frames
    }

    #[test]
    fn animated_gifs_are_resized_frame_by_frame_and_keep_their_loop() {
        let dir = workspace("animated");
        let source = dir.join("dance.gif");
        animated_gif(&source, 300, 200, 3);
        let still = dir.join("emoji_png");
        let animation = dir.join("emoji_gif");
        let targets = RenderTargets {
            still: &still,
            animation: &animation,
        };
        let emoji = RenderOptions {
            fit: Fit::Within(128, 128),
            jpeg_for_opaque: false,
            keep_animation: true,
        };
        let rendered = render(ImageKind::Gif, &source, targets, emoji).expect("emoji");
        assert_eq!(
            rendered,
            Rendered {
                width: 128,
                height: 85,
                still: StillFormat::Png,
                animated: true,
            }
        );
        assert_eq!(frames_of(&animation), [(128, 85, 8); 3]);
        assert_eq!(
            sniff(&std::fs::read(&still).expect("still"), None),
            Detected::Image(ImageKind::Png)
        );
        let square = RenderOptions {
            fit: Fit::Square(64),
            ..emoji
        };
        render(ImageKind::Gif, &source, targets, square).expect("square avatar");
        assert_eq!(frames_of(&animation), [(64, 64, 8); 3]);
        let small = dir.join("small.gif");
        animated_gif(&small, 40, 30, 2);
        let kept = render(ImageKind::Gif, &small, targets, emoji).expect("small emoji");
        assert!(kept.animated);
        assert_eq!(frames_of(&animation), [(40, 30, 8); 2]);
        let frozen = RenderOptions {
            keep_animation: false,
            ..emoji
        };
        std::fs::remove_file(&animation).expect("reset");
        assert!(
            !render(ImageKind::Gif, &small, targets, frozen)
                .expect("frozen")
                .animated
        );
        assert!(!animation.exists());
        let single = dir.join("single.gif");
        animated_gif(&single, 20, 20, 1);
        assert!(
            !render(ImageKind::Gif, &single, targets, emoji)
                .expect("single")
                .animated
        );
        std::fs::remove_dir_all(&dir).expect("cleanup");
    }

    fn crop(x: f64, y: f64, w: f64, h: f64, rotation: u16) -> Option<ImageCrop> {
        Some(ImageCrop {
            x,
            y,
            w,
            h,
            rotation,
        })
    }

    #[test]
    fn framed_avatars_turn_then_cut_stills_and_every_gif_frame() {
        let dir = workspace("framed");
        let source = dir.join("halves.png");
        let halves = DynamicImage::ImageRgba8(RgbaImage::from_fn(600, 200, |x, _| {
            if x < 300 {
                Rgba([220, 20, 20, 255])
            } else {
                Rgba([20, 20, 220, 255])
            }
        }));
        std::fs::write(&source, bytes_of(&halves, ImageFormat::Png)).expect("source");
        let still = dir.join("still");
        let animation = dir.join("still_gif");
        let targets = RenderTargets {
            still: &still,
            animation: &animation,
        };
        let avatar = RenderOptions {
            fit: Fit::Square(512),
            jpeg_for_opaque: false,
            keep_animation: true,
        };
        let turned = render_framed(
            ImageKind::Png,
            &source,
            targets,
            avatar,
            Framing {
                crop: crop(0.0, 0.0, 1.0, 0.5, 90),
                animation_fit: Some(Fit::Square(256)),
            },
        )
        .expect("turned still");
        assert_eq!((turned.width, turned.height), (200, 200));
        let written = image::load_from_memory(&std::fs::read(&still).expect("written still"))
            .expect("decoded still")
            .to_rgba8();
        assert_eq!(written.get_pixel(100, 100).0, [220, 20, 20, 255]);
        render_framed(
            ImageKind::Png,
            &source,
            targets,
            avatar,
            Framing {
                crop: crop(0.0, 0.5, 1.0, 0.5, 90),
                animation_fit: None,
            },
        )
        .expect("lower half");
        let lower = image::load_from_memory(&std::fs::read(&still).expect("lower"))
            .expect("decoded lower")
            .to_rgba8();
        assert_eq!(lower.get_pixel(100, 100).0, [20, 20, 220, 255]);
        let dance = dir.join("dance.gif");
        animated_gif(&dance, 300, 200, 3);
        let framed = render_framed(
            ImageKind::Gif,
            &dance,
            targets,
            avatar,
            Framing {
                crop: crop(0.5, 0.0, 0.5, 1.0, 0),
                animation_fit: Some(Fit::Square(64)),
            },
        )
        .expect("framed gif");
        assert!(framed.animated);
        assert_eq!((framed.width, framed.height), (150, 150));
        assert_eq!(frames_of(&animation), [(64, 64, 8); 3]);
        render_framed(
            ImageKind::Gif,
            &dance,
            targets,
            RenderOptions {
                fit: Fit::Within(1000, 1000),
                ..avatar
            },
            Framing {
                crop: crop(0.0, 0.0, 1.0, 1.0, 270),
                animation_fit: None,
            },
        )
        .expect("turned gif");
        assert_eq!(frames_of(&animation), [(200, 300, 8); 3]);
        for outside in [
            crop(0.8, 0.0, 0.5, 1.0, 0),
            crop(0.0, 0.0, 0.0, 1.0, 0),
            crop(f64::NAN, 0.0, 0.5, 0.5, 0),
            crop(0.0, 0.0, 1.0, 1.0, 45),
        ] {
            assert!(matches!(
                render_framed(
                    ImageKind::Gif,
                    &dance,
                    targets,
                    avatar,
                    Framing {
                        crop: outside,
                        animation_fit: None,
                    },
                ),
                Err(MediaError::Unreadable)
            ));
        }
        std::fs::remove_dir_all(&dir).expect("cleanup");
    }

    #[test]
    fn huge_canvases_with_many_tiny_frames_are_refused_before_compositing() {
        let dir = workspace("canvas");
        let source = dir.join("sparse.gif");
        {
            let palette = [0u8, 0, 0, 255, 255, 255];
            let mut encoder = gif::Encoder::new(
                File::create(&source).expect("source file"),
                4_000,
                2_500,
                &palette,
            )
            .expect("gif encoder");
            for index in 0..41u16 {
                let frame = gif::Frame {
                    left: index,
                    top: 0,
                    width: 1,
                    height: 1,
                    delay: 2,
                    buffer: std::borrow::Cow::Owned(vec![1]),
                    ..gif::Frame::default()
                };
                encoder.write_frame(&frame).expect("frame");
            }
        }
        assert!(matches!(
            survey_gif(&source, Fit::Within(128, 128)),
            Err(MediaError::AnimationTooLarge)
        ));
        let targets = RenderTargets {
            still: &dir.join("still"),
            animation: &dir.join("animation"),
        };
        let emoji = RenderOptions {
            fit: Fit::Within(128, 128),
            jpeg_for_opaque: false,
            keep_animation: true,
        };
        assert!(matches!(
            render(ImageKind::Gif, &source, targets, emoji),
            Err(MediaError::AnimationTooLarge)
        ));
        assert!(composited_budget(4_000, 2_500, 40).is_ok());
        assert!(matches!(
            composited_budget(4_000, 2_500, 41),
            Err(MediaError::TooLarge)
        ));
        assert!(matches!(
            composited_budget(1, 1, GIF_MAX_FRAMES + 1),
            Err(MediaError::TooLarge)
        ));
        std::fs::remove_dir_all(&dir).expect("cleanup");
    }

    fn raw_gif(width: u16, height: u16, frames: usize, data: &[u8]) -> Vec<u8> {
        let mut out = b"GIF89a".to_vec();
        out.extend(width.to_le_bytes());
        out.extend(height.to_le_bytes());
        out.extend([0x80, 0, 0]);
        out.extend([0, 0, 0, 255, 255, 255]);
        out.extend([0x21, 0xFF, 0x0B]);
        out.extend(b"NETSCAPE2.0");
        out.extend([3, 1, 0, 0, 0]);
        for _ in 0..frames {
            out.extend([0x21, 0xF9, 4, 0, 8, 0, 0, 0]);
            out.push(0x2C);
            out.extend(0u16.to_le_bytes());
            out.extend(0u16.to_le_bytes());
            out.extend(width.to_le_bytes());
            out.extend(height.to_le_bytes());
            out.push(0);
            out.push(2);
            out.push(u8::try_from(data.len()).expect("one sub-block"));
            out.extend(data);
            out.push(0);
        }
        out.push(0x3B);
        out
    }

    #[test]
    fn gif_bombs_are_refused_from_their_headers_before_any_frame_is_decoded() {
        let dir = workspace("bomb");
        let source = dir.join("bomb.gif");
        std::fs::write(&source, raw_gif(6_000, 6_000, 400, &[0xFF, 0xFF, 0xFF])).expect("bomb");
        let banner = Fit::Within(960, 540);
        let started = std::time::Instant::now();
        assert!(matches!(
            survey_gif(&source, banner),
            Err(MediaError::AnimationTooLarge)
        ));
        let targets = RenderTargets {
            still: &dir.join("still"),
            animation: &dir.join("animation"),
        };
        let options = RenderOptions {
            fit: banner,
            jpeg_for_opaque: true,
            keep_animation: true,
        };
        assert!(
            matches!(
                render(ImageKind::Gif, &source, targets, options),
                Err(MediaError::AnimationTooLarge)
            ),
            "the corrupt pixel data is never reached"
        );
        assert!(
            started.elapsed() < std::time::Duration::from_secs(2),
            "refused in {:?}",
            started.elapsed()
        );
        assert!(!dir.join("still").exists());
        std::fs::remove_dir_all(&dir).expect("cleanup");
    }

    #[test]
    fn attachment_gif_bombs_are_refused_before_their_frames_are_copied() {
        let dir = workspace("attachment-bomb");
        let source = dir.join("bomb.gif");
        std::fs::write(&source, raw_gif(6_000, 6_000, 400, &[0xFF, 0xFF, 0xFF])).expect("bomb");
        let started = std::time::Instant::now();
        assert!(matches!(
            process(ImageKind::Gif, &source, &dir, "stored"),
            Err(MediaError::AnimationTooLarge)
        ));
        assert!(started.elapsed() < std::time::Duration::from_secs(2));
        assert!(!dir.join("stored").exists(), "nothing was written");
        std::fs::remove_dir_all(&dir).expect("cleanup");
    }

    fn riff_webp(width: u32, height: u32, frames: usize) -> Vec<u8> {
        let mut body = b"WEBP".to_vec();
        body.extend(b"VP8X");
        body.extend(10u32.to_le_bytes());
        body.extend([0x02, 0, 0, 0]);
        body.extend(&(width - 1).to_le_bytes()[..3]);
        body.extend(&(height - 1).to_le_bytes()[..3]);
        body.extend(b"ANIM");
        body.extend(6u32.to_le_bytes());
        body.extend([0, 0, 0, 0, 0, 0]);
        for _ in 0..frames {
            body.extend(b"ANMF");
            body.extend(17u32.to_le_bytes());
            body.extend([0xFF; 17]);
            body.push(0);
        }
        let mut out = b"RIFF".to_vec();
        out.extend(u32::try_from(body.len()).expect("small file").to_le_bytes());
        out.extend(body);
        out
    }

    #[test]
    fn animated_webp_is_surveyed_from_its_chunks_before_any_frame_is_decoded() {
        let dir = workspace("webp-survey");
        let bomb = dir.join("bomb.webp");
        std::fs::write(&bomb, riff_webp(6_000, 6_000, 400)).expect("bomb");
        let banner = Fit::Within(960, 540);
        assert!(matches!(
            webp_stride(&bomb, banner),
            Err(MediaError::AnimationTooLarge)
        ));
        let targets = RenderTargets {
            still: &dir.join("still"),
            animation: &dir.join("animation"),
        };
        let options = RenderOptions {
            fit: banner,
            jpeg_for_opaque: true,
            keep_animation: true,
        };
        assert!(
            matches!(
                render(ImageKind::WebP, &bomb, targets, options),
                Err(MediaError::AnimationTooLarge)
            ),
            "the corrupt frames are never reached"
        );
        let hd = dir.join("hd.webp");
        std::fs::write(&hd, riff_webp(1_280, 720, 135)).expect("hd");
        assert_eq!(webp_stride(&hd, banner).expect("hd banner"), 2);
        let still = dir.join("still.webp");
        std::fs::write(&still, riff_webp(1_280, 720, 0)).expect("still");
        assert_eq!(webp_stride(&still, banner).expect("no animation"), 1);
        std::fs::remove_dir_all(&dir).expect("cleanup");
    }

    #[test]
    fn the_chosen_stride_always_keeps_the_output_within_budget() {
        for target in [960 * 540, 256 * 256, 128 * 128, 512 * 512] {
            for frames in 1..=GIF_MAX_FRAMES {
                let kept = |stride: usize| (frames.div_ceil(stride) as u64) * target;
                match output_stride(target, frames) {
                    Ok(stride) => {
                        assert!(kept(stride) <= ANIMATION_OUTPUT_PIXELS, "{target} {frames}");
                        assert!(
                            stride == 1 || kept(stride - 1) > ANIMATION_OUTPUT_PIXELS,
                            "the smallest stride wins: {target} {frames}"
                        );
                    }
                    Err(_) => assert!(
                        kept(ANIMATION_STRIDE_MAX as usize) > ANIMATION_OUTPUT_PIXELS,
                        "refused only beyond the last stride: {target} {frames}"
                    ),
                }
            }
        }
        assert_eq!(output_stride(960 * 540, 231).expect("231 frames"), 3);
    }

    #[test]
    fn hd_banner_animations_are_subsampled_and_keep_their_duration() {
        assert_eq!(output_stride(960 * 540, 135).expect("banner"), 2);
        assert_eq!(output_stride(128 * 128, 2_000).expect("emoji"), 1);
        assert!(matches!(
            output_stride(960 * 540, 2_000),
            Err(MediaError::AnimationTooLarge)
        ));
        let dir = workspace("hd-banner");
        let source = dir.join("banner.gif");
        {
            let palette = [20u8, 30, 40, 200, 210, 220, 90, 10, 160];
            let mut encoder = gif::Encoder::new(
                File::create(&source).expect("source file"),
                1_280,
                720,
                &palette,
            )
            .expect("gif encoder");
            encoder.set_repeat(gif::Repeat::Infinite).expect("repeat");
            for index in 0..135u16 {
                let (width, height) = if index == 0 { (1_280, 720) } else { (64, 36) };
                let shade = u8::try_from(index % 3).expect("palette index");
                let frame = gif::Frame {
                    left: if index == 0 { 0 } else { (index * 9) % 1_200 },
                    top: if index == 0 { 0 } else { (index * 5) % 680 },
                    width,
                    height,
                    delay: 4,
                    buffer: std::borrow::Cow::Owned(vec![
                        shade;
                        usize::from(width) * usize::from(height)
                    ]),
                    ..gif::Frame::default()
                };
                encoder.write_frame(&frame).expect("frame");
            }
        }
        let banner = Fit::Within(960, 540);
        let survey = survey_gif(&source, banner).expect("survey");
        assert_eq!(
            (survey.width, survey.height, survey.frames, survey.stride),
            (1_280, 720, 135, 2)
        );
        assert!(!survey.copied);
        let targets = RenderTargets {
            still: &dir.join("still"),
            animation: &dir.join("animation.gif"),
        };
        let rendered = render(
            ImageKind::Gif,
            &source,
            targets,
            RenderOptions {
                fit: banner,
                jpeg_for_opaque: true,
                keep_animation: true,
            },
        )
        .expect("an HD banner is accepted");
        assert!(rendered.animated);
        assert_eq!((rendered.width, rendered.height), (960, 540));
        let frames = frames_of(&dir.join("animation.gif"));
        assert_eq!(frames.len(), 68);
        assert!(frames
            .iter()
            .all(|(width, height, _)| (*width, *height) == (960, 540)));
        let total: u32 = frames.iter().map(|(_, _, delay)| u32::from(*delay)).sum();
        assert_eq!(total, 135 * 4, "the subsampled animation lasts as long");
        std::fs::remove_dir_all(&dir).expect("cleanup");
    }

    const LIMIT_MS: u32 = 5_000;

    fn wav(duration_ms: u32, rate: u32, channels: u16) -> Vec<u8> {
        let block = channels * 2;
        let byte_rate = rate * u32::from(block);
        let data_len = u32::try_from(u64::from(byte_rate) * u64::from(duration_ms) / 1000)
            .expect("short clip");
        let mut out = b"RIFF".to_vec();
        out.extend((36 + 12 + data_len).to_le_bytes());
        out.extend(b"WAVE");
        out.extend(b"fmt ");
        out.extend(16u32.to_le_bytes());
        out.extend(1u16.to_le_bytes());
        out.extend(channels.to_le_bytes());
        out.extend(rate.to_le_bytes());
        out.extend(byte_rate.to_le_bytes());
        out.extend(block.to_le_bytes());
        out.extend(16u16.to_le_bytes());
        out.extend(b"LIST");
        out.extend(3u32.to_le_bytes());
        out.extend(b"abc\0");
        out.extend(b"data");
        out.extend(data_len.to_le_bytes());
        out.resize(out.len() + data_len as usize, 0);
        out
    }

    fn ogg_page(header_type: u8, granule: i64, sequence: u32, packet: &[u8]) -> Vec<u8> {
        let mut page = b"OggS".to_vec();
        page.push(0);
        page.push(header_type);
        page.extend(granule.to_le_bytes());
        page.extend(7u32.to_le_bytes());
        page.extend(sequence.to_le_bytes());
        page.extend(0u32.to_le_bytes());
        let mut laces = vec![255u8; packet.len() / 255];
        laces.push((packet.len() % 255) as u8);
        page.push(laces.len() as u8);
        page.extend(laces);
        page.extend(packet);
        page
    }

    fn ogg(identification: &[u8], samples: u64, step: u64) -> Vec<u8> {
        let mut out = ogg_page(0x02, 0, 0, identification);
        out.extend(ogg_page(0, 0, 1, b"tags-packet"));
        let mut granule = 0u64;
        let mut sequence = 2;
        while granule < samples {
            granule = (granule + step).min(samples);
            let last = if granule == samples { 0x04 } else { 0 };
            out.extend(ogg_page(
                last,
                i64::try_from(granule).expect("granule"),
                sequence,
                &[0xFC; 120],
            ));
            sequence += 1;
        }
        out
    }

    fn opus(duration_ms: u64) -> Vec<u8> {
        let mut head = b"OpusHead".to_vec();
        head.push(1);
        head.push(2);
        head.extend(312u16.to_le_bytes());
        head.extend(48_000u32.to_le_bytes());
        head.extend(0u16.to_le_bytes());
        head.push(0);
        ogg(&head, duration_ms * 48 + 312, 48_000)
    }

    fn vorbis(duration_ms: u64) -> Vec<u8> {
        let mut head = b"\x01vorbis".to_vec();
        head.extend(0u32.to_le_bytes());
        head.push(2);
        head.extend(44_100u32.to_le_bytes());
        head.extend([0u8; 12]);
        head.push(0xB8);
        head.push(1);
        ogg(&head, duration_ms * 441 / 10, 44_100)
    }

    fn mp3(header: [u8; 4], frames: usize, length: usize) -> Vec<u8> {
        let mut out = b"ID3\x04\0\0\0\0\0\x05tag!!".to_vec();
        for _ in 0..frames {
            out.extend(header);
            out.resize(out.len() + length - 4, 0);
        }
        out.extend(b"TAG");
        out.resize(out.len() + 125, b' ');
        out
    }

    #[test]
    fn short_wav_ogg_and_mp3_clips_are_measured() {
        let stereo = sound_clip(&wav(1_500, 48_000, 2), LIMIT_MS).expect("wav");
        assert_eq!(
            stereo,
            SoundClip {
                kind: SoundKind::Wav,
                duration_ms: 1_500
            }
        );
        assert_eq!(
            sound_clip(&wav(5_000, 22_050, 1), LIMIT_MS).map(|clip| clip.duration_ms),
            Ok(5_000)
        );
        assert_eq!(
            sound_clip(&wav(5_001, 8_000, 1), LIMIT_MS),
            Err(SoundError::TooLong(LIMIT_MS))
        );
        assert_eq!(
            sound_clip(&opus(2_000), LIMIT_MS),
            Ok(SoundClip {
                kind: SoundKind::Ogg,
                duration_ms: 2_000
            })
        );
        assert_eq!(
            sound_clip(&opus(5_200), LIMIT_MS),
            Err(SoundError::TooLong(LIMIT_MS))
        );
        assert_eq!(
            sound_clip(&vorbis(1_000), LIMIT_MS).map(|clip| clip.duration_ms),
            Ok(1_000)
        );
        let mpeg1 = sound_clip(&mp3([0xFF, 0xFB, 0x90, 0x00], 100, 417), LIMIT_MS).expect("mp3");
        assert_eq!(
            mpeg1,
            SoundClip {
                kind: SoundKind::Mp3,
                duration_ms: 2_612
            }
        );
        assert_eq!(
            sound_clip(&mp3([0xFF, 0xF3, 0x80, 0x00], 50, 208), LIMIT_MS)
                .map(|clip| clip.duration_ms),
            Ok(1_306)
        );
        assert_eq!(
            sound_clip(&mp3([0xFF, 0xFB, 0x90, 0x00], 192, 417), LIMIT_MS),
            Err(SoundError::TooLong(LIMIT_MS))
        );
        assert_eq!(SoundKind::of_stored_name("17_ogg"), Some(SoundKind::Ogg));
        assert_eq!(SoundKind::of_stored_name("17_mp3"), Some(SoundKind::Mp3));
        assert_eq!(SoundKind::of_stored_name("17_flac"), None);
        assert_eq!(SoundKind::of_stored_name("17"), None);
        for kind in SoundKind::ALL {
            let name = kind.stored_name(42);
            assert!(crate::storage::local_fs::is_plain_name(&name), "{name}");
            assert_eq!(SoundKind::of_stored_name(&name), Some(kind));
            assert!(is_inline(kind.content_type()));
        }
    }

    #[test]
    fn other_formats_and_broken_clips_are_refused_without_panicking() {
        let png = bytes_of(&gradient(8, 8), ImageFormat::Png);
        for unsupported in [
            png.as_slice(),
            b"fLaC\0\0\0\x22rest-of-flac".as_slice(),
            [0xFF, 0xF1, 0x50, 0x80, 0, 0, 0].as_slice(),
            b"just some words".as_slice(),
            b"".as_slice(),
        ] {
            assert_eq!(
                sound_clip(unsupported, LIMIT_MS),
                Err(SoundError::Unsupported)
            );
        }
        let mut no_data = wav(500, 8_000, 1);
        no_data.truncate(44 + 12 - 8);
        let mut theora = b"\x80theora".to_vec();
        theora.extend([0u8; 40]);
        for unreadable in [
            no_data,
            ogg(&theora, 48_000, 48_000),
            b"OggS\0\0garbage-that-is-not-a-page".to_vec(),
            b"ID3\x04\0\0\0\0\0\0not a frame at all".to_vec(),
            wav(0, 8_000, 1),
        ] {
            assert_eq!(
                sound_clip(&unreadable, LIMIT_MS),
                Err(SoundError::Unreadable)
            );
        }
        for clip in [
            wav(700, 16_000, 2),
            opus(900),
            vorbis(400),
            mp3([0xFF, 0xFB, 0x90, 0x00], 12, 417),
        ] {
            for end in 0..clip.len() {
                if let Ok(prefix) = sound_clip(&clip[..end], LIMIT_MS) {
                    assert!(prefix.duration_ms <= 900);
                }
            }
        }
    }

    fn with_metadata(webp: &[u8]) -> Vec<u8> {
        let mut body = webp[12..].to_vec();
        let mut flags_at = None;
        if &body[0..4] == b"VP8X" {
            flags_at = Some(8);
        }
        if let Some(at) = flags_at {
            body[at] |= 0x08 | 0x04 | 0x20;
        }
        let mut extended = b"WEBP".to_vec();
        let split = 8 + 10;
        extended.extend_from_slice(&body[..split]);
        extended.extend(webp_chunk(b"ICCP", b"profil couleur"));
        extended.extend_from_slice(&body[split..]);
        extended.extend(webp_chunk(b"EXIF", SECRET));
        extended.extend(webp_chunk(b"XMP ", SECRET));
        let mut file = b"RIFF".to_vec();
        file.extend_from_slice(&u32::try_from(extended.len()).expect("riff").to_le_bytes());
        file.extend(extended);
        file
    }

    fn hollow_webp(width: u32, height: u32, frames: usize) -> Vec<u8> {
        let mut vp8x = vec![0x12, 0, 0, 0];
        vp8x.extend_from_slice(&u24(width - 1));
        vp8x.extend_from_slice(&u24(height - 1));
        let mut body = b"WEBP".to_vec();
        body.extend(webp_chunk(b"VP8X", &vp8x));
        body.extend(webp_chunk(b"ANIM", &[0, 0, 0, 0, 0, 0]));
        let mut anmf = Vec::new();
        anmf.extend_from_slice(&u24(0));
        anmf.extend_from_slice(&u24(0));
        anmf.extend_from_slice(&u24(width - 1));
        anmf.extend_from_slice(&u24(height - 1));
        anmf.extend_from_slice(&u24(40));
        anmf.push(0x02);
        anmf.extend(webp_chunk(b"VP8L", &[0x2F, 0, 0, 0]));
        let frame = webp_chunk(b"ANMF", &anmf);
        for _ in 0..frames {
            body.extend_from_slice(&frame);
        }
        let mut file = b"RIFF".to_vec();
        file.extend_from_slice(&u32::try_from(body.len()).expect("riff").to_le_bytes());
        file.extend(body);
        file
    }

    fn webp_frame_count(path: &Path) -> usize {
        let decoder = WebPDecoder::new(BufReader::new(File::open(path).expect("stored")))
            .expect("webp decoder");
        assert!(decoder.has_animation());
        decoder.into_frames().fold(0, |count, frame| {
            frame.expect("frame");
            count + 1
        })
    }

    #[test]
    fn animated_webp_attachments_keep_every_frame_without_metadata() {
        let dir = workspace("animated-webp-attachment");
        let source = dir.join("upload");
        let original = with_metadata(&animated_webp(48, 32, &[10, 90, 170, 250], 80));
        assert!(contains(&original, SECRET));
        std::fs::write(&source, &original).expect("source file");
        let layout = webp_layout(&source).expect("layout").expect("animated");
        assert_eq!((layout.width, layout.height, layout.frames), (48, 32, 4));
        let processed = process(ImageKind::WebP, &source, &dir, "9").expect("processed webp");
        assert!(processed.animated);
        assert_eq!((processed.width, processed.height), (48, 32));
        let stored = std::fs::read(dir.join("9")).expect("stored file");
        assert_eq!(sniff(&stored, None), Detected::Image(ImageKind::WebP));
        assert!(!contains(&stored, SECRET), "EXIF and XMP are dropped");
        assert!(!contains(&stored, b"ICCP"));
        assert_eq!(
            stored[20] & !0x12,
            0,
            "only the alpha and animation flags remain"
        );
        assert_eq!(
            u64::from(u32::from_le_bytes([
                stored[4], stored[5], stored[6], stored[7]
            ])) + 8,
            stored.len() as u64
        );
        assert_eq!(webp_frame_count(&dir.join("9")), 4);
        assert!(dir.join("9_tp").exists() || dir.join("9_tj").exists());
        let still = gradient(40, 30);
        std::fs::write(&source, bytes_of(&still, ImageFormat::WebP)).expect("still file");
        assert!(webp_layout(&source).expect("still layout").is_none());
        let processed = process(ImageKind::WebP, &source, &dir, "10").expect("still webp");
        assert!(!processed.animated);
        std::fs::remove_dir_all(&dir).expect("cleanup");
    }

    #[test]
    fn broken_or_oversized_webp_animations_are_refused_before_storage() {
        let dir = workspace("webp-refusals");
        let source = dir.join("upload");
        let mut corrupt = animated_webp(24, 24, &[30, 200], 50);
        let second = corrupt
            .windows(4)
            .enumerate()
            .filter(|(_, window)| *window == b"VP8L")
            .map(|(at, _)| at)
            .nth(1)
            .expect("second frame");
        corrupt[second + 8] = 0;
        std::fs::write(&source, &corrupt).expect("corrupt");
        assert!(matches!(
            process(ImageKind::WebP, &source, &dir, "1"),
            Err(MediaError::Unreadable)
        ));
        let mut outside = animated_webp(24, 24, &[30], 50);
        let frame = outside
            .windows(4)
            .position(|window| window == b"ANMF")
            .expect("frame chunk");
        outside[frame + 8] = 0x10;
        std::fs::write(&source, &outside).expect("outside");
        assert!(matches!(webp_layout(&source), Err(MediaError::Unreadable)));
        std::fs::write(&source, hollow_webp(6_000, 6_000, 400)).expect("bomb");
        assert!(matches!(
            process(ImageKind::WebP, &source, &dir, "2"),
            Err(MediaError::AnimationTooLarge)
        ));
        std::fs::write(&source, hollow_webp(8, 8, GIF_MAX_FRAMES + 1)).expect("frames");
        assert!(matches!(
            webp_layout(&source),
            Err(MediaError::AnimationTooLarge)
        ));
        let mut stray = animated_webp(16, 16, &[60], 50);
        stray.extend(webp_chunk(b"VP8L", &[0x2F, 0, 0, 0, 0]));
        let size = u32::try_from(stray.len() - 8).expect("size");
        stray[4..8].copy_from_slice(&size.to_le_bytes());
        std::fs::write(&source, &stray).expect("stray");
        assert!(matches!(webp_layout(&source), Err(MediaError::Unreadable)));
        std::fs::remove_dir_all(&dir).expect("cleanup");
    }
}
