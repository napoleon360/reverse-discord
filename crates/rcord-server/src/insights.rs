use crate::state::AppState;
use rcord_db::repos::insights::{self, Batch, DayCount, RoomCount};
use rcord_proto::ids::{ChannelId, GuildId, UserId};
use rcord_proto::insights::{day_of, InsightsSettings, DAY_SECS, HOUR_SECS};
use std::collections::hash_map::RandomState;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::hash::BuildHasher;
use std::sync::{Mutex, MutexGuard, PoisonError};
use tracing::warn;

pub const FLUSH_EVERY_SECS: i64 = 300;
const SAMPLE_MAX_SECS: i64 = 60;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Seated {
    pub user_id: UserId,
    pub guild_id: GuildId,
    pub channel_id: ChannelId,
    pub for_secs: i64,
}

#[derive(Default)]
struct Tally {
    pending: DayCount,
    secret: RandomState,
    authors: HashSet<u64>,
    voices: HashSet<u64>,
}

impl Tally {
    fn room(&mut self, channel_id: ChannelId) -> &mut RoomCount {
        self.pending.rooms.entry(channel_id).or_default()
    }

    fn take(&mut self, started_at: i64) -> DayCount {
        DayCount {
            started_at,
            active_authors: i64::try_from(self.authors.len()).unwrap_or(i64::MAX),
            voice_users: i64::try_from(self.voices.len()).unwrap_or(i64::MAX),
            ..std::mem::take(&mut self.pending)
        }
    }

    fn give_back(&mut self, count: &DayCount) {
        for (channel_id, lost) in &count.rooms {
            let room = self.room(*channel_id);
            room.messages += lost.messages;
            room.voice_secs += lost.voice_secs;
        }
        for (hour, messages) in &count.hours {
            *self.pending.hours.entry(*hour).or_default() += messages;
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Followed {
    started_at: Option<i64>,
    updated_at: i64,
}

#[derive(Default)]
struct Book {
    followed: HashMap<GuildId, Followed>,
    days: BTreeMap<(GuildId, i64), Tally>,
    seats: HashSet<(UserId, ChannelId)>,
    sampled_at: Option<i64>,
    flushed_at: Option<i64>,
    settled: Option<i64>,
}

impl Book {
    fn started(&self, guild_id: GuildId) -> Option<i64> {
        self.followed.get(&guild_id)?.started_at
    }
}

#[derive(Default)]
pub struct Insights {
    book: Mutex<Book>,
}

impl Insights {
    fn book(&self) -> MutexGuard<'_, Book> {
        self.book.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn follow(&self, settings: &InsightsSettings) {
        let mut book = self.book();
        let known = book
            .followed
            .get(&settings.guild_id)
            .copied()
            .unwrap_or_default();
        if settings.updated_at <= known.updated_at {
            return;
        }
        if settings.started_at != known.started_at {
            book.days
                .retain(|(owner, _), _| *owner != settings.guild_id);
        }
        book.followed.insert(
            settings.guild_id,
            Followed {
                started_at: settings.started_at,
                updated_at: settings.updated_at,
            },
        );
    }

    pub fn counted_at(&self) -> Option<i64> {
        self.book().flushed_at
    }

    pub fn message(&self, guild_id: GuildId, channel_id: ChannelId, author: UserId, now: i64) {
        let mut book = self.book();
        if book.started(guild_id).is_none() {
            return;
        }
        let tally = book.days.entry((guild_id, day_of(now))).or_default();
        tally.room(channel_id).messages += 1;
        let hour = now.rem_euclid(DAY_SECS) / HOUR_SECS;
        *tally.pending.hours.entry(hour).or_default() += 1;
        let author = tally.secret.hash_one(author);
        tally.authors.insert(author);
    }

    pub fn sample(&self, seated: &[Seated], now: i64) {
        let mut book = self.book();
        let before = book.sampled_at.replace(now);
        let known = std::mem::take(&mut book.seats);
        let elapsed = before.map_or(0, |before| (now - before).clamp(0, SAMPLE_MAX_SECS));
        for seat in seated {
            if book.started(seat.guild_id).is_none() {
                continue;
            }
            let place = (seat.user_id, seat.channel_id);
            book.seats.insert(place);
            let present = if known.contains(&place) {
                elapsed
            } else {
                seat.for_secs.clamp(0, elapsed)
            };
            let midnight = day_of(now) * DAY_SECS;
            let today = present.min(now - midnight);
            for (day, secs) in [(day_of(now) - 1, present - today), (day_of(now), today)] {
                if secs == 0 {
                    continue;
                }
                let tally = book.days.entry((seat.guild_id, day)).or_default();
                tally.room(seat.channel_id).voice_secs += secs;
                let voice = tally.secret.hash_one(seat.user_id);
                tally.voices.insert(voice);
            }
        }
    }

    fn take(&self) -> Batch {
        let mut book = self.book();
        let Book { followed, days, .. } = &mut *book;
        days.iter_mut()
            .filter(|(_, tally)| !tally.pending.is_empty())
            .filter_map(|(place, tally)| {
                let started_at = followed.get(&place.0)?.started_at?;
                Some((*place, tally.take(started_at)))
            })
            .collect()
    }

    fn give_back(&self, batch: &Batch) {
        let mut book = self.book();
        for (place, count) in batch {
            if book.started(place.0) == Some(count.started_at) {
                book.days.entry(*place).or_default().give_back(count);
            }
        }
    }

    fn written(&self, now: i64) {
        let mut book = self.book();
        book.flushed_at = Some(now);
        book.days
            .retain(|(_, day), tally| *day >= day_of(now) || !tally.pending.is_empty());
    }

    fn flush_due(&self, now: i64) -> bool {
        self.book().flushed_at.is_none_or(|before| {
            now - before >= FLUSH_EVERY_SECS || now < before || day_of(before) != day_of(now)
        })
    }

    fn settle_due(&self, now: i64) -> bool {
        self.book().settled != Some(day_of(now))
    }
}

pub async fn recall(state: &AppState) -> sqlx::Result<()> {
    for settings in insights::every_setting(&state.db.pool).await? {
        state.insights.follow(&settings);
    }
    Ok(())
}

pub async fn flush(state: &AppState, now: i64) -> sqlx::Result<()> {
    let batch = state.insights.take();
    if !batch.is_empty() {
        if let Err(error) = insights::record(&state.db.pool, &batch).await {
            state.insights.give_back(&batch);
            return Err(error);
        }
    }
    state.insights.written(now);
    Ok(())
}

async fn advance(state: &AppState, now: i64) -> sqlx::Result<()> {
    state.insights.sample(&state.voice.guild_seats(), now);
    if state.insights.flush_due(now) {
        recall(state).await?;
        flush(state, now).await?;
    }
    if state.insights.settle_due(now) {
        insights::settle(&state.db.pool, now).await?;
        state.insights.book().settled = Some(day_of(now));
    }
    Ok(())
}

pub async fn tick(state: &AppState, now: i64) {
    if let Err(error) = advance(state, now).await {
        warn!(%error, "server statistics could not be written, trying again");
    }
}

pub async fn wind_down(state: &AppState, now: i64) {
    state.insights.sample(&state.voice.guild_seats(), now);
    if let Err(error) = flush(state, now).await {
        warn!(%error, "the last server statistics could not be written");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GUILD: GuildId = GuildId::from_u64(10);
    const QUIET: GuildId = GuildId::from_u64(11);
    const GENERAL: ChannelId = ChannelId::from_u64(20);
    const LOBBY: ChannelId = ChannelId::from_u64(21);
    const NOON: i64 = 20_000 * DAY_SECS + 12 * HOUR_SECS;

    fn user(id: u64) -> UserId {
        UserId::from_u64(id)
    }

    fn seat(id: u64, for_secs: i64) -> Seated {
        Seated {
            user_id: user(id),
            guild_id: GUILD,
            channel_id: LOBBY,
            for_secs,
        }
    }

    fn choice(started_at: Option<i64>, updated_at: i64) -> InsightsSettings {
        InsightsSettings {
            guild_id: GUILD,
            enabled: started_at.is_some(),
            keep_days: 180,
            started_at,
            updated_at,
        }
    }

    fn counting() -> Insights {
        let insights = Insights::default();
        insights.follow(&choice(Some(NOON), NOON));
        insights
    }

    #[test]
    fn messages_add_up_by_room_and_hour_and_authors_count_once() {
        let insights = counting();
        for id in [1, 1, 2] {
            insights.message(GUILD, GENERAL, user(id), NOON);
        }
        insights.message(QUIET, GENERAL, user(1), NOON);
        let batch = insights.take();
        assert_eq!(batch.len(), 1, "a server that never asked is not counted");
        let day = &batch[&(GUILD, 20_000)];
        assert_eq!((day.rooms[&GENERAL].messages, day.active_authors), (3, 2));
        assert_eq!(day.hours, BTreeMap::from([(12, 3)]));
        assert!(insights.take().is_empty(), "nothing is written twice");
        insights.message(GUILD, GENERAL, user(3), NOON + 60);
        let day = &insights.take()[&(GUILD, 20_000)];
        assert_eq!((day.rooms[&GENERAL].messages, day.active_authors), (1, 3));
    }

    #[test]
    fn a_failed_write_loses_nothing_and_a_closed_day_forgets_its_people() {
        let insights = counting();
        insights.message(GUILD, GENERAL, user(1), NOON);
        let lost = insights.take();
        insights.message(GUILD, GENERAL, user(2), NOON);
        insights.give_back(&lost);
        let whole = insights.take();
        let day = &whole[&(GUILD, 20_000)];
        assert_eq!((day.rooms[&GENERAL].messages, day.hours[&12]), (2, 2));
        insights.written(NOON + 1);
        assert_eq!(insights.book().days.len(), 1);
        insights.written(NOON + DAY_SECS);
        assert!(insights.book().days.is_empty());
        insights.message(GUILD, GENERAL, user(1), NOON);
        insights.follow(&choice(None, NOON + 1));
        assert!(insights.book().days.is_empty(), "a stop forgets at once");
        insights.give_back(&lost);
        assert!(insights.take().is_empty());
    }

    #[test]
    fn the_latest_choice_wins_whatever_the_order_it_is_heard_in() {
        let insights = counting();
        insights.message(GUILD, GENERAL, user(1), NOON);
        let lost = insights.take();
        insights.message(GUILD, GENERAL, user(1), NOON);
        insights.follow(&choice(Some(NOON + 2), NOON + 2));
        assert!(
            insights.take().is_empty(),
            "a new count keeps nothing of the one before"
        );
        insights.follow(&choice(None, NOON + 1));
        insights.follow(&choice(Some(NOON), NOON));
        insights.message(GUILD, GENERAL, user(2), NOON + 3);
        insights.give_back(&lost);
        let day = &insights.take()[&(GUILD, 20_000)];
        assert_eq!(
            (
                day.started_at,
                day.rooms[&GENERAL].messages,
                day.active_authors
            ),
            (NOON + 2, 1, 1),
            "an older stop heard late does not close the count"
        );
        insights.follow(&choice(None, NOON + 4));
        insights.follow(&choice(Some(NOON + 2), NOON + 2));
        insights.message(GUILD, GENERAL, user(2), NOON + 5);
        assert!(
            insights.take().is_empty(),
            "an older start heard late does not reopen it"
        );
    }

    #[test]
    fn two_days_never_name_a_person_the_same_way() {
        let insights = counting();
        insights.message(GUILD, GENERAL, user(1), NOON);
        insights.message(GUILD, GENERAL, user(1), NOON + DAY_SECS);
        let book = insights.book();
        let names: Vec<&HashSet<u64>> = book.days.values().map(|tally| &tally.authors).collect();
        assert_eq!(names.len(), 2);
        assert!(names[0].is_disjoint(names[1]));
        assert!(names.iter().all(|day| !day.contains(&1)));
    }

    #[test]
    fn time_in_a_voice_room_is_counted_between_two_samples_and_split_at_midnight() {
        let insights = counting();
        insights.sample(&[seat(1, 500)], NOON);
        assert!(
            insights.take().is_empty(),
            "the first sample starts the clock"
        );
        insights.sample(&[seat(1, 515), seat(2, 4), seat(3, 0)], NOON + 15);
        let day = &insights.take()[&(GUILD, 20_000)];
        assert_eq!((day.rooms[&LOBBY].voice_secs, day.voice_users), (19, 2));
        insights.sample(&[seat(1, 9_000)], NOON + 9_000);
        let day = &insights.take()[&(GUILD, 20_000)];
        assert_eq!(
            day.rooms[&LOBBY].voice_secs, SAMPLE_MAX_SECS,
            "a sleeping computer adds no hours"
        );

        let midnight = 20_001 * DAY_SECS;
        insights.sample(&[seat(1, 1)], midnight - 10);
        insights.take();
        insights.sample(&[seat(1, 1)], midnight + 5);
        let batch = insights.take();
        assert_eq!(batch[&(GUILD, 20_000)].rooms[&LOBBY].voice_secs, 10);
        assert_eq!(batch[&(GUILD, 20_001)].rooms[&LOBBY].voice_secs, 5);
        insights.sample(&[seat(1, 1)], midnight);
        assert!(
            insights.take().is_empty(),
            "a clock that goes back adds nothing"
        );
    }

    #[test]
    fn figures_are_written_every_five_minutes_and_when_the_day_changes() {
        let insights = counting();
        assert!(insights.flush_due(NOON) && insights.settle_due(NOON));
        insights.written(NOON);
        assert!(!insights.flush_due(NOON + FLUSH_EVERY_SECS - 1));
        assert!(insights.flush_due(NOON + FLUSH_EVERY_SECS));
        insights.written(20_001 * DAY_SECS - 5);
        assert!(insights.flush_due(20_001 * DAY_SECS));
    }
}
