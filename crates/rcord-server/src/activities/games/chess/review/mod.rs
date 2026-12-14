pub mod annotate;
pub mod classify;
pub mod coach;
pub mod eco;
pub mod game;
pub mod model;
pub mod phases;
pub mod tactics;

use super::board::{square_name, Color, Kind, Move, Position, Square};
use super::notation::san;
use classify::{classify, Candidate, PlyFacts};
use coach::{numbered_line, Coaching, Line};
use game::ReviewGame;
use model::{
    combined_accuracy, complexity, move_accuracy, performance, round1, side, volatility_weights,
    Eval, Outcome,
};
use rcord_proto::chess_review::{
    ChessReport, ClassCounts, GamePhase, KeyMoment, KeyMomentKind, Motif, MoveClass, ReviewLine,
    ReviewMotif, ReviewOpening, ReviewPhaseScore, ReviewPlayer, ReviewPly, CHESS_REVIEW_ALGORITHM,
    CHESS_REVIEW_KEY_MOMENTS_MAX, CHESS_REVIEW_KEY_MOMENTS_MIN, CHESS_REVIEW_LINE_SHOWN_MAX,
    CHESS_REVIEW_PLIES_MAX,
};
use tactics::Finding;

pub const TURNING_SWING: f64 = 15.0;
pub const CROSSING_SWING: f64 = 10.0;
pub const FILLER_SWING: f64 = 1.0;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EngineLine {
    pub eval: Eval,
    pub moves: Vec<Move>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PositionReview {
    pub lines: Vec<EngineLine>,
}

impl PositionReview {
    pub fn eval(&self) -> Option<Eval> {
        self.lines.first().map(|line| line.eval)
    }

    pub fn terminal(position: &Position) -> Option<Self> {
        let eval = if position.legal_moves().is_empty() {
            if position.in_check() {
                Eval::Mated(position.turn())
            } else {
                Eval::Cp(0)
            }
        } else if position.insufficient_material() {
            Eval::Cp(0)
        } else {
            return None;
        };
        Some(Self {
            lines: vec![EngineLine {
                eval,
                moves: Vec::new(),
            }],
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EngineInfo {
    pub name: String,
    pub depth: u32,
}

pub fn analysed_plies(total: usize) -> usize {
    total.min(CHESS_REVIEW_PLIES_MAX)
}

fn review_line(position: &Position, line: &EngineLine) -> ReviewLine {
    let mut current = position.clone();
    let mut uci = Vec::new();
    let mut sans = Vec::new();
    for mv in line.moves.iter().take(CHESS_REVIEW_LINE_SHOWN_MAX) {
        uci.push(mv.uci());
        sans.push(san(&current, *mv));
        current = current.after(*mv);
    }
    ReviewLine {
        eval: line.eval.to_review(),
        uci,
        san: sans,
    }
}

fn names(squares: &[Square]) -> Vec<String> {
    squares.iter().map(|square| square_name(*square)).collect()
}

fn motif_of(finding: &Finding) -> ReviewMotif {
    let (kind, squares) = match finding {
        Finding::Fork { at, targets, .. } => {
            let mut squares = vec![*at];
            squares.extend(targets.iter().map(|(square, _)| *square));
            (Motif::Fork, squares)
        }
        Finding::Pin { by, pinned, behind } => (Motif::Pin, vec![*by, pinned.0, behind.0]),
        Finding::Skewer { by, front, back } => (Motif::Skewer, vec![*by, front.0, back.0]),
        Finding::Discovered { by, target } => (Motif::DiscoveredAttack, vec![by.0, target.0]),
        Finding::Hanging { at, .. } => (Motif::HangingPiece, vec![*at]),
        Finding::MaterialGain { .. } => (Motif::MaterialGain, Vec::new()),
        Finding::Promotion { at, .. } => (Motif::Promotion, vec![*at]),
        Finding::Castling { .. } => (Motif::Castling, Vec::new()),
        Finding::Sacrifice { at, .. } => (Motif::Sacrifice, vec![*at]),
        Finding::Checkmate => (Motif::ForcedMate, Vec::new()),
    };
    ReviewMotif {
        kind,
        squares: names(&squares),
    }
}

fn outcome(game: &ReviewGame, color: Color) -> Outcome {
    match (game.winner, game.result()) {
        (Some(winner), _) if winner == color => Outcome::Win,
        (Some(_), _) => Outcome::Loss,
        (None, "1/2-1/2") => Outcome::Draw,
        (None, _) => Outcome::Unfinished,
    }
}

struct Scored {
    color: Color,
    phase: GamePhase,
    accuracy: Option<f64>,
    weight: f64,
    cp_loss: Option<u32>,
    complexity: f64,
    class: Option<MoveClass>,
}

fn player(game: &ReviewGame, color: Color, scored: &[Scored]) -> ReviewPlayer {
    let mine: Vec<&Scored> = scored.iter().filter(|entry| entry.color == color).collect();
    let samples: Vec<(f64, f64)> = mine
        .iter()
        .filter_map(|entry| entry.accuracy.map(|accuracy| (accuracy, entry.weight)))
        .collect();
    let accuracy = combined_accuracy(&samples).map(round1);
    let losses: Vec<u32> = mine.iter().filter_map(|entry| entry.cp_loss).collect();
    let acpl = (!losses.is_empty()).then(|| {
        round1(losses.iter().map(|loss| f64::from(*loss)).sum::<f64>() / losses.len() as f64)
    });
    let mut classes = ClassCounts::default();
    for class in mine.iter().filter_map(|entry| entry.class) {
        classes.add(class);
    }
    let phases = GamePhase::ALL
        .into_iter()
        .map(|phase| {
            let inside: Vec<&&Scored> = mine.iter().filter(|entry| entry.phase == phase).collect();
            let samples: Vec<(f64, f64)> = inside
                .iter()
                .filter_map(|entry| entry.accuracy.map(|accuracy| (accuracy, entry.weight)))
                .collect();
            ReviewPhaseScore {
                phase,
                moves: u32::try_from(inside.len()).unwrap_or(u32::MAX),
                accuracy: combined_accuracy(&samples).map(round1),
            }
        })
        .collect();
    let performance = accuracy.map(|accuracy| {
        let mean =
            mine.iter().map(|entry| entry.complexity).sum::<f64>() / mine.len().max(1) as f64;
        performance(accuracy, mean, outcome(game, color), samples.len())
    });
    ReviewPlayer {
        side: side(color),
        name: game.name_of(color).to_string(),
        accuracy,
        acpl,
        performance,
        classes,
        phases,
    }
}

fn moment_kind(class: Option<MoveClass>) -> Option<(KeyMomentKind, f64)> {
    match class? {
        MoveClass::Brilliant => Some((KeyMomentKind::Brilliant, 100.0)),
        MoveClass::Great => Some((KeyMomentKind::Great, 60.0)),
        MoveClass::Miss => Some((KeyMomentKind::Miss, 40.0)),
        MoveClass::Blunder => Some((KeyMomentKind::Blunder, 40.0)),
        MoveClass::Mistake => Some((KeyMomentKind::Mistake, 20.0)),
        MoveClass::Book
        | MoveClass::Best
        | MoveClass::Excellent
        | MoveClass::Good
        | MoveClass::Inaccuracy => None,
    }
}

fn turning_text(after: f64, eval: Option<Eval>) -> String {
    let sentence = if after >= coach::ADVANTAGE {
        "Les Blancs prennent l'avantage."
    } else if after <= coach::DISADVANTAGE {
        "Les Noirs prennent l'avantage."
    } else {
        "La partie s'équilibre."
    };
    match eval {
        Some(eval) => format!("{sentence} Évaluation : {}.", coach::eval_text(eval)),
        None => sentence.to_string(),
    }
}

fn key_moments(plies: &[ReviewPly], start: Option<Eval>) -> Vec<KeyMoment> {
    let mut previous = start.map(Eval::white_win);
    let mut candidates: Vec<(f64, usize, KeyMomentKind, f64)> = Vec::new();
    let mut fillers: Vec<(f64, usize, f64)> = Vec::new();
    for (index, ply) in plies.iter().enumerate() {
        let (Some(before), Some(after)) = (previous, ply.win_chance) else {
            previous = ply.win_chance;
            continue;
        };
        previous = Some(after);
        let swing = after - before;
        let crossing = (before - 50.0) * (after - 50.0) < 0.0 && swing.abs() >= CROSSING_SWING;
        match moment_kind(ply.class) {
            Some((kind, bonus)) => candidates.push((swing.abs() + bonus, index, kind, swing)),
            None if swing.abs() >= TURNING_SWING || crossing => {
                candidates.push((swing.abs(), index, KeyMomentKind::TurningPoint, swing));
            }
            None if swing.abs() >= FILLER_SWING => fillers.push((swing.abs(), index, swing)),
            None => {}
        }
    }
    candidates.sort_by(|left, right| right.0.total_cmp(&left.0).then(left.1.cmp(&right.1)));
    candidates.truncate(CHESS_REVIEW_KEY_MOMENTS_MAX);
    if candidates.len() < CHESS_REVIEW_KEY_MOMENTS_MIN {
        fillers.sort_by(|left, right| right.0.total_cmp(&left.0).then(left.1.cmp(&right.1)));
        let missing = CHESS_REVIEW_KEY_MOMENTS_MIN - candidates.len();
        candidates.extend(
            fillers
                .into_iter()
                .take(missing)
                .map(|(score, index, swing)| (score, index, KeyMomentKind::TurningPoint, swing)),
        );
    }
    candidates.sort_by_key(|candidate| candidate.1);
    candidates
        .into_iter()
        .map(|(_, index, kind, swing)| {
            let ply = &plies[index];
            let mover = match ply.side {
                rcord_proto::chess_review::ReviewSide::White => Color::White,
                rcord_proto::chess_review::ReviewSide::Black => Color::Black,
            };
            let shown = numbered_line(ply.move_number, mover, std::slice::from_ref(&ply.san));
            let label = match kind {
                KeyMomentKind::TurningPoint => "Tournant de la partie",
                _ => ply.class.map_or("Tournant de la partie", MoveClass::label),
            };
            let eval = ply.eval.as_ref().and_then(Eval::from_review);
            let text = match (kind, &ply.explanation) {
                (KeyMomentKind::TurningPoint, _) | (_, None) => {
                    turning_text(ply.win_chance.unwrap_or(50.0), eval)
                }
                (_, Some(explanation)) => explanation.clone(),
            };
            KeyMoment {
                ply: ply.ply,
                kind,
                swing: round1(swing),
                title: format!("{shown} — {label}"),
                text,
            }
        })
        .collect()
}

fn has_queen(position: &Position, color: Color) -> bool {
    position
        .pieces()
        .any(|(_, piece)| piece.color == color && piece.kind == Kind::Queen)
}

fn replay_findings(position: &Position, line: &[Move]) -> Vec<Finding> {
    match line.split_first() {
        Some((first, rest)) => {
            let next = position.after(*first);
            tactics::findings(position, *first, &next, rest)
        }
        None => Vec::new(),
    }
}

pub fn build(
    game: &ReviewGame,
    analysis: &[PositionReview],
    engine: Option<&EngineInfo>,
) -> ChessReport {
    let total = game.plies();
    let analyzed = if engine.is_some() {
        analysis.len().saturating_sub(1).min(analysed_plies(total))
    } else {
        0
    };
    let walk = if game.parts.headers.start_fen.is_none() {
        eco::book().walk(&game.positions)
    } else {
        eco::BookWalk {
            book_plies: 0,
            opening: None,
        }
    };
    let split = phases::split(&game.positions, walk.book_plies);
    let white_wins: Vec<f64> = analysis
        .iter()
        .take(analyzed + 1)
        .filter_map(|review| review.eval().map(Eval::white_win))
        .collect();
    let weights = if white_wins.len() == analyzed + 1 {
        volatility_weights(&white_wins)
    } else {
        Vec::new()
    };
    let mut plies = Vec::with_capacity(total);
    let mut scored = Vec::with_capacity(total);
    let mut previous_loss: Option<f64> = None;
    let mut opening_text: Option<String> = None;
    let mut theory = true;
    let mut book_plies = 0_usize;
    for ply in 1..=total {
        let before_position = &game.positions[ply - 1];
        let after_position = &game.positions[ply];
        let mv = game.moves[ply - 1];
        let mover = before_position.turn();
        let move_number = game.move_number(ply);
        let number = u32::try_from(ply).unwrap_or(u32::MAX);
        let phase = phases::phase_at(number, &split);
        let book = theory && ply <= walk.book_plies;
        if book {
            if let Some(opening) = eco::book().named(after_position) {
                opening_text = Some(format!("{} ({})", opening.name, opening.eco));
            }
        }
        let reviewed = (ply <= analyzed)
            .then(|| (&analysis[ply - 1], &analysis[ply]))
            .and_then(|(before, after)| Some((before, after, before.eval()?, after.eval()?)));
        let after_line: &[Move] = reviewed
            .and_then(|(_, after, _, _)| after.lines.first())
            .map_or(&[], |line| line.moves.as_slice());
        let found = tactics::findings(before_position, mv, after_position, after_line);
        let reply = match reviewed {
            Some(_) => after_line.first().copied(),
            None => game.moves.get(ply).copied(),
        };
        let hanging = tactics::left_hanging(before_position, mv, after_position, reply);
        let threat = replay_findings(after_position, after_line);
        let weakens = tactics::weakens_king(
            before_position,
            mv,
            has_queen(before_position, mover.other()),
        );
        let recapture = ply >= 2
            && tactics::is_recapture(
                Some((&game.positions[ply - 2], game.moves[ply - 2])),
                before_position,
                mv,
            );
        let mut entry = ReviewPly {
            ply: number,
            move_number,
            side: side(mover),
            san: game.sans[ply - 1].clone(),
            uci: mv.uci(),
            fen: after_position.fen(),
            material: phases::balance(after_position),
            phase,
            book,
            clock_ms: game.clocks[ply - 1],
            eval: None,
            win_chance: None,
            class: book.then_some(MoveClass::Book),
            accuracy: None,
            win_loss: None,
            cp_loss: None,
            best: None,
            alternatives: Vec::new(),
            motifs: Vec::new(),
            explanation: None,
        };
        let mut motifs: Vec<ReviewMotif> = found.iter().map(motif_of).collect();
        let mut score = Scored {
            color: mover,
            phase,
            accuracy: None,
            weight: weights.get(ply - 1).copied().unwrap_or(1.0),
            cp_loss: None,
            complexity: 0.0,
            class: entry.class,
        };
        let mut best_line: Option<ReviewLine> = None;
        let mut best_findings: Vec<Finding> = Vec::new();
        let mut continuation: Vec<String> = Vec::new();
        let mut evals: Option<(Eval, Eval, Eval)> = None;
        if let Some((before_review, _, before, after)) = reviewed {
            let lines: Vec<Candidate> = before_review
                .lines
                .iter()
                .filter_map(|line| {
                    line.moves.first().map(|first| Candidate {
                        uci: first.uci(),
                        eval: line.eval,
                    })
                })
                .collect();
            let facts = PlyFacts {
                mover,
                book,
                played: mv.uci(),
                before,
                after,
                lines,
                legal: before_position.legal_moves().len(),
                sacrifice: found
                    .iter()
                    .any(|finding| matches!(finding, Finding::Sacrifice { .. })),
                recapture,
                previous_loss,
            };
            let verdict = classify(&facts);
            if book && verdict.class != MoveClass::Book {
                theory = false;
                entry.book = false;
            }
            previous_loss = Some(verdict.loss);
            let cp_loss = if verdict.engine_move {
                0
            } else {
                model::cp_loss(before, after, mover)
            };
            let accuracy = move_accuracy(verdict.loss);
            entry.eval = Some(after.to_review());
            entry.win_chance = Some(round1(after.white_win()));
            entry.class = Some(verdict.class);
            entry.accuracy = Some(round1(accuracy));
            entry.win_loss = Some(round1(verdict.loss));
            entry.cp_loss = Some(cp_loss);
            score.accuracy = Some(accuracy);
            score.cp_loss = Some(cp_loss);
            score.class = Some(verdict.class);
            if let [first, second, ..] = before_review.lines.as_slice() {
                score.complexity =
                    complexity(Some(first.eval.win_for(mover) - second.eval.win_for(mover)));
            }
            if let Some(top) = before_review
                .lines
                .first()
                .filter(|line| !line.moves.is_empty())
            {
                best_line = Some(review_line(before_position, top));
                if top.moves.first() != Some(&mv) {
                    best_findings = replay_findings(before_position, &top.moves);
                }
            }
            entry.alternatives = before_review
                .lines
                .iter()
                .skip(1)
                .filter(|line| !line.moves.is_empty())
                .map(|line| review_line(before_position, line))
                .collect();
            continuation.push(game.sans[ply - 1].clone());
            if let Some(next) = analysis[ply].lines.first() {
                continuation.extend(
                    review_line(after_position, next)
                        .san
                        .into_iter()
                        .take(CHESS_REVIEW_LINE_SHOWN_MAX - 1),
                );
            }
            if before.mate_for(mover).is_some() && after.mate_for(mover).is_none() {
                motifs.push(ReviewMotif {
                    kind: Motif::MissedMate,
                    squares: Vec::new(),
                });
            }
            if after.mate_for(mover).is_some() && !found.contains(&Finding::Checkmate) {
                motifs.push(ReviewMotif {
                    kind: Motif::ForcedMate,
                    squares: Vec::new(),
                });
            }
            evals = Some((
                before,
                after,
                best_line
                    .as_ref()
                    .and_then(|line| Eval::from_review(&line.eval))
                    .unwrap_or(before),
            ));
        }
        if entry.book {
            book_plies = ply;
        }
        let error = entry.class.is_some_and(MoveClass::is_error);
        let judged = evals.is_some() && !error;
        motifs.retain(|motif| motif.kind != Motif::Sacrifice || judged);
        if error {
            if let Some(finding) = &hanging {
                motifs.push(motif_of(finding));
            }
            if weakens {
                motifs.push(ReviewMotif {
                    kind: Motif::KingSafety,
                    squares: Vec::new(),
                });
            }
        }
        let coaching = Coaching {
            class: entry.class,
            mover,
            opening: opening_text.as_deref().filter(|_| entry.book),
            before: evals.map(|(before, _, _)| before),
            after: evals.map(|(_, after, _)| after),
            played: &found,
            hanging: hanging.as_ref().filter(|_| error),
            threat: if error { &threat } else { &[] },
            weakens_king: weakens && error,
            best: best_line
                .as_ref()
                .zip(evals)
                .map(|(line, (_, _, eval))| Line {
                    move_number,
                    mover,
                    sans: &line.san,
                    eval,
                }),
            best_findings: &best_findings,
            continuation: evals.map(|(_, after, _)| Line {
                move_number,
                mover,
                sans: &continuation,
                eval: after,
            }),
        };
        entry.explanation = coaching.explain();
        entry.best = best_line;
        entry.motifs = motifs;
        plies.push(entry);
        scored.push(score);
    }
    let start = analysis
        .first()
        .and_then(PositionReview::eval)
        .filter(|_| analyzed > 0);
    let key_moments = if analyzed > 0 {
        key_moments(&plies, start)
    } else {
        Vec::new()
    };
    ChessReport {
        algorithm: CHESS_REVIEW_ALGORITHM,
        engine: engine.map(|info| info.name.clone()),
        depth: engine.map(|info| info.depth),
        start_fen: game.start().fen(),
        result: game.result().to_string(),
        termination: game.termination().map(str::to_string),
        total_plies: u32::try_from(total).unwrap_or(u32::MAX),
        analyzed_plies: u32::try_from(analyzed).unwrap_or(u32::MAX),
        truncated: total > CHESS_REVIEW_PLIES_MAX,
        opening: walk.opening.map(|(ply, opening)| ReviewOpening {
            eco: opening.eco.to_string(),
            name: opening.name.to_string(),
            source_name: opening.source.to_string(),
            ply: u32::try_from(ply).unwrap_or(u32::MAX),
            book_plies: u32::try_from(book_plies).unwrap_or(u32::MAX),
        }),
        phases: split,
        white: player(game, Color::White, &scored),
        black: player(game, Color::Black, &scored),
        key_moments,
        plies,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::activities::games::chess::board::Uci;
    use serde_json::json;

    fn summary(sans: &[&str], winner: Option<usize>, termination: &str) -> serde_json::Value {
        json!({
            "kind": "chess",
            "board": 1,
            "seats": ["1", "2"],
            "ended_at": 1_765_000_000_000_i64,
            "record": {
                "time_control": "300+2",
                "start_fen": null,
                "first_fullmove": 1,
                "black_first": false,
                "white": 0,
                "sans": sans,
                "clocks": [],
                "termination": termination,
                "winner": winner,
            }
        })
    }

    fn game(sans: &[&str], winner: Option<usize>, termination: &str) -> ReviewGame {
        let names = ["alice".to_string(), "bob".to_string()];
        ReviewGame::from_summary(&summary(sans, winner, termination), &names).expect("game")
    }

    fn review(position: &Position, lines: &[(Eval, &[&str])]) -> PositionReview {
        PositionReview {
            lines: lines
                .iter()
                .map(|(eval, moves)| {
                    let mut current = position.clone();
                    let moves = moves
                        .iter()
                        .map(|uci| {
                            let mv = current.find(Uci::parse(uci).expect("uci")).expect("legal");
                            current = current.after(mv);
                            mv
                        })
                        .collect();
                    EngineLine { eval: *eval, moves }
                })
                .collect(),
        }
    }

    fn from_fen(fen: &str, sans: &[&str], winner: Option<usize>, termination: &str) -> ReviewGame {
        let position = Position::from_fen(fen).expect("fen");
        let summary = json!({
            "kind": "chess",
            "board": 1,
            "seats": ["1", "2"],
            "ended_at": 1_765_000_000_000_i64,
            "record": {
                "time_control": "300+2",
                "start_fen": fen,
                "first_fullmove": position.fullmove(),
                "black_first": position.turn() == Color::Black,
                "white": 0,
                "sans": sans,
                "clocks": [],
                "termination": termination,
                "winner": winner,
            }
        });
        let names = ["alice".to_string(), "bob".to_string()];
        ReviewGame::from_summary(&summary, &names).expect("game")
    }

    fn judged(game: &ReviewGame, scripted: &[&[(Eval, &[&str])]]) -> ChessReport {
        let mut analysis: Vec<PositionReview> = scripted
            .iter()
            .enumerate()
            .map(|(index, lines)| review(&game.positions[index], lines))
            .collect();
        if analysis.len() == game.plies() {
            analysis.extend(PositionReview::terminal(&game.positions[game.plies()]));
        }
        let engine = EngineInfo {
            name: "Stockfish".into(),
            depth: 14,
        };
        build(game, &analysis, Some(&engine))
    }

    fn opening_words(report: &ChessReport) -> Vec<Option<&str>> {
        report
            .plies
            .iter()
            .map(|ply| {
                ply.explanation
                    .as_deref()
                    .and_then(|text| text.split(" — ").next())
            })
            .collect()
    }

    fn scholar() -> (ReviewGame, Vec<PositionReview>) {
        let game = game(
            &["e4", "e5", "Bc4", "Nc6", "Qh5", "Nf6", "Qxf7#"],
            Some(0),
            "checkmate",
        );
        let p = &game.positions;
        let analysis = vec![
            review(
                &p[0],
                &[
                    (Eval::Cp(30), &["e2e4", "e7e5"]),
                    (Eval::Cp(25), &["d2d4"]),
                    (Eval::Cp(20), &["g1f3"]),
                ],
            ),
            review(
                &p[1],
                &[(Eval::Cp(30), &["e7e5", "g1f3"]), (Eval::Cp(40), &["c7c5"])],
            ),
            review(
                &p[2],
                &[(Eval::Cp(35), &["g1f3", "b8c6"]), (Eval::Cp(25), &["f1c4"])],
            ),
            review(
                &p[3],
                &[(Eval::Cp(25), &["g8f6", "d2d3"]), (Eval::Cp(30), &["b8c6"])],
            ),
            review(
                &p[4],
                &[(Eval::Cp(30), &["g1f3"]), (Eval::Cp(10), &["d1h5"])],
            ),
            review(
                &p[5],
                &[
                    (Eval::Cp(20), &["g7g6", "h5f3"]),
                    (Eval::Cp(40), &["d8e7"]),
                    (Eval::Cp(80), &["d8f6"]),
                ],
            ),
            review(&p[6], &[(Eval::Mate(1), &["h5f7"])]),
            PositionReview::terminal(&p[7]).expect("checkmate"),
        ];
        (game, analysis)
    }

    #[test]
    fn a_full_review_classifies_explains_scores_and_annotates_the_game() {
        let (game, analysis) = scholar();
        let engine = EngineInfo {
            name: "Stockfish".into(),
            depth: 14,
        };
        let report = build(&game, &analysis, Some(&engine));
        assert_eq!(report.total_plies, 7);
        assert_eq!(report.analyzed_plies, 7);
        assert!(!report.truncated);
        assert_eq!(report.result, "1-0");
        let opening = report.opening.as_ref().expect("opening");
        assert_eq!(
            (opening.eco.as_str(), opening.name.as_str()),
            ("C23", "Ouverture du fou")
        );
        assert_eq!(opening.book_plies, 3);
        let classes: Vec<Option<MoveClass>> = report.plies.iter().map(|ply| ply.class).collect();
        assert_eq!(
            classes,
            vec![
                Some(MoveClass::Book),
                Some(MoveClass::Book),
                Some(MoveClass::Book),
                Some(MoveClass::Best),
                Some(MoveClass::Excellent),
                Some(MoveClass::Blunder),
                Some(MoveClass::Best),
            ]
        );
        assert_eq!(
            report.plies[2].explanation.as_deref(),
            Some("Théorie — Ouverture du fou (C23).")
        );
        assert_eq!(
            report.plies[5].explanation.as_deref(),
            Some("Gaffe — Ce coup permet à l'adversaire de mater en un coup. La meilleure suite était 3...g6 4.Df3 (+0,2).")
        );
        assert_eq!(
            report.plies[6].explanation.as_deref(),
            Some("Meilleur coup. Échec et mat.")
        );
        assert!(report.plies[6]
            .motifs
            .iter()
            .any(|motif| motif.kind == Motif::ForcedMate));
        let blunder = &report.plies[5];
        assert_eq!(
            blunder.best.as_ref().map(|line| line.san.clone()),
            Some(vec!["g6".to_string(), "Qf3".to_string()])
        );
        assert_eq!(blunder.alternatives.len(), 2);
        assert_eq!(blunder.cp_loss, Some(980));
        assert_eq!(blunder.eval.as_ref().and_then(|eval| eval.mate), Some(1));
        let white = report.white.accuracy.expect("white accuracy");
        let black = report.black.accuracy.expect("black accuracy");
        assert!(white > 90.0 && black < white, "{white} {black}");
        assert_eq!(report.black.classes.blunder, 1);
        assert_eq!(report.white.classes.book, 2);
        assert_eq!(report.white.name, "alice");
        assert!(report
            .white
            .performance
            .as_ref()
            .is_some_and(|performance| performance.elo
                > report
                    .black
                    .performance
                    .as_ref()
                    .map_or(0, |black| black.elo)));
        assert_eq!(report.white.phases.len(), 3);
        assert_eq!(report.white.phases[0].moves, 4);
        assert!(report
            .key_moments
            .iter()
            .any(|moment| moment.ply == 6 && moment.kind == KeyMomentKind::Blunder));
        assert!(report
            .key_moments
            .windows(2)
            .all(|pair| pair[0].ply < pair[1].ply));
        let pgn = annotate::annotated_pgn(&game.parts.headers, &report);
        assert!(pgn.contains("[ECO \"C23\"]"));
        assert!(pgn.contains("[WhiteAccuracy \""));
        assert!(pgn.contains("Nf6 $4 {[%eval #1]"));
        assert!(pgn.contains("( 3... g6 4. Qf3 )"));
        assert!(pgn.trim_end().ends_with("Qxf7# 1-0"));
    }

    #[test]
    fn a_theory_move_that_loses_heavily_ends_the_book_stretch() {
        let (game, mut analysis) = scholar();
        analysis[3] = review(
            &game.positions[3],
            &[
                (Eval::Cp(-300), &["g8f6", "d2d3"]),
                (Eval::Cp(-280), &["b8c6"]),
            ],
        );
        let engine = EngineInfo {
            name: "Stockfish".into(),
            depth: 14,
        };
        let report = build(&game, &analysis, Some(&engine));
        assert_eq!(report.plies[1].class, Some(MoveClass::Book));
        assert_eq!(report.plies[2].class, Some(MoveClass::Blunder));
        assert!(report.plies[1].book && !report.plies[2].book);
        let opening = report.opening.as_ref().expect("opening");
        assert_eq!((opening.eco.as_str(), opening.book_plies), ("C23", 2));
        assert!(report.plies[2]
            .explanation
            .as_deref()
            .is_some_and(|text| text.starts_with("Gaffe — ")));
    }

    #[test]
    fn without_an_engine_the_review_keeps_navigation_opening_material_and_phases() {
        let (game, _) = scholar();
        let report = build(&game, &[], None);
        assert_eq!(report.analyzed_plies, 0);
        assert_eq!(report.engine, None);
        assert_eq!(report.plies.len(), 7);
        assert!(report
            .plies
            .iter()
            .all(|ply| ply.eval.is_none() && ply.accuracy.is_none()));
        assert_eq!(report.plies[0].class, Some(MoveClass::Book));
        assert_eq!(report.plies[5].class, None);
        assert_eq!(report.plies[6].material, 1);
        assert_eq!(
            report.plies[6].explanation.as_deref(),
            Some("Échec et mat.")
        );
        assert_eq!(
            report.opening.as_ref().map(|opening| opening.eco.as_str()),
            Some("C23")
        );
        assert_eq!(report.white.accuracy, None);
        assert!(report.key_moments.is_empty());
        let pgn = annotate::annotated_pgn(&game.parts.headers, &report);
        assert!(!pgn.contains("%eval") && pgn.contains("[Opening \"Ouverture du fou\"]"));
    }

    #[test]
    fn only_the_first_three_hundred_plies_are_analysed() {
        let cycle = ["Nf3", "Nf6", "Ng1", "Ng8"];
        let sans: Vec<&str> = cycle.iter().copied().cycle().take(304).collect();
        let game = game(&sans, None, "agreement");
        assert_eq!(analysed_plies(game.plies()), 300);
        let analysis: Vec<PositionReview> = (0..=300)
            .map(|index| PositionReview {
                lines: vec![EngineLine {
                    eval: Eval::Cp(0),
                    moves: vec![game.moves[index]],
                }],
            })
            .collect();
        let report = build(
            &game,
            &analysis,
            Some(&EngineInfo {
                name: "Stockfish".into(),
                depth: 10,
            }),
        );
        assert_eq!(report.total_plies, 304);
        assert_eq!(report.analyzed_plies, 300);
        assert!(report.truncated);
        assert!(report.plies[299].class.is_some());
        assert!(report.plies[300].eval.is_none() && report.plies[300].class.is_none());
        assert_eq!(report.result, "1/2-1/2");
        assert_eq!(report.white.accuracy, Some(100.0));
        assert_eq!(report.white.acpl, Some(0.0));
    }

    #[test]
    fn legals_mate_shows_a_found_sacrifice_as_brilliant_and_the_greedy_capture_as_a_blunder() {
        let game = from_fen(
            "rn1qkbnr/ppp2p1p/3p2p1/4p3/2B1P1b1/2N2N2/PPPP1PPP/R1BQK2R w KQkq - 0 5",
            &["Nxe5", "Bxd1", "Bxf7+", "Ke7", "Nd5#"],
            Some(0),
            "checkmate",
        );
        let report = judged(
            &game,
            &[
                &[
                    (Eval::Cp(180), &["f3e5", "d6e5", "d1g4"]),
                    (Eval::Cp(40), &["h2h3", "g4f3"]),
                    (Eval::Cp(30), &["d2d3"]),
                ],
                &[
                    (Eval::Cp(180), &["d6e5", "d1g4"]),
                    (Eval::Mate(2), &["g4d1", "c4f7", "e8e7", "c3d5"]),
                ],
                &[(Eval::Mate(2), &["c4f7", "e8e7", "c3d5"])],
                &[(Eval::Mate(1), &["e8e7", "c3d5"])],
                &[(Eval::Mate(1), &["c3d5"])],
            ],
        );
        let classes: Vec<Option<MoveClass>> = report.plies.iter().map(|ply| ply.class).collect();
        assert_eq!(
            classes,
            vec![
                Some(MoveClass::Brilliant),
                Some(MoveClass::Blunder),
                Some(MoveClass::Best),
                Some(MoveClass::Best),
                Some(MoveClass::Best),
            ]
        );
        let sacrifice = &report.plies[0];
        assert!(
            sacrifice
                .motifs
                .iter()
                .any(|motif| motif.kind == Motif::Sacrifice),
            "{:?}",
            sacrifice.motifs
        );
        assert!(
            sacrifice
                .explanation
                .as_deref()
                .is_some_and(|text| text.starts_with("Coup brillant — Le sacrifice")),
            "{:?}",
            sacrifice.explanation
        );
        let greedy = &report.plies[1];
        assert!(greedy
            .motifs
            .iter()
            .all(|motif| motif.kind != Motif::Sacrifice));
        assert_eq!(greedy.eval.as_ref().and_then(|eval| eval.mate), Some(2));
        assert!(greedy
            .explanation
            .as_deref()
            .is_some_and(|text| text.starts_with("Gaffe — ")));
        assert!(report.plies[4]
            .motifs
            .iter()
            .any(|motif| motif.kind == Motif::ForcedMate));
        assert_eq!(report.white.classes.brilliant, 1);
        assert_eq!(report.black.classes.blunder, 1);
        assert!(report
            .key_moments
            .iter()
            .any(|moment| moment.ply == 1 && moment.kind == KeyMomentKind::Brilliant));
    }

    #[test]
    fn an_italian_game_walks_through_great_good_inaccuracy_mistake_miss_and_best() {
        let game = from_fen(
            "r1bqk1nr/pppp1ppp/2n5/2b1p3/2B1P3/5N2/PPPP1PPP/RNBQK2R w KQkq - 4 4",
            &["c3", "Nf6", "d4", "exd4", "cxd4", "Bb4+"],
            None,
            "agreement",
        );
        let report = judged(
            &game,
            &[
                &[
                    (Eval::Cp(40), &["c2c3", "g8f6"]),
                    (Eval::Cp(-150), &["d2d3"]),
                ],
                &[(Eval::Cp(40), &["d7d6", "d2d4"]), (Eval::Cp(78), &["g8f6"])],
                &[(Eval::Cp(78), &["d2d3", "d7d6"]), (Eval::Cp(-3), &["d2d4"])],
                &[
                    (Eval::Cp(-3), &["c5b6", "d4e5"]),
                    (Eval::Cp(165), &["e5d4"]),
                ],
                &[(Eval::Cp(165), &["e4e5", "d7d5"]), (Eval::Cp(0), &["c3d4"])],
                &[(Eval::Cp(0), &["c5b4", "c1d2"])],
                &[(Eval::Cp(0), &["c1d2", "b4d2"])],
            ],
        );
        let classes: Vec<Option<MoveClass>> = report.plies.iter().map(|ply| ply.class).collect();
        assert_eq!(
            classes,
            vec![
                Some(MoveClass::Great),
                Some(MoveClass::Good),
                Some(MoveClass::Inaccuracy),
                Some(MoveClass::Mistake),
                Some(MoveClass::Miss),
                Some(MoveClass::Best),
            ]
        );
        assert_eq!(
            opening_words(&report),
            vec![
                Some("Très bon coup"),
                Some("Bon coup."),
                Some("Imprécision"),
                Some("Erreur"),
                Some("Occasion manquée"),
                Some("Meilleur coup."),
            ]
        );
        let texts: Vec<Option<&str>> = report
            .plies
            .iter()
            .map(|ply| ply.explanation.as_deref())
            .collect();
        assert_eq!(
            texts,
            vec![
                Some("Très bon coup — Seul coup qui maintient l'équilibre. Suite : 4.c3 d6 5.d4 (+0,4)."),
                Some("Bon coup."),
                Some("Imprécision — Ce coup cède une partie de l'évaluation sans nécessité. La meilleure suite était 5.d3 d6 (+0,8)."),
                Some("Erreur — Ce coup donne l'avantage à l'adversaire. La meilleure suite était 5...Fb6 6.dxe5 (0,0)."),
                Some("Occasion manquée — L'adversaire venait de se tromper : il fallait en profiter. La meilleure suite était 6.e5 d5 (+1,6)."),
                Some("Meilleur coup."),
            ]
        );
        assert!(report.opening.is_none());
        let miss = &report.plies[4];
        assert_eq!(
            miss.best.as_ref().map(|line| line.san[0].as_str()),
            Some("e5")
        );
        assert!(report
            .key_moments
            .iter()
            .any(|moment| moment.ply == 5 && moment.kind == KeyMomentKind::Miss));
        assert!(report
            .key_moments
            .iter()
            .any(|moment| moment.ply == 4 && moment.kind == KeyMomentKind::Mistake));
        assert_eq!(report.white.classes.great, 1);
        assert_eq!(report.white.classes.miss, 1);
        assert_eq!(report.black.classes.good, 1);
        assert_eq!(report.black.classes.mistake, 1);
    }

    #[test]
    fn a_missed_mate_in_one_is_a_blunder_carrying_its_motif() {
        let game = from_fen(
            "6k1/5ppp/8/8/8/8/Q4PPP/3R2K1 w - - 0 1",
            &["h3"],
            None,
            "agreement",
        );
        let report = judged(
            &game,
            &[
                &[
                    (Eval::Mate(1), &["d1d8"]),
                    (Eval::Cp(1_500), &["h2h3", "h7h6"]),
                ],
                &[(Eval::Cp(1_500), &["h7h6", "d1d8"])],
            ],
        );
        let missed = &report.plies[0];
        assert_eq!(missed.class, Some(MoveClass::Blunder));
        assert!(missed.win_loss.is_some_and(|loss| loss < 10.0));
        assert!(missed
            .motifs
            .iter()
            .any(|motif| motif.kind == Motif::MissedMate));
        assert_eq!(
            missed.best.as_ref().map(|line| line.san.clone()),
            Some(vec!["Rd8#".to_string()])
        );
        assert!(
            missed
                .explanation
                .as_deref()
                .is_some_and(|text| text.starts_with("Gaffe — ") && text.contains("1.Td8#")),
            "{:?}",
            missed.explanation
        );
    }
}
