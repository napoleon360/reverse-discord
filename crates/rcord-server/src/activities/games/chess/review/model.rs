use super::super::board::Color;
use rcord_proto::chess_review::{
    PerformanceConfidence, ReviewEval, ReviewPerformance, ReviewSide,
    CHESS_REVIEW_PERFORMANCE_LABEL,
};

pub const WIN_SLOPE: f64 = 0.003_682_08;
pub const ACCURACY_SCALE: f64 = 103.1668;
pub const ACCURACY_DECAY: f64 = 0.04354;
pub const ACCURACY_OFFSET: f64 = 3.1669;
pub const CP_MATE: i32 = 1_000;
pub const CP_LOSS_MAX: u32 = 1_000;
pub const HARMONIC_FLOOR: f64 = 1.0;
pub const WEIGHT_MIN: f64 = 0.5;
pub const WEIGHT_MAX: f64 = 12.0;
pub const WINDOW_MIN: usize = 2;
pub const WINDOW_MAX: usize = 8;
pub const MATE_FAR_CP: i32 = 999;
pub const MATE_NEAR_CP: i32 = 700;
pub const INACCURACY_FLOOR: f64 = 6.0;
pub const MISTAKE_FLOOR: f64 = 12.0;
pub const BLUNDER_FLOOR: f64 = 22.0;
pub const PERFORMANCE_MIN: f64 = 100.0;
pub const PERFORMANCE_MAX: f64 = 3_200.0;
pub const PERFORMANCE_CENTER: f64 = 1_500.0;
pub const PERFORMANCE_STEP: f64 = 25.0;
pub const RESULT_BONUS: f64 = 60.0;
pub const COMPLEXITY_PIVOT: f64 = 0.2;
pub const COMPLEXITY_SCALE: f64 = 500.0;
pub const COMPLEXITY_BONUS_MIN: f64 = -100.0;
pub const COMPLEXITY_BONUS_MAX: f64 = 150.0;
pub const COMPLEXITY_GAP: f64 = 30.0;
pub const LOW_CONFIDENCE_MOVES: usize = 10;
pub const HIGH_CONFIDENCE_MOVES: usize = 25;
const ACCURACY_TO_ELO: [(f64, f64); 14] = [
    (0.0, 100.0),
    (40.0, 450.0),
    (50.0, 700.0),
    (60.0, 950.0),
    (70.0, 1_250.0),
    (75.0, 1_450.0),
    (80.0, 1_650.0),
    (85.0, 1_900.0),
    (90.0, 2_200.0),
    (93.0, 2_400.0),
    (95.0, 2_600.0),
    (97.0, 2_800.0),
    (99.0, 3_000.0),
    (100.0, 3_100.0),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Eval {
    Cp(i32),
    Mate(i32),
    Mated(Color),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Win,
    Draw,
    Loss,
    Unfinished,
}

pub const fn side(color: Color) -> ReviewSide {
    match color {
        Color::White => ReviewSide::White,
        Color::Black => ReviewSide::Black,
    }
}

const fn color_of(side: ReviewSide) -> Color {
    match side {
        ReviewSide::White => Color::White,
        ReviewSide::Black => Color::Black,
    }
}

impl Eval {
    pub fn from_mover(mover: Color, cp: Option<i32>, mate: Option<i32>) -> Option<Self> {
        let flip = |value: i32| match mover {
            Color::White => value,
            Color::Black => value.saturating_neg(),
        };
        match (mate, cp) {
            (Some(0), _) => Some(Self::Mated(mover)),
            (Some(plies), _) => Some(Self::Mate(flip(plies))),
            (None, Some(value)) => Some(Self::Cp(flip(value))),
            (None, None) => None,
        }
    }

    pub fn white_cp(self) -> i32 {
        match self {
            Self::Cp(value) => value.clamp(-CP_MATE, CP_MATE),
            Self::Mate(plies) if plies > 0 => CP_MATE,
            Self::Mate(_) | Self::Mated(Color::White) => -CP_MATE,
            Self::Mated(Color::Black) => CP_MATE,
        }
    }

    pub fn cp_for(self, color: Color) -> i32 {
        match color {
            Color::White => self.white_cp(),
            Color::Black => -self.white_cp(),
        }
    }

    pub fn white_win(self) -> f64 {
        match self {
            Self::Cp(value) => win_chance(value),
            Self::Mate(plies) if plies > 0 => 100.0,
            Self::Mate(_) | Self::Mated(Color::White) => 0.0,
            Self::Mated(Color::Black) => 100.0,
        }
    }

    pub fn win_for(self, color: Color) -> f64 {
        match color {
            Color::White => self.white_win(),
            Color::Black => 100.0 - self.white_win(),
        }
    }

    pub fn mate_for(self, color: Color) -> Option<u32> {
        match (self, color) {
            (Self::Mate(plies), Color::White) if plies > 0 => Some(plies.unsigned_abs()),
            (Self::Mate(plies), Color::Black) if plies < 0 => Some(plies.unsigned_abs()),
            (Self::Mated(loser), _) if loser != color => Some(0),
            _ => None,
        }
    }

    pub fn to_review(self) -> ReviewEval {
        match self {
            Self::Cp(value) => ReviewEval {
                cp: Some(value),
                ..ReviewEval::default()
            },
            Self::Mate(plies) => ReviewEval {
                mate: Some(plies),
                ..ReviewEval::default()
            },
            Self::Mated(color) => ReviewEval {
                mated: Some(side(color)),
                ..ReviewEval::default()
            },
        }
    }

    pub fn from_review(eval: &ReviewEval) -> Option<Self> {
        match (eval.mated, eval.mate, eval.cp) {
            (Some(loser), _, _) => Some(Self::Mated(color_of(loser))),
            (None, Some(plies), _) if plies != 0 => Some(Self::Mate(plies)),
            (None, None, Some(value)) => Some(Self::Cp(value)),
            _ => None,
        }
    }
}

pub fn win_chance(cp: i32) -> f64 {
    50.0 + 50.0 * (2.0 / (1.0 + (-WIN_SLOPE * f64::from(cp)).exp()) - 1.0)
}

pub fn move_loss(before: Eval, after: Eval, mover: Color) -> f64 {
    let raw = (before.win_for(mover) - after.win_for(mover)).max(0.0);
    let opponent = mover.other();
    let mating_before = before.mate_for(mover).is_some();
    let mating_after = after.mate_for(mover).is_some();
    let mated_before = before.mate_for(opponent).is_some();
    let mated_after = after.mate_for(opponent).is_some();
    if mating_before && mating_after {
        return 0.0;
    }
    if mated_before && mated_after {
        return 0.0;
    }
    if mating_before && !mating_after {
        let kept = after.cp_for(mover);
        let floor = if mated_after {
            BLUNDER_FLOOR
        } else if kept > MATE_FAR_CP {
            INACCURACY_FLOOR
        } else if kept > MATE_NEAR_CP {
            MISTAKE_FLOOR
        } else {
            BLUNDER_FLOOR
        };
        return raw.max(floor);
    }
    if !mated_before && mated_after {
        let held = before.cp_for(mover);
        let floor = if held < -MATE_FAR_CP {
            INACCURACY_FLOOR
        } else if held < -MATE_NEAR_CP {
            MISTAKE_FLOOR
        } else {
            BLUNDER_FLOOR
        };
        return raw.max(floor);
    }
    raw
}

pub fn move_accuracy(loss: f64) -> f64 {
    (ACCURACY_SCALE * (-ACCURACY_DECAY * loss.max(0.0)).exp() - ACCURACY_OFFSET).clamp(0.0, 100.0)
}

pub fn cp_loss(before: Eval, after: Eval, mover: Color) -> u32 {
    let lost = before.cp_for(mover) - after.cp_for(mover);
    u32::try_from(lost.max(0))
        .unwrap_or(CP_LOSS_MAX)
        .min(CP_LOSS_MAX)
}

pub fn std_dev(values: &[f64]) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    let count = values.len() as f64;
    let mean = values.iter().sum::<f64>() / count;
    let variance = values
        .iter()
        .map(|value| (value - mean).powi(2))
        .sum::<f64>()
        / count;
    variance.sqrt()
}

pub fn volatility_weights(white_wins: &[f64]) -> Vec<f64> {
    let len = white_wins.len();
    if len < 2 {
        return Vec::new();
    }
    let plies = len - 1;
    let window = (plies / 10).clamp(WINDOW_MIN, WINDOW_MAX).min(len);
    let lead = window.saturating_sub(2);
    (0..plies)
        .map(|index| {
            let start = index.saturating_sub(lead).min(len - window);
            std_dev(&white_wins[start..start + window]).clamp(WEIGHT_MIN, WEIGHT_MAX)
        })
        .collect()
}

pub fn weighted_mean(samples: &[(f64, f64)]) -> Option<f64> {
    let total: f64 = samples.iter().map(|(_, weight)| weight).sum();
    (total > 0.0).then(|| {
        samples
            .iter()
            .map(|(value, weight)| value * weight)
            .sum::<f64>()
            / total
    })
}

pub fn harmonic_mean(values: &[f64]) -> Option<f64> {
    (!values.is_empty()).then(|| {
        values.len() as f64
            / values
                .iter()
                .map(|value| 1.0 / value.max(HARMONIC_FLOOR))
                .sum::<f64>()
    })
}

pub fn combined_accuracy(samples: &[(f64, f64)]) -> Option<f64> {
    let weighted = weighted_mean(samples)?;
    let accuracies: Vec<f64> = samples.iter().map(|(accuracy, _)| *accuracy).collect();
    let harmonic = harmonic_mean(&accuracies)?;
    Some(((weighted + harmonic) / 2.0).clamp(0.0, 100.0))
}

pub fn round1(value: f64) -> f64 {
    (value * 10.0).round() / 10.0
}

fn accuracy_to_elo(accuracy: f64) -> f64 {
    let accuracy = accuracy.clamp(0.0, 100.0);
    for pair in ACCURACY_TO_ELO.windows(2) {
        let (low, low_elo) = pair[0];
        let (high, high_elo) = pair[1];
        if accuracy <= high {
            let share = (accuracy - low) / (high - low);
            return low_elo + share * (high_elo - low_elo);
        }
    }
    ACCURACY_TO_ELO[ACCURACY_TO_ELO.len() - 1].1
}

pub fn performance(
    accuracy: f64,
    complexity: f64,
    outcome: Outcome,
    moves: usize,
) -> ReviewPerformance {
    let complexity_bonus = ((complexity - COMPLEXITY_PIVOT) * COMPLEXITY_SCALE)
        .clamp(COMPLEXITY_BONUS_MIN, COMPLEXITY_BONUS_MAX);
    let result_bonus = match outcome {
        Outcome::Win => RESULT_BONUS,
        Outcome::Loss => -RESULT_BONUS,
        Outcome::Draw | Outcome::Unfinished => 0.0,
    };
    let raw = accuracy_to_elo(accuracy) + complexity_bonus + result_bonus;
    let (estimate, confidence) = if moves < LOW_CONFIDENCE_MOVES {
        (
            PERFORMANCE_CENTER + (raw - PERFORMANCE_CENTER) / 2.0,
            PerformanceConfidence::Low,
        )
    } else if moves < HIGH_CONFIDENCE_MOVES {
        (raw, PerformanceConfidence::Medium)
    } else {
        (raw, PerformanceConfidence::High)
    };
    let stepped = (estimate.clamp(PERFORMANCE_MIN, PERFORMANCE_MAX) / PERFORMANCE_STEP).round()
        * PERFORMANCE_STEP;
    ReviewPerformance {
        elo: stepped as u32,
        label: CHESS_REVIEW_PERFORMANCE_LABEL.to_string(),
        confidence,
    }
}

pub fn complexity(gap: Option<f64>) -> f64 {
    gap.map_or(0.0, |gap| (gap / COMPLEXITY_GAP).clamp(0.0, 1.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(left: f64, right: f64, margin: f64) -> bool {
        (left - right).abs() <= margin
    }

    #[test]
    fn win_chances_follow_the_logistic_curve_and_mates_saturate() {
        assert!(close(win_chance(0), 50.0, 1e-9));
        assert!(close(win_chance(100), 59.1, 0.05));
        assert!(close(win_chance(-100), 40.9, 0.05));
        assert!(close(win_chance(300), 75.11, 0.01));
        assert!(close(win_chance(100) + win_chance(-100), 100.0, 1e-9));
        assert_eq!(Eval::Mate(3).white_win(), 100.0);
        assert_eq!(Eval::Mate(-1).white_win(), 0.0);
        assert_eq!(Eval::Mate(-2).win_for(Color::Black), 100.0);
        assert_eq!(Eval::Mated(Color::Black).win_for(Color::White), 100.0);
        assert_eq!(
            Eval::from_mover(Color::Black, Some(40), None),
            Some(Eval::Cp(-40))
        );
        assert_eq!(
            Eval::from_mover(Color::Black, None, Some(2)),
            Some(Eval::Mate(-2))
        );
        assert_eq!(
            Eval::from_mover(Color::White, None, Some(0)),
            Some(Eval::Mated(Color::White))
        );
        for eval in [Eval::Cp(-35), Eval::Mate(4), Eval::Mated(Color::White)] {
            assert_eq!(Eval::from_review(&eval.to_review()), Some(eval));
        }
    }

    #[test]
    fn move_accuracy_decays_from_a_hundred_with_the_lost_winning_chances() {
        assert!(close(move_accuracy(0.0), 99.9999, 1e-3));
        assert!(close(move_accuracy(5.0), 79.82, 0.01));
        assert!(close(move_accuracy(10.0), 63.58, 0.01));
        assert!(close(move_accuracy(20.0), 40.02, 0.01));
        assert_eq!(move_accuracy(100.0), 0.0);
        assert_eq!(move_accuracy(-3.0), move_accuracy(0.0));
    }

    #[test]
    fn missed_and_suffered_mates_carry_a_differentiated_penalty() {
        let white = Color::White;
        assert_eq!(move_loss(Eval::Mate(3), Eval::Mate(5), white), 0.0);
        assert_eq!(
            move_loss(Eval::Mate(3), Eval::Cp(1_500), white),
            INACCURACY_FLOOR
        );
        assert_eq!(
            move_loss(Eval::Mate(3), Eval::Cp(800), white),
            MISTAKE_FLOOR
        );
        assert!(move_loss(Eval::Mate(3), Eval::Cp(200), white) >= BLUNDER_FLOOR);
        assert_eq!(move_loss(Eval::Mate(2), Eval::Mate(-4), white), 100.0);
        assert_eq!(
            move_loss(Eval::Cp(-1_200), Eval::Mate(-6), white),
            INACCURACY_FLOOR
        );
        assert_eq!(
            move_loss(Eval::Cp(-800), Eval::Mate(-6), white),
            MISTAKE_FLOOR
        );
        assert!(move_loss(Eval::Cp(0), Eval::Mate(-2), white) >= 50.0);
        assert_eq!(move_loss(Eval::Mate(-3), Eval::Mate(-1), white), 0.0);
        assert_eq!(move_loss(Eval::Cp(50), Eval::Cp(80), white), 0.0);
        assert!(close(
            move_loss(Eval::Cp(0), Eval::Cp(-100), white),
            50.0 - win_chance(-100),
            1e-9
        ));
        assert!(close(
            move_loss(Eval::Cp(0), Eval::Cp(100), Color::Black),
            50.0 - win_chance(-100),
            1e-9
        ));
    }

    #[test]
    fn centipawn_loss_is_capped_at_a_thousand() {
        assert_eq!(cp_loss(Eval::Cp(30), Eval::Cp(-20), Color::White), 50);
        assert_eq!(cp_loss(Eval::Cp(30), Eval::Cp(-20), Color::Black), 0);
        assert_eq!(
            cp_loss(Eval::Mate(2), Eval::Mate(-2), Color::White),
            CP_LOSS_MAX
        );
        assert_eq!(
            cp_loss(Eval::Cp(900), Eval::Cp(-4_000), Color::White),
            CP_LOSS_MAX
        );
    }

    #[test]
    fn game_accuracy_weights_volatile_moments_and_punishes_a_blunder_through_the_harmonic_mean() {
        let flat = [50.0, 50.0, 50.0, 50.0, 50.0];
        let weights = volatility_weights(&flat);
        assert_eq!(weights.len(), 4);
        assert!(weights.iter().all(|weight| *weight == WEIGHT_MIN));
        let swing = [50.0, 52.0, 48.0, 90.0, 10.0, 95.0];
        let swinging = volatility_weights(&swing);
        assert_eq!(swinging.len(), 5);
        assert!(swinging
            .iter()
            .all(|weight| (WEIGHT_MIN..=WEIGHT_MAX).contains(weight)));
        assert!(swinging[4] > swinging[0]);
        let steady: Vec<(f64, f64)> = vec![(95.0, 1.0); 10];
        let clean = combined_accuracy(&steady).expect("accuracy");
        assert!(close(clean, 95.0, 1e-9));
        let mut spoiled = steady.clone();
        spoiled.push((5.0, 1.0));
        let dirty = combined_accuracy(&spoiled).expect("accuracy");
        let arithmetic = spoiled.iter().map(|(value, _)| value).sum::<f64>() / 11.0;
        assert!(dirty < arithmetic - 10.0, "{dirty} vs {arithmetic}");
        assert_eq!(harmonic_mean(&[0.0, 100.0]), Some(2.0 / 1.01));
        assert_eq!(combined_accuracy(&[]), None);
        assert!(volatility_weights(&[50.0]).is_empty());
    }

    #[test]
    fn performance_rises_with_accuracy_complexity_and_the_result() {
        let base = performance(85.0, 0.2, Outcome::Draw, 30);
        assert_eq!(base.elo, 1_900);
        assert_eq!(base.label, "Performance estimée sur la partie");
        assert_eq!(base.confidence, PerformanceConfidence::High);
        assert!(performance(95.0, 0.2, Outcome::Draw, 30).elo > base.elo);
        assert!(performance(85.0, 0.8, Outcome::Draw, 30).elo > base.elo);
        assert!(performance(85.0, 0.2, Outcome::Win, 30).elo > base.elo);
        assert!(performance(85.0, 0.2, Outcome::Loss, 30).elo < base.elo);
        let short = performance(99.0, 0.2, Outcome::Win, 4);
        assert_eq!(short.confidence, PerformanceConfidence::Low);
        assert!(short.elo < performance(99.0, 0.2, Outcome::Win, 40).elo);
        assert_eq!(performance(0.0, 0.0, Outcome::Loss, 40).elo, 100);
        assert_eq!(performance(100.0, 1.0, Outcome::Win, 40).elo % 25, 0);
        assert!(performance(100.0, 1.0, Outcome::Win, 40).elo <= 3_200);
        assert_eq!(complexity(Some(45.0)), 1.0);
        assert_eq!(complexity(None), 0.0);
    }
}
