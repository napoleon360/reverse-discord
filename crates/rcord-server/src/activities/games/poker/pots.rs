use serde::Serialize;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Pot {
    pub amount: u64,
    pub eligible: Vec<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Share {
    pub index: usize,
    pub amount: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Award {
    pub amount: u64,
    pub eligible: Vec<usize>,
    pub winners: Vec<Share>,
    pub score: Option<u32>,
}

pub fn build(totals: &[u64], folded: &[bool]) -> Vec<Pot> {
    let live = |index: usize| !folded.get(index).copied().unwrap_or(true);
    let mut levels: Vec<u64> = totals
        .iter()
        .enumerate()
        .filter(|(index, total)| live(*index) && **total > 0)
        .map(|(_, total)| *total)
        .collect();
    levels.sort_unstable();
    levels.dedup();
    let mut pots: Vec<Pot> = Vec::new();
    let mut previous = 0u64;
    for level in levels {
        let amount: u64 = totals
            .iter()
            .map(|total| (*total).min(level) - (*total).min(previous))
            .sum();
        let eligible: Vec<usize> = (0..totals.len())
            .filter(|index| live(*index) && totals[*index] >= level)
            .collect();
        if amount > 0 {
            pots.push(Pot { amount, eligible });
        }
        previous = level;
    }
    let rest: u64 = totals
        .iter()
        .map(|total| total.saturating_sub(previous))
        .sum();
    if rest > 0 {
        match pots.last_mut() {
            Some(last) => last.amount += rest,
            None => pots.push(Pot {
                amount: rest,
                eligible: (0..totals.len()).filter(|index| live(*index)).collect(),
            }),
        }
    }
    pots
}

pub fn award(pots: &[Pot], scores: &[Option<u32>], order: &[usize]) -> Vec<Award> {
    let rank_of = |index: usize| {
        order
            .iter()
            .position(|candidate| *candidate == index)
            .unwrap_or(usize::MAX)
    };
    pots.iter()
        .map(|pot| {
            let best = pot
                .eligible
                .iter()
                .filter_map(|index| scores.get(*index).copied().flatten())
                .max();
            let mut winners: Vec<usize> = match best {
                Some(best) => pot
                    .eligible
                    .iter()
                    .copied()
                    .filter(|index| scores.get(*index).copied().flatten() == Some(best))
                    .collect(),
                None => pot.eligible.clone(),
            };
            winners.sort_by_key(|index| rank_of(*index));
            let count = winners.len().max(1) as u64;
            let base = pot.amount / count;
            let odd = pot.amount % count;
            let shares = winners
                .iter()
                .enumerate()
                .map(|(position, index)| Share {
                    index: *index,
                    amount: base + u64::from((position as u64) < odd),
                })
                .collect();
            Award {
                amount: pot.amount,
                eligible: pot.eligible.clone(),
                winners: shares,
                score: best,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paid(awards: &[Award], players: usize) -> Vec<u64> {
        let mut out = vec![0; players];
        for award in awards {
            for share in &award.winners {
                out[share.index] += share.amount;
            }
        }
        out
    }

    #[test]
    fn three_all_ins_of_different_sizes_make_a_main_pot_and_two_side_pots() {
        let totals = [100, 250, 600, 600];
        let folded = [false, false, false, false];
        let pots = build(&totals, &folded);
        assert_eq!(
            pots,
            vec![
                Pot {
                    amount: 400,
                    eligible: vec![0, 1, 2, 3]
                },
                Pot {
                    amount: 450,
                    eligible: vec![1, 2, 3]
                },
                Pot {
                    amount: 700,
                    eligible: vec![2, 3]
                },
            ]
        );
        assert_eq!(pots.iter().map(|pot| pot.amount).sum::<u64>(), 1_550);
        let scores = [Some(900), Some(500), Some(100), Some(300)];
        let awards = award(&pots, &scores, &[0, 1, 2, 3]);
        assert_eq!(paid(&awards, 4), vec![400, 450, 0, 700]);
    }

    #[test]
    fn four_all_ins_and_folded_contributions_feed_the_right_pots() {
        let totals = [50, 120, 300, 500, 200, 80];
        let folded = [false, false, false, false, true, true];
        let pots = build(&totals, &folded);
        assert_eq!(
            pots,
            vec![
                Pot {
                    amount: 300,
                    eligible: vec![0, 1, 2, 3]
                },
                Pot {
                    amount: 310,
                    eligible: vec![1, 2, 3]
                },
                Pot {
                    amount: 440,
                    eligible: vec![2, 3]
                },
                Pot {
                    amount: 200,
                    eligible: vec![3]
                },
            ]
        );
        assert_eq!(
            pots.iter().map(|pot| pot.amount).sum::<u64>(),
            totals.iter().sum::<u64>()
        );
        let scores = [Some(10), Some(10), Some(20), Some(5), None, None];
        let awards = award(&pots, &scores, &[0, 1, 2, 3, 4, 5]);
        assert_eq!(paid(&awards, 6), vec![0, 0, 1_050, 200, 0, 0]);
        let reversed = [Some(40), Some(30), Some(20), Some(10), None, None];
        let awards = award(&pots, &reversed, &[0, 1, 2, 3, 4, 5]);
        assert_eq!(paid(&awards, 6), vec![300, 310, 440, 200, 0, 0]);
    }

    #[test]
    fn a_folded_player_who_put_in_more_than_a_short_all_in_still_pays_into_the_side_pot() {
        let totals = [100, 400, 400];
        let folded = [false, true, false];
        let pots = build(&totals, &folded);
        assert_eq!(
            pots,
            vec![
                Pot {
                    amount: 300,
                    eligible: vec![0, 2]
                },
                Pot {
                    amount: 600,
                    eligible: vec![2]
                },
            ]
        );
        assert!(pots.iter().all(|pot| !pot.eligible.is_empty()));
    }

    #[test]
    fn a_tie_splits_the_pot_and_the_odd_chip_goes_to_the_first_winner_left_of_the_button() {
        let pots = build(&[35, 35, 35], &[false, false, false]);
        assert_eq!(
            pots,
            vec![Pot {
                amount: 105,
                eligible: vec![0, 1, 2]
            }]
        );
        let scores = [Some(7), Some(9), Some(9)];
        let left_of_button = [2, 0, 1];
        let awards = award(&pots, &scores, &left_of_button);
        assert_eq!(paid(&awards, 3), vec![0, 52, 53]);
        assert_eq!(
            awards[0].winners[0],
            Share {
                index: 2,
                amount: 53
            }
        );
        let three_way = build(&[101, 101, 101, 0], &[false, false, false, true]);
        let awards = award(
            &three_way,
            &[Some(5), Some(5), Some(5), None],
            &[1, 2, 3, 0],
        );
        assert_eq!(paid(&awards, 4), vec![101, 101, 101, 0]);
        let odd_pair = build(&[51, 50, 50], &[false, false, false]);
        assert_eq!(odd_pair.iter().map(|pot| pot.amount).sum::<u64>(), 151);
        let awards = award(&odd_pair, &[Some(3), Some(3), Some(3)], &[1, 2, 0]);
        assert_eq!(paid(&awards, 3), vec![51, 50, 50]);
        let five_way = vec![Pot {
            amount: 17,
            eligible: vec![0, 1, 2, 3, 4],
        }];
        let awards = award(&five_way, &[Some(1); 5], &[3, 4, 0, 1, 2]);
        let total: Vec<u64> = paid(&awards, 5);
        assert_eq!(total.iter().sum::<u64>(), 17);
        assert_eq!(total, vec![3, 3, 3, 4, 4]);
    }

    #[test]
    fn nothing_is_lost_when_nobody_but_one_player_remains() {
        let pots = build(&[20, 10, 0], &[false, true, true]);
        assert_eq!(
            pots,
            vec![Pot {
                amount: 30,
                eligible: vec![0]
            }]
        );
        let awards = award(&pots, &[None, None, None], &[0, 1, 2]);
        assert_eq!(paid(&awards, 3), vec![30, 0, 0]);
    }
}
