use super::super::notation::{clock_command, tag_section, wrap_movetext, PgnHeaders};
use super::model::Eval;
use rcord_proto::chess_review::{ChessReport, MoveClass, ReviewEval, ReviewPly, ReviewSide};

pub const ANNOTATOR: &str = "rcord";

pub fn eval_command(eval: &ReviewEval) -> Option<String> {
    match Eval::from_review(eval)? {
        Eval::Cp(cp) => Some(format!("[%eval {:+.2}]", f64::from(cp) / 100.0)),
        Eval::Mate(moves) => Some(format!("[%eval #{moves}]")),
        Eval::Mated(_) => None,
    }
}

fn clean(text: &str) -> String {
    text.chars()
        .filter(|letter| !letter.is_control())
        .map(|letter| match letter {
            '{' => '(',
            '}' => ')',
            other => other,
        })
        .collect()
}

fn accuracy_tag(value: Option<f64>) -> Option<String> {
    value.map(|accuracy| format!("{accuracy:.1}"))
}

fn commented(ply: &ReviewPly, opening_ply: Option<u32>) -> bool {
    ply.class.is_some_and(|class| {
        matches!(
            class,
            MoveClass::Brilliant
                | MoveClass::Great
                | MoveClass::Inaccuracy
                | MoveClass::Mistake
                | MoveClass::Miss
                | MoveClass::Blunder
        )
    }) || opening_ply == Some(ply.ply)
}

fn number_token(ply: &ReviewPly, forced: bool) -> Option<String> {
    match ply.side {
        ReviewSide::White => Some(format!("{}.", ply.move_number)),
        ReviewSide::Black if forced => Some(format!("{}...", ply.move_number)),
        ReviewSide::Black => None,
    }
}

fn variation(ply: &ReviewPly) -> Option<Vec<String>> {
    let line = ply.best.as_ref()?;
    if line.san.is_empty() || !ply.class.is_some_and(MoveClass::is_error) {
        return None;
    }
    let mut tokens = vec!["(".to_string()];
    let mut number = ply.move_number;
    let mut side = ply.side;
    for (index, san) in line.san.iter().enumerate() {
        match side {
            ReviewSide::White => tokens.push(format!("{number}.")),
            ReviewSide::Black if index == 0 => tokens.push(format!("{number}...")),
            ReviewSide::Black => {}
        }
        tokens.push(san.clone());
        if side == ReviewSide::Black {
            number += 1;
        }
        side = side.other();
    }
    tokens.push(")".into());
    Some(tokens)
}

pub fn annotated_pgn(headers: &PgnHeaders, report: &ChessReport) -> String {
    let mut extra: Vec<(&str, String)> = Vec::new();
    if let Some(opening) = &report.opening {
        extra.push(("ECO", opening.eco.clone()));
        extra.push(("Opening", opening.name.clone()));
    }
    if let Some(accuracy) = accuracy_tag(report.white.accuracy) {
        extra.push(("WhiteAccuracy", accuracy));
    }
    if let Some(accuracy) = accuracy_tag(report.black.accuracy) {
        extra.push(("BlackAccuracy", accuracy));
    }
    extra.push(("Annotator", ANNOTATOR.into()));
    let mut text = tag_section(headers, &extra);
    let opening_ply = report.opening.as_ref().map(|opening| opening.ply);
    let mut tokens: Vec<String> = Vec::with_capacity(report.plies.len() * 4 + 1);
    let mut forced = true;
    for ply in &report.plies {
        if let Some(number) = number_token(ply, forced) {
            tokens.push(number);
        }
        tokens.push(ply.san.clone());
        if let Some(nag) = ply.class.and_then(MoveClass::nag) {
            tokens.push(format!("${nag}"));
        }
        let mut commands: Vec<String> = Vec::new();
        if let Some(command) = ply.eval.as_ref().and_then(eval_command) {
            commands.push(command);
        }
        if let Some(ms) = ply.clock_ms {
            commands.push(clock_command(ms));
        }
        let words: Vec<String> = ply
            .explanation
            .as_deref()
            .filter(|_| commented(ply, opening_ply))
            .map(|explanation| {
                clean(explanation)
                    .split_whitespace()
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
        forced = false;
        if !commands.is_empty() || !words.is_empty() {
            let mut parts: Vec<String> = commands;
            parts.extend(words);
            if let Some(first) = parts.first_mut() {
                first.insert(0, '{');
            }
            if let Some(last) = parts.last_mut() {
                last.push('}');
            }
            tokens.extend(parts);
            forced = true;
        }
        if let Some(line) = variation(ply) {
            tokens.extend(line);
            forced = true;
        }
    }
    tokens.push(report.result.clone());
    text.push_str(&wrap_movetext(&tokens));
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use rcord_proto::chess_review::{
        ClassCounts, GamePhase, ReviewLine, ReviewOpening, ReviewPhases, ReviewPlayer,
    };

    fn player(side: ReviewSide, accuracy: Option<f64>) -> ReviewPlayer {
        ReviewPlayer {
            side,
            name: "joueur".into(),
            accuracy,
            acpl: None,
            performance: None,
            classes: ClassCounts::default(),
            phases: Vec::new(),
        }
    }

    fn ply(number: u32, side: ReviewSide, san: &str) -> ReviewPly {
        ReviewPly {
            ply: (number - 1) * 2 + if side == ReviewSide::White { 1 } else { 2 },
            move_number: number,
            side,
            san: san.into(),
            uci: String::new(),
            fen: String::new(),
            material: 0,
            phase: GamePhase::Opening,
            book: false,
            clock_ms: None,
            eval: None,
            win_chance: None,
            class: None,
            accuracy: None,
            win_loss: None,
            cp_loss: None,
            best: None,
            alternatives: Vec::new(),
            motifs: Vec::new(),
            explanation: None,
        }
    }

    fn headers() -> PgnHeaders {
        PgnHeaders {
            event: "Partie amicale rcord".into(),
            site: "rcord".into(),
            date: "2026.12.14".into(),
            round: "1".into(),
            white: "alice".into(),
            black: "bob".into(),
            result: "0-1".into(),
            time_control: "300+2".into(),
            termination: "bob won by checkmate".into(),
            start_fen: None,
        }
    }

    #[test]
    fn evals_nags_comments_and_variations_are_written_in_pgn_form() {
        let mut first = ply(1, ReviewSide::White, "e4");
        first.eval = Some(ReviewEval {
            cp: Some(31),
            ..ReviewEval::default()
        });
        first.class = Some(MoveClass::Book);
        first.clock_ms = Some(299_000);
        first.explanation = Some("Théorie — Partie du pion roi (B00).".into());
        let mut second = ply(1, ReviewSide::Black, "f6");
        second.eval = Some(ReviewEval {
            cp: Some(142),
            ..ReviewEval::default()
        });
        second.class = Some(MoveClass::Inaccuracy);
        second.explanation = Some("Imprécision — Ce coup {affaiblit} le Roi.".into());
        second.best = Some(ReviewLine {
            eval: ReviewEval {
                cp: Some(30),
                ..ReviewEval::default()
            },
            uci: vec!["e7e5".into(), "g1f3".into()],
            san: vec!["e5".into(), "Nf3".into()],
        });
        let mut third = ply(2, ReviewSide::White, "d4");
        third.class = Some(MoveClass::Best);
        third.explanation = Some("Meilleur coup.".into());
        third.eval = Some(ReviewEval {
            mate: Some(-3),
            ..ReviewEval::default()
        });
        let mut fourth = ply(2, ReviewSide::Black, "g5");
        fourth.class = Some(MoveClass::Blunder);
        fourth.eval = Some(ReviewEval {
            mate: Some(1),
            ..ReviewEval::default()
        });
        let mut fifth = ply(3, ReviewSide::White, "Qh5#");
        fifth.class = Some(MoveClass::Best);
        fifth.eval = Some(ReviewEval {
            mated: Some(ReviewSide::Black),
            ..ReviewEval::default()
        });
        let report = ChessReport {
            algorithm: 1,
            engine: Some("Stockfish".into()),
            depth: Some(14),
            start_fen: String::new(),
            result: "1-0".into(),
            termination: None,
            total_plies: 5,
            analyzed_plies: 5,
            truncated: false,
            opening: Some(ReviewOpening {
                eco: "B00".into(),
                name: "Partie du pion roi".into(),
                source_name: "King's Pawn Game".into(),
                ply: 1,
                book_plies: 1,
            }),
            phases: ReviewPhases::default(),
            white: player(ReviewSide::White, Some(92.345)),
            black: player(ReviewSide::Black, Some(31.0)),
            key_moments: Vec::new(),
            plies: vec![first, second, third, fourth, fifth],
        };
        let mut tags = headers();
        tags.result = "1-0".into();
        let pgn = annotated_pgn(&tags, &report);
        assert!(pgn.contains("[ECO \"B00\"]\n[Opening \"Partie du pion roi\"]\n"));
        assert!(pgn.contains(
            "[WhiteAccuracy \"92.3\"]\n[BlackAccuracy \"31.0\"]\n[Annotator \"rcord\"]\n\n"
        ));
        let movetext: String = pgn
            .split("\n\n")
            .nth(1)
            .expect("movetext")
            .lines()
            .collect::<Vec<_>>()
            .join(" ");
        assert_eq!(
            movetext,
            "1. e4 {[%eval +0.31] [%clk 0:04:59.0] Théorie — Partie du pion roi (B00).} 1... f6 $6 {[%eval +1.42] Imprécision — Ce coup (affaiblit) le Roi.} ( 1... e5 2. Nf3 ) 2. d4 {[%eval #-3]} 2... g5 $4 {[%eval #1]} 3. Qh5# 1-0"
        );
        assert!(pgn.lines().all(|line| line.chars().count() <= 79));
    }

    #[test]
    fn without_an_engine_the_pgn_keeps_the_opening_and_the_clocks_only() {
        let mut first = ply(1, ReviewSide::White, "d4");
        first.clock_ms = Some(60_000);
        first.class = Some(MoveClass::Book);
        let report = ChessReport {
            algorithm: 1,
            engine: None,
            depth: None,
            start_fen: String::new(),
            result: "*".into(),
            termination: None,
            total_plies: 1,
            analyzed_plies: 0,
            truncated: false,
            opening: None,
            phases: ReviewPhases::default(),
            white: player(ReviewSide::White, None),
            black: player(ReviewSide::Black, None),
            key_moments: Vec::new(),
            plies: vec![first],
        };
        let pgn = annotated_pgn(&headers(), &report);
        assert!(!pgn.contains("Accuracy"));
        assert!(!pgn.contains("[ECO"));
        assert!(pgn.ends_with("1. d4 {[%clk 0:01:00.0]} *\n"), "{pgn}");
    }
}
