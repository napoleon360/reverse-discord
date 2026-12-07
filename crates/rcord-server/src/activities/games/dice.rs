use rand::rngs::OsRng;
#[cfg(test)]
use rand::rngs::StdRng;
use rand::seq::SliceRandom;
use rand::Rng;
#[cfg(test)]
use rand::SeedableRng;

pub enum Dice {
    System,
    #[cfg(test)]
    Seeded(Box<StdRng>),
}

impl Dice {
    #[cfg(test)]
    pub fn seeded(seed: u64) -> Self {
        Self::Seeded(Box::new(StdRng::seed_from_u64(seed)))
    }

    pub fn shuffle<T>(&mut self, items: &mut [T]) {
        match self {
            Self::System => items.shuffle(&mut OsRng),
            #[cfg(test)]
            Self::Seeded(rng) => items.shuffle(rng.as_mut()),
        }
    }

    pub fn below(&mut self, bound: usize) -> usize {
        if bound <= 1 {
            return 0;
        }
        match self {
            Self::System => OsRng.gen_range(0..bound),
            #[cfg(test)]
            Self::Seeded(rng) => rng.gen_range(0..bound),
        }
    }

    pub fn coin(&mut self) -> bool {
        self.below(2) == 1
    }
}
