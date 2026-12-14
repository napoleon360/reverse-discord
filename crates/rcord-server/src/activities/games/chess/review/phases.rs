use super::super::board::{rank_of, square_at, Color, Kind, Position};
use rcord_proto::chess_review::{GamePhase, ReviewPhases};

pub const ENDGAME_PIECES: u32 = 6;
pub const ENDGAME_QUEENLESS_MATERIAL: i32 = 26;
pub const MIDDLEGAME_PIECES: u32 = 10;
pub const BACK_RANK_SPARSE: u32 = 4;
pub const DEVELOPED_MINORS: u32 = 3;
pub const MIDDLEGAME_LATEST_PLY: usize = 30;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Material {
    pub white: i32,
    pub black: i32,
    pub queens: u32,
    pub pieces: u32,
    pub non_pawn: i32,
}

pub const fn value(kind: Kind) -> i32 {
    match kind {
        Kind::Pawn => 1,
        Kind::Knight | Kind::Bishop => 3,
        Kind::Rook => 5,
        Kind::Queen => 9,
        Kind::King => 0,
    }
}

pub fn material(position: &Position) -> Material {
    let mut found = Material::default();
    for (_, piece) in position.pieces() {
        let worth = value(piece.kind);
        match piece.color {
            Color::White => found.white += worth,
            Color::Black => found.black += worth,
        }
        match piece.kind {
            Kind::Pawn | Kind::King => {}
            Kind::Queen => {
                found.queens += 1;
                found.pieces += 1;
                found.non_pawn += worth;
            }
            Kind::Knight | Kind::Bishop | Kind::Rook => {
                found.pieces += 1;
                found.non_pawn += worth;
            }
        }
    }
    found
}

pub fn balance(position: &Position) -> i32 {
    let found = material(position);
    found.white - found.black
}

pub fn balance_for(position: &Position, color: Color) -> i32 {
    match color {
        Color::White => balance(position),
        Color::Black => -balance(position),
    }
}

fn home_rank(color: Color) -> u8 {
    match color {
        Color::White => 0,
        Color::Black => 7,
    }
}

fn developed(position: &Position, color: Color) -> u32 {
    let rank = home_rank(color);
    let homes = [
        (1, Kind::Knight),
        (6, Kind::Knight),
        (2, Kind::Bishop),
        (5, Kind::Bishop),
    ];
    let mut count = homes
        .iter()
        .filter(|(file, kind)| {
            position
                .piece_at(square_at(*file, rank))
                .is_none_or(|piece| piece.color != color || piece.kind != *kind)
        })
        .count() as u32;
    let king = position.king(color);
    if rank_of(king) == rank && matches!(king & 7, 1 | 2 | 6) {
        count += 1;
    }
    count
}

fn back_rank_pieces(position: &Position, color: Color) -> u32 {
    let rank = home_rank(color);
    (0..8)
        .filter_map(|file| position.piece_at(square_at(file, rank)))
        .filter(|piece| piece.color == color && !matches!(piece.kind, Kind::Pawn | Kind::King))
        .count() as u32
}

pub fn is_endgame(position: &Position) -> bool {
    let found = material(position);
    found.pieces <= ENDGAME_PIECES
        || (found.queens == 0 && found.non_pawn <= ENDGAME_QUEENLESS_MATERIAL)
}

pub fn is_middlegame(position: &Position, ply: usize) -> bool {
    let found = material(position);
    found.pieces <= MIDDLEGAME_PIECES
        || back_rank_pieces(position, Color::White) < BACK_RANK_SPARSE
        || back_rank_pieces(position, Color::Black) < BACK_RANK_SPARSE
        || (developed(position, Color::White) >= DEVELOPED_MINORS
            && developed(position, Color::Black) >= DEVELOPED_MINORS)
        || ply >= MIDDLEGAME_LATEST_PLY
}

pub fn split(positions: &[Position], book_plies: usize) -> ReviewPhases {
    let mut phases = ReviewPhases::default();
    for (ply, position) in positions.iter().enumerate().skip(1) {
        let number = u32::try_from(ply).unwrap_or(u32::MAX);
        if is_endgame(position) {
            phases.endgame_ply = Some(number);
            break;
        }
        if phases.middlegame_ply.is_none() && ply > book_plies && is_middlegame(position, ply) {
            phases.middlegame_ply = Some(number);
        }
    }
    phases
}

pub fn phase_at(ply: u32, phases: &ReviewPhases) -> GamePhase {
    if phases.endgame_ply.is_some_and(|start| ply >= start) {
        GamePhase::Endgame
    } else if phases.middlegame_ply.is_some_and(|start| ply >= start) {
        GamePhase::Middlegame
    } else {
        GamePhase::Opening
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::activities::games::chess::review::game::find_san;

    fn replay(sans: &[&str]) -> Vec<Position> {
        let mut positions = vec![Position::start()];
        for san in sans {
            let current = positions.last().expect("position");
            let mv = find_san(current, san).expect(san);
            positions.push(current.after(mv));
        }
        positions
    }

    #[test]
    fn material_counts_pieces_and_balance() {
        let start = material(&Position::start());
        assert_eq!((start.white, start.black), (39, 39));
        assert_eq!(start.queens, 2);
        assert_eq!(start.pieces, 14);
        let position = Position::from_fen("4k3/8/8/8/8/8/4P3/R3K3 w - - 0 1").expect("fen");
        assert_eq!(balance(&position), 6);
        assert_eq!(balance_for(&position, Color::Black), -6);
        assert!(is_endgame(&position));
    }

    #[test]
    fn a_game_moves_from_opening_to_middlegame_then_endgame() {
        let positions = replay(&[
            "e4", "e5", "Nf3", "Nc6", "Bc4", "Bc5", "O-O", "Nf6", "d3", "d6", "Nc3", "O-O", "Bg5",
            "h6", "Bxf6", "Qxf6", "Nd5", "Qd8", "c3", "Be6", "Bb5", "Bxd5", "exd5", "Ne7", "Qb3",
            "c6", "dxc6", "bxc6", "Ba4", "Ng6", "Rfe1", "Qb6", "Qxb6", "axb6",
        ]);
        let phases = split(&positions, 5);
        let middlegame = phases.middlegame_ply.expect("middlegame");
        assert!(middlegame > 5 && middlegame <= 12, "{middlegame}");
        assert_eq!(phase_at(1, &phases), GamePhase::Opening);
        assert_eq!(phase_at(middlegame, &phases), GamePhase::Middlegame);
        assert_eq!(middlegame, 8);
        assert_eq!(
            phases.endgame_ply, None,
            "two rooks and two minors each stay a middlegame"
        );
        assert_eq!(phase_at(34, &phases), GamePhase::Middlegame);
    }

    #[test]
    fn trading_down_or_losing_the_queens_starts_the_endgame() {
        let fens = [
            "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
            "r1bq1rk1/ppp2ppp/2np1n2/2b1p3/2B1P3/2NP1N2/PPP2PPP/R1BQ1RK1 w - - 0 7",
            "r4rk1/ppp2ppp/2n5/8/8/2N5/PPP2PPP/R4RK1 w - - 0 20",
            "8/5k2/8/8/8/8/5K2/8 w - - 0 60",
        ];
        let positions: Vec<Position> = fens
            .iter()
            .map(|fen| Position::from_fen(fen).expect("fen"))
            .collect();
        let phases = split(&positions, 0);
        assert_eq!(phases.middlegame_ply, Some(1));
        assert_eq!(phases.endgame_ply, Some(2));
        assert_eq!(phase_at(3, &phases), GamePhase::Endgame);
    }

    #[test]
    fn a_short_game_stays_in_the_opening() {
        let positions = replay(&["e4", "e5", "Bc4", "Nc6", "Qh5", "Nf6", "Qxf7#"]);
        let phases = split(&positions, 3);
        assert_eq!(phases, ReviewPhases::default());
        assert_eq!(phase_at(7, &phases), GamePhase::Opening);
    }
}
