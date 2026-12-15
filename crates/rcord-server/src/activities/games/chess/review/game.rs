use super::super::board::{parse_square, Color, Kind, Move, Position, Special};
use super::super::notation::{pgn, san, PgnMove};
use super::super::{pgn_parts, PgnParts};
use serde_json::Value;

const UNFINISHED: &str = "*";

pub struct ReviewGame {
    pub positions: Vec<Position>,
    pub moves: Vec<Move>,
    pub sans: Vec<String>,
    pub clocks: Vec<Option<u64>>,
    pub names: [String; 2],
    pub parts: PgnParts,
    pub winner: Option<Color>,
}

impl ReviewGame {
    pub fn from_summary(summary: &Value, seat_names: &[String; 2]) -> Option<Self> {
        let parts = pgn_parts(summary, seat_names)?;
        let start = match &parts.headers.start_fen {
            Some(fen) => Position::from_fen(fen).ok()?,
            None => Position::start(),
        };
        let mut positions = Vec::with_capacity(parts.moves.len() + 1);
        let mut moves = Vec::with_capacity(parts.moves.len());
        let mut sans = Vec::with_capacity(parts.moves.len());
        let mut clocks = Vec::with_capacity(parts.moves.len());
        positions.push(start);
        for entry in &parts.moves {
            let current = positions.last()?;
            let mv = find_san(current, &entry.san)?;
            sans.push(san(current, mv));
            let next = current.after(mv);
            moves.push(mv);
            clocks.push(entry.clock_ms);
            positions.push(next);
        }
        let white = parts.white_seat;
        let names = [seat_names[white].clone(), seat_names[1 - white].clone()];
        let winner = parts.winner_seat.and_then(|seat| {
            let aborted = matches!(
                parts.termination.as_deref(),
                Some("aborted" | "first_move_timeout") | None
            );
            (!aborted).then_some(if seat == white {
                Color::White
            } else {
                Color::Black
            })
        });
        Some(Self {
            positions,
            moves,
            sans,
            clocks,
            names,
            parts,
            winner,
        })
    }

    pub fn pgn(&self) -> String {
        pgn(
            &self.parts.headers,
            &self.parts.moves,
            self.parts.first_fullmove,
            self.parts.black_first,
        )
    }

    pub fn stored_pgn(&self, cap: usize) -> String {
        let full = self.pgn();
        if full.len() <= cap {
            return full;
        }
        let bare: Vec<PgnMove> = self
            .parts
            .moves
            .iter()
            .map(|entry| PgnMove {
                san: entry.san.clone(),
                clock_ms: None,
            })
            .collect();
        let whole = pgn(
            &self.parts.headers,
            &bare,
            self.parts.first_fullmove,
            self.parts.black_first,
        );
        if whole.len() <= cap {
            return whole;
        }
        let mut headers = self.parts.headers.clone();
        headers.result = UNFINISHED.to_string();
        let cut = |count: usize| {
            pgn(
                &headers,
                &bare[..count],
                self.parts.first_fullmove,
                self.parts.black_first,
            )
        };
        let (mut low, mut high) = (0, bare.len());
        while low < high {
            let middle = (low + high).div_ceil(2);
            if cut(middle).len() <= cap {
                low = middle;
            } else {
                high = middle - 1;
            }
        }
        cut(low)
    }

    pub fn plies(&self) -> usize {
        self.moves.len()
    }

    pub fn start(&self) -> &Position {
        &self.positions[0]
    }

    pub fn result(&self) -> &str {
        &self.parts.headers.result
    }

    pub fn termination(&self) -> Option<&str> {
        self.parts.termination.as_deref()
    }

    pub fn mover(&self, ply: usize) -> Color {
        self.positions[ply - 1].turn()
    }

    pub fn move_number(&self, ply: usize) -> u32 {
        self.positions[ply - 1].fullmove()
    }

    pub fn name_of(&self, color: Color) -> &str {
        &self.names[color.index()]
    }
}

pub fn find_san(position: &Position, text: &str) -> Option<Move> {
    let clean = text.trim_end_matches(['+', '#', '!', '?']);
    let legal = position.legal_moves();
    if clean == "O-O" || clean == "O-O-O" {
        let king_side = clean == "O-O";
        return legal
            .into_iter()
            .find(|mv| mv.special == Special::Castle && (mv.to > mv.from) == king_side);
    }
    let body = clean.split('=').next()?;
    let target = parse_square(body.get(body.len().checked_sub(2)?..)?)?;
    let kind = body
        .chars()
        .next()
        .filter(char::is_ascii_uppercase)
        .and_then(Kind::from_letter)
        .unwrap_or(Kind::Pawn);
    legal
        .into_iter()
        .filter(|mv| {
            mv.to == target
                && position
                    .piece_at(mv.from)
                    .is_some_and(|piece| piece.kind == kind)
        })
        .find(|mv| san(position, *mv).trim_end_matches(['+', '#']) == clean)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn summary(sans: &[&str], white: usize, winner: Option<usize>, termination: &str) -> Value {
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
                "white": white,
                "sans": sans,
                "clocks": sans.iter().map(|_| Some(290_000)).collect::<Vec<_>>(),
                "termination": termination,
                "winner": winner,
            }
        })
    }

    #[test]
    fn a_scholars_mate_replays_from_its_san_record_with_white_on_the_second_seat() {
        let names = ["alice".to_string(), "bob".to_string()];
        let record = summary(
            &["e4", "e5", "Bc4", "Nc6", "Qh5", "Nf6", "Qxf7#"],
            1,
            Some(1),
            "checkmate",
        );
        let game = ReviewGame::from_summary(&record, &names).expect("replayed");
        assert_eq!(game.plies(), 7);
        assert_eq!(game.positions.len(), 8);
        assert_eq!(game.names, ["bob".to_string(), "alice".to_string()]);
        assert_eq!(game.winner, Some(Color::White));
        assert_eq!(game.result(), "1-0");
        assert!(game.positions[7].in_check() && game.positions[7].legal_moves().is_empty());
        assert_eq!(game.mover(2), Color::Black);
        assert_eq!(game.move_number(7), 4);
        assert_eq!(game.sans[6], "Qxf7#");
    }

    #[test]
    fn a_pgn_beyond_its_cap_drops_the_clocks_then_the_last_moves() {
        let names = ["alice".to_string(), "bob".to_string()];
        let shuffle = ["Nf3", "Nf6", "Ng1", "Ng8"];
        let sans: Vec<&str> = shuffle.iter().copied().cycle().take(400).collect();
        let game = ReviewGame::from_summary(&summary(&sans, 0, None, "agreement"), &names)
            .expect("replayed");
        let full = game.stored_pgn(usize::MAX);
        assert!(full.contains("%clk"));
        assert_eq!(game.stored_pgn(full.len()), full);
        let bare = game.stored_pgn(full.len() - 1);
        assert!(
            !bare.contains("%clk") && bare.contains("200. Ng1") && bare.contains("Ng8 1/2-1/2")
        );
        let cap = bare.len() / 2;
        let cut = game.stored_pgn(cap);
        assert!(cut.len() <= cap, "{} > {cap}", cut.len());
        assert!(!cut.contains("%clk") && !cut.contains("200. Ng1"));
        assert!(cut.contains("[Result \"*\"]") && cut.trim_end().ends_with('*'));
        assert!(cut.len() + 12 > cap, "{} far under {cap}", cut.len());
    }

    #[test]
    fn castles_promotions_and_disambiguation_are_found_from_their_san() {
        let position =
            Position::from_fen("r3k2r/1P6/8/1N6/8/5N2/8/R3K2R w KQkq - 0 1").expect("fen");
        assert_eq!(
            find_san(&position, "O-O-O").map(|mv| mv.uci()).as_deref(),
            Some("e1c1")
        );
        assert_eq!(
            find_san(&position, "bxa8=Q+").map(|mv| mv.uci()).as_deref(),
            Some("b7a8q")
        );
        assert_eq!(
            find_san(&position, "Ngh3").map(|mv| mv.uci()).as_deref(),
            None
        );
        assert_eq!(
            find_san(&position, "Nfd4").map(|mv| mv.uci()).as_deref(),
            Some("f3d4")
        );
        assert_eq!(find_san(&position, "Qd4"), None);
        assert_eq!(find_san(&position, "zz"), None);
    }

    #[test]
    fn a_corrupt_record_or_a_missing_one_gives_no_game() {
        let names = ["a".to_string(), "b".to_string()];
        assert!(
            ReviewGame::from_summary(&summary(&["e4", "e4"], 0, None, "agreement"), &names)
                .is_none()
        );
        assert!(ReviewGame::from_summary(&json!({ "kind": "chess" }), &names).is_none());
        let aborted = ReviewGame::from_summary(&summary(&["d4"], 0, Some(0), "aborted"), &names)
            .expect("aborted game");
        assert_eq!(aborted.winner, None);
        assert_eq!(aborted.result(), "*");
    }
}
