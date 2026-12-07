use rand::rngs::OsRng;
#[cfg(test)]
use rand::rngs::StdRng;
use rand::seq::SliceRandom;
#[cfg(test)]
use rand::SeedableRng;
use serde::{Serialize, Serializer};

pub const RANK_CODES: &[u8; 13] = b"23456789TJQKA";
pub const SUIT_CODES: &[u8; 4] = b"shdc";
pub const DECK_SIZE: usize = 52;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Card(u8);

impl Card {
    pub const fn new(rank: u8, suit: u8) -> Self {
        Self((rank - 2) * 4 + suit)
    }

    pub const fn from_index(index: u8) -> Self {
        Self(index % DECK_SIZE as u8)
    }

    pub const fn index(self) -> u8 {
        self.0
    }

    pub const fn rank(self) -> u8 {
        self.0 / 4 + 2
    }

    pub const fn suit(self) -> u8 {
        self.0 % 4
    }

    pub fn code(self) -> String {
        let rank = RANK_CODES[usize::from(self.rank() - 2)] as char;
        let suit = SUIT_CODES[usize::from(self.suit())] as char;
        format!("{rank}{suit}")
    }

    pub fn parse(text: &str) -> Option<Self> {
        let bytes = text.as_bytes();
        if bytes.len() != 2 {
            return None;
        }
        let rank = RANK_CODES.iter().position(|code| *code == bytes[0])?;
        let suit = SUIT_CODES.iter().position(|code| *code == bytes[1])?;
        Some(Self::new(rank as u8 + 2, suit as u8))
    }
}

impl Serialize for Card {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.code())
    }
}

pub fn ordered_deck() -> Vec<Card> {
    (0..DECK_SIZE as u8).map(Card::from_index).collect()
}

pub enum Shuffler {
    System,
    #[cfg(test)]
    Seeded(Box<StdRng>),
}

impl Shuffler {
    #[cfg(test)]
    pub fn seeded(seed: u64) -> Self {
        Self::Seeded(Box::new(StdRng::seed_from_u64(seed)))
    }

    pub fn deck(&mut self) -> Vec<Card> {
        let mut deck = ordered_deck();
        match self {
            Self::System => deck.shuffle(&mut OsRng),
            #[cfg(test)]
            Self::Seeded(rng) => deck.shuffle(rng.as_mut()),
        }
        deck
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn every_card_has_a_unique_two_letter_code_that_parses_back() {
        let deck = ordered_deck();
        assert_eq!(deck.len(), DECK_SIZE);
        let codes: HashSet<String> = deck.iter().map(|card| card.code()).collect();
        assert_eq!(codes.len(), DECK_SIZE);
        for card in deck {
            assert_eq!(Card::parse(&card.code()), Some(card));
            assert!((2..=14).contains(&card.rank()));
            assert!(card.suit() < 4);
        }
        assert_eq!(Card::new(14, 0).code(), "As");
        assert_eq!(Card::new(10, 1).code(), "Th");
        assert_eq!(Card::new(2, 3).code(), "2c");
        assert_eq!(Card::parse("1s"), None);
        assert_eq!(Card::parse("Ax"), None);
        assert_eq!(Card::parse("sb"), None);
        assert_eq!(Card::parse("bb"), None);
        assert_eq!(Card::parse("Ahh"), None);
        assert_eq!(
            serde_json::to_value(Card::new(13, 2)).expect("serialise"),
            serde_json::json!("Kd")
        );
    }

    #[test]
    fn the_system_shuffle_deals_a_full_deck_in_a_fresh_order() {
        let mut shuffler = Shuffler::System;
        let first = shuffler.deck();
        let second = shuffler.deck();
        let mut sorted = first.clone();
        sorted.sort();
        assert_eq!(sorted, ordered_deck());
        assert_ne!(first, second);
        assert_ne!(first, ordered_deck());
    }

    #[test]
    fn a_seeded_shuffle_is_reproducible_for_tests() {
        assert_eq!(Shuffler::seeded(7).deck(), Shuffler::seeded(7).deck());
        assert_ne!(Shuffler::seeded(7).deck(), Shuffler::seeded(8).deck());
    }
}
