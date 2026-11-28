use crate::error::{AppError, AppResult};
use crate::gateway::dispatcher::GatewayEvent;
use crate::gateway::presence;
use crate::state::AppState;
use rcord_db::repos::{echo as repo, roles, system as system_repo, users};
use rcord_proto::echo::{
    entries_between, snowflake_floor, stats_day, validated_afk_reason, AfkNoticeEvent,
    AfkNoticeUser, AfkStatus, Changelog, ChangelogEntry, StatsChannel, UserStats, AFK_NOTICE,
    STATS_CACHE_SECS, STATS_TOP_CHANNELS, STATS_WINDOW_DAYS,
};
use rcord_proto::gateway::PresenceStatus;
use rcord_proto::ids::{ChannelId, GuildId, MessageId, UserId};
use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};
use tracing::warn;

const AFK_NOTICE_LIMIT: u32 = 1;
const AFK_NOTICE_WINDOW: Duration = Duration::from_secs(60);
const STATS_CACHE_CAP: usize = 512;
const STATS_CANDIDATES: usize = 12;
const CHANGELOG_JSON: &str = include_str!("../CHANGELOG_APP.json");

#[derive(Default)]
pub struct AfkBook {
    entries: Mutex<HashMap<UserId, AfkStatus>>,
}

impl AfkBook {
    fn entries(&self) -> MutexGuard<'_, HashMap<UserId, AfkStatus>> {
        self.entries.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn get(&self, user_id: UserId) -> Option<AfkStatus> {
        self.entries().get(&user_id).cloned()
    }

    pub fn set(&self, user_id: UserId, status: AfkStatus) {
        self.entries().insert(user_id, status);
    }

    pub fn remove(&self, user_id: UserId) -> bool {
        self.entries().remove(&user_id).is_some()
    }

    pub fn contains(&self, user_id: UserId) -> bool {
        self.entries().contains_key(&user_id)
    }

    pub fn is_empty(&self) -> bool {
        self.entries().is_empty()
    }

    pub fn among(&self, user_ids: &[UserId]) -> Vec<(UserId, AfkStatus)> {
        let entries = self.entries();
        user_ids
            .iter()
            .filter_map(|id| entries.get(id).map(|status| (*id, status.clone())))
            .collect()
    }

    pub fn replace_all(&self, loaded: impl IntoIterator<Item = (UserId, AfkStatus)>) {
        let mut entries = self.entries();
        entries.clear();
        entries.extend(loaded);
    }
}

#[derive(Default)]
pub struct StatsCache {
    entries: Mutex<HashMap<UserId, (Instant, UserStats)>>,
}

impl StatsCache {
    fn entries(&self) -> MutexGuard<'_, HashMap<UserId, (Instant, UserStats)>> {
        self.entries.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn get(&self, user_id: UserId, ttl: Duration) -> Option<UserStats> {
        self.entries()
            .get(&user_id)
            .filter(|(at, _)| at.elapsed() < ttl)
            .map(|(_, stats)| stats.clone())
    }

    pub fn put(&self, user_id: UserId, stats: UserStats, ttl: Duration) {
        let mut entries = self.entries();
        entries.retain(|_, (at, _)| at.elapsed() < ttl);
        if entries.len() >= STATS_CACHE_CAP && !entries.contains_key(&user_id) {
            if let Some(oldest) = entries
                .iter()
                .min_by_key(|(_, (at, _))| *at)
                .map(|(id, _)| *id)
            {
                entries.remove(&oldest);
            }
        }
        entries.insert(user_id, (Instant::now(), stats));
    }

    pub fn forget(&self, user_id: UserId) {
        self.entries().remove(&user_id);
    }

    pub fn len(&self) -> usize {
        self.entries().len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries().is_empty()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Channel {
        guild_id: GuildId,
        channel_id: ChannelId,
    },
    Dm {
        dm_id: ChannelId,
    },
}

pub async fn load_afk(state: &AppState) -> AppResult<usize> {
    let stored = repo::all_afk(&state.db.pool).await?;
    let count = stored.len();
    state.afk.replace_all(stored.into_iter().map(|afk| {
        (
            afk.user_id,
            AfkStatus {
                reason: afk.reason,
                since: afk.since,
            },
        )
    }));
    Ok(count)
}

async fn apply_status(state: &AppState, user_id: UserId, status: PresenceStatus) -> AppResult<()> {
    users::set_presence_status(&state.db.pool, user_id, status).await?;
    if presence::set_status(user_id, status) {
        presence::broadcast(state, user_id).await;
    }
    if status == PresenceStatus::Offline {
        let ended = crate::gateway::activity_log::close_user(user_id, presence::now_secs());
        crate::gateway::activity_log::persist(state, user_id, ended).await;
    }
    Ok(())
}

pub async fn set_afk(state: &AppState, user_id: UserId, raw: Option<&str>) -> AppResult<AfkStatus> {
    let reason =
        validated_afk_reason(raw).map_err(|issue| AppError::BadRequest(issue.message()))?;
    let pool = &state.db.pool;
    let previous = users::presence_status(pool, user_id).await?;
    let stored = repo::set_afk(
        pool,
        user_id,
        &reason,
        AppState::now_secs() as i64,
        Some(previous.as_str()),
    )
    .await?;
    let status = AfkStatus {
        reason: stored.reason,
        since: stored.since,
    };
    state.afk.set(user_id, status.clone());
    if previous != PresenceStatus::Idle {
        apply_status(state, user_id, PresenceStatus::Idle).await?;
    }
    Ok(status)
}

pub async fn clear_afk(state: &AppState, user_id: UserId) -> AppResult<bool> {
    state.afk.remove(user_id);
    let Some(stored) = repo::clear_afk(&state.db.pool, user_id).await? else {
        return Ok(false);
    };
    let current = users::presence_status(&state.db.pool, user_id).await?;
    let restored = stored
        .previous_status
        .as_deref()
        .and_then(PresenceStatus::parse)
        .unwrap_or_default();
    if current == PresenceStatus::Idle && restored != PresenceStatus::Idle {
        apply_status(state, user_id, restored).await?;
    }
    Ok(true)
}

pub fn after_message(
    state: &AppState,
    author: UserId,
    mentioned: &[UserId],
    place: Place,
    message_id: MessageId,
) {
    if state.afk.is_empty() {
        return;
    }
    if state.afk.contains(author) {
        let state = state.clone();
        tokio::spawn(async move {
            if let Err(error) = clear_afk(&state, author).await {
                warn!(%error, %author, "afk status not cleared after a message");
            }
        });
    }
    let others: Vec<UserId> = mentioned
        .iter()
        .copied()
        .filter(|id| *id != author)
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    let users: Vec<AfkNoticeUser> = state
        .afk
        .among(&others)
        .into_iter()
        .filter(|(target, _)| {
            state.rate_limiter.allow(
                &format!("afk-notice:{author}:{target}"),
                AFK_NOTICE_LIMIT,
                AFK_NOTICE_WINDOW,
            )
        })
        .map(|(user_id, status)| AfkNoticeUser {
            user_id,
            reason: status.reason,
            since: status.since,
        })
        .collect();
    if users.is_empty() {
        return;
    }
    let (guild_id, channel_id, dm_id) = match place {
        Place::Channel {
            guild_id,
            channel_id,
        } => (Some(guild_id), Some(channel_id), None),
        Place::Dm { dm_id } => (None, None, Some(dm_id)),
    };
    let notice = AfkNoticeEvent {
        guild_id,
        channel_id,
        dm_id,
        message_id,
        users,
    };
    let _ = state.events.send(GatewayEvent::user(
        author,
        AFK_NOTICE,
        GatewayEvent::payload(&notice),
    ));
}

pub async fn user_stats(state: &AppState, user_id: UserId) -> AppResult<UserStats> {
    let ttl = Duration::from_secs(STATS_CACHE_SECS);
    if let Some(cached) = state.stats.get(user_id, ttl) {
        return Ok(cached);
    }
    let pool = &state.db.pool;
    let now = AppState::now_secs() as i64;
    let floor = snowflake_floor(now - STATS_WINDOW_DAYS * 86_400);
    let messages_sent = repo::messages_sent_since(pool, user_id, floor).await?;
    let voice_secs =
        repo::voice_seconds_since(pool, user_id, stats_day(now) - (STATS_WINDOW_DAYS - 1)).await?;
    let mut visible: HashMap<GuildId, HashSet<ChannelId>> = HashMap::new();
    let mut top_channels = Vec::with_capacity(STATS_TOP_CHANNELS);
    for tally in repo::top_channels(pool, user_id, floor, STATS_CANDIDATES).await? {
        if top_channels.len() == STATS_TOP_CHANNELS {
            break;
        }
        let seen = match visible.entry(tally.guild_id) {
            Entry::Occupied(known) => known.into_mut(),
            Entry::Vacant(slot) => slot.insert(
                roles::visible_channel_ids(pool, tally.guild_id, user_id)
                    .await?
                    .unwrap_or_default()
                    .into_iter()
                    .collect(),
            ),
        };
        if seen.contains(&tally.channel_id) {
            top_channels.push(StatsChannel {
                channel_id: tally.channel_id,
                guild_id: tally.guild_id,
                channel_name: tally.channel_name,
                guild_name: tally.guild_name,
                messages: tally.messages,
            });
        }
    }
    let stats = UserStats {
        window_days: STATS_WINDOW_DAYS,
        messages_sent,
        voice_secs,
        top_channels,
        generated_at: now,
    };
    state.stats.put(user_id, stats.clone(), ttl);
    Ok(stats)
}

pub async fn sample_voice(state: &AppState, elapsed: Duration) -> AppResult<usize> {
    let now = Instant::now();
    let day = stats_day(AppState::now_secs() as i64);
    let entries: Vec<(UserId, i64, i64)> = state
        .voice
        .participants()
        .into_iter()
        .map(|(user_id, joined_at)| {
            let present = now.saturating_duration_since(joined_at).min(elapsed);
            (user_id, day, i64::try_from(present.as_secs()).unwrap_or(0))
        })
        .filter(|(_, _, secs)| *secs > 0)
        .collect();
    repo::add_voice_seconds(&state.db.pool, &entries).await?;
    Ok(entries.len())
}

pub fn changelog_entries() -> &'static [ChangelogEntry] {
    static PARSED: OnceLock<Vec<ChangelogEntry>> = OnceLock::new();
    PARSED.get_or_init(|| serde_json::from_str(CHANGELOG_JSON).unwrap_or_default())
}

pub fn changelog_for(current: &str, after: Option<&str>) -> Changelog {
    Changelog {
        current_version: current.to_string(),
        entries: entries_between(changelog_entries(), after, current)
            .into_iter()
            .cloned()
            .collect(),
    }
}

pub fn highlights_of(version: &str) -> Vec<String> {
    changelog_entries()
        .iter()
        .find(|entry| entry.version == version)
        .map(|entry| entry.highlights.clone())
        .unwrap_or_default()
}

pub async fn check_changelog(state: &AppState, user_id: UserId) -> AppResult<bool> {
    let pool = &state.db.pool;
    if system_repo::reachable(pool, user_id).await?.is_none() {
        return Ok(false);
    }
    let version = state.server_version.to_string();
    match repo::advance_server_version(pool, user_id, &version).await? {
        repo::VersionSeen::Upgraded { previous } => {
            crate::system::deliver_now(
                state,
                user_id,
                crate::system::Notice::Changelog {
                    highlights: highlights_of(&version),
                    version,
                    previous,
                },
            )
            .await
        }
        _ => Ok(false),
    }
}

pub fn spawn_changelog_check(state: &AppState, user_id: UserId) {
    let state = state.clone();
    tokio::spawn(async move {
        if let Err(error) = check_changelog(&state, user_id).await {
            warn!(%error, %user_id, "changelog card not delivered");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use rcord_proto::echo::parse_version;

    fn sample(sent: i64) -> UserStats {
        UserStats {
            window_days: 7,
            messages_sent: sent,
            voice_secs: 0,
            top_channels: Vec::new(),
            generated_at: 0,
        }
    }

    #[test]
    fn the_afk_book_answers_only_for_listed_users() {
        let book = AfkBook::default();
        assert!(book.is_empty());
        let alice = UserId::from_u64(1);
        let bob = UserId::from_u64(2);
        book.set(
            alice,
            AfkStatus {
                reason: "café".into(),
                since: 10,
            },
        );
        assert!(book.contains(alice));
        assert_eq!(book.among(&[bob, alice]).len(), 1);
        assert!(book.remove(alice));
        assert!(!book.remove(alice));
        book.replace_all([(
            bob,
            AfkStatus {
                reason: String::new(),
                since: 1,
            },
        )]);
        assert_eq!(book.get(bob).map(|status| status.since), Some(1));
    }

    #[test]
    fn the_stats_cache_expires_and_stays_bounded() {
        let cache = StatsCache::default();
        let ttl = Duration::from_secs(60);
        assert!(cache.is_empty());
        for id in 0..(STATS_CACHE_CAP as u64 + 10) {
            cache.put(UserId::from_u64(id), sample(id as i64), ttl);
        }
        assert_eq!(cache.len(), STATS_CACHE_CAP);
        let last = UserId::from_u64(STATS_CACHE_CAP as u64 + 9);
        assert_eq!(
            cache.get(last, ttl).map(|stats| stats.messages_sent),
            Some(STATS_CACHE_CAP as i64 + 9)
        );
        assert_eq!(cache.get(last, Duration::ZERO), None);
    }

    #[test]
    fn the_embedded_changelog_parses_and_lists_the_running_version() {
        let entries = changelog_entries();
        assert!(!entries.is_empty());
        assert!(entries
            .iter()
            .all(|entry| parse_version(&entry.version).is_some()
                && !entry.highlights.is_empty()
                && entry.date.len() == 10));
        let current = env!("CARGO_PKG_VERSION");
        assert!(entries.iter().any(|entry| entry.version == current));
        assert!(!highlights_of(current).is_empty());
        assert!(!changelog_for(current, None).entries.is_empty());
        assert!(changelog_for(current, Some(current)).entries.is_empty());
    }
}
