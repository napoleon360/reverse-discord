use super::Limits;
use crate::activities::games::chess::board::{file_of, rank_of, Color, Kind, Move, Position};
use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};

pub const MATE: i32 = 100_000;
pub const NOVICE: u16 = 800;
pub const BEGINNER: u16 = 400;
const BEGINNER_RANDOM_PERCENT: u32 = 35;
const BEGINNER_NOISE: i32 = 220;
const NOVICE_MARGIN: i32 = 45;
const NOVICE_NOISE: i32 = 20;
const NOVICE_DEPTH: u32 = 2;

pub const fn value(kind: Kind) -> i32 {
    match kind {
        Kind::Pawn => 100,
        Kind::Knight => 320,
        Kind::Bishop => 330,
        Kind::Rook => 500,
        Kind::Queen => 900,
        Kind::King => 0,
    }
}

fn centrality(square: u8) -> i32 {
    let file = i32::from(file_of(square));
    let rank = i32::from(rank_of(square));
    6 - ((2 * file - 7).abs() + (2 * rank - 7).abs()) / 2
}

fn endgame(position: &Position) -> bool {
    let heavy: i32 = position
        .pieces()
        .filter(|(_, piece)| !matches!(piece.kind, Kind::Pawn | Kind::King))
        .map(|(_, piece)| value(piece.kind))
        .sum();
    heavy <= 2_600
}

fn placement(kind: Kind, square: u8, color: Color, late: bool) -> i32 {
    let rank = i32::from(rank_of(square));
    let advance = if color == Color::White {
        rank
    } else {
        7 - rank
    };
    let center = centrality(square);
    match kind {
        Kind::Pawn => {
            let file = file_of(square);
            advance * 6
                + if (2..=5).contains(&file) {
                    center * 2
                } else {
                    0
                }
        }
        Kind::Knight => center * 8 - 10,
        Kind::Bishop => center * 4,
        Kind::Rook => {
            if advance == 6 {
                18
            } else {
                0
            }
        }
        Kind::Queen => center * 2,
        Kind::King => {
            if late {
                center * 6
            } else {
                -center * 5
            }
        }
    }
}

pub fn evaluate(position: &Position) -> i32 {
    let late = endgame(position);
    position
        .pieces()
        .map(|(square, piece)| {
            let worth = value(piece.kind) + placement(piece.kind, square, piece.color, late);
            if piece.color == Color::White {
                worth
            } else {
                -worth
            }
        })
        .sum()
}

fn relative(position: &Position) -> i32 {
    let white = evaluate(position);
    if position.turn() == Color::White {
        white
    } else {
        -white
    }
}

fn gain(position: &Position, mv: Move) -> i32 {
    let taken = position
        .captured_by(mv)
        .map_or(0, |piece| value(piece.kind));
    let promoted = mv
        .promotion
        .map_or(0, |kind| value(kind) - value(Kind::Pawn));
    taken + promoted
}

struct Search<'a, 'b> {
    limits: &'a Limits<'b>,
    nodes: u64,
    stopped: bool,
}

impl Search<'_, '_> {
    fn leaf(&self, position: &Position, ply: i32) -> i32 {
        if position.in_check() && position.legal_moves().is_empty() {
            return -(MATE - ply);
        }
        relative(position)
    }

    fn negamax(
        &mut self,
        position: &Position,
        depth: u32,
        mut alpha: i32,
        beta: i32,
        ply: i32,
    ) -> i32 {
        self.nodes += 1;
        if self.limits.exhausted(self.nodes) {
            self.stopped = true;
            return relative(position);
        }
        if depth == 0 {
            return self.leaf(position, ply);
        }
        let mut moves = position.legal_moves();
        if moves.is_empty() {
            return if position.in_check() {
                -(MATE - ply)
            } else {
                0
            };
        }
        moves.sort_by_key(|mv| -gain(position, *mv));
        let mut best = -MATE - 1;
        for mv in moves {
            let score = -self.negamax(&position.after(mv), depth - 1, -beta, -alpha, ply + 1);
            if score > best {
                best = score;
            }
            if best > alpha {
                alpha = best;
            }
            if alpha >= beta || self.stopped {
                break;
            }
        }
        best
    }
}

fn beginner(position: &Position, moves: &[Move], rng: &mut StdRng) -> Move {
    if rng.gen_range(0..100) < BEGINNER_RANDOM_PERCENT {
        return moves[rng.gen_range(0..moves.len())];
    }
    let mut best = moves[0];
    let mut best_score = i32::MIN;
    for mv in moves {
        let score = gain(position, *mv) + rng.gen_range(-BEGINNER_NOISE..=BEGINNER_NOISE);
        if score > best_score {
            best_score = score;
            best = *mv;
        }
    }
    best
}

fn novice(position: &Position, moves: &[Move], rng: &mut StdRng, limits: &Limits<'_>) -> Move {
    let mut search = Search {
        limits,
        nodes: 0,
        stopped: false,
    };
    let mut scored: Vec<(Move, i32)> = Vec::with_capacity(moves.len());
    for mv in moves {
        let score = -search.negamax(
            &position.after(*mv),
            NOVICE_DEPTH - 1,
            -MATE - 1,
            MATE + 1,
            1,
        );
        scored.push((*mv, score));
        if search.stopped {
            break;
        }
    }
    let best = scored.iter().map(|(_, score)| *score).max().unwrap_or(0);
    let margin = if best >= MATE - 100 { 0 } else { NOVICE_MARGIN };
    scored
        .iter()
        .filter(|(_, score)| *score >= best - margin)
        .map(|(mv, score)| (*mv, score + rng.gen_range(-NOVICE_NOISE..=NOVICE_NOISE)))
        .max_by_key(|(_, noisy)| *noisy)
        .map_or(moves[0], |(mv, _)| mv)
}

pub fn choose(position: &Position, elo: u16, seed: u64, limits: &Limits<'_>) -> Option<Move> {
    let moves = position.legal_moves();
    if moves.is_empty() {
        return None;
    }
    let mut rng = StdRng::seed_from_u64(seed);
    Some(if elo <= BEGINNER {
        beginner(position, &moves, &mut rng)
    } else {
        novice(position, &moves, &mut rng, limits)
    })
}

pub fn choose_fen(fen: &str, elo: u16, seed: u64, limits: &Limits<'_>) -> Option<String> {
    let position = Position::from_fen(fen).ok()?;
    choose(&position, elo, seed, limits).map(|mv| mv.uci())
}

pub fn assess(position: &Position, color: Color, limits: &Limits<'_>) -> i32 {
    let mut search = Search {
        limits,
        nodes: 0,
        stopped: false,
    };
    let score = search.negamax(position, NOVICE_DEPTH, -MATE - 1, MATE + 1, 0);
    if position.turn() == color {
        score
    } else {
        -score
    }
}

pub fn assess_fen(fen: &str, color: Color, limits: &Limits<'_>) -> Option<i32> {
    let position = Position::from_fen(fen).ok()?;
    Some(assess(&position, color, limits))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicBool;

    fn open(cancel: &AtomicBool) -> Limits<'_> {
        Limits {
            nodes: u64::MAX,
            deadline: None,
            cancel,
        }
    }

    fn pick(fen: &str, elo: u16, seed: u64) -> String {
        let cancel = AtomicBool::new(false);
        choose_fen(fen, elo, seed, &open(&cancel)).expect("a move")
    }

    const POSITIONS: [&str; 5] = [
        "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
        "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1",
        "8/2p5/3p4/KP5r/1R3p1k/8/4P1P1/8 w - - 0 1",
        "r1bq1rk1/pp2ppbp/2np1np1/8/3NP3/2N1BP2/PPPQ2PP/R3KB1R b KQ - 3 9",
        "rnbq1k1r/pp1Pbppp/2p5/8/2B5/8/PPP1NnPP/RNBQK2R w KQ - 1 8",
    ];

    #[test]
    fn both_house_levels_only_ever_play_legal_moves() {
        for fen in POSITIONS {
            let position = Position::from_fen(fen).expect("fen");
            let legal: Vec<String> = position.legal_moves().iter().map(Move::uci).collect();
            for seed in 0..12 {
                for elo in [BEGINNER, NOVICE] {
                    let chosen = pick(fen, elo, seed);
                    assert!(legal.contains(&chosen), "{elo} played {chosen} in {fen}");
                }
            }
        }
    }

    #[test]
    fn the_novice_mates_in_one_and_takes_a_hanging_queen() {
        for seed in 0..10 {
            assert_eq!(
                pick("6k1/5ppp/8/8/8/8/5PPP/R5K1 w - - 0 1", NOVICE, seed),
                "a1a8"
            );
            assert_eq!(
                pick("4k3/8/8/3q4/8/8/3R4/4K3 w - - 0 1", NOVICE, seed),
                "d2d5"
            );
        }
    }

    #[test]
    fn the_novice_never_walks_into_an_obvious_mate() {
        for seed in 0..16 {
            assert_ne!(
                pick("1r4k1/p4ppp/8/8/8/8/5PPP/R5K1 w - - 0 1", NOVICE, seed),
                "a1a7"
            );
        }
    }

    #[test]
    fn a_position_without_moves_gives_no_bot_move() {
        let cancel = AtomicBool::new(false);
        assert_eq!(
            choose_fen("7k/5Q2/6K1/8/8/8/8/8 b - - 0 1", NOVICE, 1, &open(&cancel)),
            None
        );
    }

    #[test]
    fn the_draw_assessment_reads_the_material_from_the_bot_side() {
        let cancel = AtomicBool::new(false);
        let fen = "4k3/8/8/8/8/8/8/Q3K3 b - - 0 1";
        let black = assess_fen(fen, Color::Black, &open(&cancel)).expect("fen");
        let white = assess_fen(fen, Color::White, &open(&cancel)).expect("fen");
        assert!(black <= super::super::DRAW_ACCEPT_CP, "{black}");
        assert!(white >= 700, "{white}");
    }

    fn material(position: &Position) -> i32 {
        position
            .pieces()
            .map(|(_, piece)| {
                if piece.color == Color::White {
                    value(piece.kind)
                } else {
                    -value(piece.kind)
                }
            })
            .sum()
    }

    fn duel(novice_is_white: bool, seed: u64) -> i32 {
        let cancel = AtomicBool::new(false);
        let limits = open(&cancel);
        let mut position = Position::start();
        for ply in 0..140u64 {
            let novice_turn = (position.turn() == Color::White) == novice_is_white;
            let elo = if novice_turn { NOVICE } else { BEGINNER };
            let Some(mv) = choose(&position, elo, seed * 1_000 + ply, &limits) else {
                if !position.in_check() {
                    return 0;
                }
                return if novice_turn { -1 } else { 1 };
            };
            position.apply(mv);
            if position.insufficient_material() {
                return 0;
            }
        }
        let balance = material(&position) * if novice_is_white { 1 } else { -1 };
        match balance {
            score if score >= 300 => 1,
            score if score <= -300 => -1,
            _ => 0,
        }
    }

    #[test]
    fn the_novice_clearly_beats_the_beginner() {
        let results: Vec<i32> = (0..6).map(|game| duel(game % 2 == 0, game)).collect();
        let wins = results.iter().filter(|result| **result == 1).count();
        let losses = results.iter().filter(|result| **result == -1).count();
        assert!(wins >= 5 && losses == 0, "{results:?}");
    }

    #[test]
    fn a_cancelled_search_still_answers_a_legal_move() {
        let cancel = AtomicBool::new(true);
        let limits = Limits {
            nodes: 1,
            deadline: None,
            cancel: &cancel,
        };
        let position = Position::start();
        let chosen = choose(&position, NOVICE, 3, &limits).expect("move");
        assert!(position.legal_moves().contains(&chosen));
    }
}
