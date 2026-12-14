use super::super::board::Color;
use super::model::{move_loss, Eval};
use rcord_proto::chess_review::MoveClass;

pub const BEST_LOSS: f64 = 0.5;
pub const NEAR_BEST_LOSS: f64 = 1.0;
pub const EXCELLENT_LOSS: f64 = 2.0;
pub const GOOD_LOSS: f64 = 5.0;
pub const INACCURACY_LOSS: f64 = 10.0;
pub const MISTAKE_LOSS: f64 = 20.0;
pub const GREAT_EDGE: f64 = 15.0;
pub const BRILLIANT_EDGE: f64 = 10.0;
pub const BRILLIANT_BEFORE_MAX: f64 = 92.0;
pub const BRILLIANT_AFTER_MIN: f64 = 45.0;
pub const MISS_OFFER: f64 = 10.0;
pub const MISS_LOSS: f64 = 10.0;
pub const MISS_BAND: (f64, f64) = (35.0, 65.0);
pub const BOOK_LOSS_MAX: f64 = INACCURACY_LOSS;

#[derive(Clone, Debug, PartialEq)]
pub struct Candidate {
    pub uci: String,
    pub eval: Eval,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlyFacts {
    pub mover: Color,
    pub book: bool,
    pub played: String,
    pub before: Eval,
    pub after: Eval,
    pub lines: Vec<Candidate>,
    pub legal: usize,
    pub sacrifice: bool,
    pub recapture: bool,
    pub previous_loss: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Verdict {
    pub class: MoveClass,
    pub loss: f64,
    pub engine_move: bool,
    pub edge: Option<f64>,
}

impl PlyFacts {
    pub fn engine_move(&self) -> bool {
        self.lines
            .first()
            .is_some_and(|line| line.uci == self.played)
    }

    pub fn loss(&self) -> f64 {
        if self.engine_move() {
            0.0
        } else {
            move_loss(self.before, self.after, self.mover)
        }
    }

    pub fn edge(&self) -> Option<f64> {
        let played = self
            .lines
            .iter()
            .find(|line| line.uci == self.played)
            .map_or(self.after, |line| line.eval)
            .win_for(self.mover);
        self.lines
            .iter()
            .filter(|line| line.uci != self.played)
            .map(|line| line.eval.win_for(self.mover))
            .reduce(f64::max)
            .map(|alternative| played - alternative)
    }
}

pub fn classify(facts: &PlyFacts) -> Verdict {
    let loss = facts.loss();
    let engine_move = facts.engine_move();
    let edge = facts.edge();
    let verdict = |class| Verdict {
        class,
        loss,
        engine_move,
        edge,
    };
    if facts.book && loss < BOOK_LOSS_MAX {
        return verdict(MoveClass::Book);
    }
    let near_best = engine_move || loss <= NEAR_BEST_LOSS;
    let choice = facts.legal >= 2;
    let edge_at_least = |threshold: f64| edge.is_some_and(|edge| edge >= threshold);
    let before = facts.before.win_for(facts.mover);
    let after = facts.after.win_for(facts.mover);
    let critical = near_best && choice && facts.before.mate_for(facts.mover).is_none();
    if critical
        && facts.sacrifice
        && !facts.recapture
        && before < BRILLIANT_BEFORE_MAX
        && after >= BRILLIANT_AFTER_MIN
        && edge_at_least(BRILLIANT_EDGE)
    {
        return verdict(MoveClass::Brilliant);
    }
    if critical && !facts.recapture && edge_at_least(GREAT_EDGE) {
        return verdict(MoveClass::Great);
    }
    if engine_move || loss <= BEST_LOSS {
        return verdict(MoveClass::Best);
    }
    if loss >= MISS_LOSS
        && facts
            .previous_loss
            .is_some_and(|offered| offered >= MISS_OFFER)
        && (MISS_BAND.0..=MISS_BAND.1).contains(&after)
    {
        return verdict(MoveClass::Miss);
    }
    let opponent = facts.mover.other();
    let mate_thrown =
        facts.before.mate_for(facts.mover).is_some() && facts.after.mate_for(facts.mover).is_none();
    let mate_allowed =
        facts.before.mate_for(opponent).is_none() && facts.after.mate_for(opponent).is_some();
    let class = if loss >= MISTAKE_LOSS || mate_thrown || mate_allowed {
        MoveClass::Blunder
    } else if loss >= INACCURACY_LOSS {
        MoveClass::Mistake
    } else if loss >= GOOD_LOSS {
        MoveClass::Inaccuracy
    } else if loss > EXCELLENT_LOSS {
        MoveClass::Good
    } else {
        MoveClass::Excellent
    };
    verdict(class)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts(before: Eval, after: Eval, played: &str, lines: &[(&str, Eval)]) -> PlyFacts {
        PlyFacts {
            mover: Color::White,
            book: false,
            played: played.into(),
            before,
            after,
            lines: lines
                .iter()
                .map(|(uci, eval)| Candidate {
                    uci: (*uci).into(),
                    eval: *eval,
                })
                .collect(),
            legal: 20,
            sacrifice: false,
            recapture: false,
            previous_loss: None,
        }
    }

    fn class_of(facts: &PlyFacts) -> MoveClass {
        classify(facts).class
    }

    #[test]
    fn a_theory_move_is_book_unless_it_loses_heavily() {
        let mut gambit = facts(
            Eval::Cp(30),
            Eval::Cp(-20),
            "f2f4",
            &[("e2e4", Eval::Cp(30))],
        );
        gambit.book = true;
        assert_eq!(class_of(&gambit), MoveClass::Book);
        let mut heavy = gambit.clone();
        heavy.after = Eval::Cp(-200);
        assert_eq!(class_of(&heavy), MoveClass::Blunder);
    }

    #[test]
    fn a_sound_sacrifice_that_stands_out_is_brilliant() {
        let mut ply = facts(
            Eval::Cp(40),
            Eval::Cp(260),
            "d1h5",
            &[
                ("d1h5", Eval::Cp(260)),
                ("e1g1", Eval::Cp(30)),
                ("a2a3", Eval::Cp(10)),
            ],
        );
        ply.sacrifice = true;
        assert_eq!(class_of(&ply), MoveClass::Brilliant);
        let mut winning_already = ply.clone();
        winning_already.before = Eval::Cp(900);
        assert_eq!(class_of(&winning_already), MoveClass::Great);
        let mut unsound = ply.clone();
        unsound.after = Eval::Cp(-150);
        unsound.lines[0].uci = "e1g1".into();
        unsound.lines[1].uci = "d1h5".into();
        unsound.lines[1].eval = Eval::Cp(-150);
        assert_ne!(class_of(&unsound), MoveClass::Brilliant);
        let mut no_sacrifice = ply.clone();
        no_sacrifice.sacrifice = false;
        assert_eq!(class_of(&no_sacrifice), MoveClass::Great);
    }

    #[test]
    fn the_only_good_move_is_great_but_a_forced_recapture_is_not() {
        let ply = facts(
            Eval::Cp(0),
            Eval::Cp(0),
            "f3e5",
            &[("f3e5", Eval::Cp(0)), ("d2d4", Eval::Cp(-250))],
        );
        assert_eq!(class_of(&ply), MoveClass::Great);
        assert!(classify(&ply).edge.is_some_and(|edge| edge >= GREAT_EDGE));
        let mut recapture = ply.clone();
        recapture.recapture = true;
        assert_eq!(class_of(&recapture), MoveClass::Best);
        let mut forced = ply.clone();
        forced.legal = 1;
        assert_eq!(class_of(&forced), MoveClass::Best);
        let cashing_in = facts(
            Eval::Mate(1),
            Eval::Mated(Color::Black),
            "h5f7",
            &[("h5f7", Eval::Mate(1)), ("h5e5", Eval::Cp(100))],
        );
        assert_eq!(class_of(&cashing_in), MoveClass::Best);
        let mut sacrifice_for_mate = cashing_in.clone();
        sacrifice_for_mate.sacrifice = true;
        assert_eq!(class_of(&sacrifice_for_mate), MoveClass::Best);
    }

    #[test]
    fn the_engine_move_or_a_negligible_loss_is_best() {
        let ply = facts(
            Eval::Cp(30),
            Eval::Cp(10),
            "e2e4",
            &[("e2e4", Eval::Cp(30)), ("d2d4", Eval::Cp(25))],
        );
        assert_eq!(class_of(&ply), MoveClass::Best);
        assert_eq!(classify(&ply).loss, 0.0);
        let close = facts(
            Eval::Cp(30),
            Eval::Cp(27),
            "c2c4",
            &[("e2e4", Eval::Cp(30)), ("d2d4", Eval::Cp(29))],
        );
        assert_eq!(class_of(&close), MoveClass::Best);
    }

    #[test]
    fn losses_map_to_excellent_good_inaccuracy_mistake_and_blunder() {
        let lines = [("e2e4", Eval::Cp(0)), ("d2d4", Eval::Cp(0))];
        let cases = [
            (Eval::Cp(-10), MoveClass::Excellent),
            (Eval::Cp(-30), MoveClass::Good),
            (Eval::Cp(-70), MoveClass::Inaccuracy),
            (Eval::Cp(-150), MoveClass::Mistake),
            (Eval::Cp(-400), MoveClass::Blunder),
            (Eval::Mate(-3), MoveClass::Blunder),
        ];
        for (after, expected) in cases {
            let ply = facts(Eval::Cp(0), after, "a2a3", &lines);
            assert_eq!(class_of(&ply), expected, "{after:?} {}", ply.loss());
        }
        let missed_mate = facts(
            Eval::Mate(2),
            Eval::Cp(1_400),
            "a2a3",
            &[("d1h5", Eval::Mate(2))],
        );
        assert_eq!(class_of(&missed_mate), MoveClass::Blunder);
        assert!(classify(&missed_mate).loss < INACCURACY_LOSS);
        let thrown_mate = facts(
            Eval::Mate(2),
            Eval::Cp(300),
            "a2a3",
            &[("d1h5", Eval::Mate(2))],
        );
        assert_eq!(class_of(&thrown_mate), MoveClass::Blunder);
        let slower_mate = facts(
            Eval::Mate(2),
            Eval::Mate(4),
            "a2a3",
            &[("d1h5", Eval::Mate(2))],
        );
        assert_eq!(class_of(&slower_mate), MoveClass::Best);
        let allowed_mate = facts(
            Eval::Cp(-1_200),
            Eval::Mate(-6),
            "a2a3",
            &[("d1d2", Eval::Cp(-1_200))],
        );
        assert_eq!(class_of(&allowed_mate), MoveClass::Blunder);
        assert!(classify(&allowed_mate).loss < INACCURACY_LOSS);
        let already_mated = facts(
            Eval::Mate(-3),
            Eval::Mate(-2),
            "a2a3",
            &[("d1d2", Eval::Mate(-3))],
        );
        assert_eq!(class_of(&already_mated), MoveClass::Best);
    }

    #[test]
    fn missing_the_opponents_gift_is_a_miss() {
        let mut ply = facts(
            Eval::Cp(450),
            Eval::Cp(20),
            "a2a3",
            &[("d1d8", Eval::Cp(450)), ("e1g1", Eval::Cp(60))],
        );
        ply.previous_loss = Some(35.0);
        assert_eq!(class_of(&ply), MoveClass::Miss);
        let mut no_gift = ply.clone();
        no_gift.previous_loss = Some(2.0);
        assert_eq!(class_of(&no_gift), MoveClass::Blunder);
        let mut collapse = ply.clone();
        collapse.after = Eval::Cp(-400);
        assert_eq!(class_of(&collapse), MoveClass::Blunder);
        let mut offered_mate = ply.clone();
        offered_mate.before = Eval::Mate(2);
        offered_mate.lines[0].eval = Eval::Mate(2);
        assert_eq!(class_of(&offered_mate), MoveClass::Miss);
        offered_mate.previous_loss = Some(2.0);
        assert_eq!(class_of(&offered_mate), MoveClass::Blunder);
    }

    #[test]
    fn black_moves_are_judged_from_blacks_side() {
        let mut ply = facts(
            Eval::Cp(0),
            Eval::Cp(400),
            "e7e5",
            &[("d7d5", Eval::Cp(0)), ("g8f6", Eval::Cp(10))],
        );
        ply.mover = Color::Black;
        assert_eq!(class_of(&ply), MoveClass::Blunder);
        ply.after = Eval::Cp(-50);
        assert_eq!(class_of(&ply), MoveClass::Best);
    }
}
