use crate::api::profile_media;
use crate::config::Config;
use crate::gateway::dispatcher::GatewayEvent;
use crate::state::AppState;
use crate::storage::local_fs;
use anyhow::Context;
use rcord_db::repos::retention::ExpiredMessages;
use rcord_db::repos::{
    attachments, channels, devices, dms, emojis, erasing, guild_events, instance, link_previews,
    public_web, reminders, retention, sessions, sounds, summaries, throttle, voice_places,
};
use rcord_db::Db;
use rcord_proto::admin::{BackupReport, PurgeReport};
use rcord_proto::ids::UserId;
use rcord_proto::moderation::{
    DmMessageDeleteBulkEvent, MessageDeleteBulkEvent, MESSAGE_DELETE_BULK,
};
use rcord_proto::reminder::FIRED_REMINDER_KEEP_SECS;
use rcord_proto::rest::CHANNEL_SLOWMODE_MAX_SECS;
use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;
use std::fs::File;
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use time::{OffsetDateTime, UtcOffset};
use tracing::{info, warn};

pub const BACKUP_DIR: &str = "backups";
pub const AVATAR_DIR: &str = "avatars";
pub const SOUND_DIR: &str = "sounds";
pub const EMOJI_DIR: &str = "emojis";
pub const MARKETPLACE_DIR: &str = "marketplace";
pub const EMBED_THUMB_DIR: &str = "embed_thumbs";
pub const EMBED_RETENTION_SECS: i64 = 7 * 86_400;
pub const AVATAR_ROUTE: &str = "/api/v1/avatars/";
pub const DATABASE_FILE: &str = "rcord.db";
pub const ARCHIVE_FILE: &str = "files.tar";
pub const MANIFEST_FILE: &str = "manifest.json";
pub const UPLOAD_SUFFIX: &str = "_upload";
pub const STRAY_MIN_AGE: Duration = Duration::from_secs(3_600);
const PURGE_INTERVAL: Duration = Duration::from_secs(1_800);
const ERASING_PAUSE: Duration = Duration::from_secs(5);
const ERASING_TRIES: u32 = 5;
pub const EXPIRED_EVENT_MAX_IDS: usize = 500;
const BLOCK: usize = 512;
const ATTACHMENT_PREFIX: &str = "attachments/";
const AVATAR_PREFIX: &str = "avatars/";
const SOUND_PREFIX: &str = "sounds/";
const EMOJI_PREFIX: &str = "emojis/";
const MARKETPLACE_PREFIX: &str = "marketplace/";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    pub created_at: i64,
    pub schema_version: i64,
    pub files: u64,
    pub database_bytes: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Sweep {
    pub report: PurgeReport,
    pub expired: ExpiredMessages,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RestoreReport {
    pub database: PathBuf,
    pub files: u64,
    pub schema_version: i64,
    pub public_rooms_closed: u64,
    pub external_ai_to_confirm: bool,
    pub adult_summaries_closed: bool,
    pub site_accesses_closed: u64,
    pub personal_apps_removed: u64,
}

pub fn avatar_dir(config: &Config) -> PathBuf {
    config.data_dir.join(AVATAR_DIR)
}

pub fn sound_dir(config: &Config) -> PathBuf {
    config.data_dir.join(SOUND_DIR)
}

pub fn emoji_dir(config: &Config) -> PathBuf {
    config.data_dir.join(EMOJI_DIR)
}

pub fn marketplace_dir(config: &Config) -> PathBuf {
    config.data_dir.join(MARKETPLACE_DIR)
}

pub fn embed_thumb_dir(config: &Config) -> PathBuf {
    config.data_dir.join(EMBED_THUMB_DIR)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileDirs {
    pub attachments: PathBuf,
    pub avatars: PathBuf,
    pub sounds: PathBuf,
    pub emojis: PathBuf,
    pub marketplace: PathBuf,
}

impl FileDirs {
    pub fn of(config: &Config) -> Self {
        Self {
            attachments: config.attachment_dir.clone(),
            avatars: avatar_dir(config),
            sounds: sound_dir(config),
            emojis: emoji_dir(config),
            marketplace: marketplace_dir(config),
        }
    }

    fn entries(&self) -> [(&'static str, &Path); 5] {
        [
            (ATTACHMENT_PREFIX, &self.attachments),
            (AVATAR_PREFIX, &self.avatars),
            (SOUND_PREFIX, &self.sounds),
            (EMOJI_PREFIX, &self.emojis),
            (MARKETPLACE_PREFIX, &self.marketplace),
        ]
    }
}

pub fn backup_root(config: &Config) -> PathBuf {
    config.data_dir.join(BACKUP_DIR)
}

pub const BACKUPS_KEPT: usize = 7;

pub async fn prune_backups(root: &Path, kept: usize) -> anyhow::Result<usize> {
    let mut entries = match tokio::fs::read_dir(root).await {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(0),
        Err(error) => return Err(error.into()),
    };
    let mut backups: Vec<(String, PathBuf)> = Vec::new();
    while let Some(entry) = entries.next_entry().await? {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with("rcord-") && entry.file_type().await?.is_dir() {
            backups.push((name, entry.path()));
        }
    }
    backups.sort();
    let surplus = backups.len().saturating_sub(kept.max(1));
    for (_, path) in backups.iter().take(surplus) {
        tokio::fs::remove_dir_all(path).await?;
    }
    Ok(surplus)
}

fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs() as i64)
        .unwrap_or_default()
}

fn backup_stamp(at: OffsetDateTime) -> String {
    let at = at.to_offset(UtcOffset::UTC);
    format!(
        "{:04}{:02}{:02}-{:02}{:02}{:02}{:03}",
        at.year(),
        u8::from(at.month()),
        at.day(),
        at.hour(),
        at.minute(),
        at.second(),
        at.millisecond()
    )
}

fn octal(field: &mut [u8], value: u64) {
    let digits = field.len() - 1;
    let text = format!("{value:0digits$o}");
    let bytes = text.as_bytes();
    let start = bytes.len().saturating_sub(digits);
    field[..digits].copy_from_slice(&bytes[start..]);
    field[digits] = 0;
}

fn header(name: &str, size: u64, mtime: u64) -> anyhow::Result<[u8; BLOCK]> {
    anyhow::ensure!(name.len() < 100, "archive entry name too long: {name}");
    let mut block = [0u8; BLOCK];
    block[..name.len()].copy_from_slice(name.as_bytes());
    octal(&mut block[100..108], 0o644);
    octal(&mut block[108..116], 0);
    octal(&mut block[116..124], 0);
    octal(&mut block[124..136], size);
    octal(&mut block[136..148], mtime);
    block[148..156].fill(b' ');
    block[156] = b'0';
    block[257..263].copy_from_slice(b"ustar\0");
    block[263..265].copy_from_slice(b"00");
    let checksum: u64 = block.iter().map(|byte| u64::from(*byte)).sum();
    let text = format!("{checksum:06o}");
    block[148..154].copy_from_slice(text.as_bytes());
    block[154] = 0;
    block[155] = b' ';
    Ok(block)
}

fn parse_octal(field: &[u8]) -> anyhow::Result<u64> {
    let text: String = field
        .iter()
        .take_while(|byte| **byte != 0)
        .map(|byte| char::from(*byte))
        .collect();
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Ok(0);
    }
    u64::from_str_radix(trimmed, 8).context("invalid octal field in archive")
}

fn listed_files(directory: &Path) -> Vec<(String, PathBuf, u64, u64)> {
    let Ok(entries) = std::fs::read_dir(directory) else {
        return Vec::new();
    };
    let mut listed: Vec<(String, PathBuf, u64, u64)> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let name = entry.file_name().to_str()?.to_string();
            let metadata = entry.metadata().ok()?;
            let plain = local_fs::is_plain_name(&name) && !name.ends_with(UPLOAD_SUFFIX);
            let mtime = metadata
                .modified()
                .ok()
                .and_then(|modified| modified.duration_since(UNIX_EPOCH).ok())
                .map(|elapsed| elapsed.as_secs())
                .unwrap_or_default();
            (metadata.is_file() && plain).then(|| (name, entry.path(), metadata.len(), mtime))
        })
        .collect();
    listed.sort_by(|left, right| left.0.cmp(&right.0));
    listed
}

pub fn write_archive(target: &Path, dirs: &FileDirs) -> anyhow::Result<u64> {
    let mut out = BufWriter::new(
        File::create(target).with_context(|| format!("cannot create {}", target.display()))?,
    );
    let mut files = 0u64;
    for (prefix, directory) in dirs.entries() {
        for (name, path, size, mtime) in listed_files(directory) {
            let mut source = match File::open(&path) {
                Ok(source) => source,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
                Err(error) => return Err(error.into()),
            };
            out.write_all(&header(&format!("{prefix}{name}"), size, mtime)?)?;
            let copied = std::io::copy(&mut (&mut source).take(size), &mut out)?;
            anyhow::ensure!(
                copied == size,
                "{} changed while being archived",
                path.display()
            );
            let padding = (BLOCK - (size as usize % BLOCK)) % BLOCK;
            out.write_all(&vec![0u8; padding])?;
            files += 1;
        }
    }
    out.write_all(&[0u8; BLOCK * 2])?;
    out.flush()?;
    Ok(files)
}

pub fn extract_archive(source: &Path, dirs: &FileDirs) -> anyhow::Result<u64> {
    let mut input = BufReader::new(
        File::open(source).with_context(|| format!("cannot open {}", source.display()))?,
    );
    for (_, directory) in dirs.entries() {
        std::fs::create_dir_all(directory)?;
    }
    let mut files = 0u64;
    let mut block = [0u8; BLOCK];
    loop {
        input
            .read_exact(&mut block)
            .context("truncated archive header")?;
        if block.iter().all(|byte| *byte == 0) {
            break;
        }
        let name: String = block[..100]
            .iter()
            .take_while(|byte| **byte != 0)
            .map(|byte| char::from(*byte))
            .collect();
        let size = parse_octal(&block[124..136])?;
        anyhow::ensure!(
            matches!(block[156], b'0' | 0),
            "unsupported archive entry {name}"
        );
        let Some((directory, file)) = dirs.entries().into_iter().find_map(|(prefix, directory)| {
            name.strip_prefix(prefix).map(|file| (directory, file))
        }) else {
            anyhow::bail!("unexpected archive entry {name}");
        };
        anyhow::ensure!(local_fs::is_plain_name(file), "unsafe archive entry {name}");
        let mut out = BufWriter::new(File::create(directory.join(file))?);
        let copied = std::io::copy(&mut (&mut input).take(size), &mut out)?;
        anyhow::ensure!(copied == size, "truncated archive entry {name}");
        out.flush()?;
        let padding = (BLOCK - (size as usize % BLOCK)) % BLOCK;
        let mut skipped = vec![0u8; padding];
        input.read_exact(&mut skipped)?;
        files += 1;
    }
    Ok(files)
}

pub async fn backup(pool: &SqlitePool, config: &Config) -> anyhow::Result<BackupReport> {
    Db::database_path(&config.database_url)?
        .context("backups need a DATABASE_URL that points to a file")?;
    let created_at = now_secs();
    let stamp = backup_stamp(OffsetDateTime::now_utc());
    let directory = backup_root(config).join(format!("rcord-{stamp}"));
    tokio::fs::create_dir_all(&directory)
        .await
        .with_context(|| format!("cannot create {}", directory.display()))?;
    let database = directory.join(DATABASE_FILE);
    instance::snapshot_into(pool, &database)
        .await
        .context("database snapshot")?;
    let database_bytes = tokio::fs::metadata(&database).await?.len();
    let archive = directory.join(ARCHIVE_FILE);
    let dirs = FileDirs::of(config);
    let target = archive.clone();
    let files = tokio::task::spawn_blocking(move || write_archive(&target, &dirs)).await??;
    let archive_bytes = tokio::fs::metadata(&archive).await?.len();
    let manifest = Manifest {
        created_at,
        schema_version: rcord_db::pool::latest_migration(),
        files,
        database_bytes,
    };
    tokio::fs::write(
        directory.join(MANIFEST_FILE),
        serde_json::to_vec_pretty(&manifest)?,
    )
    .await?;
    info!(directory = %directory.display(), files, "backup written");
    let pruned = prune_backups(&backup_root(config), BACKUPS_KEPT).await?;
    if pruned > 0 {
        info!(pruned, kept = BACKUPS_KEPT, "older backups removed");
    }
    Ok(BackupReport {
        directory: directory.to_string_lossy().into_owned(),
        database_bytes,
        files,
        archive_bytes,
        created_at,
    })
}

pub async fn restore(config: &Config, source: &Path) -> anyhow::Result<RestoreReport> {
    let manifest: Manifest = serde_json::from_slice(
        &tokio::fs::read(source.join(MANIFEST_FILE))
            .await
            .with_context(|| format!("{} is not an rcord backup", source.display()))?,
    )
    .context("unreadable backup manifest")?;
    let latest = rcord_db::pool::latest_migration();
    anyhow::ensure!(
        manifest.schema_version <= latest,
        "the backup uses schema {} but this build only knows {latest}",
        manifest.schema_version
    );
    let database = Db::database_path(&config.database_url)?
        .context("restoring needs a DATABASE_URL that points to a file")?;
    if let Some(parent) = database.parent().filter(|p| !p.as_os_str().is_empty()) {
        tokio::fs::create_dir_all(parent).await?;
    }
    for suffix in ["-wal", "-shm"] {
        let mut sidecar = database.as_os_str().to_owned();
        sidecar.push(suffix);
        match tokio::fs::remove_file(PathBuf::from(sidecar)).await {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
    }
    tokio::fs::copy(source.join(DATABASE_FILE), &database)
        .await
        .with_context(|| format!("cannot write {}", database.display()))?;
    voice_places::forget_in(&database)
        .await
        .context("the voice places of the backup cannot be cleared")?;
    let public_rooms_closed = public_web::close_in(&database)
        .await
        .context("the public web channels of the backup cannot be closed")?;
    let external_ai_to_confirm = instance::forget_external_ai_in(&database)
        .await
        .context("the external AI agreement of the backup cannot be cleared")?;
    let adult_summaries_closed = summaries::close_adult_rooms_in(&database)
        .await
        .context("the 18+ rooms of the backup cannot be kept out of the summaries")?;
    let site_accesses_closed = rcord_db::repos::oauth::forget_all_in(&database)
        .await
        .context("the accesses given to other sites cannot be erased from the backup")?;
    let personal_apps_removed = rcord_db::repos::user_apps::forget_all_in(&database)
        .await
        .context("the personal applications of the backup cannot be removed")?;
    let archive = source.join(ARCHIVE_FILE);
    let dirs = FileDirs::of(config);
    let files = tokio::task::spawn_blocking(move || extract_archive(&archive, &dirs)).await??;
    info!(database = %database.display(), files, public_rooms_closed, external_ai_to_confirm, "backup restored");
    Ok(RestoreReport {
        database,
        files,
        schema_version: manifest.schema_version,
        public_rooms_closed,
        external_ai_to_confirm,
        adult_summaries_closed,
        site_accesses_closed,
        personal_apps_removed,
    })
}

fn is_older_than(modified: u64, age: Duration) -> bool {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or_default();
    now.saturating_sub(modified) >= age.as_secs()
}

async fn remove_strays(
    directory: &Path,
    kept: &std::collections::HashSet<String>,
    age: Duration,
) -> u64 {
    let directory = directory.to_path_buf();
    let listed = tokio::task::spawn_blocking(move || listed_files(&directory))
        .await
        .unwrap_or_default();
    let mut removed = 0u64;
    for (name, path, _, mtime) in listed {
        if kept.contains(&name) || !is_older_than(mtime, age) {
            continue;
        }
        match tokio::fs::remove_file(&path).await {
            Ok(()) => removed += 1,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => warn!(%error, file = %path.display(), "stray file could not be removed"),
        }
    }
    removed
}

pub const THROTTLE_KEEP_SECS: i64 = 3_600;
pub const SECURITY_LOG_KEEP_SECS: i64 = 90 * 86_400;

pub fn app_media_names(texts: &[String]) -> std::collections::HashSet<String> {
    let route = crate::api::app_media::APP_MEDIA_ROUTE;
    let mut names = std::collections::HashSet::new();
    for text in texts {
        let mut rest = text.as_str();
        while let Some(at) = rest.find(route) {
            let tail = &rest[at + route.len()..];
            let name: String = tail
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
                .collect();
            if !name.is_empty() {
                names.insert(name);
            }
            rest = tail;
        }
    }
    names
}

pub async fn sweep(pool: &SqlitePool, config: &Config) -> anyhow::Result<Sweep> {
    let now = now_secs();
    rcord_db::repos::qr_logins::revoke_expired(pool, now).await?;
    let expired_sessions = sessions::purge_expired(pool).await?;
    rcord_db::repos::qr_logins::purge(pool, now).await?;
    rcord_db::repos::family::purge(pool, now).await?;
    rcord_db::repos::admission::purge(pool, now).await?;
    rcord_db::repos::vanities::purge(pool, now).await?;
    rcord_db::repos::emails::purge(pool, now).await?;
    rcord_db::repos::passkeys::purge(pool, now).await?;
    rcord_db::repos::oauth::purge(pool, now).await?;
    throttle::purge(pool, now.saturating_sub(THROTTLE_KEEP_SECS)).await?;
    devices::purge(pool, now).await?;
    let settings = instance::settings(pool).await?;
    let expired = match settings.message_retention_days {
        Some(days) => retention::expire_messages_listed(pool, days).await?,
        None => ExpiredMessages::default(),
    };
    let expired_messages = expired.removed;
    let expired_attachments = match settings.attachment_retention_days {
        Some(days) => retention::expire_attachments(pool, days).await?,
        None => 0,
    };
    let expired_audit_entries = match settings.audit_log_retention_days {
        Some(days) => retention::expire_audit_entries(pool, days).await?,
        None => 0,
    };
    let retention = settings.pending_upload_retention_hours.max(1) * 3_600;
    let orphans = attachments::take_orphans(pool, retention).await?;
    let orphan_uploads = local_fs::remove_all(&config.attachment_dir, &orphans).await as u64;
    let stale =
        local_fs::purge_suffixed(&config.attachment_dir, UPLOAD_SUFFIX, STRAY_MIN_AGE).await as u64;
    let referenced = instance::referenced_files(pool).await?;
    let mut stray_files =
        stale + remove_strays(&config.attachment_dir, &referenced, STRAY_MIN_AGE).await;
    let avatars = profile_media::kept_files(&instance::avatar_paths(pool).await?);
    let avatar_directory = avatar_dir(config);
    stray_files +=
        local_fs::purge_suffixed(&avatar_directory, UPLOAD_SUFFIX, STRAY_MIN_AGE).await as u64;
    stray_files += remove_strays(&avatar_directory, &avatars, STRAY_MIN_AGE).await;
    let kept_sounds = sounds::stored_names(pool).await?;
    let sound_directory = sound_dir(config);
    stray_files +=
        local_fs::purge_suffixed(&sound_directory, UPLOAD_SUFFIX, STRAY_MIN_AGE).await as u64;
    stray_files += remove_strays(&sound_directory, &kept_sounds, STRAY_MIN_AGE).await;
    let mut kept_emojis = emojis::kept_files(pool).await?;
    kept_emojis.extend(rcord_db::repos::chat::kept_sticker_files(pool).await?);
    kept_emojis.extend(rcord_db::repos::gif_library::kept_files(pool).await?);
    kept_emojis.extend(rcord_db::repos::decorations::kept_files(pool).await?);
    let emoji_directory = emoji_dir(config);
    stray_files +=
        local_fs::purge_suffixed(&emoji_directory, UPLOAD_SUFFIX, STRAY_MIN_AGE).await as u64;
    stray_files += remove_strays(&emoji_directory, &kept_emojis, STRAY_MIN_AGE).await;
    let slowmode_horizon_ms = now
        .saturating_sub(i64::from(CHANNEL_SLOWMODE_MAX_SECS))
        .saturating_mul(1000);
    channels::purge_slowmode(pool, slowmode_horizon_ms).await?;
    guild_events::purge(pool, now).await?;
    reminders::purge_fired(pool, now.saturating_sub(FIRED_REMINDER_KEEP_SECS)).await?;
    let app_directory = config.data_dir.join(crate::api::app_media::APP_MEDIA_DIR);
    let kept_app_media = app_media_names(
        &rcord_db::repos::message_apps::media_texts(pool, crate::api::app_media::APP_MEDIA_ROUTE)
            .await?,
    );
    stray_files += remove_strays(&app_directory, &kept_app_media, STRAY_MIN_AGE).await;
    rcord_db::repos::lockouts::purge(
        pool,
        now.saturating_sub(rcord_proto::hardening::LOGIN_FAILURE_MEMORY_SECS),
    )
    .await?;
    rcord_db::repos::security_log::purge(pool, now.saturating_sub(SECURITY_LOG_KEEP_SECS)).await?;
    rcord_db::repos::push::purge_dead(pool, now).await?;
    let embed_directory = embed_thumb_dir(config);
    let expired_previews =
        link_previews::take_fetched_before(pool, now.saturating_sub(EMBED_RETENTION_SECS)).await?;
    local_fs::remove_all(&embed_directory, &expired_previews.thumbs).await;
    let kept_thumbs = link_previews::thumb_names(pool).await?;
    stray_files +=
        local_fs::purge_suffixed(&embed_directory, UPLOAD_SUFFIX, STRAY_MIN_AGE).await as u64;
    stray_files += remove_strays(&embed_directory, &kept_thumbs, STRAY_MIN_AGE).await;
    Ok(Sweep {
        report: PurgeReport {
            expired_sessions,
            orphan_uploads,
            stray_files,
            expired_messages,
            expired_attachments,
            expired_audit_entries,
            expired_link_previews: expired_previews.removed,
        },
        expired,
    })
}

pub async fn purge(pool: &SqlitePool, config: &Config) -> anyhow::Result<PurgeReport> {
    Ok(sweep(pool, config).await?.report)
}

pub async fn announce_expired(state: &AppState, expired: &ExpiredMessages) {
    for (guild_id, channel_id, ids) in &expired.channels {
        for chunk in ids.chunks(EXPIRED_EVENT_MAX_IDS) {
            let _ = state.events.send(GatewayEvent::channel(
                *guild_id,
                *channel_id,
                MESSAGE_DELETE_BULK,
                GatewayEvent::payload(&MessageDeleteBulkEvent {
                    ids: chunk.to_vec(),
                    channel_id: *channel_id,
                    guild_id: *guild_id,
                }),
            ));
        }
        crate::summaries::announce_stale(state, *channel_id, ids).await;
    }
    for (dm_id, ids) in &expired.dms {
        let recipients = match dms::recipient_ids(&state.db.pool, *dm_id).await {
            Ok(recipients) => recipients,
            Err(error) => {
                warn!(%error, "expired direct messages could not be announced");
                continue;
            }
        };
        for chunk in ids.chunks(EXPIRED_EVENT_MAX_IDS) {
            let payload = GatewayEvent::payload(&DmMessageDeleteBulkEvent {
                ids: chunk.to_vec(),
                dm_id: *dm_id,
            });
            for event in GatewayEvent::users(&recipients, MESSAGE_DELETE_BULK, &payload) {
                let _ = state.events.send(event);
            }
        }
        crate::api::message_requests::announce_held(state, *dm_id);
    }
}

pub async fn purge_and_announce(state: &AppState) -> anyhow::Result<PurgeReport> {
    let swept = sweep(&state.db.pool, &state.config).await?;
    state.disk.forget();
    announce_expired(state, &swept.expired).await;
    Ok(swept.report)
}

pub async fn erase_set_aside(state: AppState) {
    let _turn = state.erasing.lock().await;
    let mut failures = 0;
    loop {
        match erasing::step(&state.db.pool).await {
            Ok(Some(files)) => {
                failures = 0;
                local_fs::remove_all(&state.config.attachment_dir, &files).await;
            }
            Ok(None) => return,
            Err(error) => {
                failures += 1;
                warn!(%error, failures, "the messages of a deleted room could not all be erased yet");
                if failures == ERASING_TRIES {
                    return;
                }
                tokio::time::sleep(ERASING_PAUSE).await;
            }
        }
    }
}

pub async fn run_periodic(state: AppState) {
    let mut ticker = tokio::time::interval(PURGE_INTERVAL);
    loop {
        ticker.tick().await;
        tokio::spawn(erase_set_aside(state.clone()));
        match crate::health::run_if_due(&state).await {
            Ok(Some(sent)) => info!(recipients = sent.recipients, "weekly health report sent"),
            Ok(None) => {}
            Err(error) => warn!(%error, "health report could not be sent"),
        }
        let outcome = purge_and_announce(&state).await;
        match state.db.shrink_memory().await {
            Ok(connections) => tracing::debug!(connections, "sqlite memory released"),
            Err(error) => warn!(%error, "sqlite memory could not be released"),
        }
        match outcome {
            Ok(report) if report == PurgeReport::default() => {}
            Ok(report) => info!(
                expired_sessions = report.expired_sessions,
                orphan_uploads = report.orphan_uploads,
                stray_files = report.stray_files,
                expired_messages = report.expired_messages,
                expired_attachments = report.expired_attachments,
                expired_audit_entries = report.expired_audit_entries,
                expired_link_previews = report.expired_link_previews,
                "maintenance purge"
            ),
            Err(error) => warn!(%error, "maintenance purge failed"),
        }
    }
}

pub const HOST_PROMOTE_ROUTE: &str = "rcord-cli admin promote";
pub const HOST_DEMOTE_ROUTE: &str = "rcord-cli admin demote";

pub async fn set_instance_admin(
    pool: &SqlitePool,
    username: &str,
    granted: bool,
) -> anyhow::Result<Option<UserId>> {
    let username = username.trim();
    if username.is_empty() {
        return Ok(None);
    }
    let changed = instance::set_admin_by_username(pool, username, granted).await?;
    let route = if granted {
        HOST_PROMOTE_ROUTE
    } else {
        HOST_DEMOTE_ROUTE
    };
    let detail = format!("username={username}");
    rcord_db::repos::security_log::record(
        pool,
        &rcord_db::repos::security_log::NewEntry {
            created_at: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |elapsed| elapsed.as_secs() as i64),
            user_id: changed,
            ip_addr: None,
            user_agent: Some("rcord-cli"),
            method: "HOST",
            route,
            status: if changed.is_some() { 200 } else { 404 },
            outcome: rcord_proto::hardening::SecurityLogOutcome::Host,
            detail: Some(&detail),
        },
    )
    .await?;
    match changed {
        Some(user_id) if granted => {
            info!(%user_id, username, "instance administrator granted from the host")
        }
        Some(user_id) => info!(%user_id, username, "instance administrator revoked from the host"),
        None => warn!(username, "no account matches this username"),
    }
    Ok(changed)
}

#[cfg(windows)]
pub fn process_memory() -> Option<u64> {
    use windows_sys::Win32::System::ProcessStatus::{
        K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
    };
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    let size = u32::try_from(std::mem::size_of::<PROCESS_MEMORY_COUNTERS>()).ok()?;
    let mut counters = PROCESS_MEMORY_COUNTERS {
        cb: size,
        ..PROCESS_MEMORY_COUNTERS::default()
    };
    let read = unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, size) };
    (read != 0 && counters.WorkingSetSize > 0).then_some(counters.WorkingSetSize as u64)
}

#[cfg(not(windows))]
pub fn process_memory() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let line = status.lines().find(|line| line.starts_with("VmRSS:"))?;
    let kib: u64 = line
        .trim_start_matches("VmRSS:")
        .trim()
        .trim_end_matches("kB")
        .trim()
        .parse()
        .ok()?;
    Some(kib * 1024)
}

pub async fn files_on_disk(config: &Config) -> u64 {
    let directories = [
        config.attachment_dir.clone(),
        avatar_dir(config),
        sound_dir(config),
        emoji_dir(config),
        embed_thumb_dir(config),
        config.data_dir.join(crate::api::app_media::APP_MEDIA_DIR),
    ];
    tokio::task::spawn_blocking(move || {
        directories
            .iter()
            .flat_map(|directory| listed_files(directory))
            .map(|(_, _, size, _)| size)
            .sum()
    })
    .await
    .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn workspace(name: &str) -> PathBuf {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|elapsed| elapsed.as_nanos())
            .unwrap_or_default();
        let dir = std::env::temp_dir().join(format!(
            "rcord-maintenance-{name}-{}-{stamp}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).expect("workspace");
        dir
    }

    #[tokio::test]
    async fn only_the_newest_backups_are_kept_and_other_files_stay() {
        let root = workspace("prune");
        for day in 1..=9 {
            std::fs::create_dir_all(root.join(format!("rcord-202611{day:02}-000000000")))
                .expect("backup directory");
        }
        std::fs::write(root.join("pre-migration-0043-to-0044-x.db"), b"keep").expect("file");
        std::fs::create_dir_all(root.join("notes")).expect("foreign directory");
        assert_eq!(prune_backups(&root, 7).await.expect("prune"), 2);
        let mut left: Vec<String> = std::fs::read_dir(&root)
            .expect("listing")
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        left.sort();
        assert_eq!(left.len(), 9);
        assert_eq!(left[0], "notes");
        assert!(left.contains(&"pre-migration-0043-to-0044-x.db".to_string()));
        assert!(!left.contains(&"rcord-20261101-000000000".to_string()));
        assert!(!left.contains(&"rcord-20261102-000000000".to_string()));
        assert!(left.contains(&"rcord-20261109-000000000".to_string()));
        assert_eq!(prune_backups(&root, 7).await.expect("again"), 0);
        assert_eq!(
            prune_backups(&root.join("absent"), 7)
                .await
                .expect("absent root"),
            0
        );
        std::fs::remove_dir_all(&root).expect("cleanup");
    }

    #[test]
    fn backup_stamps_are_utc_with_truncated_milliseconds() {
        let at =
            OffsetDateTime::from_unix_timestamp_nanos(1_700_000_000_123_987_654).expect("instant");
        assert_eq!(backup_stamp(at), "20231114-221320123");
        let shifted = at.to_offset(UtcOffset::from_hms(5, 30, 0).expect("offset"));
        assert_eq!(backup_stamp(shifted), "20231114-221320123");
        let epoch = OffsetDateTime::from_unix_timestamp(0).expect("epoch");
        assert_eq!(backup_stamp(epoch), "19700101-000000000");
    }

    fn dirs_under(root: &Path) -> FileDirs {
        FileDirs {
            attachments: root.join("files"),
            avatars: root.join("avatars"),
            sounds: root.join("sounds"),
            emojis: root.join("emojis"),
            marketplace: root.join("marketplace"),
        }
    }

    #[test]
    fn archives_round_trip_attachments_avatars_sounds_emojis_and_marketplace_mods() {
        let root = workspace("archive");
        let dirs = dirs_under(&root);
        let (files, avatars, sounds) = (&dirs.attachments, &dirs.avatars, &dirs.sounds);
        for (_, directory) in dirs.entries() {
            std::fs::create_dir_all(directory).expect("directory");
        }
        std::fs::write(sounds.join("77_ogg"), b"OggS-clip").expect("sound");
        std::fs::write(dirs.emojis.join("55_gif"), b"GIF89a").expect("emoji");
        std::fs::write(avatars.join("a_9_ff_gif"), b"GIF89a-avatar").expect("animated avatar");
        std::fs::write(files.join("101"), b"bonjour").expect("first");
        std::fs::write(files.join("101_tj"), vec![7u8; 1_500]).expect("thumbnail");
        std::fs::write(files.join("102_upload"), b"partial").expect("partial");
        std::fs::write(files.join("note.txt"), b"skipped").expect("unsafe");
        std::fs::write(avatars.join("9_abcdef"), b"png").expect("avatar");
        std::fs::write(dirs.marketplace.join("12-34_rcordmod"), b"PK-mod").expect("mod");
        std::fs::write(dirs.marketplace.join("12-35_rcordmod.part"), b"PK-half").expect("part");
        let archive = root.join("files.tar");
        assert_eq!(write_archive(&archive, &dirs).expect("archive"), 7);
        let bytes = std::fs::read(&archive).expect("archive bytes");
        assert_eq!(bytes.len() % BLOCK, 0);
        assert_eq!(&bytes[257..263], b"ustar\0");
        let restored = dirs_under(&root.join("restored"));
        let (out_files, out_avatars, out_sounds) =
            (&restored.attachments, &restored.avatars, &restored.sounds);
        assert_eq!(extract_archive(&archive, &restored).expect("extract"), 7);
        assert_eq!(
            std::fs::read(restored.marketplace.join("12-34_rcordmod")).expect("mod"),
            b"PK-mod"
        );
        assert!(!restored.marketplace.join("12-35_rcordmod.part").exists());
        assert_eq!(
            std::fs::read(restored.emojis.join("55_gif")).expect("emoji"),
            b"GIF89a"
        );
        assert_eq!(
            std::fs::read(out_avatars.join("a_9_ff_gif")).expect("animated avatar"),
            b"GIF89a-avatar"
        );
        assert_eq!(
            std::fs::read(out_sounds.join("77_ogg")).expect("sound"),
            b"OggS-clip"
        );
        assert_eq!(
            std::fs::read(out_files.join("101")).expect("101"),
            b"bonjour"
        );
        assert_eq!(
            std::fs::read(out_files.join("101_tj")).expect("thumb"),
            vec![7u8; 1_500]
        );
        assert_eq!(
            std::fs::read(out_avatars.join("9_abcdef")).expect("avatar"),
            b"png"
        );
        assert!(!out_files.join("102_upload").exists());
        std::fs::remove_dir_all(&root).expect("cleanup");
    }

    #[test]
    fn archives_refuse_entries_outside_the_known_directories() {
        let root = workspace("hostile");
        let archive = root.join("evil.tar");
        let mut bytes = header("../escape", 3, 0).expect("header").to_vec();
        bytes.extend_from_slice(b"bad");
        bytes.extend(std::iter::repeat_n(0u8, BLOCK - 3 + BLOCK * 2));
        std::fs::write(&archive, &bytes).expect("archive");
        let dirs = dirs_under(&root.join("out"));
        assert!(extract_archive(&archive, &dirs).is_err());
        let mut bytes = header("attachments/../x", 1, 0).expect("header").to_vec();
        bytes.extend(std::iter::repeat_n(0u8, BLOCK * 3));
        std::fs::write(&archive, &bytes).expect("archive");
        assert!(extract_archive(&archive, &dirs).is_err());
        let mut bytes = header("emojis/../x", 1, 0).expect("header").to_vec();
        bytes.extend(std::iter::repeat_n(0u8, BLOCK * 3));
        std::fs::write(&archive, &bytes).expect("archive");
        assert!(extract_archive(&archive, &dirs).is_err());
        assert!(header(&"a".repeat(100), 0, 0).is_err());
        std::fs::remove_dir_all(&root).expect("cleanup");
    }

    #[test]
    fn resident_memory_is_read_from_proc_when_it_exists() {
        let reading = process_memory();
        if Path::new("/proc/self/status").exists() || cfg!(windows) {
            assert!(reading.is_some_and(|bytes| bytes > 0));
        } else {
            assert_eq!(reading, None);
        }
    }
}
