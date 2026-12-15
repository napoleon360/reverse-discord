use crate::ids::Snowflake;
use serde::{Deserialize, Serialize};

pub const CHESS_REVIEW_UPDATE: &str = "CHESS_REVIEW_UPDATE";
pub const CHESS_REVIEW_ALGORITHM: u32 = 1;
pub const CHESS_REVIEW_PLIES_MAX: usize = 300;
pub const CHESS_REVIEW_LINES: usize = 3;
pub const CHESS_REVIEW_PV_MAX: usize = 8;
pub const CHESS_REVIEW_LINE_SHOWN_MAX: usize = 6;
pub const CHESS_REVIEW_KEY_MOMENTS_MIN: usize = 3;
pub const CHESS_REVIEW_KEY_MOMENTS_MAX: usize = 6;
pub const CHESS_REVIEW_PERFORMANCE_LABEL: &str = "Performance estimée sur la partie";
pub const CHESS_REVIEW_UNAVAILABLE_CODE: i32 = 40144;
pub const CHESS_REVIEW_UNAVAILABLE: &str =
    "this game cannot be reviewed: it is not a chess game or its moves were not kept";
pub const CHESS_REVIEW_QUEUE_FULL_CODE: i32 = 40145;
pub const CHESS_REVIEW_QUEUE_FULL: &str =
    "too many chess reviews are waiting on this instance: retry in a few minutes";
pub const CHESS_REVIEW_PERSONAL_FULL_CODE: i32 = 40146;
pub const CHESS_REVIEW_PERSONAL_FULL: &str =
    "you already have 4 chess reviews waiting or running: wait until one of them is done";
pub const CHESS_REVIEW_ENGINE_MISSING_CODE: i32 = 40147;
pub const CHESS_REVIEW_ENGINE_MISSING: &str =
    "a deep review needs the chess engine, which is not installed on this instance";
pub const CHESS_REVIEW_INTERRUPTED: &str = "interrupted";
pub const CHESS_REVIEW_ENGINE_FAILED: &str = "engine_failed";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChessReviewStatus {
    Queued,
    Running,
    Ready,
    Failed,
    EngineUnavailable,
}

impl ChessReviewStatus {
    pub const ALL: [Self; 5] = [
        Self::Queued,
        Self::Running,
        Self::Ready,
        Self::Failed,
        Self::EngineUnavailable,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Running => "running",
            Self::Ready => "ready",
            Self::Failed => "failed",
            Self::EngineUnavailable => "engine_unavailable",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|status| status.as_str() == raw)
    }

    pub const fn is_pending(self) -> bool {
        matches!(self, Self::Queued | Self::Running)
    }

    pub const fn is_finished(self) -> bool {
        matches!(self, Self::Ready | Self::EngineUnavailable)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChessReviewProfile {
    #[default]
    Quick,
    Deep,
}

impl ChessReviewProfile {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Quick => "quick",
            Self::Deep => "deep",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        [Self::Quick, Self::Deep]
            .into_iter()
            .find(|profile| profile.as_str() == raw)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChessReviewRequest {
    #[serde(default)]
    pub profile: ChessReviewProfile,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChessReviewProgress {
    pub result_id: Snowflake,
    pub status: ChessReviewStatus,
    pub profile: ChessReviewProfile,
    pub depth: u32,
    pub analyzed_plies: u32,
    pub total_plies: u32,
    pub algorithm: u32,
    #[serde(default)]
    pub error: Option<String>,
    pub updated_at: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ChessReviewState {
    #[serde(default)]
    pub progress: Option<ChessReviewProgress>,
    #[serde(default)]
    pub report: Option<ChessReport>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChessReviewPgn {
    pub pgn: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MoveClass {
    Book,
    Brilliant,
    Great,
    Best,
    Excellent,
    Good,
    Inaccuracy,
    Mistake,
    Miss,
    Blunder,
}

impl MoveClass {
    pub const ALL: [Self; 10] = [
        Self::Book,
        Self::Brilliant,
        Self::Great,
        Self::Best,
        Self::Excellent,
        Self::Good,
        Self::Inaccuracy,
        Self::Mistake,
        Self::Miss,
        Self::Blunder,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Book => "book",
            Self::Brilliant => "brilliant",
            Self::Great => "great",
            Self::Best => "best",
            Self::Excellent => "excellent",
            Self::Good => "good",
            Self::Inaccuracy => "inaccuracy",
            Self::Mistake => "mistake",
            Self::Miss => "miss",
            Self::Blunder => "blunder",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Book => "Théorie",
            Self::Brilliant => "Coup brillant",
            Self::Great => "Très bon coup",
            Self::Best => "Meilleur coup",
            Self::Excellent => "Excellent",
            Self::Good => "Bon coup",
            Self::Inaccuracy => "Imprécision",
            Self::Mistake => "Erreur",
            Self::Miss => "Occasion manquée",
            Self::Blunder => "Gaffe",
        }
    }

    pub const fn nag(self) -> Option<u8> {
        match self {
            Self::Brilliant => Some(3),
            Self::Great => Some(1),
            Self::Inaccuracy => Some(6),
            Self::Mistake | Self::Miss => Some(2),
            Self::Blunder => Some(4),
            Self::Book | Self::Best | Self::Excellent | Self::Good => None,
        }
    }

    pub const fn is_error(self) -> bool {
        matches!(
            self,
            Self::Inaccuracy | Self::Mistake | Self::Miss | Self::Blunder
        )
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClassCounts {
    pub book: u32,
    pub brilliant: u32,
    pub great: u32,
    pub best: u32,
    pub excellent: u32,
    pub good: u32,
    pub inaccuracy: u32,
    pub mistake: u32,
    pub miss: u32,
    pub blunder: u32,
}

impl ClassCounts {
    pub fn add(&mut self, class: MoveClass) {
        let slot = match class {
            MoveClass::Book => &mut self.book,
            MoveClass::Brilliant => &mut self.brilliant,
            MoveClass::Great => &mut self.great,
            MoveClass::Best => &mut self.best,
            MoveClass::Excellent => &mut self.excellent,
            MoveClass::Good => &mut self.good,
            MoveClass::Inaccuracy => &mut self.inaccuracy,
            MoveClass::Mistake => &mut self.mistake,
            MoveClass::Miss => &mut self.miss,
            MoveClass::Blunder => &mut self.blunder,
        };
        *slot += 1;
    }

    pub const fn get(&self, class: MoveClass) -> u32 {
        match class {
            MoveClass::Book => self.book,
            MoveClass::Brilliant => self.brilliant,
            MoveClass::Great => self.great,
            MoveClass::Best => self.best,
            MoveClass::Excellent => self.excellent,
            MoveClass::Good => self.good,
            MoveClass::Inaccuracy => self.inaccuracy,
            MoveClass::Mistake => self.mistake,
            MoveClass::Miss => self.miss,
            MoveClass::Blunder => self.blunder,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GamePhase {
    Opening,
    Middlegame,
    Endgame,
}

impl GamePhase {
    pub const ALL: [Self; 3] = [Self::Opening, Self::Middlegame, Self::Endgame];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Opening => "Ouverture",
            Self::Middlegame => "Milieu de jeu",
            Self::Endgame => "Finale",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewSide {
    White,
    Black,
}

impl ReviewSide {
    pub const fn other(self) -> Self {
        match self {
            Self::White => Self::Black,
            Self::Black => Self::White,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewEval {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cp: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mate: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mated: Option<ReviewSide>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewLine {
    pub eval: ReviewEval,
    pub uci: Vec<String>,
    pub san: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Motif {
    Fork,
    Pin,
    Skewer,
    DiscoveredAttack,
    HangingPiece,
    ForcedMate,
    MissedMate,
    MaterialGain,
    Promotion,
    KingSafety,
    Castling,
    Sacrifice,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewMotif {
    pub kind: Motif,
    #[serde(default)]
    pub squares: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReviewPly {
    pub ply: u32,
    pub move_number: u32,
    pub side: ReviewSide,
    pub san: String,
    pub uci: String,
    pub fen: String,
    pub material: i32,
    pub phase: GamePhase,
    pub book: bool,
    #[serde(default)]
    pub clock_ms: Option<u64>,
    #[serde(default)]
    pub eval: Option<ReviewEval>,
    #[serde(default)]
    pub win_chance: Option<f64>,
    #[serde(default)]
    pub class: Option<MoveClass>,
    #[serde(default)]
    pub accuracy: Option<f64>,
    #[serde(default)]
    pub win_loss: Option<f64>,
    #[serde(default)]
    pub cp_loss: Option<u32>,
    #[serde(default)]
    pub best: Option<ReviewLine>,
    #[serde(default)]
    pub alternatives: Vec<ReviewLine>,
    #[serde(default)]
    pub motifs: Vec<ReviewMotif>,
    #[serde(default)]
    pub explanation: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReviewPhaseScore {
    pub phase: GamePhase,
    pub moves: u32,
    #[serde(default)]
    pub accuracy: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PerformanceConfidence {
    Low,
    Medium,
    High,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewPerformance {
    pub elo: u32,
    pub label: String,
    pub confidence: PerformanceConfidence,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReviewPlayer {
    pub side: ReviewSide,
    pub name: String,
    #[serde(default)]
    pub accuracy: Option<f64>,
    #[serde(default)]
    pub acpl: Option<f64>,
    #[serde(default)]
    pub performance: Option<ReviewPerformance>,
    pub classes: ClassCounts,
    pub phases: Vec<ReviewPhaseScore>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewOpening {
    pub eco: String,
    pub name: String,
    pub source_name: String,
    pub ply: u32,
    pub book_plies: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewPhases {
    #[serde(default)]
    pub middlegame_ply: Option<u32>,
    #[serde(default)]
    pub endgame_ply: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KeyMomentKind {
    Brilliant,
    Great,
    Miss,
    Blunder,
    Mistake,
    TurningPoint,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct KeyMoment {
    pub ply: u32,
    pub kind: KeyMomentKind,
    pub swing: f64,
    pub title: String,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ChessReport {
    pub algorithm: u32,
    #[serde(default)]
    pub engine: Option<String>,
    #[serde(default)]
    pub depth: Option<u32>,
    pub start_fen: String,
    pub result: String,
    #[serde(default)]
    pub termination: Option<String>,
    pub total_plies: u32,
    pub analyzed_plies: u32,
    pub truncated: bool,
    #[serde(default)]
    pub opening: Option<ReviewOpening>,
    pub phases: ReviewPhases,
    pub white: ReviewPlayer,
    pub black: ReviewPlayer,
    pub key_moments: Vec<KeyMoment>,
    pub plies: Vec<ReviewPly>,
}

pub const CHESS_EXERCISES_KEPT: usize = 500;
pub const CHESS_EXERCISES_LISTED: usize = 200;
pub const CHESS_EXERCISE_MASTERED_STREAK: u32 = 4;
pub const CHESS_EXERCISE_INTERVALS_SECS: [i64; 4] = [86_400, 259_200, 604_800, 1_814_400];
pub const CHESS_EXERCISE_HINTED_SECS: i64 = 86_400;
pub const CHESS_EXERCISE_CLASSES: [MoveClass; 3] =
    [MoveClass::Mistake, MoveClass::Miss, MoveClass::Blunder];

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChessResultTarget {
    #[serde(default)]
    pub result_id: Option<Snowflake>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ChessReviewCardPlayer {
    pub name: String,
    #[serde(default)]
    pub accuracy: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChessReviewCardOpening {
    pub eco: String,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ChessReviewCard {
    pub result_id: Snowflake,
    #[serde(default)]
    pub status: Option<ChessReviewStatus>,
    pub white: ChessReviewCardPlayer,
    pub black: ChessReviewCardPlayer,
    #[serde(default)]
    pub opening: Option<ChessReviewCardOpening>,
    pub total_plies: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ChessExercise {
    pub result_id: Snowflake,
    pub ply: u32,
    pub move_number: u32,
    pub side: ReviewSide,
    pub fen: String,
    pub played_uci: String,
    pub played_san: String,
    pub class: MoveClass,
    pub lines: Vec<ReviewLine>,
    pub opponent: String,
    #[serde(default)]
    pub opening: Option<String>,
    pub attempts: u32,
    pub successes: u32,
    pub streak: u32,
    pub mastered: bool,
    pub due_at: i64,
    #[serde(default)]
    pub last_attempt_at: Option<i64>,
    pub created_at: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ChessExerciseList {
    pub exercises: Vec<ChessExercise>,
    pub total: u32,
    pub due: u32,
    pub mastered: u32,
    pub now: i64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChessExerciseAttempt {
    pub solved: bool,
    #[serde(default)]
    pub hinted: bool,
}

pub const fn exercise_schedule(streak: u32, attempt: ChessExerciseAttempt, now: i64) -> (u32, i64) {
    if !attempt.solved {
        return (0, now);
    }
    if attempt.hinted {
        return (streak, now + CHESS_EXERCISE_HINTED_SECS);
    }
    let next = if streak >= CHESS_EXERCISE_MASTERED_STREAK {
        CHESS_EXERCISE_MASTERED_STREAK
    } else {
        streak + 1
    };
    let index = (next - 1) as usize;
    (next, now + CHESS_EXERCISE_INTERVALS_SECS[index])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn statuses_profiles_and_classes_round_trip_in_snake_case() {
        for status in ChessReviewStatus::ALL {
            assert_eq!(ChessReviewStatus::parse(status.as_str()), Some(status));
            assert_eq!(
                serde_json::to_value(status).expect("status"),
                serde_json::Value::String(status.as_str().into())
            );
        }
        assert!(ChessReviewStatus::Running.is_pending());
        assert!(ChessReviewStatus::EngineUnavailable.is_finished());
        assert!(!ChessReviewStatus::Failed.is_finished());
        for profile in [ChessReviewProfile::Quick, ChessReviewProfile::Deep] {
            assert_eq!(ChessReviewProfile::parse(profile.as_str()), Some(profile));
        }
        for class in MoveClass::ALL {
            assert_eq!(
                serde_json::to_value(class).expect("class"),
                serde_json::Value::String(class.as_str().into())
            );
        }
        assert_eq!(MoveClass::ALL.len(), 10);
    }

    #[test]
    fn a_request_defaults_to_the_quick_profile_and_refuses_unknown_fields() {
        let empty: ChessReviewRequest = serde_json::from_str("{}").expect("empty body");
        assert_eq!(empty.profile, ChessReviewProfile::Quick);
        let deep: ChessReviewRequest = serde_json::from_str(r#"{"profile":"deep"}"#).expect("deep");
        assert_eq!(deep.profile, ChessReviewProfile::Deep);
        assert!(serde_json::from_str::<ChessReviewRequest>(r#"{"depth":40}"#).is_err());
        assert!(serde_json::from_str::<ChessReviewRequest>(r#"{"profile":"max"}"#).is_err());
    }

    #[test]
    fn exercises_space_out_on_success_and_come_back_at_once_on_failure() {
        let solved = ChessExerciseAttempt {
            solved: true,
            hinted: false,
        };
        assert_eq!(exercise_schedule(0, solved, 100), (1, 100 + 86_400));
        assert_eq!(exercise_schedule(1, solved, 100), (2, 100 + 259_200));
        assert_eq!(exercise_schedule(3, solved, 100), (4, 100 + 1_814_400));
        assert_eq!(exercise_schedule(4, solved, 100), (4, 100 + 1_814_400));
        let hinted = ChessExerciseAttempt {
            solved: true,
            hinted: true,
        };
        assert_eq!(exercise_schedule(2, hinted, 100), (2, 100 + 86_400));
        let failed = ChessExerciseAttempt {
            solved: false,
            hinted: true,
        };
        assert_eq!(exercise_schedule(3, failed, 100), (0, 100));
        assert!(
            serde_json::from_str::<ChessExerciseAttempt>(r#"{"solved":true,"streak":4}"#).is_err()
        );
        let target: ChessResultTarget = serde_json::from_str("{}").expect("empty target");
        assert_eq!(target.result_id, None);
    }

    #[test]
    fn nags_follow_the_pgn_standard_and_counts_add_up() {
        assert_eq!(MoveClass::Brilliant.nag(), Some(3));
        assert_eq!(MoveClass::Great.nag(), Some(1));
        assert_eq!(MoveClass::Mistake.nag(), Some(2));
        assert_eq!(MoveClass::Blunder.nag(), Some(4));
        assert_eq!(MoveClass::Inaccuracy.nag(), Some(6));
        assert_eq!(MoveClass::Best.nag(), None);
        let mut counts = ClassCounts::default();
        for class in MoveClass::ALL {
            counts.add(class);
            counts.add(class);
        }
        assert!(MoveClass::ALL.iter().all(|class| counts.get(*class) == 2));
        let eval = ReviewEval {
            mate: Some(-3),
            ..ReviewEval::default()
        };
        assert_eq!(
            serde_json::to_string(&eval).expect("eval"),
            r#"{"mate":-3}"#
        );
    }
}
