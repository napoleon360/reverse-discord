use crate::config::Config;
use crate::error::AppResult;
use crate::hardening::SecurityPolicy;
use crate::state::AppState;
use crate::system::Delivery;
use rcord_db::repos::{notices as repo, system as system_repo, users};
use rcord_db::Db;
use rcord_proto::ids::SnowflakeGenerator;
use rcord_proto::notices::{
    health_report_content, HealthReport, HealthReportSent, SystemCard, HEALTH_REPORT_WINDOW_DAYS,
};
use rcord_proto::system::SystemNoticeKind;
use sqlx::SqlitePool;
use std::path::{Path, PathBuf};
use tokio::sync::Mutex;
use tracing::{info, warn};

fn existing_ancestor(path: &Path) -> Option<PathBuf> {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir().ok()?.join(path)
    };
    absolute
        .ancestors()
        .find(|candidate| candidate.exists())
        .map(Path::to_path_buf)
}

#[cfg(unix)]
#[allow(clippy::unnecessary_cast)]
fn volume_space(path: &Path) -> Option<(u64, u64)> {
    use std::os::unix::ffi::OsStrExt;
    let name = std::ffi::CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut stat = std::mem::MaybeUninit::<libc::statvfs>::zeroed();
    let status = unsafe { libc::statvfs(name.as_ptr(), stat.as_mut_ptr()) };
    if status != 0 {
        return None;
    }
    let stat = unsafe { stat.assume_init() };
    let block = stat.f_frsize as u64;
    Some((
        (stat.f_bavail as u64).saturating_mul(block),
        (stat.f_blocks as u64).saturating_mul(block),
    ))
}

#[cfg(windows)]
fn volume_space(path: &Path) -> Option<(u64, u64)> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut free: u64 = 0;
    let mut total: u64 = 0;
    let succeeded =
        unsafe { GetDiskFreeSpaceExW(wide.as_ptr(), &mut free, &mut total, std::ptr::null_mut()) };
    (succeeded != 0).then_some((free, total))
}

#[cfg(not(any(unix, windows)))]
fn volume_space(_path: &Path) -> Option<(u64, u64)> {
    None
}

pub async fn disk_space(path: &Path) -> Option<(u64, u64)> {
    let target = existing_ancestor(path)?;
    tokio::task::spawn_blocking(move || volume_space(&target))
        .await
        .ok()
        .flatten()
}

pub async fn database_bytes(config: &Config) -> u64 {
    let Ok(Some(database)) = Db::database_path(&config.database_url) else {
        return 0;
    };
    let mut total = 0;
    for suffix in ["", "-wal"] {
        let mut name = database.clone().into_os_string();
        name.push(suffix);
        if let Ok(metadata) = tokio::fs::metadata(PathBuf::from(name)).await {
            total += metadata.len();
        }
    }
    total
}

pub async fn flush_server_errors(pool: &SqlitePool) {
    let pending = crate::metrics::take_server_errors();
    if pending == 0 {
        return;
    }
    if let Err(error) = repo::add_server_errors(pool, pending).await {
        crate::metrics::restore_server_errors(pending);
        warn!(%error, "server error counter not saved");
    }
}

pub async fn compose(
    pool: &SqlitePool,
    config: &Config,
    now: i64,
    since: Option<i64>,
    server_errors: u64,
) -> sqlx::Result<HealthReport> {
    let (disk_free_bytes, disk_total_bytes) = match disk_space(&config.data_dir).await {
        Some((free, total)) => (Some(free), Some(total)),
        None => (None, None),
    };
    Ok(HealthReport {
        generated_at: now,
        window_days: HEALTH_REPORT_WINDOW_DAYS,
        since,
        disk_free_bytes,
        disk_total_bytes,
        database_bytes: database_bytes(config).await,
        media_bytes: crate::maintenance::files_on_disk(config).await,
        new_accounts: users::created_within(pool, HEALTH_REPORT_WINDOW_DAYS * 86_400).await?,
        active_sessions: repo::active_sessions(pool, now).await?,
        server_errors,
    })
}

pub async fn send_report(
    pool: &SqlitePool,
    ids: &Mutex<SnowflakeGenerator>,
    config: &Config,
    policy: &SecurityPolicy,
    now: i64,
) -> sqlx::Result<(HealthReportSent, Vec<Delivery>)> {
    flush_server_errors(pool).await;
    let settings = repo::health_report_settings(pool).await?;
    let system_id = match system_repo::account_id(pool).await? {
        Some(id) => id,
        None => {
            let seed = ids.lock().await.generate();
            system_repo::ensure_account(pool, seed).await?.id
        }
    };
    let server_errors = repo::take_server_errors(pool).await?;
    let report = match compose(pool, config, now, settings.last_sent_at, server_errors).await {
        Ok(report) => report,
        Err(error) => {
            repo::add_server_errors(pool, server_errors).await?;
            return Err(error);
        }
    };
    let recipients: Vec<_> = repo::instance_admins(pool)
        .await?
        .into_iter()
        .filter(|admin| policy.admits_admin(admin.id))
        .collect();
    let slots: Vec<system_repo::Slot> = {
        let mut generator = ids.lock().await;
        recipients
            .iter()
            .map(|admin| system_repo::Slot {
                user_id: admin.id,
                new_dm_id: generator.generate(),
                message_id: generator.generate(),
            })
            .collect()
    };
    let card = SystemCard::HealthReport {
        report: report.clone(),
    };
    let placed = system_repo::deliver_with_card(
        pool,
        system_id,
        &slots,
        SystemNoticeKind::Announcement,
        &health_report_content(&report),
        Some(&card),
        now,
    )
    .await?;
    repo::mark_health_report_sent(pool, now).await?;
    let deliveries: Vec<Delivery> = recipients
        .into_iter()
        .zip(placed)
        .map(|(user, placed)| Delivery { user, placed })
        .collect();
    Ok((
        HealthReportSent {
            recipients: deliveries.len(),
            report,
        },
        deliveries,
    ))
}

pub async fn send_and_announce(state: &AppState) -> AppResult<HealthReportSent> {
    let now = AppState::now_secs() as i64;
    let (sent, deliveries) = send_report(
        &state.db.pool,
        &state.ids,
        &state.config,
        &state.security,
        now,
    )
    .await?;
    if let Some(system) = system_repo::account(&state.db.pool).await? {
        let content = health_report_content(&sent.report);
        let card = SystemCard::HealthReport {
            report: sent.report.clone(),
        };
        for delivery in deliveries {
            crate::system::broadcast_one(
                state,
                &system,
                &delivery.user,
                delivery.placed,
                SystemNoticeKind::Announcement,
                &content,
                Some(&card),
            );
        }
    }
    info!(recipients = sent.recipients, "health report sent");
    Ok(sent)
}

pub async fn run_if_due(state: &AppState) -> AppResult<Option<HealthReportSent>> {
    flush_server_errors(&state.db.pool).await;
    let settings = repo::health_report_settings(&state.db.pool).await?;
    if !settings.due(AppState::now_secs() as i64) {
        return Ok(None);
    }
    Ok(Some(send_and_announce(state).await?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn the_volume_of_a_missing_directory_is_read_from_its_parent() {
        let missing = std::env::temp_dir()
            .join("rcord-health-absent")
            .join("deeper");
        let measured = disk_space(&missing).await;
        let (free, total) = measured.expect("temporary volume");
        assert!(total > 0);
        assert!(free <= total);
    }
}
