use super::cards::Card;
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    HighCard,
    Pair,
    TwoPair,
    Trips,
    Straight,
    Flush,
    FullHouse,
    Quads,
    StraightFlush,
    RoyalFlush,
}

impl Category {
    pub const ALL: [Self; 10] = [
        Self::HighCard,
        Self::Pair,
        Self::TwoPair,
        Self::Trips,
        Self::Straight,
        Self::Flush,
        Self::FullHouse,
        Self::Quads,
        Self::StraightFlush,
        Self::RoyalFlush,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::HighCard => "Carte haute",
            Self::Pair => "Paire",
            Self::TwoPair => "Double paire",
            Self::Trips => "Brelan",
            Self::Straight => "Quinte",
            Self::Flush => "Couleur",
            Self::FullHouse => "Full",
            Self::Quads => "Carré",
            Self::StraightFlush => "Quinte flush",
            Self::RoyalFlush => "Quinte flush royale",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Made {
    pub score: u32,
    pub category: Category,
    pub best: [Card; 5],
    pub ranks: [u8; 5],
}

const ACE: u8 = 14;
const ACE_LOW: u8 = 1;

fn score_of(category: Category, ranks: [u8; 5]) -> u32 {
    ranks
        .iter()
        .enumerate()
        .fold((category as u32) << 20, |score, (index, rank)| {
            score | (u32::from(*rank) << (16 - 4 * index))
        })
}

fn straight_top(mask: u16) -> Option<u8> {
    let full = if mask & (1 << ACE) != 0 {
        mask | (1 << ACE_LOW)
    } else {
        mask
    };
    (5..=ACE).rev().find(|top| {
        let need = 0b1_1111u16 << (top - 4);
        full & need == need
    })
}

fn straight_ranks(top: u8) -> [u8; 5] {
    [top, top - 1, top - 2, top - 3, top - 4]
}

struct Pool {
    cards: [Card; 7],
    len: usize,
}

impl Pool {
    fn new(cards: &[Card]) -> Self {
        let mut pool = Self {
            cards: [Card::from_index(0); 7],
            len: cards.len().min(7),
        };
        pool.cards[..pool.len].copy_from_slice(&cards[..pool.len]);
        pool.cards[..pool.len].sort_unstable_by(|left, right| {
            right
                .rank()
                .cmp(&left.rank())
                .then(left.suit().cmp(&right.suit()))
        });
        pool
    }

    fn sorted(&self) -> &[Card] {
        &self.cards[..self.len]
    }

    fn pick(&self, rank: u8, suit: Option<u8>, used: &[Card]) -> Option<Card> {
        let wanted = if rank == ACE_LOW { ACE } else { rank };
        self.sorted().iter().copied().find(|card| {
            card.rank() == wanted
                && suit.is_none_or(|suit| card.suit() == suit)
                && !used.contains(card)
        })
    }
}

struct Builder {
    best: [Card; 5],
    len: usize,
}

impl Builder {
    fn new() -> Self {
        Self {
            best: [Card::from_index(0); 5],
            len: 0,
        }
    }

    fn push(&mut self, card: Option<Card>) {
        if let (Some(card), true) = (card, self.len < 5) {
            self.best[self.len] = card;
            self.len += 1;
        }
    }

    fn take_rank(&mut self, pool: &Pool, rank: u8, count: usize) {
        for _ in 0..count {
            let card = pool.pick(rank, None, &self.best[..self.len]);
            self.push(card);
        }
    }

    fn kickers(&mut self, pool: &Pool, excluded: &[u8], ranks: &mut [u8; 5], from: usize) {
        let mut slot = from;
        for card in pool.sorted() {
            if self.len >= 5 {
                break;
            }
            if excluded.contains(&card.rank()) || self.best[..self.len].contains(card) {
                continue;
            }
            self.push(Some(*card));
            if slot < 5 {
                ranks[slot] = card.rank();
                slot += 1;
            }
        }
    }
}

fn made(category: Category, ranks: [u8; 5], best: [Card; 5]) -> Made {
    Made {
        score: score_of(category, ranks),
        category,
        best,
        ranks,
    }
}

pub fn evaluate(cards: &[Card]) -> Made {
    let pool = Pool::new(cards);
    let mut counts = [0u8; 15];
    let mut suit_counts = [0u8; 4];
    let mut suit_masks = [0u16; 4];
    let mut mask = 0u16;
    for card in pool.sorted() {
        counts[usize::from(card.rank())] += 1;
        suit_counts[usize::from(card.suit())] += 1;
        suit_masks[usize::from(card.suit())] |= 1 << card.rank();
        mask |= 1 << card.rank();
    }
    let flush = (0u8..4).find(|suit| suit_counts[usize::from(*suit)] >= 5);
    if let Some(suit) = flush {
        if let Some(top) = straight_top(suit_masks[usize::from(suit)]) {
            let mut builder = Builder::new();
            for rank in straight_ranks(top) {
                let card = pool.pick(rank, Some(suit), &builder.best[..builder.len]);
                builder.push(card);
            }
            let category = if top == ACE {
                Category::RoyalFlush
            } else {
                Category::StraightFlush
            };
            return made(category, [top, 0, 0, 0, 0], builder.best);
        }
    }
    let ranks_with = |count: u8| -> ([u8; 7], usize) {
        let mut found = [0u8; 7];
        let mut len = 0;
        for rank in (2..=ACE).rev() {
            if counts[usize::from(rank)] >= count {
                found[len] = rank;
                len += 1;
            }
        }
        (found, len)
    };
    let (quads, quad_count) = ranks_with(4);
    if quad_count > 0 {
        let quad = quads[0];
        let mut builder = Builder::new();
        builder.take_rank(&pool, quad, 4);
        let mut ranks = [quad, 0, 0, 0, 0];
        builder.kickers(&pool, &[quad], &mut ranks, 1);
        return made(Category::Quads, ranks, builder.best);
    }
    let (trips, trip_count) = ranks_with(3);
    let (pairs, pair_count) = ranks_with(2);
    if trip_count > 0 {
        let three = trips[0];
        let two = pairs[..pair_count]
            .iter()
            .copied()
            .find(|rank| *rank != three);
        if let Some(two) = two {
            let mut builder = Builder::new();
            builder.take_rank(&pool, three, 3);
            builder.take_rank(&pool, two, 2);
            return made(Category::FullHouse, [three, two, 0, 0, 0], builder.best);
        }
    }
    if let Some(suit) = flush {
        let mut builder = Builder::new();
        let mut ranks = [0u8; 5];
        for (slot, card) in pool
            .sorted()
            .iter()
            .filter(|card| card.suit() == suit)
            .take(5)
            .enumerate()
        {
            builder.push(Some(*card));
            ranks[slot] = card.rank();
        }
        return made(Category::Flush, ranks, builder.best);
    }
    if let Some(top) = straight_top(mask) {
        let mut builder = Builder::new();
        for rank in straight_ranks(top) {
            let card = pool.pick(rank, None, &builder.best[..builder.len]);
            builder.push(card);
        }
        return made(Category::Straight, [top, 0, 0, 0, 0], builder.best);
    }
    if trip_count > 0 {
        let three = trips[0];
        let mut builder = Builder::new();
        builder.take_rank(&pool, three, 3);
        let mut ranks = [three, 0, 0, 0, 0];
        builder.kickers(&pool, &[three], &mut ranks, 1);
        return made(Category::Trips, ranks, builder.best);
    }
    if pair_count >= 2 {
        let (high, low) = (pairs[0], pairs[1]);
        let mut builder = Builder::new();
        builder.take_rank(&pool, high, 2);
        builder.take_rank(&pool, low, 2);
        let mut ranks = [high, low, 0, 0, 0];
        builder.kickers(&pool, &[high, low], &mut ranks, 2);
        return made(Category::TwoPair, ranks, builder.best);
    }
    if pair_count == 1 {
        let pair = pairs[0];
        let mut builder = Builder::new();
        builder.take_rank(&pool, pair, 2);
        let mut ranks = [pair, 0, 0, 0, 0];
        builder.kickers(&pool, &[pair], &mut ranks, 1);
        return made(Category::Pair, ranks, builder.best);
    }
    let mut builder = Builder::new();
    let mut ranks = [0u8; 5];
    builder.kickers(&pool, &[], &mut ranks, 0);
    made(Category::HighCard, ranks, builder.best)
}

const fn singular(rank: u8) -> &'static str {
    match rank {
        14 | 1 => "As",
        13 => "Roi",
        12 => "Dame",
        11 => "Valet",
        10 => "10",
        9 => "9",
        8 => "8",
        7 => "7",
        6 => "6",
        5 => "5",
        4 => "4",
        3 => "3",
        _ => "2",
    }
}

const fn plural(rank: u8) -> &'static str {
    match rank {
        14 | 1 => "As",
        13 => "Rois",
        12 => "Dames",
        11 => "Valets",
        other => singular(other),
    }
}

fn of(rank: u8) -> String {
    if rank == ACE {
        String::from("d'As")
    } else {
        format!("de {}", plural(rank))
    }
}

fn to(rank: u8) -> String {
    match rank {
        14 => String::from("à l'As"),
        12 => String::from("à la Dame"),
        other => format!("au {}", singular(other)),
    }
}

impl Made {
    pub fn label(&self) -> String {
        let [first, second, ..] = self.ranks;
        match self.category {
            Category::HighCard => format!("Hauteur {}", singular(first)),
            Category::Pair => format!("Paire {}", of(first)),
            Category::TwoPair => format!("Double paire, {} et {}", plural(first), plural(second)),
            Category::Trips => format!("Brelan {}", of(first)),
            Category::Straight => format!("Quinte {}", to(first)),
            Category::Flush => format!("Couleur {}", to(first)),
            Category::FullHouse => format!("Full aux {} par les {}", plural(first), plural(second)),
            Category::Quads => format!("Carré {}", of(first)),
            Category::StraightFlush => format!("Quinte flush {}", to(first)),
            Category::RoyalFlush => String::from("Quinte flush royale"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::activities::games::poker::cards::ordered_deck;
    use rand::rngs::StdRng;
    use rand::seq::SliceRandom;
    use rand::SeedableRng;

    fn hand(codes: &str) -> Vec<Card> {
        codes
            .split_whitespace()
            .map(|code| Card::parse(code).expect("card code"))
            .collect()
    }

    fn codes(cards: &[Card]) -> Vec<String> {
        let mut listed: Vec<String> = cards.iter().map(|card| card.code()).collect();
        listed.sort();
        listed
    }

    fn brute(cards: &[Card]) -> u32 {
        let mut best = 0;
        let count = cards.len();
        for a in 0..count {
            for b in a + 1..count {
                let five: Vec<Card> = (0..count)
                    .filter(|index| *index != a && *index != b)
                    .map(|index| cards[index])
                    .collect();
                if five.len() == 5 {
                    best = best.max(evaluate(&five).score);
                }
            }
        }
        best
    }

    #[test]
    fn every_five_card_hand_falls_in_the_textbook_category_counts() {
        let deck = ordered_deck();
        let mut counts = [0u32; 10];
        let mut five = [deck[0]; 5];
        for a in 0..52 {
            five[0] = deck[a];
            for b in a + 1..52 {
                five[1] = deck[b];
                for c in b + 1..52 {
                    five[2] = deck[c];
                    for d in c + 1..52 {
                        five[3] = deck[d];
                        for last in &deck[d + 1..] {
                            five[4] = *last;
                            counts[evaluate(&five).category as usize] += 1;
                        }
                    }
                }
            }
        }
        assert_eq!(
            counts,
            [1_302_540, 1_098_240, 123_552, 54_912, 10_200, 5_108, 3_744, 624, 36, 4]
        );
        assert_eq!(counts.iter().sum::<u32>(), 2_598_960);
    }

    #[test]
    fn the_seven_card_evaluator_matches_the_best_of_its_twenty_one_five_card_hands() {
        let mut rng = StdRng::seed_from_u64(53);
        let mut deck = ordered_deck();
        for _ in 0..20_000 {
            deck.shuffle(&mut rng);
            let seven = &deck[..7];
            let made = evaluate(seven);
            assert_eq!(made.score, brute(seven), "{:?}", codes(seven));
            assert_eq!(evaluate(&made.best).score, made.score);
            for card in made.best {
                assert!(seven.contains(&card));
            }
            let mut unique = made.best.to_vec();
            unique.sort();
            unique.dedup();
            assert_eq!(unique.len(), 5);
        }
    }

    #[test]
    fn the_wheel_is_the_lowest_straight_and_the_ace_counts_as_one() {
        let wheel = evaluate(&hand("Ah 2c 3d 4s 5h Kd Qc"));
        assert_eq!(wheel.category, Category::Straight);
        assert_eq!(wheel.ranks[0], 5);
        assert_eq!(codes(&wheel.best), codes(&hand("Ah 2c 3d 4s 5h")));
        assert_eq!(wheel.label(), "Quinte au 5");
        let six = evaluate(&hand("2c 3d 4s 5h 6c Kd Qc"));
        assert!(six.score > wheel.score);
        let broadway = evaluate(&hand("Ah Kc Qd Js Th 2d 3c"));
        assert_eq!(broadway.label(), "Quinte à l'As");
        assert!(broadway.score > six.score);
        let steel = evaluate(&hand("Ad 2d 3d 4d 5d 6c 7h"));
        assert_eq!(steel.category, Category::StraightFlush);
        assert_eq!(steel.label(), "Quinte flush au 5");
        let higher = evaluate(&hand("2d 3d 4d 5d 6d Ad Kd"));
        assert_eq!(higher.label(), "Quinte flush au 6");
        assert!(higher.score > steel.score);
        assert!(evaluate(&hand("Ad Kd 2c 3h 4s 9c 8d")).category == Category::HighCard);
    }

    #[test]
    fn every_category_carries_its_french_label() {
        let cases = [
            ("Ah Kd 9c 7s 4h 3d 2c", Category::HighCard, "Hauteur As"),
            ("Ah Ad 9c 7s 4h 3d 2c", Category::Pair, "Paire d'As"),
            (
                "Kh Kd 9c 9s 4h 3d 2c",
                Category::TwoPair,
                "Double paire, Rois et 9",
            ),
            ("7h 7d 7c As 4h 3d Jc", Category::Trips, "Brelan de 7"),
            ("9h Td Jc Qs Kh 3d 2c", Category::Straight, "Quinte au Roi"),
            ("2h 7h 9h Jh Qh 3d 2c", Category::Flush, "Couleur à la Dame"),
            (
                "Kh Kd Kc 9s 9h 3d 2c",
                Category::FullHouse,
                "Full aux Rois par les 9",
            ),
            ("Qh Qd Qc Qs 9h 3d 2c", Category::Quads, "Carré de Dames"),
            (
                "5c 6c 7c 8c 9c Ad 2h",
                Category::StraightFlush,
                "Quinte flush au 9",
            ),
            (
                "Ts Js Qs Ks As 2d 3c",
                Category::RoyalFlush,
                "Quinte flush royale",
            ),
        ];
        for (codes_text, category, label) in cases {
            let made = evaluate(&hand(codes_text));
            assert_eq!(made.category, category, "{codes_text}");
            assert_eq!(made.label(), label, "{codes_text}");
            assert!(!category.name().is_empty());
        }
        assert_eq!(
            evaluate(&hand("Jh Jd 2c 5s 7h 9d Kc")).label(),
            "Paire de Valets"
        );
        assert_eq!(
            evaluate(&hand("Ah Ad Ac Ks Kh 3d 2c")).label(),
            "Full aux As par les Rois"
        );
        assert_eq!(
            evaluate(&hand("As Ad Ac Ah 9h 3d 2c")).label(),
            "Carré d'As"
        );
        assert_eq!(
            evaluate(&hand("Kh 2h 9h 7h 4h 3d 2c")).label(),
            "Couleur au Roi"
        );
        assert_eq!(
            evaluate(&hand("Th Td Tc 3s 4h 8d Kc")).label(),
            "Brelan de 10"
        );
        assert_eq!(Category::ALL.len(), 10);
    }

    #[test]
    fn kickers_break_ties_and_equal_hands_tie_exactly() {
        let board = "Kh Kd 8c 5s 2h";
        let ace = evaluate(&hand(&format!("{board} Ac 3d")));
        let queen = evaluate(&hand(&format!("{board} Qc 3d")));
        assert!(ace.score > queen.score);
        let split_a = evaluate(&hand("Ah Kd Qc Js 9h 3c 2d"));
        let split_b = evaluate(&hand("As Kc Qd Jh 9c 4h 2s"));
        assert_eq!(split_a.score, split_b.score);
        let two_pair = evaluate(&hand("Ah Ad Kc Ks Qh Qd 2c"));
        assert_eq!(two_pair.category, Category::TwoPair);
        assert_eq!(two_pair.ranks, [14, 13, 12, 0, 0]);
        let full = evaluate(&hand("9h 9d 9c 5s 5h 5d 2c"));
        assert_eq!(full.ranks, [9, 5, 0, 0, 0]);
        assert_eq!(codes(&full.best).len(), 5);
        let flush_kicker_a = evaluate(&hand("Ah 9h 7h 5h 3h Kd Qc"));
        let flush_kicker_b = evaluate(&hand("Ah 9h 7h 5h 2h Kd Qc"));
        assert!(flush_kicker_a.score > flush_kicker_b.score);
        let quads_kicker = evaluate(&hand("7h 7d 7c 7s Ah Kd Qc"));
        assert_eq!(quads_kicker.ranks, [7, 14, 0, 0, 0]);
        let board_plays = evaluate(&hand("Ts Js Qs Ks 9s 2d 3c"));
        assert_eq!(board_plays.category, Category::StraightFlush);
        assert_eq!(board_plays.label(), "Quinte flush au Roi");
        let pairs_beat_flush_draws = evaluate(&hand("Ah Ad Kh Qh 2h 7c 9s"));
        assert_eq!(pairs_beat_flush_draws.category, Category::Pair);
        assert!(evaluate(&hand("2c 3c 4c 5c 7d 8d 9d")).category == Category::HighCard);
    }
}
