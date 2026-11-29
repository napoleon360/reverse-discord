use crate::error::{AppError, AppResult};
use crate::gateway::dispatcher::GatewayEvent;
use crate::gateway::presence;
use crate::state::AppState;
use rcord_db::repos::echo::{AfkMentionRow, NewAfk};
use rcord_db::repos::{dms, echo as repo, messages, roles, system as system_repo, users};
use rcord_proto::echo::{
    afk_excerpt, afk_until, entries_between, snowflake_floor, stats_day, validated_afk_reason,
    AfkMention, AfkNoticeEvent, AfkNoticeUser, AfkRecap, AfkRequest, AfkReturnEvent, AfkStatus,
    Changelog, ChangelogEntry, StatsChannel, UserStats, AFK_CLOSED_KEEP_SECS,
    AFK_ENCRYPTED_EXCERPT, AFK_MENTIONS_MAX, AFK_MENTION_KEEP_SECS, AFK_NOTICE, AFK_RETURN,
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AfkEntry {
    pub status: AfkStatus,
    pub absence: i64,
}

#[derive(Default)]
pub struct AfkBook {
    entries: Mutex<HashMap<UserId, AfkEntry>>,
    transitions: tokio::sync::Mutex<()>,
}

impl AfkBook {
    fn entries(&self) -> MutexGuard<'_, HashMap<UserId, AfkEntry>> {
        self.entries.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub async fn turn(&self) -> tokio::sync::MutexGuard<'_, ()> {
        self.transitions.lock().await
    }

    pub fn get(&self, user_id: UserId) -> Option<AfkStatus> {
        self.entries()
            .get(&user_id)
            .map(|entry| entry.status.clone())
    }

    pub fn entry(&self, user_id: UserId) -> Option<AfkEntry> {
        self.entries().get(&user_id).cloned()
    }

    pub fn set(&self, user_id: UserId, entry: AfkEntry) {
        self.entries().insert(user_id, entry);
    }

    pub fn take(&self, user_id: UserId) -> Option<AfkEntry> {
        self.entries().remove(&user_id)
    }

    pub fn remove(&self, user_id: UserId) -> bool {
        self.take(user_id).is_some()
    }

    pub fn contains(&self, user_id: UserId) -> bool {
        self.entries().contains_key(&user_id)
    }

    pub fn is_empty(&self) -> bool {
        self.entries().is_empty()
    }

    pub fn among(&self, user_ids: &[UserId]) -> Vec<(UserId, AfkEntry)> {
        let entries = self.entries();
        user_ids
            .iter()
            .filter_map(|id| entries.get(id).map(|entry| (*id, entry.clone())))
            .collect()
    }

    pub fn replace_all(&self, loaded: impl IntoIterator<Item = (UserId, AfkEntry)>) {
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

type PlaceParts = (Option<GuildId>, Option<ChannelId>, Option<ChannelId>);

impl Place {
    fn parts(self) -> PlaceParts {
        match self {
            Self::Channel {
                guild_id,
                channel_id,
            } => (Some(guild_id), Some(channel_id), None),
            Self::Dm { dm_id } => (None, None, Some(dm_id)),
        }
    }
}

fn status_of(stored: &repo::StoredAfk) -> AfkStatus {
    AfkStatus {
        reason: stored.reason.clone(),
        since: stored.since,
        until: stored.until,
    }
}

pub async fn load_afk(state: &AppState) -> AppResult<usize> {
    let stored = repo::all_afk(&state.db.pool).await?;
    let count = stored.len();
    state.afk.replace_all(stored.iter().map(|afk| {
        (
            afk.user_id,
            AfkEntry {
                status: status_of(afk),
                absence: afk.absence_id,
            },
        )
    }));
    sweep_afk_mentions(state, AppState::now_secs() as i64).await?;
    Ok(count)
}

pub async fn sweep_afk_mentions(state: &AppState, now: i64) -> AppResult<u64> {
    Ok(repo::sweep_mentions(
        &state.db.pool,
        now.saturating_sub(AFK_MENTION_KEEP_SECS),
        now.saturating_sub(AFK_CLOSED_KEEP_SECS),
    )
    .await?)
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

pub fn imposed_status(previous: PresenceStatus) -> Option<PresenceStatus> {
    (previous == PresenceStatus::Online).then_some(PresenceStatus::Idle)
}

pub async fn set_afk(
    state: &AppState,
    user_id: UserId,
    request: &AfkRequest,
) -> AppResult<AfkStatus> {
    let reason = validated_afk_reason(request.reason.as_deref())
        .map_err(|issue| AppError::BadRequest(issue.message()))?;
    let now = AppState::now_secs() as i64;
    let until = afk_until(now, request.duration_secs)
        .map_err(|issue| AppError::BadRequest(issue.message()))?;
    let _turn = state.afk.turn().await;
    let pool = &state.db.pool;
    let previous = users::presence_status(pool, user_id).await?;
    let absence_id = state.next_id().await.as_u64() as i64;
    let stored = repo::set_afk(
        pool,
        &NewAfk {
            user_id,
            reason: &reason,
            since: now,
            until,
            previous_status: Some(previous.as_str()),
            absence_id,
        },
    )
    .await?;
    let status = status_of(&stored);
    state.afk.set(
        user_id,
        AfkEntry {
            status: status.clone(),
            absence: stored.absence_id,
        },
    );
    if let Some(imposed) = imposed_status(previous) {
        if let Err(error) = apply_status(state, user_id, imposed).await {
            warn!(%error, %user_id, "afk presence not applied");
        }
    }
    Ok(status)
}

pub async fn end_absence(
    state: &AppState,
    user_id: UserId,
    place: Option<Place>,
) -> AppResult<Option<AfkReturnEvent>> {
    let _turn = state.afk.turn().await;
    let entry = state.afk.take(user_id);
    let pool = &state.db.pool;
    let returned_at = AppState::now_secs() as i64;
    let ended = match repo::end_absence(
        pool,
        user_id,
        entry.as_ref().map(|entry| entry.absence),
        returned_at,
    )
    .await
    {
        Ok(ended) => ended,
        Err(error) => {
            if let Some(entry) = entry {
                state.afk.set(user_id, entry);
            }
            return Err(error.into());
        }
    };
    let Some((stored, recorded)) = ended else {
        return Ok(None);
    };
    match users::presence_status(pool, user_id).await {
        Ok(current) => {
            let restored = stored
                .previous_status
                .as_deref()
                .and_then(PresenceStatus::parse)
                .unwrap_or_default();
            if current == PresenceStatus::Idle && restored != PresenceStatus::Idle {
                if let Err(error) = apply_status(state, user_id, restored).await {
                    warn!(%error, %user_id, "presence not restored after an absence");
                }
            }
        }
        Err(error) => warn!(%error, %user_id, "presence not read after an absence"),
    }
    let mentions = if recorded == 0 {
        0
    } else {
        match afk_recap(state, user_id).await {
            Ok(recap) => recap.mentions.len() as i64,
            Err(error) => {
                warn!(%error, %user_id, "afk recap not counted after an absence");
                recorded
            }
        }
    };
    let (guild_id, channel_id, dm_id) = place.map(Place::parts).unwrap_or_default();
    let event = AfkReturnEvent {
        reason: stored.reason,
        since: stored.since,
        returned_at,
        mentions,
        missed: stored.missed,
        guild_id,
        channel_id,
        dm_id,
    };
    let _ = state.events.send(GatewayEvent::user(
        user_id,
        AFK_RETURN,
        GatewayEvent::payload(&event),
    ));
    Ok(Some(event))
}

pub async fn after_message(
    state: &AppState,
    author: UserId,
    reached: &[UserId],
    place: Place,
    message_id: MessageId,
    returns: bool,
) {
    if state.afk.is_empty() {
        return;
    }
    if returns && state.afk.contains(author) {
        if let Err(error) = end_absence(state, author, Some(place)).await {
            warn!(%error, %author, "afk status not cleared after a message");
        }
    }
    let others: Vec<UserId> = reached
        .iter()
        .copied()
        .filter(|id| *id != author)
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    let away = state.afk.among(&others);
    if away.is_empty() {
        return;
    }
    let (guild_id, channel_id, dm_id) = place.parts();
    let created_at = AppState::now_secs() as i64;
    let rows: Vec<AfkMentionRow> = away
        .iter()
        .map(|(target, entry)| AfkMentionRow {
            user_id: *target,
            message_id,
            absence_id: entry.absence,
            guild_id,
            channel_id,
            dm_id,
            author_id: author,
            created_at,
        })
        .collect();
    let pool = state.db.pool.clone();
    tokio::spawn(async move {
        for row in rows {
            if let Err(error) = repo::record_mention(&pool, &row, AFK_MENTIONS_MAX).await {
                warn!(%error, user_id = %row.user_id, "afk mention not recorded");
            }
        }
    });
    let users: Vec<AfkNoticeUser> = away
        .into_iter()
        .filter(|(target, _)| {
            state.rate_limiter.allow(
                &format!("afk-notice:{author}:{target}"),
                AFK_NOTICE_LIMIT,
                AFK_NOTICE_WINDOW,
            )
        })
        .map(|(user_id, entry)| AfkNoticeUser {
            user_id,
            reason: entry.status.reason,
            since: entry.status.since,
            until: entry.status.until,
        })
        .collect();
    if users.is_empty() {
        return;
    }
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

pub async fn afk_recap(state: &AppState, user_id: UserId) -> AppResult<AfkRecap> {
    let pool = &state.db.pool;
    let rows = repo::mentions_of(pool, user_id).await?;
    let absence = state.afk.get(user_id);
    if rows.is_empty() {
        return Ok(AfkRecap {
            absence,
            mentions: Vec::new(),
        });
    }
    let conversations: HashSet<ChannelId> = dms::conversation_ids(pool, user_id)
        .await?
        .into_iter()
        .collect();
    let mut visible: HashMap<GuildId, HashSet<ChannelId>> = HashMap::new();
    let mut in_channels: Vec<MessageId> = Vec::new();
    let mut in_dms: Vec<MessageId> = Vec::new();
    let mut kept: Vec<&AfkMentionRow> = Vec::new();
    for row in &rows {
        let open = match (row.guild_id, row.channel_id, row.dm_id) {
            (Some(guild_id), Some(channel_id), None) => {
                let seen = match visible.entry(guild_id) {
                    Entry::Occupied(known) => known.into_mut(),
                    Entry::Vacant(slot) => slot.insert(
                        roles::visible_channel_ids(pool, guild_id, user_id)
                            .await?
                            .unwrap_or_default()
                            .into_iter()
                            .collect(),
                    ),
                };
                let open = seen.contains(&channel_id);
                if open {
                    in_channels.push(row.message_id);
                }
                open
            }
            (None, None, Some(dm_id)) => {
                let open = conversations.contains(&dm_id);
                if open {
                    in_dms.push(row.message_id);
                }
                open
            }
            _ => false,
        };
        if open {
            kept.push(row);
        }
    }
    let mut excerpts: HashMap<MessageId, String> = HashMap::new();
    for message in messages::by_ids(pool, &in_channels).await? {
        if message.thread_id.is_none() {
            excerpts.insert(message.id, afk_excerpt(&message.content));
        }
    }
    for message in dms::messages_by_ids(pool, &in_dms).await? {
        let excerpt = if message.encrypted.is_some() {
            AFK_ENCRYPTED_EXCERPT.to_string()
        } else {
            afk_excerpt(&message.content)
        };
        excerpts.insert(message.id, excerpt);
    }
    let mentions = kept
        .into_iter()
        .filter_map(|row| {
            excerpts.remove(&row.message_id).map(|excerpt| AfkMention {
                message_id: row.message_id,
                guild_id: row.guild_id,
                channel_id: row.channel_id,
                dm_id: row.dm_id,
                author_id: row.author_id,
                created_at: row.created_at,
                excerpt,
            })
        })
        .collect();
    Ok(AfkRecap { absence, mentions })
}

pub async fn forget_afk_recap(state: &AppState, user_id: UserId) -> AppResult<u64> {
    let keep = state.afk.entry(user_id).map(|entry| entry.absence);
    Ok(repo::forget_mentions(&state.db.pool, user_id, keep).await?)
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

    fn away(reason: &str, since: i64, absence: i64) -> AfkEntry {
        AfkEntry {
            status: AfkStatus {
                reason: reason.into(),
                since,
                until: None,
            },
            absence,
        }
    }

    #[test]
    fn the_afk_book_answers_only_for_listed_users() {
        let book = AfkBook::default();
        assert!(book.is_empty());
        let alice = UserId::from_u64(1);
        let bob = UserId::from_u64(2);
        book.set(alice, away("café", 10, 7));
        assert!(book.contains(alice));
        assert_eq!(book.among(&[bob, alice]).len(), 1);
        assert_eq!(book.entry(alice).map(|entry| entry.absence), Some(7));
        assert_eq!(book.take(alice).map(|entry| entry.status.since), Some(10));
        assert!(!book.remove(alice));
        book.replace_all([(bob, away("", 1, 1))]);
        assert_eq!(book.get(bob).map(|status| status.since), Some(1));
    }

    #[test]
    fn only_an_online_member_is_shown_idle_while_away() {
        assert_eq!(
            imposed_status(PresenceStatus::Online),
            Some(PresenceStatus::Idle)
        );
        for kept in [
            PresenceStatus::Idle,
            PresenceStatus::Dnd,
            PresenceStatus::Offline,
        ] {
            assert_eq!(imposed_status(kept), None, "{kept:?}");
        }
    }

    #[tokio::test]
    async fn absence_turns_are_taken_one_at_a_time() {
        let book = std::sync::Arc::new(AfkBook::default());
        let first = book.turn().await;
        let waiting = {
            let book = book.clone();
            tokio::spawn(async move {
                let _second = book.turn().await;
                book.set(UserId::from_u64(3), away("après", 2, 2));
            })
        };
        tokio::time::sleep(Duration::from_millis(30)).await;
        assert!(!book.contains(UserId::from_u64(3)));
        drop(first);
        waiting.await.expect("second turn");
        assert!(book.contains(UserId::from_u64(3)));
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
