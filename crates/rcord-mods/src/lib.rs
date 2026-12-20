#![forbid(unsafe_code)]

mod audio;
mod css;
mod zip;

use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

pub use audio::{probe_audio, AudioContainer, AudioProbe};
pub use css::{css_issue, CSS_BUDGET_BYTES, CSS_NESTING_MAX};

pub const MOD_FORMAT: f64 = 1.0;
pub const ARCHIVE_MAX_BYTES: usize = 16 * 1024 * 1024;
pub const ENTRIES_MAX: usize = 100;
pub const RATIO_MAX: u64 = 20;
pub const RATIO_FLOOR_BYTES: u64 = 1024;
pub const UNPACKED_MAX_BYTES: usize = 15 * 1024 * 1024;
pub const MANIFEST_MAX_BYTES: usize = 64 * 1024;
pub const SOUND_MAX_BYTES: usize = 1024 * 1024;
pub const RING_MAX_BYTES: usize = 2 * 1024 * 1024;
pub const CODE_MAX_BYTES: usize = 256 * 1024;
pub const PREVIEW_MAX_BYTES: usize = 512 * 1024;
pub const SOUND_MAX_SECONDS: f64 = 10.0;
pub const RING_MAX_SECONDS: f64 = 15.0;
pub const RING_SOUND_ID: &str = "call.incoming";
pub const PATH_MAX_BYTES: usize = 128;
pub const PATH_DEPTH_MAX: usize = 4;
pub const NAME_MAX: usize = 64;
pub const DESCRIPTION_MAX: usize = 280;
pub const STYLES_MAX: usize = 16;
pub const PERMISSIONS_MAX: usize = 16;
pub const JSON_DEPTH_MAX: usize = 32;
pub const RESERVED_Z_INDEX: f64 = 2_000_000_000.0;
pub const MOD_CLASSES: [&str; 3] = ["theme", "soundpack", "plugin"];
pub const KNOWN_PERMISSIONS: [&str; 12] = [
    "sounds:override",
    "theme:css",
    "ui:toolbar-button",
    "ui:sidebar-panel",
    "ui:status-badge",
    "commands:register",
    "events:voice",
    "events:presence",
    "events:activity",
    "events:ui",
    "storage:local",
    "notifications:toast",
];
pub const SOUND_EXTENSIONS: [&str; 7] = ["ogg", "opus", "webm", "m4a", "mp4", "mp3", "wav"];
pub const PREVIEW_EXTENSIONS: [&str; 4] = ["png", "jpg", "jpeg", "webp"];
pub const SOUND_IDS: [&str; 91] = [
    "call.connected",
    "call.ended",
    "call.incoming",
    "call.outgoing",
    "chat.mention",
    "chat.message",
    "chat.reminder",
    "chat.super_reaction",
    "chat.vip",
    "chess.capture",
    "chess.castle",
    "chess.check",
    "chess.game_end",
    "chess.illegal",
    "chess.move",
    "chess.offer",
    "chess.premove",
    "chess.promote",
    "codenames.ally",
    "codenames.assassin",
    "codenames.clue",
    "codenames.enemy",
    "codenames.mark",
    "codenames.neutral",
    "codenames.turn_end",
    "connect4.drop",
    "connect4.full",
    "connect4.hover",
    "connect4.round_end",
    "connect4.win_line",
    "game.countdown_tick",
    "game.draw",
    "game.lobby_join",
    "game.lose",
    "game.podium",
    "game.start",
    "game.timer_low",
    "game.win",
    "game.your_turn",
    "gartic.album_next",
    "gartic.pass_book",
    "gartic.react",
    "gartic.ready",
    "gartic.step_start",
    "petitbac.contest",
    "petitbac.letter_lock",
    "petitbac.letter_spin",
    "petitbac.round_score",
    "petitbac.stop_alert",
    "petitbac.vote",
    "poker.all_in",
    "poker.blinds_up",
    "poker.check",
    "poker.chips",
    "poker.deal",
    "poker.eliminated",
    "poker.flip",
    "poker.fold",
    "poker.pot_win",
    "sketch.found_other",
    "sketch.found_self",
    "sketch.hint_reveal",
    "sketch.react",
    "sketch.round_clear",
    "sketch.warm",
    "sketch.word_pick",
    "stream.start",
    "stream.stop",
    "stream.watch_start",
    "stream.watch_stop",
    "trivia.correct",
    "trivia.leaderboard",
    "trivia.lock",
    "trivia.question",
    "trivia.streak",
    "trivia.wrong",
    "ui.activity_invite",
    "ui.error",
    "voice.deafen",
    "voice.disconnected",
    "voice.join_other",
    "voice.join_self",
    "voice.leave_other",
    "voice.leave_self",
    "voice.moved",
    "voice.mute",
    "voice.ptt_off",
    "voice.ptt_on",
    "voice.undeafen",
    "voice.unmute",
    "voice.whisper",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModError {
    ArchiveSize,
    ZipInvalid,
    ZipUnsupported,
    EntryCount,
    PathInvalid,
    Symlink,
    NestedArchive,
    DuplicateEntry,
    Ratio,
    UnpackedSize,
    ManifestMissing,
    ManifestInvalid,
    ClassUnknown,
    PermissionUnknown,
    PermissionForbidden,
    FileUnlisted,
    FileMissing,
    HashMismatch,
    FileSize,
    TypeForbidden,
    SoundUnknown,
    AudioFormat,
    AudioDuration,
    ImageFormat,
    TextEncoding,
    CssImport,
    CssUrl,
    CssScript,
    CssForbidden,
    CssSensitive,
    CssProtected,
    CssAtRule,
    CssSyntax,
}

impl ModError {
    pub fn code(self) -> &'static str {
        match self {
            Self::ArchiveSize => "archive-size",
            Self::ZipInvalid => "zip-invalid",
            Self::ZipUnsupported => "zip-unsupported",
            Self::EntryCount => "entry-count",
            Self::PathInvalid => "path-invalid",
            Self::Symlink => "symlink",
            Self::NestedArchive => "nested-archive",
            Self::DuplicateEntry => "duplicate-entry",
            Self::Ratio => "ratio",
            Self::UnpackedSize => "unpacked-size",
            Self::ManifestMissing => "manifest-missing",
            Self::ManifestInvalid => "manifest-invalid",
            Self::ClassUnknown => "class-unknown",
            Self::PermissionUnknown => "permission-unknown",
            Self::PermissionForbidden => "permission-forbidden",
            Self::FileUnlisted => "file-unlisted",
            Self::FileMissing => "file-missing",
            Self::HashMismatch => "hash-mismatch",
            Self::FileSize => "file-size",
            Self::TypeForbidden => "type-forbidden",
            Self::SoundUnknown => "sound-unknown",
            Self::AudioFormat => "audio-format",
            Self::AudioDuration => "audio-duration",
            Self::ImageFormat => "image-format",
            Self::TextEncoding => "text-encoding",
            Self::CssImport => "css-import",
            Self::CssUrl => "css-url",
            Self::CssScript => "css-script",
            Self::CssForbidden => "css-forbidden",
            Self::CssSensitive => "css-sensitive",
            Self::CssProtected => "css-protected",
            Self::CssAtRule => "css-at-rule",
            Self::CssSyntax => "css-syntax",
        }
    }

    fn from_css(kind: &str) -> Self {
        match kind {
            "import" => Self::CssImport,
            "network-url" | "unsafe-url" | "font-face" => Self::CssUrl,
            "script-scheme" => Self::CssScript,
            "expression" | "behavior" | "binding" => Self::CssForbidden,
            "sensitive-selector" => Self::CssSensitive,
            "protected" => Self::CssProtected,
            "at-rule" => Self::CssAtRule,
            "budget" => Self::FileSize,
            _ => Self::CssSyntax,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    pub error: ModError,
    pub detail: String,
}

impl Refusal {
    pub fn new(error: ModError, detail: impl Into<String>) -> Self {
        Self {
            error,
            detail: detail.into(),
        }
    }
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{} ({})", self.error.code(), self.detail)
    }
}

impl std::error::Error for Refusal {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManifestFile {
    pub path: String,
    pub sha256: String,
    pub size: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manifest {
    pub id: String,
    pub name: String,
    pub version: String,
    pub author: String,
    pub description: String,
    pub class: String,
    pub permissions: Vec<String>,
    pub files: Vec<ManifestFile>,
    pub sounds: BTreeMap<String, String>,
    pub styles: Vec<String>,
    pub preview: Option<String>,
    pub main: Option<String>,
}

#[derive(Debug, Clone)]
pub struct VerifiedSound {
    pub id: String,
    pub path: String,
    pub probe: AudioProbe,
}

#[derive(Debug, Clone)]
pub struct VerifiedMod {
    pub manifest: Manifest,
    pub sha256: String,
    pub bytes: usize,
    pub unpacked: u64,
    pub sounds: Vec<VerifiedSound>,
    pub styles: Vec<String>,
    pub preview: Option<(String, &'static str)>,
}

fn invalid(detail: impl Into<String>) -> Refusal {
    Refusal::new(ModError::ManifestInvalid, detail)
}

pub fn extension_of(path: &str) -> String {
    let name = path.rsplit('/').next().unwrap_or(path);
    match name.rfind('.') {
        Some(dot) if dot > 0 => name[dot + 1..].to_lowercase(),
        _ => String::new(),
    }
}

const NESTED_EXTENSIONS: [&str; 14] = [
    "zip", "rcordmod", "jar", "7z", "rar", "gz", "tgz", "tar", "bz2", "xz", "zst", "cab", "apk",
    "war",
];

pub(crate) fn is_nested_extension(path: &str) -> bool {
    NESTED_EXTENSIONS.contains(&extension_of(path).as_str())
}

pub fn looks_like_archive(bytes: &[u8]) -> bool {
    let prefixes: [&[u8]; 10] = [
        &[0x50, 0x4b, 0x03, 0x04],
        &[0x50, 0x4b, 0x05, 0x06],
        &[0x50, 0x4b, 0x07, 0x08],
        &[0x37, 0x7a, 0xbc, 0xaf, 0x27, 0x1c],
        &[0x52, 0x61, 0x72, 0x21],
        &[0x1f, 0x8b],
        &[0x42, 0x5a, 0x68],
        &[0xfd, 0x37, 0x7a, 0x58, 0x5a, 0x00],
        &[0x28, 0xb5, 0x2f, 0xfd],
        &[0x4d, 0x53, 0x43, 0x46],
    ];
    prefixes.iter().any(|prefix| bytes.starts_with(prefix))
        || bytes.get(257..262) == Some(b"ustar".as_slice())
}

pub fn path_issue(path: &str) -> bool {
    if path.is_empty() || path.len() > PATH_MAX_BYTES {
        return true;
    }
    if !path
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'/' | b'-'))
    {
        return true;
    }
    let segments: Vec<&str> = path.split('/').collect();
    if segments.len() > PATH_DEPTH_MAX {
        return true;
    }
    segments.iter().any(|segment| {
        segment.is_empty() || *segment == "." || *segment == ".." || segment.starts_with('.')
    })
}

fn js_space(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\u{b}' | '\u{c}' | '\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200a}'
                | '\u{2028}'
                | '\u{2029}'
                | '\u{202f}'
                | '\u{205f}'
                | '\u{3000}'
                | '\u{feff}'
    )
}

fn clean_text(value: Option<&Value>, max: usize, required: bool) -> Result<String, Refusal> {
    let text = match value {
        Some(Value::String(text)) => text,
        None if !required => return Ok(String::new()),
        _ => return Err(invalid("texte attendu")),
    };
    let trimmed = text.trim_matches(js_space);
    let bad = trimmed.chars().any(|c| {
        (c as u32) <= 0x1f
            || c == '\u{7f}'
            || c == '<'
            || c == '>'
            || matches!(c, '\u{61c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
    });
    if bad || trimmed.chars().count() > max || (required && trimmed.is_empty()) {
        return Err(invalid("texte invalide"));
    }
    Ok(trimmed.to_owned())
}

fn valid_id(id: &str) -> bool {
    if id.len() < 3 || id.len() > NAME_MAX {
        return false;
    }
    let bytes = id.as_bytes();
    let alnum = |byte: u8| byte.is_ascii_lowercase() || byte.is_ascii_digit();
    if !alnum(bytes[0]) || !alnum(bytes[bytes.len() - 1]) {
        return false;
    }
    let mut previous_separator = false;
    for byte in bytes {
        if alnum(*byte) {
            previous_separator = false;
        } else if matches!(byte, b'.' | b'-') {
            if previous_separator {
                return false;
            }
            previous_separator = true;
        } else {
            return false;
        }
    }
    true
}

fn valid_version(version: &str) -> bool {
    let parts: Vec<&str> = version.split('.').collect();
    parts.len() == 3
        && parts.iter().all(|part| {
            !part.is_empty() && part.len() <= 4 && part.bytes().all(|byte| byte.is_ascii_digit())
        })
}

const MANIFEST_KEYS: [&str; 13] = [
    "format",
    "id",
    "name",
    "version",
    "author",
    "description",
    "class",
    "permissions",
    "files",
    "sounds",
    "styles",
    "preview",
    "main",
];

fn too_deep(value: &Value, depth: usize) -> bool {
    match value {
        Value::Array(items) => {
            depth > JSON_DEPTH_MAX || items.iter().any(|item| too_deep(item, depth + 1))
        }
        Value::Object(map) => {
            depth > JSON_DEPTH_MAX || map.values().any(|item| too_deep(item, depth + 1))
        }
        _ => false,
    }
}

pub fn parse_manifest(text: &str) -> Result<Manifest, Refusal> {
    let raw: Value = serde_json::from_str(text).map_err(|_| invalid("JSON illisible"))?;
    if too_deep(&raw, 0) {
        return Err(invalid("JSON illisible"));
    }
    let record = raw.as_object().ok_or_else(|| invalid("objet attendu"))?;
    if let Some(key) = record
        .keys()
        .find(|key| !MANIFEST_KEYS.contains(&key.as_str()))
    {
        return Err(invalid(format!(
            "clé inconnue {}",
            key.chars().take(32).collect::<String>()
        )));
    }
    if record.get("format").and_then(Value::as_f64) != Some(MOD_FORMAT) {
        return Err(invalid("format"));
    }
    let id = match record.get("id") {
        Some(Value::String(id)) if valid_id(id) => id.clone(),
        _ => return Err(invalid("identifiant")),
    };
    let version = match record.get("version") {
        Some(Value::String(version)) if valid_version(version) => version.clone(),
        _ => return Err(invalid("version")),
    };
    let name = clean_text(record.get("name"), NAME_MAX, true)?;
    let author = clean_text(record.get("author"), NAME_MAX, true)?;
    let description = clean_text(record.get("description"), DESCRIPTION_MAX, false)?;
    let class = match record.get("class") {
        Some(Value::String(class)) => class.clone(),
        _ => return Err(invalid("classe")),
    };
    if !MOD_CLASSES.contains(&class.as_str()) {
        return Err(Refusal::new(
            ModError::ClassUnknown,
            class.chars().take(32).collect::<String>(),
        ));
    }
    let permissions: Vec<String> = match record.get("permissions") {
        Some(Value::Array(items)) if items.len() <= PERMISSIONS_MAX => items
            .iter()
            .map(|item| item.as_str().map(str::to_owned))
            .collect::<Option<Vec<String>>>()
            .ok_or_else(|| invalid("permissions"))?,
        _ => return Err(invalid("permissions")),
    };
    for (index, permission) in permissions.iter().enumerate() {
        if permissions[..index].contains(permission) {
            return Err(invalid("permission en double"));
        }
    }
    if let Some(unknown) = permissions
        .iter()
        .find(|permission| !KNOWN_PERMISSIONS.contains(&permission.as_str()))
    {
        return Err(Refusal::new(
            ModError::PermissionUnknown,
            unknown.chars().take(32).collect::<String>(),
        ));
    }
    if class != "plugin" && !permissions.is_empty() {
        return Err(Refusal::new(
            ModError::PermissionForbidden,
            permissions[0].clone(),
        ));
    }
    let files = match record.get("files") {
        Some(Value::Array(files)) if !files.is_empty() && files.len() < ENTRIES_MAX => files,
        _ => return Err(invalid("liste des fichiers")),
    };
    let mut listed: Vec<ManifestFile> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    for file in files {
        let entry = file.as_object().ok_or_else(|| invalid("fichier"))?;
        if entry
            .keys()
            .any(|key| key != "path" && key != "sha256" && key != "size")
        {
            return Err(invalid("clé de fichier inconnue"));
        }
        let path = match entry.get("path") {
            Some(Value::String(path))
                if !path_issue(path) && path.to_lowercase() != "manifest.json" =>
            {
                path.clone()
            }
            Some(Value::String(path)) => {
                return Err(Refusal::new(
                    ModError::PathInvalid,
                    path.chars().take(PATH_MAX_BYTES).collect::<String>(),
                ))
            }
            _ => return Err(Refusal::new(ModError::PathInvalid, "chemin")),
        };
        let sha = match entry.get("sha256") {
            Some(Value::String(sha))
                if sha.len() == 64
                    && sha
                        .bytes()
                        .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)) =>
            {
                sha.clone()
            }
            _ => return Err(invalid("empreinte")),
        };
        let size = match entry.get("size").and_then(Value::as_f64) {
            Some(size)
                if size.fract() == 0.0 && size >= 0.0 && size <= UNPACKED_MAX_BYTES as f64 =>
            {
                size as u64
            }
            _ => return Err(invalid("taille")),
        };
        let key = path.to_lowercase();
        if seen.contains(&key) {
            return Err(invalid("fichier en double"));
        }
        seen.push(key);
        listed.push(ManifestFile {
            path,
            sha256: sha,
            size,
        });
    }
    let mut sounds = BTreeMap::new();
    match record.get("sounds") {
        None => {}
        Some(Value::Object(map)) => {
            for (sound, path) in map {
                let Some(path) = path.as_str() else {
                    return Err(invalid("chemin de son"));
                };
                sounds.insert(sound.clone(), path.to_owned());
            }
        }
        Some(_) => return Err(invalid("sons")),
    }
    let styles: Vec<String> = match record.get("styles") {
        None => Vec::new(),
        Some(Value::Array(items)) if items.len() <= STYLES_MAX => items
            .iter()
            .map(|item| item.as_str().map(str::to_owned))
            .collect::<Option<Vec<String>>>()
            .ok_or_else(|| invalid("feuilles de style"))?,
        Some(_) => return Err(invalid("feuilles de style")),
    };
    for (index, style) in styles.iter().enumerate() {
        if styles[..index].contains(style) {
            return Err(invalid("feuille de style en double"));
        }
    }
    let optional = |key: &str| -> Result<Option<String>, Refusal> {
        match record.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::String(value)) => Ok(Some(value.clone())),
            Some(_) => Err(invalid("aperçu ou script")),
        }
    };
    let preview = optional("preview")?;
    let main = optional("main")?;
    match class.as_str() {
        "theme" if styles.is_empty() || !sounds.is_empty() || main.is_some() => {
            return Err(invalid(
                "un thème déclare des feuilles de style et rien d'autre",
            ))
        }
        "soundpack"
            if sounds.is_empty() || !styles.is_empty() || preview.is_some() || main.is_some() =>
        {
            return Err(invalid("un pack de sons déclare des sons et rien d'autre"))
        }
        "plugin" if main.is_none() || preview.is_some() => {
            return Err(invalid("un plugin déclare son script principal"))
        }
        "plugin"
            if !sounds.is_empty()
                && !permissions.iter().any(|entry| entry == "sounds:override") =>
        {
            return Err(invalid(
                "des sons embarqués demandent la permission sounds:override",
            ))
        }
        "plugin" if !styles.is_empty() && !permissions.iter().any(|entry| entry == "theme:css") => {
            return Err(invalid(
                "des feuilles de style demandent la permission theme:css",
            ))
        }
        _ => {}
    }
    let mut used: Vec<&String> = sounds.values().chain(styles.iter()).collect();
    used.extend(preview.iter());
    used.extend(main.iter());
    for path in &used {
        if !listed.iter().any(|file| &file.path == *path) {
            return Err(invalid(format!("fichier non déclaré {path}")));
        }
    }
    for file in &listed {
        if !used.contains(&&file.path) {
            return Err(invalid(format!("fichier inutilisé {}", file.path)));
        }
    }
    Ok(Manifest {
        id,
        name,
        version,
        author,
        description,
        class,
        permissions,
        files: listed,
        sounds,
        styles,
        preview,
        main,
    })
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn utf8(bytes: &[u8]) -> Result<String, Refusal> {
    let text = std::str::from_utf8(bytes)
        .map_err(|_| Refusal::new(ModError::TextEncoding, "texte non UTF-8"))?;
    Ok(text.strip_prefix('\u{feff}').unwrap_or(text).to_owned())
}

pub fn sniff_image(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]) {
        return Some("image/png");
    }
    if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        return Some("image/jpeg");
    }
    if bytes.get(0..4) == Some(b"RIFF".as_slice()) && bytes.get(8..12) == Some(b"WEBP".as_slice()) {
        return Some("image/webp");
    }
    None
}

pub fn sound_limits(ids: &[String]) -> (usize, f64) {
    if !ids.is_empty() && ids.iter().all(|id| id == RING_SOUND_ID) {
        (RING_MAX_BYTES, RING_MAX_SECONDS)
    } else {
        (SOUND_MAX_BYTES, SOUND_MAX_SECONDS)
    }
}

pub fn check_sound(bytes: &[u8], ids: &[String], label: &str) -> Result<AudioProbe, Refusal> {
    let (max_bytes, max_seconds) = sound_limits(ids);
    if looks_like_archive(bytes) {
        return Err(Refusal::new(ModError::NestedArchive, label));
    }
    if bytes.len() > max_bytes {
        return Err(Refusal::new(ModError::FileSize, label));
    }
    let probe = probe_audio(bytes)?;
    if probe.duration.is_nan() || probe.duration <= 0.0 || !probe.duration.is_finite() {
        return Err(Refusal::new(ModError::AudioFormat, label));
    }
    if probe.duration > max_seconds {
        return Err(Refusal::new(ModError::AudioDuration, label));
    }
    Ok(probe)
}

pub fn read_member(bytes: &[u8], path: &str) -> Result<Vec<u8>, Refusal> {
    let entries = zip::read_entries(bytes)?;
    let entry = entries
        .iter()
        .find(|entry| !entry.directory && entry.name == path)
        .ok_or_else(|| {
            Refusal::new(
                ModError::FileMissing,
                path.chars().take(PATH_MAX_BYTES).collect::<String>(),
            )
        })?;
    zip::content_of(bytes, entry)
}

pub fn verify_archive(bytes: &[u8]) -> Result<VerifiedMod, Refusal> {
    let entries = zip::read_entries(bytes)?;
    let files: Vec<&zip::Entry> = entries.iter().filter(|entry| !entry.directory).collect();
    let manifest_entry = files
        .iter()
        .find(|entry| entry.name == "manifest.json")
        .ok_or_else(|| Refusal::new(ModError::ManifestMissing, "manifest.json"))?;
    if manifest_entry.size as usize > MANIFEST_MAX_BYTES {
        return Err(Refusal::new(ModError::FileSize, "manifest.json"));
    }
    let manifest = parse_manifest(&utf8(&zip::content_of(bytes, manifest_entry)?)?)?;
    for entry in &files {
        if entry.name != "manifest.json"
            && !manifest.files.iter().any(|file| file.path == entry.name)
        {
            return Err(Refusal::new(ModError::FileUnlisted, entry.name.clone()));
        }
    }
    let mut contents: Vec<(String, Vec<u8>)> = Vec::new();
    for file in &manifest.files {
        let entry = files
            .iter()
            .find(|entry| entry.name == file.path)
            .ok_or_else(|| Refusal::new(ModError::FileMissing, file.path.clone()))?;
        let data = zip::content_of(bytes, entry)?;
        if data.len() as u64 != file.size || sha256_hex(&data) != file.sha256 {
            return Err(Refusal::new(ModError::HashMismatch, file.path.clone()));
        }
        contents.push((file.path.clone(), data));
    }
    for (path, data) in &contents {
        if looks_like_archive(data) {
            return Err(Refusal::new(ModError::NestedArchive, path.clone()));
        }
    }
    let content = |path: &str| -> &[u8] {
        contents
            .iter()
            .find(|(candidate, _)| candidate == path)
            .map(|(_, data)| data.as_slice())
            .unwrap_or(&[])
    };
    let mut sound_paths: Vec<(String, Vec<String>)> = Vec::new();
    for (sound, path) in &manifest.sounds {
        if !SOUND_IDS.contains(&sound.as_str()) {
            return Err(Refusal::new(
                ModError::SoundUnknown,
                sound.chars().take(64).collect::<String>(),
            ));
        }
        match sound_paths
            .iter_mut()
            .find(|(candidate, _)| candidate == path)
        {
            Some((_, ids)) => ids.push(sound.clone()),
            None => sound_paths.push((path.clone(), vec![sound.clone()])),
        }
    }
    let mut probes: Vec<(String, AudioProbe)> = Vec::new();
    for (path, ids) in &sound_paths {
        if !SOUND_EXTENSIONS.contains(&extension_of(path).as_str()) {
            return Err(Refusal::new(ModError::TypeForbidden, path.clone()));
        }
        probes.push((path.clone(), check_sound(content(path), ids, path)?));
    }
    let sounds: Vec<VerifiedSound> = manifest
        .sounds
        .iter()
        .filter_map(|(sound, path)| {
            probes
                .iter()
                .find(|(candidate, _)| candidate == path)
                .map(|(_, probe)| VerifiedSound {
                    id: sound.clone(),
                    path: path.clone(),
                    probe: *probe,
                })
        })
        .collect();
    for path in &manifest.styles {
        if extension_of(path) != "css" {
            return Err(Refusal::new(ModError::TypeForbidden, path.clone()));
        }
        let data = content(path);
        if data.len() > CODE_MAX_BYTES {
            return Err(Refusal::new(ModError::FileSize, path.clone()));
        }
        if let Some(kind) = css_issue(&utf8(data)?) {
            return Err(Refusal::new(ModError::from_css(kind), path.clone()));
        }
    }
    let mut preview = None;
    if let Some(path) = &manifest.preview {
        if !PREVIEW_EXTENSIONS.contains(&extension_of(path).as_str()) {
            return Err(Refusal::new(ModError::TypeForbidden, path.clone()));
        }
        let data = content(path);
        if data.len() > PREVIEW_MAX_BYTES {
            return Err(Refusal::new(ModError::FileSize, path.clone()));
        }
        let kind =
            sniff_image(data).ok_or_else(|| Refusal::new(ModError::ImageFormat, path.clone()))?;
        preview = Some((path.clone(), kind));
    }
    if let Some(path) = &manifest.main {
        if extension_of(path) != "js" {
            return Err(Refusal::new(ModError::TypeForbidden, path.clone()));
        }
        let data = content(path);
        if data.len() > CODE_MAX_BYTES {
            return Err(Refusal::new(ModError::FileSize, path.clone()));
        }
        utf8(data)?;
    }
    let unpacked = files.iter().map(|entry| u64::from(entry.size)).sum();
    Ok(VerifiedMod {
        styles: manifest.styles.clone(),
        manifest,
        sha256: sha256_hex(bytes),
        bytes: bytes.len(),
        unpacked,
        sounds,
        preview,
    })
}

#[cfg(test)]
mod tests;
