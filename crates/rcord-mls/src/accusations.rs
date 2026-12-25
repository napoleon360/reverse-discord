use std::collections::{BTreeMap, BTreeSet};

use crate::{DEMOTION_REPORTERS, REPORTER_ACCUSATIONS};

#[derive(Default)]
struct Tally {
    against: BTreeMap<u64, usize>,
    by: BTreeMap<u64, usize>,
}

impl Tally {
    fn count(&mut self, reporter: u64, accused: u64) -> bool {
        let against = self.against.entry(accused).or_default();
        let by = self.by.entry(reporter).or_default();
        let counted = *against < DEMOTION_REPORTERS && *by < REPORTER_ACCUSATIONS;
        if counted {
            *against += 1;
            *by += 1;
        }
        counted
    }

    fn enough(&self, accused: u64) -> bool {
        self.against
            .get(&accused)
            .is_some_and(|reporters| *reporters >= DEMOTION_REPORTERS)
    }
}

struct Accusation {
    reporter: u64,
    accused: u64,
    counted: bool,
}

#[derive(Default)]
pub(crate) struct Accusations {
    list: Vec<Accusation>,
    reporters: BTreeMap<u64, BTreeSet<u64>>,
    ever: Tally,
    seated: Tally,
    present: BTreeSet<u64>,
    unsettled: bool,
}

impl Accusations {
    pub(crate) fn add(&mut self, reporter: u64, accused: u64, seated: bool) {
        if !self.reporters.entry(accused).or_default().insert(reporter) {
            return;
        }
        let counted = self.ever.count(reporter, accused);
        if seated {
            self.seated.count(reporter, accused);
        }
        self.unsettled |= !self.present.contains(&accused) || !self.present.contains(&reporter);
        self.list.push(Accusation {
            reporter,
            accused,
            counted,
        });
    }

    pub(crate) fn made(&self, reporter: u64, accused: u64) -> bool {
        self.reporters
            .get(&accused)
            .is_some_and(|reporters| reporters.contains(&reporter))
    }

    pub(crate) fn contested(&self, user: u64) -> bool {
        self.ever.enough(user)
    }

    pub(crate) fn demoted(&self, user: u64) -> bool {
        self.seated.enough(user)
    }

    pub(crate) fn all_demoted(&self) -> BTreeSet<u64> {
        self.seated
            .against
            .keys()
            .copied()
            .filter(|user| self.demoted(*user))
            .collect()
    }

    pub(crate) fn seat(&mut self, seated: impl Fn(u64) -> bool) {
        self.seated = Tally::default();
        for one in self.list.iter().filter(|one| seated(one.reporter)) {
            self.seated.count(one.reporter, one.accused);
        }
    }

    pub(crate) fn keep(&mut self, present: &BTreeSet<u64>) -> bool {
        if !self.unsettled && self.present == *present {
            return false;
        }
        self.present.clone_from(present);
        self.list.retain(|one| {
            present.contains(&one.accused) && (present.contains(&one.reporter) || one.counted)
        });
        self.ever = Tally::default();
        self.reporters.clear();
        self.unsettled = false;
        for one in &mut self.list {
            one.counted = self.ever.count(one.reporter, one.accused);
            self.reporters
                .entry(one.accused)
                .or_default()
                .insert(one.reporter);
            self.unsettled |= !one.counted && !present.contains(&one.reporter);
        }
        true
    }
}

#[cfg(test)]
impl Accusations {
    pub(crate) fn pairs(&self) -> Vec<(u64, u64)> {
        self.list
            .iter()
            .map(|one| (one.reporter, one.accused))
            .collect()
    }

    pub(crate) fn assert_matches_a_full_recount(&self, seated: impl Fn(u64) -> bool) {
        let pairs = self.pairs();
        let sitting: Vec<(u64, u64)> = pairs
            .iter()
            .copied()
            .filter(|(reporter, _)| seated(*reporter))
            .collect();
        let (ever, now) = (recount(&pairs), recount(&sitting));
        let accused: BTreeSet<u64> = pairs.iter().map(|(_, accused)| *accused).collect();
        for user in &accused {
            assert_eq!(self.contested(*user), enough(&ever, *user));
            assert_eq!(self.demoted(*user), enough(&now, *user));
        }
        let demoted: BTreeSet<u64> = accused
            .into_iter()
            .filter(|user| enough(&now, *user))
            .collect();
        assert_eq!(self.all_demoted(), demoted);
    }
}

#[cfg(test)]
fn recount(pairs: &[(u64, u64)]) -> Vec<(u64, u64)> {
    let mut counted: Vec<(u64, u64)> = Vec::new();
    for (reporter, accused) in pairs.iter().copied() {
        let against = counted.iter().filter(|one| one.1 == accused).count();
        let by = counted.iter().filter(|one| one.0 == reporter).count();
        if against < DEMOTION_REPORTERS && by < REPORTER_ACCUSATIONS {
            counted.push((reporter, accused));
        }
    }
    counted
}

#[cfg(test)]
fn enough(counted: &[(u64, u64)], user: u64) -> bool {
    counted.iter().filter(|one| one.1 == user).count() >= DEMOTION_REPORTERS
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recovery::Dice;

    #[test]
    fn tallies_kept_up_to_date_match_a_full_recount_whoever_comes_and_goes() {
        let mut settled = 0;
        for seed in 1..=150u64 {
            let mut dice = Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
            let people = 3 + dice.roll(7);
            let mut present: BTreeSet<u64> = BTreeSet::new();
            let mut seats: BTreeSet<u64> = BTreeSet::new();
            let mut kept = Accusations::default();
            let mut pairs: Vec<(u64, u64)> = Vec::new();
            for _ in 0..200 {
                let user = dice.roll(people);
                let mut moved = false;
                match dice.roll(10) {
                    0 if !present.remove(&user) => {
                        present.insert(user);
                    }
                    0 => moved = seats.remove(&user),
                    1 if present.contains(&user) => {
                        moved = true;
                        if !seats.remove(&user) {
                            seats.insert(user);
                        }
                    }
                    2 | 3 => {
                        let counted = recount(&pairs);
                        pairs.retain(|one| {
                            present.contains(&one.1)
                                && (present.contains(&one.0) || counted.contains(one))
                        });
                        moved = kept.keep(&present);
                        settled += u64::from(!moved);
                        assert_eq!(kept.pairs(), pairs, "seed {seed}");
                    }
                    _ => {
                        let accused = dice.roll(people);
                        if user != accused && !pairs.contains(&(user, accused)) {
                            pairs.push((user, accused));
                        }
                        if user != accused {
                            kept.add(user, accused, seats.contains(&user));
                        }
                    }
                }
                if moved {
                    kept.seat(|user| seats.contains(&user));
                }
                for reporter in 0..people {
                    for accused in 0..people {
                        assert_eq!(
                            kept.made(reporter, accused),
                            pairs.contains(&(reporter, accused))
                        );
                    }
                }
                kept.assert_matches_a_full_recount(|user| seats.contains(&user));
            }
        }
        assert!(settled > 0, "a sweep that has nothing to drop is skipped");
    }
}
