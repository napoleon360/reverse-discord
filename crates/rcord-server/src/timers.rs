use crate::api::messages::now_secs;
use crate::gateway::dispatcher::GatewayEvent;
use crate::maintenance::announce_expired;
use crate::state::AppState;
use crate::storage::local_fs;
use rcord_db::repos::{ephemeral, reminders};
use rcord_proto::reminder::REMINDER_TRIGGERED;
use std::time::Duration;
use tokio::time::MissedTickBehavior;
use tracing::{debug, warn};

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

pub async fn run(state: AppState) {
    run_every(state, EPHEMERAL_SWEEP_EVERY, REMINDER_CHECK_EVERY).await;
}

pub async fn run_every(state: AppState, sweep_every: Duration, remind_every: Duration) {
    let mut sweep = tokio::time::interval(sweep_every);
    let mut remind = tokio::time::interval(remind_every);
    sweep.set_missed_tick_behavior(MissedTickBehavior::Delay);
    remind.set_missed_tick_behavior(MissedTickBehavior::Delay);
    loop {
        tokio::select! {
            _ = sweep.tick() => match sweep_ephemeral(&state, now_secs()).await {
                Ok(0) => {}
                Ok(removed) => debug!(removed, "disappearing messages removed"),
                Err(error) => warn!(%error, "disappearing messages could not be removed"),
            },
            _ = remind.tick() => match fire_reminders(&state, now_secs()).await {
                Ok(0) => {}
                Ok(fired) => debug!(fired, "reminders fired"),
                Err(error) => warn!(%error, "reminders could not be fired"),
            },
        }
    }
}
