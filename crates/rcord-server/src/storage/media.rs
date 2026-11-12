use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::PngEncoder;
use image::codecs::webp::WebPEncoder;
use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageError, ImageFormat, ImageReader, Limits};
use std::fs::File;
use std::io::{BufReader, BufWriter, Write};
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

pub fn avatar(
    kind: ImageKind,
    source: &Path,
    target: &Path,
    max_edge: u32,
) -> Result<(u32, u32), MediaError> {
    let decoded = decode(kind, source)?;
    let side = decoded.width().min(decoded.height());
    let left = (decoded.width() - side) / 2;
    let top = (decoded.height() - side) / 2;
    let square = decoded.crop_imm(left, top, side, side);
    let edge = side.min(max_edge.max(1));
    let resized = if edge == side {
        square
    } else {
        square.resize_exact(edge, edge, image::imageops::FilterType::Lanczos3)
    };
    let mut out = BufWriter::new(File::create(target)?);
    if resized.color().has_alpha() {
        DynamicImage::ImageRgba8(resized.to_rgba8())
            .write_with_encoder(PngEncoder::new(&mut out))?;
    } else {
        opaque(&resized).write_with_encoder(PngEncoder::new(&mut out))?;
    }
    out.flush()?;
    Ok((resized.width(), resized.height()))
}

pub fn process(
    kind: ImageKind,
    source: &Path,
    directory: &Path,
    stored_name: &str,
) -> Result<Processed, MediaError> {
    let target = directory.join(stored_name);
    let picture = if kind == ImageKind::Gif {
        copy_animation(source, &target)?;
        decode(kind, &target)?
    } else {
        let decoded = decode(kind, source)?;
        encode(&decoded, kind, &target)?;
        decoded
    };
    let thumb_name = write_thumbnail(&picture, directory, stored_name)?;
    Ok(Processed {
        width: picture.width(),
        height: picture.height(),
        size_bytes: std::fs::metadata(&target)?.len(),
        thumb_name,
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
        let target = dir.join("avatar");
        assert_eq!(
            avatar(ImageKind::Jpeg, &source, &target, 256).expect("avatar"),
            (256, 256)
        );
        let written = std::fs::read(&target).expect("avatar bytes");
        assert!(written.starts_with(b"\x89PNG\r\n\x1a\n"));
        let small = dir.join("small.png");
        std::fs::write(&small, bytes_of(&gradient(40, 64), ImageFormat::Png)).expect("small file");
        assert_eq!(
            avatar(ImageKind::Png, &small, &target, 256).expect("small avatar"),
            (40, 40)
        );
        std::fs::write(&source, b"not an image").expect("broken file");
        assert!(matches!(
            avatar(ImageKind::Png, &source, &target, 256),
            Err(MediaError::Unreadable)
        ));
        std::fs::remove_dir_all(&dir).expect("cleanup");
    }
}
