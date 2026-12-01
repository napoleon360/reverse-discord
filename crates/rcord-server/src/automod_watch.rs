use rcord_proto::automod::{
    similarity_percent, AUTOMOD_RAID_WINDOW_MAX_SECS, AUTOMOD_SPAM_WINDOW_MAX_SECS,
};
use rcord_proto::ids::{GuildId, UserId};
use std::collections::{HashMap, VecDeque};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

pub const SPAM_ENTRIES_PER_AUTHOR: usize = 12;
pub const SPAM_AUTHORS_MAX: usize = 4_096;
pub const JOINS_PER_GUILD: usize = 600;
pub const JOIN_GUILDS_MAX: usize = 2_048;

const SPAM_HORIZON: Duration = Duration::from_secs(AUTOMOD_SPAM_WINDOW_MAX_SECS as u64);
const JOIN_HORIZON: Duration = Duration::from_secs(AUTOMOD_RAID_WINDOW_MAX_SECS as u64);

type AuthorKey = (GuildId, UserId);

#[derive(Default)]
pub struct SpamWatch {
    authors: Mutex<HashMap<AuthorKey, VecDeque<(Instant, String)>>>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SpamHistory {
    earlier: Vec<(Duration, String)>,
}

impl SpamHistory {
    pub fn similar(&self, print: &str, window: Duration, threshold: u32) -> usize {
        self.earlier
            .iter()
            .filter(|(age, _)| *age <= window)
            .filter(|(_, earlier)| similarity_percent(earlier, print) >= threshold)
            .count()
    }

    pub fn len(&self) -> usize {
        self.earlier.len()
    }

    pub fn is_empty(&self) -> bool {
        self.earlier.is_empty()
    }
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl SpamWatch {
    pub fn observe(
        &self,
        guild_id: GuildId,
        author: UserId,
        print: &str,
        now: Instant,
    ) -> SpamHistory {
        let mut authors = locked(&self.authors);
        let entries = authors.entry((guild_id, author)).or_default();
        entries.retain(|(at, _)| now.saturating_duration_since(*at) <= SPAM_HORIZON);
        let earlier = entries
            .iter()
            .map(|(at, earlier)| (now.saturating_duration_since(*at), earlier.clone()))
            .collect();
        entries.push_back((now, print.to_string()));
        while entries.len() > SPAM_ENTRIES_PER_AUTHOR {
            entries.pop_front();
        }
        if authors.len() > SPAM_AUTHORS_MAX {
            authors.retain(|_, entries| {
                entries
                    .back()
                    .is_some_and(|(at, _)| now.saturating_duration_since(*at) <= SPAM_HORIZON)
            });
            while authors.len() > SPAM_AUTHORS_MAX {
                let stalest = authors
                    .iter()
                    .min_by_key(|(key, entries)| {
                        (
                            entries.back().map(|(at, _)| *at),
                            key.0.as_u64(),
                            key.1.as_u64(),
                        )
                    })
                    .map(|(key, _)| *key);
                match stalest {
                    Some(key) => {
                        authors.remove(&key);
                    }
                    None => break,
                }
            }
        }
        SpamHistory { earlier }
    }

    pub fn forget(&self, guild_id: GuildId, author: UserId) {
        locked(&self.authors).remove(&(guild_id, author));
    }

    pub fn tracked(&self) -> usize {
        locked(&self.authors).len()
    }
}

#[derive(Default)]
pub struct JoinWatch {
    guilds: Mutex<HashMap<GuildId, VecDeque<Instant>>>,
}

impl JoinWatch {
    pub fn record(&self, guild_id: GuildId, now: Instant) -> Vec<Duration> {
        let mut guilds = locked(&self.guilds);
        let joins = guilds.entry(guild_id).or_default();
        joins.retain(|at| now.saturating_duration_since(*at) <= JOIN_HORIZON);
        joins.push_back(now);
        while joins.len() > JOINS_PER_GUILD {
            joins.pop_front();
        }
        let ages = joins
            .iter()
            .map(|at| now.saturating_duration_since(*at))
            .collect();
        if guilds.len() > JOIN_GUILDS_MAX {
            guilds.retain(|_, joins| {
                joins
                    .back()
                    .is_some_and(|at| now.saturating_duration_since(*at) <= JOIN_HORIZON)
            });
            while guilds.len() > JOIN_GUILDS_MAX {
                let stalest = guilds
                    .iter()
                    .min_by_key(|(guild, joins)| (joins.back().copied(), guild.as_u64()))
                    .map(|(guild, _)| *guild);
                match stalest {
                    Some(guild) => {
                        guilds.remove(&guild);
                    }
                    None => break,
                }
            }
        }
        ages
    }

    pub fn clear(&self, guild_id: GuildId) {
        locked(&self.guilds).remove(&guild_id);
    }
}

pub fn joins_within(ages: &[Duration], window: Duration) -> usize {
    ages.iter().filter(|age| **age <= window).count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use rcord_proto::automod::spam_print;

    const GUILD: GuildId = GuildId::from_u64(1);
    const ALICE: UserId = UserId::from_u64(2);
    const BOB: UserId = UserId::from_u64(3);

    #[test]
    fn spam_history_is_per_author_bounded_and_ages_out() {
        let watch = SpamWatch::default();
        let start = Instant::now();
        let print = spam_print("Gagnez des cryptos maintenant").expect("print");
        for step in 0..15u64 {
            watch.observe(GUILD, ALICE, &print, start + Duration::from_secs(step));
        }
        let history = watch.observe(GUILD, ALICE, &print, start + Duration::from_secs(15));
        assert_eq!(history.len(), SPAM_ENTRIES_PER_AUTHOR);
        assert_eq!(history.similar(&print, Duration::from_secs(5), 85), 5);
        assert!(watch
            .observe(GUILD, BOB, &print, start + Duration::from_secs(15))
            .is_empty());
        let late = start + SPAM_HORIZON + Duration::from_secs(60);
        assert!(watch.observe(GUILD, ALICE, &print, late).is_empty());
        watch.forget(GUILD, ALICE);
        assert_eq!(watch.tracked(), 1);
    }

    #[test]
    fn the_author_table_never_exceeds_its_cap() {
        let watch = SpamWatch::default();
        let now = Instant::now();
        for id in 0..(SPAM_AUTHORS_MAX as u64 + 50) {
            watch.observe(GUILD, UserId::from_u64(id + 10), "bonjour", now);
        }
        assert!(watch.tracked() <= SPAM_AUTHORS_MAX);
    }

    #[test]
    fn joins_are_counted_inside_each_rule_window() {
        let watch = JoinWatch::default();
        let start = Instant::now();
        for step in 0..8u64 {
            watch.record(GUILD, start + Duration::from_secs(step * 10));
        }
        let ages = watch.record(GUILD, start + Duration::from_secs(80));
        assert_eq!(joins_within(&ages, Duration::from_secs(30)), 4);
        assert_eq!(joins_within(&ages, Duration::from_secs(3_600)), 9);
        let much_later = start + JOIN_HORIZON + Duration::from_secs(200);
        assert_eq!(watch.record(GUILD, much_later).len(), 1);
        watch.clear(GUILD);
        assert_eq!(watch.record(GUILD, much_later).len(), 1);
    }
}
