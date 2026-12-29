use crate::api::messages::now_secs;
use crate::gateway::dispatcher::GatewayEvent;
use crate::gateway::presence;
use crate::maintenance::announce_expired;
use crate::state::AppState;
use crate::storage::local_fs;
use rcord_db::repos::{ephemeral, guild_events, guilds, preferences, reminders, users};
use rcord_proto::event::{GuildEventReminderEvent, GUILD_EVENT_REMINDER};
use rcord_proto::preferences::USER_SETTINGS_UPDATE;
use rcord_proto::reminder::REMINDER_TRIGGERED;
use std::time::Duration;
use tokio::time::MissedTickBehavior;
use tracing::{debug, info, warn};

pub const EPHEMERAL_SWEEP_EVERY: Duration = Duration::from_secs(15);
pub const REMINDER_CHECK_EVERY: Duration = Duration::from_secs(5);
const REMINDER_BATCH: i64 = 200;

pub async fn sweep_ephemeral(state: &AppState, now: i64) -> anyhow::Result<u64> {
    let vanished = ephemeral::take_expired(&state.db.pool, now).await?;
    if vanished.expired.removed == 0 {
        return Ok(0);
    }
    local_fs::remove_all(&state.config.attachment_dir, &vanished.stored).await;
    announce_expired(state, &vanished.expired).await;
    Ok(vanished.expired.removed)
}

pub async fn expire_custom_statuses(state: &AppState, now: i64) -> anyhow::Result<usize> {
    let expired = users::expire_custom_statuses(&state.db.pool, now).await?;
    if expired.is_empty() {
        return Ok(0);
    }
    for user_id in &expired {
        if let Some(user) = users::find_by_id(&state.db.pool, *user_id).await? {
            crate::api::users::announce_own_card(state, user).await?;
        }
    }
    for user_id in presence::expire_custom(&expired) {
        presence::broadcast(state, user_id).await;
    }
    Ok(expired.len())
}

pub async fn expire_mutes(state: &AppState, now: i64) -> anyhow::Result<usize> {
    let woken = preferences::expire_mutes(&state.db.pool, now).await?;
    for user_id in &woken {
        let settings = preferences::settings(&state.db.pool, *user_id).await?;
        let _ = state.events.send(GatewayEvent::user(
            *user_id,
            USER_SETTINGS_UPDATE,
            GatewayEvent::payload(&settings),
        ));
    }
    Ok(woken.len())
}

pub async fn fire_reminders(state: &AppState, now: i64) -> anyhow::Result<usize> {
    let mut total = 0;
    loop {
        let fired = reminders::fire_due(&state.db.pool, now, REMINDER_BATCH).await?;
        for (user_id, reminder) in &fired {
            let _ = state.events.send(GatewayEvent::user(
                *user_id,
                REMINDER_TRIGGERED,
                GatewayEvent::payload(&reminder.without_preview()),
            ));
        }
        total += fired.len();
        if (fired.len() as i64) < REMINDER_BATCH {
            return Ok(total);
        }
    }
}

pub async fn fire_event_reminders(state: &AppState, now: i64) -> anyhow::Result<usize> {
    let mut total = 0;
    loop {
        let due = guild_events::fire_due_reminders(&state.db.pool, now, REMINDER_BATCH).await?;
        for reminder in &due {
            if !guilds::is_member(&state.db.pool, reminder.guild_id, reminder.user_id).await? {
                continue;
            }
            let Some(event) = guild_events::get(
                &state.db.pool,
                reminder.guild_id,
                reminder.event_id,
                reminder.user_id,
                now,
            )
            .await?
            else {
                continue;
            };
            let event = crate::api::guild_events::shown_to(state, reminder.user_id, event).await?;
            let _ = state.events.send(GatewayEvent::user(
                reminder.user_id,
                GUILD_EVENT_REMINDER,
                GatewayEvent::payload(&GuildEventReminderEvent {
                    guild_id: reminder.guild_id,
                    starts_in_secs: event.starts_at.saturating_sub(now).max(0),
                    event,
                }),
            ));
            total += 1;
        }
        if (due.len() as i64) < REMINDER_BATCH {
            return Ok(total);
        }
    }
}

pub async fn run(state: AppState) {
    run_every(state, EPHEMERAL_SWEEP_EVERY, REMINDER_CHECK_EVERY).await;
}

pub async fn run_every(state: AppState, sweep_every: Duration, remind_every: Duration) {
    match crate::api::scheduled::recover(&state, now_secs()).await {
        Ok(0) => {}
        Ok(interrupted) => info!(
            interrupted,
            "interrupted scheduled messages marked as failed"
        ),
        Err(error) => warn!(%error, "interrupted scheduled messages could not be settled"),
    }
    match crate::api::upload_sessions::recover(&state).await {
        Ok(0) => {}
        Ok(reopened) => info!(reopened, "interrupted upload completions reopened"),
        Err(error) => warn!(%error, "interrupted upload completions could not be reopened"),
    }
    tokio::join!(
        send_scheduled(&state, remind_every),
        keep_time(state.clone(), sweep_every, remind_every)
    );
}

async fn send_scheduled(state: &AppState, every: Duration) {
    let mut due = tokio::time::interval(every);
    due.set_missed_tick_behavior(MissedTickBehavior::Delay);
    loop {
        due.tick().await;
        match crate::api::scheduled::fire_due(state, now_secs()).await {
            Ok(0) => {}
            Ok(handled) => debug!(handled, "scheduled messages handled"),
            Err(error) => warn!(%error, "scheduled messages could not be handled"),
        }
    }
}

async fn keep_time(state: AppState, sweep_every: Duration, remind_every: Duration) {
    let mut sweep = tokio::time::interval(sweep_every);
    let mut remind = tokio::time::interval(remind_every);
    sweep.set_missed_tick_behavior(MissedTickBehavior::Delay);
    remind.set_missed_tick_behavior(MissedTickBehavior::Delay);
    loop {
        tokio::select! {
            _ = sweep.tick() => {
                crate::insights::tick(&state, now_secs()).await;
                match sweep_ephemeral(&state, now_secs()).await {
                    Ok(0) => {}
                    Ok(removed) => debug!(removed, "disappearing messages removed"),
                    Err(error) => warn!(%error, "disappearing messages could not be removed"),
                }
                match expire_custom_statuses(&state, now_secs()).await {
                    Ok(0) => {}
                    Ok(expired) => debug!(expired, "custom statuses expired"),
                    Err(error) => warn!(%error, "custom statuses could not be expired"),
                }
                match crate::api::forums::archive_idle_posts(&state, now_secs()).await {
                    Ok(0) => {}
                    Ok(archived) => debug!(archived, "idle forum posts archived"),
                    Err(error) => warn!(%error, "idle forum posts could not be archived"),
                }
                match crate::api::voice_channels::sweep_stale_statuses(&state).await {
                    Ok(0) => {}
                    Ok(cleared) => debug!(cleared, "statuses of empty voice channels cleared"),
                    Err(error) => warn!(%error, "voice channel statuses could not be swept"),
                }
                match crate::api::voice_channels::sweep_temporary(&state, now_secs()).await {
                    Ok(0) => {}
                    Ok(removed) => debug!(removed, "empty temporary voice channels removed"),
                    Err(error) => warn!(%error, "temporary voice channels could not be swept"),
                }
                let stale = crate::api::stream_previews::sweep(&state);
                if stale > 0 {
                    debug!(stale, "stale stream previews dropped");
                }
                if state.sfu.configured() {
                    let pending = state.clone();
                    tokio::spawn(async move {
                        crate::api::voice::flush_codec_notices(&pending, None).await;
                    });
                }
                match rcord_db::repos::connections::purge_expired(&state.db.pool, now_secs()).await {
                    Ok(0) => {}
                    Ok(removed) => debug!(removed, "expired connection flows and domain challenges removed"),
                    Err(error) => warn!(%error, "connection flows could not be purged"),
                }
                let closed = crate::gateway::whiteboard::sweep(&state);
                if closed > 0 {
                    debug!(closed, "idle whiteboards settled");
                }
                match rcord_db::repos::moderation::prune_expired_sanctions(&state.db.pool, now_secs()).await {
                    Ok(0) => {}
                    Ok(removed) => debug!(removed, "lifted guild sanctions removed"),
                    Err(error) => warn!(%error, "lifted guild sanctions could not be removed"),
                }
                match rcord_db::repos::automod::prune_lockdowns(&state.db.pool, now_secs()).await {
                    Ok(0) => {}
                    Ok(removed) => debug!(removed, "ended raid lockdowns removed"),
                    Err(error) => warn!(%error, "ended raid lockdowns could not be removed"),
                }
                match crate::api::scheduled::purge(&state, now_secs()).await {
                    Ok(0) => {}
                    Ok(removed) => debug!(removed, "settled scheduled messages purged"),
                    Err(error) => warn!(%error, "settled scheduled messages could not be purged"),
                }
                match crate::api::upload_sessions::sweep(&state, now_secs()).await {
                    Ok(0) => {}
                    Ok(removed) => debug!(removed, "expired or orphan upload sessions removed"),
                    Err(error) => warn!(%error, "upload sessions could not be swept"),
                }
                match rcord_db::repos::reactions::purge_burst_uses(&state.db.pool, now_secs()).await {
                    Ok(0) => {}
                    Ok(removed) => debug!(removed, "expired super reaction uses removed"),
                    Err(error) => warn!(%error, "super reaction uses could not be purged"),
                }
            }
            _ = remind.tick() => {
                match expire_mutes(&state, now_secs()).await {
                    Ok(0) => {}
                    Ok(expired) => debug!(expired, "temporary mutes expired"),
                    Err(error) => warn!(%error, "temporary mutes could not be expired"),
                }
                match fire_reminders(&state, now_secs()).await {
                    Ok(0) => {}
                    Ok(fired) => debug!(fired, "reminders fired"),
                    Err(error) => warn!(%error, "reminders could not be fired"),
                }
                match fire_event_reminders(&state, now_secs()).await {
                    Ok(0) => {}
                    Ok(fired) => debug!(fired, "event reminders fired"),
                    Err(error) => warn!(%error, "event reminders could not be fired"),
                }
            }
        }
    }
}
