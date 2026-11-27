use axum::body::Bytes;
use rcord_proto::ids::{ChannelId, UserId};
use rcord_proto::voice_pro::{
    PreviewFormat, STREAM_PREVIEWS_MAX, STREAM_PREVIEW_INTERVAL_SECS, STREAM_PREVIEW_TTL_SECS,
};
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

const SPACING_SLACK_SECS: u64 = 5;

#[derive(Clone, Debug)]
pub struct StoredPreview {
    pub channel_id: ChannelId,
    pub format: PreviewFormat,
    pub bytes: Bytes,
    pub captured_at: Instant,
    pub captured_unix: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StoreRefusal {
    TooSoon(Duration),
}

pub struct StreamPreviews {
    entries: Mutex<HashMap<UserId, StoredPreview>>,
    spacing: Duration,
    ttl: Duration,
    capacity: usize,
}

impl Default for StreamPreviews {
    fn default() -> Self {
        Self::new(
            Duration::from_secs(STREAM_PREVIEW_INTERVAL_SECS - SPACING_SLACK_SECS),
            Duration::from_secs(STREAM_PREVIEW_TTL_SECS),
            STREAM_PREVIEWS_MAX,
        )
    }
}

impl StreamPreviews {
    pub fn new(spacing: Duration, ttl: Duration, capacity: usize) -> Self {
        Self {
            entries: Mutex::new(HashMap::new()),
            spacing,
            ttl,
            capacity: capacity.max(1),
        }
    }

    fn entries(&self) -> MutexGuard<'_, HashMap<UserId, StoredPreview>> {
        self.entries.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn store(&self, user_id: UserId, preview: StoredPreview) -> Result<(), StoreRefusal> {
        let mut entries = self.entries();
        let now = preview.captured_at;
        if let Some(previous) = entries.get(&user_id) {
            let elapsed = now.saturating_duration_since(previous.captured_at);
            if previous.channel_id == preview.channel_id && elapsed < self.spacing {
                return Err(StoreRefusal::TooSoon(self.spacing - elapsed));
            }
        }
        entries.retain(|_, entry| now.saturating_duration_since(entry.captured_at) < self.ttl);
        if !entries.contains_key(&user_id) && entries.len() >= self.capacity {
            let oldest = entries
                .iter()
                .min_by_key(|(_, entry)| entry.captured_at)
                .map(|(owner, _)| *owner);
            if let Some(oldest) = oldest {
                entries.remove(&oldest);
            }
        }
        entries.insert(user_id, preview);
        Ok(())
    }

    pub fn get(
        &self,
        user_id: UserId,
        channel_id: ChannelId,
        now: Instant,
    ) -> Option<StoredPreview> {
        let mut entries = self.entries();
        let entry = entries.get(&user_id)?;
        if entry.channel_id != channel_id {
            return None;
        }
        if now.saturating_duration_since(entry.captured_at) >= self.ttl {
            entries.remove(&user_id);
            return None;
        }
        Some(entry.clone())
    }

    pub fn forget_in(&self, user_id: UserId, channel_id: ChannelId) -> bool {
        let mut entries = self.entries();
        if entries
            .get(&user_id)
            .is_some_and(|entry| entry.channel_id == channel_id)
        {
            entries.remove(&user_id);
            return true;
        }
        false
    }

    pub fn sweep(&self, now: Instant, alive: impl Fn(UserId, ChannelId) -> bool) -> usize {
        let mut entries = self.entries();
        let before = entries.len();
        entries.retain(|owner, entry| {
            now.saturating_duration_since(entry.captured_at) < self.ttl
                && alive(*owner, entry.channel_id)
        });
        before - entries.len()
    }

    pub fn len(&self) -> usize {
        self.entries().len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries().is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALICE: UserId = UserId::from_u64(1);
    const BOB: UserId = UserId::from_u64(2);
    const CAROL: UserId = UserId::from_u64(3);
    const LOBBY: ChannelId = ChannelId::from_u64(10);
    const ARENA: ChannelId = ChannelId::from_u64(11);

    fn shot(channel_id: ChannelId, at: Instant) -> StoredPreview {
        StoredPreview {
            channel_id,
            format: PreviewFormat::Jpeg,
            bytes: Bytes::from_static(&[0xFF, 0xD8, 0xFF]),
            captured_at: at,
            captured_unix: 0,
        }
    }

    #[test]
    fn previews_are_spaced_expired_and_bounded() {
        let previews = StreamPreviews::new(Duration::from_secs(10), Duration::from_secs(60), 2);
        let start = Instant::now();
        assert!(previews.store(ALICE, shot(LOBBY, start)).is_ok());
        assert!(matches!(
            previews.store(ALICE, shot(LOBBY, start + Duration::from_secs(3))),
            Err(StoreRefusal::TooSoon(left)) if left == Duration::from_secs(7)
        ));
        assert!(
            previews
                .store(ALICE, shot(ARENA, start + Duration::from_secs(3)))
                .is_ok(),
            "moving to another channel publishes at once"
        );
        assert!(previews.get(ALICE, LOBBY, start).is_none());
        assert!(
            !previews.forget_in(ALICE, LOBBY),
            "a preview held for another channel stays"
        );
        assert_eq!(previews.len(), 1);
        assert!(previews
            .get(ALICE, ARENA, start + Duration::from_secs(4))
            .is_some());
        assert!(previews
            .store(BOB, shot(LOBBY, start + Duration::from_secs(5)))
            .is_ok());
        assert!(previews
            .store(CAROL, shot(LOBBY, start + Duration::from_secs(6)))
            .is_ok());
        assert_eq!(
            previews.len(),
            2,
            "the oldest preview leaves when the store is full"
        );
        assert!(previews
            .get(ALICE, ARENA, start + Duration::from_secs(6))
            .is_none());
        assert!(previews
            .get(BOB, LOBBY, start + Duration::from_secs(70))
            .is_none());
        assert_eq!(
            previews.sweep(start + Duration::from_secs(7), |owner, _| owner != CAROL),
            1
        );
        assert!(previews.is_empty());
    }
}
