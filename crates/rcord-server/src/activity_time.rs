use crate::state::AppState;
use rcord_db::repos::activity_time::{self, TimeDelta};
use rcord_proto::ids::UserId;
use std::collections::BTreeMap;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};
use tracing::warn;

pub const CHECKPOINT: Duration = Duration::from_secs(60);

#[derive(Debug)]
pub struct ActivityClock {
    since: Mutex<Instant>,
}

impl Default for ActivityClock {
    fn default() -> Self {
        Self {
            since: Mutex::new(Instant::now()),
        }
    }
}

impl ActivityClock {
    fn advance(&self, now: Instant) -> Instant {
        let mut since = self.since.lock().unwrap_or_else(PoisonError::into_inner);
        let previous = *since;
        *since = now.max(previous);
        previous
    }
}

fn whole_secs(elapsed: Duration) -> i64 {
    i64::try_from((elapsed.as_millis() + 500) / 1000).unwrap_or(i64::MAX)
}

pub fn deltas(state: &AppState, since: Instant, now: Instant) -> Vec<TimeDelta> {
    let counted = |from: Instant| whole_secs(now.saturating_duration_since(from.max(since)));
    let mut found: BTreeMap<UserId, TimeDelta> = BTreeMap::new();
    for sample in state.voice.time_sample() {
        let secs = counted(sample.joined_at);
        let entry = found.entry(sample.user_id).or_insert(TimeDelta {
            user_id: sample.user_id,
            ..TimeDelta::default()
        });
        entry.voice_secs += secs;
        if sample.streaming {
            entry.stream_secs += secs;
        }
    }
    let played = counted(since);
    for user_id in state.activities.playing_seats() {
        found
            .entry(user_id)
            .or_insert(TimeDelta {
                user_id,
                ..TimeDelta::default()
            })
            .game_secs += played;
    }
    found
        .into_values()
        .filter(|delta| !delta.is_empty())
        .collect()
}

pub async fn checkpoint(state: &AppState) -> usize {
    let now = Instant::now();
    let since = state.activity_clock.advance(now);
    let found = deltas(state, since, now);
    let stamp = i64::try_from(AppState::now_secs()).unwrap_or(i64::MAX);
    match activity_time::add(&state.db.pool, &found, stamp).await {
        Ok(written) => written,
        Err(error) => {
            warn!(%error, "the activity time checkpoint could not be written");
            0
        }
    }
}

pub async fn run(state: AppState) {
    loop {
        tokio::time::sleep(CHECKPOINT).await;
        checkpoint(&state).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seconds_round_to_the_nearest_whole_second() {
        assert_eq!(whole_secs(Duration::from_millis(1_499)), 1);
        assert_eq!(whole_secs(Duration::from_millis(1_500)), 2);
        assert_eq!(whole_secs(Duration::ZERO), 0);
    }

    #[test]
    fn the_clock_hands_back_the_previous_checkpoint_and_never_goes_back() {
        let clock = ActivityClock::default();
        let start = *clock.since.lock().expect("clock");
        let later = start + Duration::from_secs(60);
        assert_eq!(clock.advance(later), start);
        assert_eq!(clock.advance(start), later);
        assert_eq!(clock.advance(later + Duration::from_secs(5)), later);
    }
}
