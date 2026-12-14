use super::super::board::{file_of, rank_of, Color, Kind, Move, Piece, Position, Special, Square};
use super::phases::balance_for;

const KNIGHT: [(i8, i8); 8] = [
    (1, 2),
    (2, 1),
    (2, -1),
    (1, -2),
    (-1, -2),
    (-2, -1),
    (-2, 1),
    (-1, 2),
];
const KING: [(i8, i8); 8] = [
    (1, 0),
    (1, 1),
    (0, 1),
    (-1, 1),
    (-1, 0),
    (-1, -1),
    (0, -1),
    (1, -1),
];
const ORTHOGONAL: [(i8, i8); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];
const DIAGONAL: [(i8, i8); 4] = [(1, 1), (1, -1), (-1, 1), (-1, -1)];
pub const SACRIFICE_MIN: i32 = 2;
pub const MATERIAL_SWING_MIN: i32 = 2;
pub const MATERIAL_HORIZON: usize = 5;
pub const VALUABLE: i32 = 3;
pub const HEAVY: i32 = 5;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Finding {
    Fork {
        at: Square,
        piece: Piece,
        targets: Vec<(Square, Piece)>,
    },
    Pin {
        by: Square,
        pinned: (Square, Piece),
        behind: (Square, Piece),
    },
    Skewer {
        by: Square,
        front: (Square, Piece),
        back: (Square, Piece),
    },
    Discovered {
        by: (Square, Piece),
        target: (Square, Piece),
    },
    Hanging {
        at: Square,
        piece: Piece,
    },
    MaterialGain {
        amount: i32,
    },
    Promotion {
        at: Square,
        kind: Kind,
    },
    Castling {
        king_side: bool,
    },
    Sacrifice {
        at: Square,
        piece: Piece,
        amount: i32,
    },
    Checkmate,
}

pub const fn worth(kind: Kind) -> i32 {
    match kind {
        Kind::Pawn => 1,
        Kind::Knight | Kind::Bishop => 3,
        Kind::Rook => 5,
        Kind::Queen => 9,
        Kind::King => 100,
    }
}

const fn bit(square: Square) -> u64 {
    1u64 << square
}

fn step(square: Square, file_step: i8, rank_step: i8) -> Option<Square> {
    let file = file_of(square) as i8 + file_step;
    let rank = rank_of(square) as i8 + rank_step;
    ((0..8).contains(&file) && (0..8).contains(&rank)).then(|| (rank * 8 + file) as Square)
}

fn occupancy(position: &Position) -> u64 {
    position
        .pieces()
        .fold(0u64, |mask, (square, _)| mask | bit(square))
}

fn rays(kind: Kind) -> &'static [(i8, i8)] {
    match kind {
        Kind::Bishop => &DIAGONAL,
        Kind::Rook => &ORTHOGONAL,
        Kind::Queen => &[
            (1, 0),
            (-1, 0),
            (0, 1),
            (0, -1),
            (1, 1),
            (1, -1),
            (-1, 1),
            (-1, -1),
        ],
        Kind::Pawn | Kind::Knight | Kind::King => &[],
    }
}

const fn slides(kind: Kind) -> bool {
    matches!(kind, Kind::Bishop | Kind::Rook | Kind::Queen)
}

pub fn attacks(occupied: u64, from: Square, piece: Piece) -> u64 {
    let mut mask = 0u64;
    match piece.kind {
        Kind::Pawn => {
            for file_step in [-1i8, 1] {
                if let Some(target) = step(from, file_step, piece.color.forward()) {
                    mask |= bit(target);
                }
            }
        }
        Kind::Knight => {
            for (file_step, rank_step) in KNIGHT {
                if let Some(target) = step(from, file_step, rank_step) {
                    mask |= bit(target);
                }
            }
        }
        Kind::King => {
            for (file_step, rank_step) in KING {
                if let Some(target) = step(from, file_step, rank_step) {
                    mask |= bit(target);
                }
            }
        }
        Kind::Bishop | Kind::Rook | Kind::Queen => {
            for &(file_step, rank_step) in rays(piece.kind) {
                let mut cursor = from;
                while let Some(next) = step(cursor, file_step, rank_step) {
                    mask |= bit(next);
                    if occupied & bit(next) != 0 {
                        break;
                    }
                    cursor = next;
                }
            }
        }
    }
    mask
}

pub fn attackers(
    position: &Position,
    occupied: u64,
    target: Square,
    color: Color,
) -> Vec<(Square, Piece)> {
    position
        .pieces()
        .filter(|(square, piece)| {
            piece.color == color
                && occupied & bit(*square) != 0
                && attacks(occupied, *square, *piece) & bit(target) != 0
        })
        .collect()
}

fn least_valuable(
    position: &Position,
    occupied: u64,
    target: Square,
    color: Color,
) -> Option<(Square, Piece)> {
    attackers(position, occupied, target, color)
        .into_iter()
        .min_by_key(|(_, piece)| worth(piece.kind))
}

pub fn see(position: &Position, target: Square, by: Color) -> i32 {
    let Some(victim) = position.piece_at(target) else {
        return 0;
    };
    if victim.color == by {
        return 0;
    }
    let mut occupied = occupancy(position);
    let Some((from, first)) = least_valuable(position, occupied, target, by) else {
        return 0;
    };
    let mut gains = vec![worth(victim.kind)];
    let mut standing = first.kind;
    occupied &= !bit(from);
    let mut side = by.other();
    while let Some((from, piece)) = least_valuable(position, occupied, target, side) {
        let previous = gains[gains.len() - 1];
        gains.push(worth(standing) - previous);
        standing = piece.kind;
        occupied &= !bit(from);
        side = side.other();
    }
    for depth in (1..gains.len()).rev() {
        gains[depth - 1] = -(-gains[depth - 1]).max(gains[depth]);
    }
    gains[0]
}

pub fn hanging(position: &Position, color: Color) -> Vec<(Square, Piece, i32)> {
    let mut found: Vec<(Square, Piece, i32)> = position
        .pieces()
        .filter(|(_, piece)| piece.color == color && piece.kind != Kind::King)
        .filter_map(|(square, piece)| {
            let gain = see(position, square, color.other());
            (gain > 0).then_some((square, piece, gain))
        })
        .collect();
    found.sort_by_key(|(square, piece, gain)| (-gain, -worth(piece.kind), *square));
    found
}

pub fn newly_hanging(
    before: &Position,
    after: &Position,
    mover: Color,
    moved_to: Square,
) -> Option<(Square, Piece, i32)> {
    let earlier: Vec<Square> = hanging(before, mover)
        .into_iter()
        .map(|(square, _, _)| square)
        .collect();
    hanging(after, mover)
        .into_iter()
        .find(|(square, _, _)| *square == moved_to || !earlier.contains(square))
}

fn defended(position: &Position, occupied: u64, square: Square, color: Color) -> bool {
    !attackers(position, occupied, square, color).is_empty()
}

fn fork(after: &Position, mv: Move, mover: Color) -> Option<Finding> {
    let piece = after.piece_at(mv.to)?;
    let occupied = occupancy(after);
    let reach = attacks(occupied, mv.to, piece);
    let opponent = mover.other();
    let targets: Vec<(Square, Piece)> = after
        .pieces()
        .filter(|(square, target)| target.color == opponent && reach & bit(*square) != 0)
        .filter(|(square, target)| {
            target.kind == Kind::King
                || worth(target.kind) > worth(piece.kind)
                || (worth(target.kind) >= VALUABLE && !defended(after, occupied, *square, opponent))
        })
        .collect();
    let safe = after.in_check() || see(after, mv.to, opponent) <= 0;
    (targets.len() >= 2 && safe).then_some(Finding::Fork {
        at: mv.to,
        piece,
        targets,
    })
}

fn ray_pieces(position: &Position, from: Square, direction: (i8, i8)) -> Vec<(Square, Piece)> {
    let mut found = Vec::new();
    let mut cursor = from;
    while let Some(next) = step(cursor, direction.0, direction.1) {
        if let Some(piece) = position.piece_at(next) {
            found.push((next, piece));
            if found.len() == 2 {
                break;
            }
        }
        cursor = next;
    }
    found
}

fn lines(after: &Position, mv: Move, mover: Color) -> Vec<Finding> {
    let Some(piece) = after.piece_at(mv.to) else {
        return Vec::new();
    };
    if !slides(piece.kind) {
        return Vec::new();
    }
    let opponent = mover.other();
    let mut found = Vec::new();
    for &direction in rays(piece.kind) {
        let seen = ray_pieces(after, mv.to, direction);
        let [(front_square, front), (back_square, back)] = seen[..] else {
            continue;
        };
        if front.color != opponent || back.color != opponent {
            continue;
        }
        if front.kind != Kind::King
            && (back.kind == Kind::King || worth(back.kind) > worth(front.kind))
            && (worth(front.kind) >= VALUABLE || back.kind == Kind::King)
        {
            found.push(Finding::Pin {
                by: mv.to,
                pinned: (front_square, front),
                behind: (back_square, back),
            });
        } else if (front.kind == Kind::King || worth(front.kind) >= HEAVY)
            && worth(back.kind) < worth(front.kind)
            && worth(back.kind) >= VALUABLE
        {
            found.push(Finding::Skewer {
                by: mv.to,
                front: (front_square, front),
                back: (back_square, back),
            });
        }
    }
    found
}

fn discovered(before: &Position, after: &Position, mv: Move, mover: Color) -> Option<Finding> {
    let opponent = mover.other();
    let occupied_before = occupancy(before);
    let occupied_after = occupancy(after);
    let mut best: Option<Finding> = None;
    let mut best_worth = 0;
    for (square, piece) in after.pieces() {
        if piece.color != mover || square == mv.to || !slides(piece.kind) {
            continue;
        }
        let gained =
            attacks(occupied_after, square, piece) & !attacks(occupied_before, square, piece);
        if gained == 0 {
            continue;
        }
        for (target_square, target) in after.pieces() {
            if target.color != opponent || gained & bit(target_square) == 0 {
                continue;
            }
            let interesting = target.kind == Kind::King
                || worth(target.kind) >= HEAVY
                || (worth(target.kind) >= VALUABLE
                    && !defended(after, occupied_after, target_square, opponent));
            if interesting && worth(target.kind) > best_worth {
                best_worth = worth(target.kind);
                best = Some(Finding::Discovered {
                    by: (square, piece),
                    target: (target_square, target),
                });
            }
        }
    }
    best
}

fn replay(start: &Position, moves: &[Move], limit: usize) -> Vec<Position> {
    let mut positions = vec![start.clone()];
    for mv in moves.iter().take(limit) {
        let next = positions.last().map(|position| position.after(*mv));
        match next {
            Some(position) => positions.push(position),
            None => break,
        }
    }
    positions
}

pub fn material_after(after: &Position, continuation: &[Move], mover: Color) -> i32 {
    let positions = replay(after, continuation, MATERIAL_HORIZON);
    positions
        .iter()
        .rev()
        .find(|position| position.turn() == mover)
        .map_or_else(
            || balance_for(after, mover),
            |position| balance_for(position, mover),
        )
}

pub fn findings(
    before: &Position,
    mv: Move,
    after: &Position,
    continuation: &[Move],
) -> Vec<Finding> {
    let mover = before.turn();
    let mut found = Vec::new();
    if after.in_check() && after.legal_moves().is_empty() {
        found.push(Finding::Checkmate);
    }
    if mv.special == Special::Castle {
        found.push(Finding::Castling {
            king_side: mv.to > mv.from,
        });
    }
    if let Some(kind) = mv.promotion {
        found.push(Finding::Promotion { at: mv.to, kind });
    }
    if let Some(forking) = fork(after, mv, mover) {
        found.push(forking);
    }
    found.extend(lines(after, mv, mover));
    if let Some(uncovered) = discovered(before, after, mv, mover) {
        found.push(uncovered);
    }
    let base = balance_for(before, mover);
    let gained = material_after(after, continuation, mover) - base;
    if !continuation.is_empty() && gained >= MATERIAL_SWING_MIN {
        found.push(Finding::MaterialGain { amount: gained });
    }
    if let Some((square, piece, amount)) = newly_hanging(before, after, mover, mv.to) {
        let captured = before.captured_by(mv).map_or(0, |taken| worth(taken.kind));
        if amount >= SACRIFICE_MIN && captured < worth(piece.kind) {
            found.push(Finding::Sacrifice {
                at: square,
                piece,
                amount,
            });
        }
    }
    found
}

pub fn left_hanging(
    before: &Position,
    mv: Move,
    after: &Position,
    reply: Option<Move>,
) -> Option<Finding> {
    let mover = before.turn();
    let (square, piece, amount) = newly_hanging(before, after, mover, mv.to)?;
    let taken = reply.is_some_and(|reply| reply.to == square);
    (taken || amount >= SACRIFICE_MIN).then_some(Finding::Hanging { at: square, piece })
}

pub fn weakens_king(before: &Position, mv: Move, opponent_has_queen: bool) -> bool {
    let mover = before.turn();
    let Some(piece) = before.piece_at(mv.from) else {
        return false;
    };
    let rights = match mover {
        Color::White => before.castling() & 3,
        Color::Black => before.castling() & 12,
    };
    if piece.kind == Kind::King && mv.special != Special::Castle {
        return opponent_has_queen && rights != 0;
    }
    if piece.kind != Kind::Pawn || !opponent_has_queen {
        return false;
    }
    let king = before.king(mover);
    let home = match mover {
        Color::White => 0,
        Color::Black => 7,
    };
    let castled = rank_of(king) == home && matches!(file_of(king), 0..=2 | 6 | 7);
    castled && file_of(mv.from).abs_diff(file_of(king)) <= 1
}

pub fn is_recapture(previous: Option<(&Position, Move)>, before: &Position, mv: Move) -> bool {
    let Some((earlier, last)) = previous else {
        return false;
    };
    earlier.captured_by(last).is_some() && last.to == mv.to && before.captured_by(mv).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::activities::games::chess::board::{parse_square, Uci};

    fn position(fen: &str) -> Position {
        Position::from_fen(fen).expect("fen")
    }

    fn mv(position: &Position, uci: &str) -> Move {
        position.find(Uci::parse(uci).expect("uci")).expect("legal")
    }

    fn square(name: &str) -> Square {
        parse_square(name).expect("square")
    }

    #[test]
    fn static_exchange_counts_defenders_and_x_rays() {
        let defended = position("4k3/8/3p4/4p3/8/5N2/8/4K3 w - - 0 1");
        assert_eq!(see(&defended, square("e5"), Color::White), -2);
        let loose = position("4k3/8/8/4p3/8/5N2/8/4K3 w - - 0 1");
        assert_eq!(see(&loose, square("e5"), Color::White), 1);
        let battery = position("3rk3/8/8/3p4/8/8/3R4/3RK3 w - - 0 1");
        assert_eq!(see(&battery, square("d5"), Color::White), 1);
        let empty = position("4k3/8/8/8/8/8/8/4K3 w - - 0 1");
        assert_eq!(see(&empty, square("e5"), Color::White), 0);
    }

    #[test]
    fn a_knight_fork_on_the_king_and_the_rook_is_found() {
        let before = position("r3k3/8/8/1N6/8/8/8/4K3 w - - 0 1");
        let jump = mv(&before, "b5c7");
        let after = before.after(jump);
        let found = findings(&before, jump, &after, &[]);
        let fork = found
            .iter()
            .find_map(|finding| match finding {
                Finding::Fork { targets, .. } => Some(targets.clone()),
                _ => None,
            })
            .expect("fork");
        let kinds: Vec<Kind> = fork.iter().map(|(_, piece)| piece.kind).collect();
        assert!(kinds.contains(&Kind::King) && kinds.contains(&Kind::Rook));
    }

    #[test]
    fn a_bishop_pins_a_knight_to_the_queen_and_a_rook_skewers_the_king() {
        let before = position("3qk3/8/5n2/8/8/8/8/2B1K3 w - - 0 1");
        let pin_move = mv(&before, "c1g5");
        let after = before.after(pin_move);
        let found = findings(&before, pin_move, &after, &[]);
        assert!(
            found.iter().any(|finding| matches!(
                finding,
                Finding::Pin {
                    pinned: (
                        _,
                        Piece {
                            kind: Kind::Knight,
                            ..
                        }
                    ),
                    behind: (
                        _,
                        Piece {
                            kind: Kind::Queen,
                            ..
                        }
                    ),
                    ..
                }
            )),
            "{found:?}"
        );
        let lifted = position("8/8/q3k3/8/8/8/8/4K2R w - - 0 1");
        let check = mv(&lifted, "h1h6");
        let after = lifted.after(check);
        let found = findings(&lifted, check, &after, &[]);
        assert!(
            found.iter().any(|finding| matches!(
                finding,
                Finding::Skewer {
                    front: (
                        _,
                        Piece {
                            kind: Kind::King,
                            ..
                        }
                    ),
                    back: (
                        _,
                        Piece {
                            kind: Kind::Queen,
                            ..
                        }
                    ),
                    ..
                }
            )),
            "{found:?}"
        );
    }

    #[test]
    fn a_piece_left_without_defence_is_reported_as_hanging() {
        let before = position("4k3/8/8/3n4/8/8/8/2B1K3 w - - 0 1");
        let careless = mv(&before, "c1b2");
        let after = before.after(careless);
        let reply = mv(&after, "d5b4");
        assert_eq!(left_hanging(&before, careless, &after, Some(reply)), None);
        let before = position("4k3/8/8/8/2q5/8/8/2B1K3 w - - 0 1");
        let careless = mv(&before, "c1f4");
        let after = before.after(careless);
        let reply = mv(&after, "c4f4");
        let found = left_hanging(&before, careless, &after, Some(reply)).expect("hanging");
        assert!(matches!(
            found,
            Finding::Hanging {
                piece: Piece {
                    kind: Kind::Bishop,
                    ..
                },
                ..
            }
        ));
    }

    #[test]
    fn a_rook_offered_on_a_defended_square_is_a_sacrifice_and_a_discovered_check_is_seen() {
        let before = position("6k1/5ppp/8/8/8/8/5PPP/3RR1K1 w - - 0 1");
        let offer = mv(&before, "e1e8");
        let after = before.after(offer);
        assert!(findings(&before, offer, &after, &[]).contains(&Finding::Checkmate));
        let before = position("4k3/8/8/8/8/8/4B3/4R1K1 w - - 0 1");
        let unveil = mv(&before, "e2b5");
        let after = before.after(unveil);
        let found = findings(&before, unveil, &after, &[]);
        assert!(
            found.iter().any(|finding| matches!(
                finding,
                Finding::Discovered {
                    target: (
                        _,
                        Piece {
                            kind: Kind::King,
                            ..
                        }
                    ),
                    ..
                }
            )),
            "{found:?}"
        );
        let before = position("r5k1/5ppp/8/8/8/8/5PPP/4R1K1 w - - 0 1");
        let offer = mv(&before, "e1e7");
        let after = before.after(offer);
        let found = findings(&before, offer, &after, &[]);
        assert!(found
            .iter()
            .all(|finding| !matches!(finding, Finding::Sacrifice { .. })));
        let before = position("6k1/5ppp/8/8/8/3Q4/5PPP/6K1 w - - 0 1");
        let offer = mv(&before, "d3h7");
        let after = before.after(offer);
        let found = findings(&before, offer, &after, &[]);
        assert!(
            found.iter().any(|finding| matches!(
                finding,
                Finding::Sacrifice {
                    piece: Piece {
                        kind: Kind::Queen,
                        ..
                    },
                    ..
                }
            )),
            "{found:?}"
        );
    }

    #[test]
    fn castling_promotion_material_and_king_safety_are_recognized() {
        let before = position("4k3/1P6/8/8/8/8/8/R3K2R w KQ - 0 1");
        let castle = mv(&before, "e1g1");
        let after = before.after(castle);
        assert!(
            findings(&before, castle, &after, &[]).contains(&Finding::Castling { king_side: true })
        );
        let promote = mv(&before, "b7b8q");
        let after = before.after(promote);
        assert!(findings(&before, promote, &after, &[])
            .iter()
            .any(|finding| matches!(
                finding,
                Finding::Promotion {
                    kind: Kind::Queen,
                    ..
                }
            )));
        let start = Position::start();
        let walk = mv(&start, "e2e4");
        assert!(!weakens_king(&start, walk, true));
        let open = position("rnbqkbnr/pppp1ppp/8/4p3/4P3/8/PPPP1PPP/RNBQKBNR w KQkq - 0 2");
        let king_walk = mv(&open, "e1e2");
        assert!(weakens_king(&open, king_walk, true));
        assert!(!weakens_king(&open, king_walk, false));
        let castled =
            position("r1bq1rk1/pppp1ppp/2n2n2/2b1p3/2B1P3/2NP1N2/PPP2PPP/R1BQ1RK1 w - - 0 7");
        let push = mv(&castled, "g2g4");
        assert!(weakens_king(&castled, push, true));
        let grab = position("4k3/8/8/3q4/8/8/8/3RK3 w - - 0 1");
        let take = mv(&grab, "d1d5");
        let after = grab.after(take);
        assert!(findings(&grab, take, &after, &[mv(&after, "e8e7")])
            .iter()
            .any(|finding| matches!(finding, Finding::MaterialGain { amount } if *amount >= 9)));
    }

    #[test]
    fn a_recapture_on_the_same_square_is_recognized() {
        let start = position("4k3/8/8/3p4/4P3/2N5/8/4K3 b - - 0 1");
        let first = mv(&start, "d5e4");
        let middle = start.after(first);
        let back = mv(&middle, "c3e4");
        assert!(is_recapture(Some((&start, first)), &middle, back));
        assert!(!is_recapture(None, &middle, back));
    }
}
