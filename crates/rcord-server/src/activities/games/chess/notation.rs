use super::board::{file_of, rank_of, square_name, Kind, Move, Position, Special};
use std::fmt::Write as _;

pub fn san(position: &Position, mv: Move) -> String {
    let legal = position.legal_moves();
    let mut text = String::with_capacity(8);
    let Some(piece) = position.piece_at(mv.from) else {
        return mv.uci();
    };
    if mv.special == Special::Castle {
        text.push_str(if mv.to > mv.from { "O-O" } else { "O-O-O" });
    } else if piece.kind == Kind::Pawn {
        let capture = position.captured_by(mv).is_some();
        if capture {
            text.push(char::from(b'a' + file_of(mv.from)));
            text.push('x');
        }
        text.push_str(&square_name(mv.to));
        if let Some(kind) = mv.promotion {
            text.push('=');
            text.push(kind.letter());
        }
    } else {
        text.push(piece.kind.letter());
        let rivals: Vec<&Move> = legal
            .iter()
            .filter(|other| {
                other.to == mv.to
                    && other.from != mv.from
                    && position.piece_at(other.from).map(|found| found.kind) == Some(piece.kind)
            })
            .collect();
        if !rivals.is_empty() {
            let same_file = rivals
                .iter()
                .any(|other| file_of(other.from) == file_of(mv.from));
            let same_rank = rivals
                .iter()
                .any(|other| rank_of(other.from) == rank_of(mv.from));
            if !same_file {
                text.push(char::from(b'a' + file_of(mv.from)));
            } else if !same_rank {
                text.push(char::from(b'1' + rank_of(mv.from)));
            } else {
                text.push_str(&square_name(mv.from));
            }
        }
        if position.captured_by(mv).is_some() {
            text.push('x');
        }
        text.push_str(&square_name(mv.to));
    }
    let next = position.after(mv);
    if next.in_check() {
        text.push(if next.legal_moves().is_empty() {
            '#'
        } else {
            '+'
        });
    }
    text
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PgnMove {
    pub san: String,
    pub clock_ms: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PgnHeaders {
    pub event: String,
    pub site: String,
    pub date: String,
    pub round: String,
    pub white: String,
    pub black: String,
    pub result: String,
    pub time_control: String,
    pub termination: String,
    pub start_fen: Option<String>,
}

fn quoted(value: &str) -> String {
    value
        .chars()
        .filter(|c| !c.is_control())
        .flat_map(|c| match c {
            '"' => vec!['\\', '"'],
            '\\' => vec!['\\', '\\'],
            other => vec![other],
        })
        .collect()
}

pub fn clock_command(ms: u64) -> String {
    let tenths = ms / 100;
    let hours = tenths / 36_000;
    let minutes = (tenths / 600) % 60;
    let seconds = (tenths / 10) % 60;
    let fraction = tenths % 10;
    format!("[%clk {hours}:{minutes:02}:{seconds:02}.{fraction}]")
}

pub fn clock_comment(ms: u64) -> String {
    format!("{{{}}}", clock_command(ms))
}

pub fn tag_section(headers: &PgnHeaders, extra: &[(&str, String)]) -> String {
    let mut text = String::with_capacity(512);
    let mut tags: Vec<(&str, String)> = vec![
        ("Event", headers.event.clone()),
        ("Site", headers.site.clone()),
        ("Date", headers.date.clone()),
        ("Round", headers.round.clone()),
        ("White", headers.white.clone()),
        ("Black", headers.black.clone()),
        ("Result", headers.result.clone()),
    ];
    if let Some(fen) = &headers.start_fen {
        tags.push(("SetUp", "1".into()));
        tags.push(("FEN", fen.clone()));
    }
    tags.push(("TimeControl", headers.time_control.clone()));
    tags.push(("Termination", headers.termination.clone()));
    tags.extend(extra.iter().map(|(name, value)| (*name, value.clone())));
    for (name, value) in tags {
        let _ = writeln!(text, "[{name} \"{}\"]", quoted(&value));
    }
    text.push('\n');
    text
}

pub fn wrap_movetext(tokens: &[String]) -> String {
    let mut text = String::with_capacity(tokens.iter().map(|token| token.len() + 1).sum());
    let mut line = String::new();
    for token in tokens {
        if !line.is_empty() && line.len() + 1 + token.len() > 79 {
            text.push_str(&line);
            text.push('\n');
            line.clear();
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(token);
    }
    text.push_str(&line);
    text.push('\n');
    text
}

pub fn pgn(
    headers: &PgnHeaders,
    moves: &[PgnMove],
    first_fullmove: u32,
    black_first: bool,
) -> String {
    let mut text = tag_section(headers, &[]);
    let mut tokens: Vec<String> = Vec::with_capacity(moves.len() * 2 + 1);
    let mut number = first_fullmove;
    let mut black = black_first;
    for (index, entry) in moves.iter().enumerate() {
        if !black {
            tokens.push(format!("{number}."));
        } else if index == 0 {
            tokens.push(format!("{number}..."));
        }
        tokens.push(entry.san.clone());
        if let Some(ms) = entry.clock_ms {
            tokens.push(clock_comment(ms));
        }
        if black {
            number += 1;
        }
        black = !black;
    }
    tokens.push(headers.result.clone());
    text.push_str(&wrap_movetext(&tokens));
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::activities::games::chess::board::Uci;

    fn position(fen: &str) -> Position {
        Position::from_fen(fen).expect("valid fen")
    }

    fn san_of(fen: &str, uci: &str) -> String {
        let board = position(fen);
        let mv = board
            .find(Uci::parse(uci).expect("uci"))
            .unwrap_or_else(|| panic!("{uci} legal in {fen}"));
        san(&board, mv)
    }

    #[test]
    fn san_disambiguates_by_file_then_rank_then_square() {
        let knights = "4k3/8/8/8/8/8/8/1N2KN2 w - - 0 1";
        assert_eq!(san_of(knights, "b1d2"), "Nbd2");
        assert_eq!(san_of(knights, "f1d2"), "Nfd2");
        assert_eq!(san_of(knights, "f1g3"), "Ng3");
        let rooks = "4k3/R7/8/8/8/8/8/R3K3 w - - 0 1";
        assert_eq!(san_of(rooks, "a1a4"), "R1a4");
        assert_eq!(san_of(rooks, "a7a4"), "R7a4");
        let queens = "8/8/7k/8/Q3Q3/8/8/Q3K3 w - - 0 1";
        assert_eq!(san_of(queens, "e4b4"), "Qeb4");
        let triple = "8/8/6k1/8/8/Q7/8/Q1Q1K3 w - - 0 1";
        assert_eq!(san_of(triple, "a1b2"), "Qa1b2");
        assert_eq!(san_of("4k3/8/8/8/8/2N3N1/8/4K3 w - - 0 1", "c3e4"), "Nce4");
        assert_eq!(
            san_of("4k3/8/8/8/7b/2N3N1/8/4K3 w - - 0 1", "c3e4"),
            "Ne4",
            "a pinned knight needs no disambiguation"
        );
    }

    #[test]
    fn san_marks_captures_promotions_castles_checks_and_mates() {
        assert_eq!(san_of("4k3/8/8/3p4/4P3/8/8/4K3 w - - 0 1", "e4d5"), "exd5");
        assert_eq!(san_of("4k3/8/8/3pP3/8/8/8/4K3 w - d6 0 1", "e5d6"), "exd6");
        assert_eq!(
            san_of("1r2k3/P7/8/8/8/8/8/4K3 w - - 0 1", "a7b8q"),
            "axb8=Q+"
        );
        assert_eq!(san_of("4k3/P7/8/8/8/8/8/4K3 w - - 0 1", "a7a8n"), "a8=N");
        assert_eq!(san_of("4k3/8/8/8/8/8/8/R3K2R w KQ - 0 1", "e1g1"), "O-O");
        assert_eq!(san_of("4k3/8/8/8/8/8/8/R3K2R w KQ - 0 1", "e1c1"), "O-O-O");
        assert_eq!(san_of("4k3/8/8/8/8/8/8/R3K2R w KQ - 0 1", "a1a8"), "Ra8+");
        assert_eq!(
            san_of(
                "r1bqkb1r/pppp1ppp/2n2n2/4p2Q/2B1P3/8/PPPP1PPP/RNB1K1NR w KQkq - 4 4",
                "h5f7"
            ),
            "Qxf7#"
        );
    }

    #[test]
    fn pgn_carries_the_standard_tags_numbering_clocks_and_result() {
        let headers = PgnHeaders {
            event: "Partie rcord".into(),
            site: "rcord".into(),
            date: "2026.12.06".into(),
            round: "1".into(),
            white: "alice".into(),
            black: "bob \"le roi\"".into(),
            result: "1-0".into(),
            time_control: "300+2".into(),
            termination: "alice won by checkmate".into(),
            start_fen: None,
        };
        let moves: Vec<PgnMove> = ["e4", "e5", "Bc4", "Nc6", "Qh5", "Nf6", "Qxf7#"]
            .iter()
            .enumerate()
            .map(|(index, san)| PgnMove {
                san: (*san).into(),
                clock_ms: (index == 0).then_some(301_500),
            })
            .collect();
        let text = pgn(&headers, &moves, 1, false);
        assert!(
            text.starts_with("[Event \"Partie rcord\"]\n[Site \"rcord\"]\n[Date \"2026.12.06\"]\n")
        );
        for tag in [
            "[White \"alice\"]",
            "[Black \"bob \\\"le roi\\\"\"]",
            "[Result \"1-0\"]",
            "[TimeControl \"300+2\"]",
            "[Termination \"alice won by checkmate\"]",
        ] {
            assert!(text.contains(tag), "{tag} in {text}");
        }
        assert!(
            text.ends_with("\n1. e4 {[%clk 0:05:01.5]} e5 2. Bc4 Nc6 3. Qh5 Nf6 4. Qxf7# 1-0\n")
        );
        let resumed = pgn(
            &PgnHeaders {
                start_fen: Some("4k3/8/8/8/8/8/8/4K2R b K - 0 30".into()),
                result: "*".into(),
                ..headers
            },
            &[PgnMove {
                san: "Kd7".into(),
                clock_ms: None,
            }],
            30,
            true,
        );
        assert!(resumed.contains("[SetUp \"1\"]\n[FEN \"4k3/8/8/8/8/8/8/4K2R b K - 0 30\"]"));
        assert!(resumed.ends_with("\n30... Kd7 *\n"));
        assert_eq!(clock_comment(3_723_400), "{[%clk 1:02:03.4]}");
    }
}
