use std::fmt::Write as _;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Color {
    White,
    Black,
}

impl Color {
    pub const fn other(self) -> Self {
        match self {
            Self::White => Self::Black,
            Self::Black => Self::White,
        }
    }

    pub const fn index(self) -> usize {
        match self {
            Self::White => 0,
            Self::Black => 1,
        }
    }

    pub const fn forward(self) -> i8 {
        match self {
            Self::White => 1,
            Self::Black => -1,
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::White => "white",
            Self::Black => "black",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Pawn,
    Knight,
    Bishop,
    Rook,
    Queen,
    King,
}

impl Kind {
    pub const fn letter(self) -> char {
        match self {
            Self::Pawn => 'P',
            Self::Knight => 'N',
            Self::Bishop => 'B',
            Self::Rook => 'R',
            Self::Queen => 'Q',
            Self::King => 'K',
        }
    }

    pub fn from_letter(letter: char) -> Option<Self> {
        match letter.to_ascii_uppercase() {
            'P' => Some(Self::Pawn),
            'N' => Some(Self::Knight),
            'B' => Some(Self::Bishop),
            'R' => Some(Self::Rook),
            'Q' => Some(Self::Queen),
            'K' => Some(Self::King),
            _ => None,
        }
    }

    pub const fn promotable(self) -> bool {
        matches!(self, Self::Knight | Self::Bishop | Self::Rook | Self::Queen)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Piece {
    pub color: Color,
    pub kind: Kind,
}

impl Piece {
    pub const fn new(color: Color, kind: Kind) -> Self {
        Self { color, kind }
    }

    pub fn fen_char(self) -> char {
        let letter = self.kind.letter();
        match self.color {
            Color::White => letter,
            Color::Black => letter.to_ascii_lowercase(),
        }
    }

    pub fn from_fen_char(letter: char) -> Option<Self> {
        let kind = Kind::from_letter(letter)?;
        let color = if letter.is_ascii_uppercase() {
            Color::White
        } else {
            Color::Black
        };
        Some(Self { color, kind })
    }
}

pub type Square = u8;

pub const fn file_of(square: Square) -> u8 {
    square & 7
}

pub const fn rank_of(square: Square) -> u8 {
    square >> 3
}

pub const fn square_at(file: u8, rank: u8) -> Square {
    rank * 8 + file
}

pub fn square_name(square: Square) -> String {
    let mut name = String::with_capacity(2);
    name.push(char::from(b'a' + file_of(square)));
    name.push(char::from(b'1' + rank_of(square)));
    name
}

pub fn parse_square(text: &str) -> Option<Square> {
    let bytes = text.as_bytes();
    if bytes.len() != 2 {
        return None;
    }
    let file = bytes[0].checked_sub(b'a')?;
    let rank = bytes[1].checked_sub(b'1')?;
    (file < 8 && rank < 8).then(|| square_at(file, rank))
}

fn offset(square: Square, file_step: i8, rank_step: i8) -> Option<Square> {
    let file = file_of(square) as i8 + file_step;
    let rank = rank_of(square) as i8 + rank_step;
    if !(0..=7).contains(&file) || !(0..=7).contains(&rank) {
        None
    } else {
        Some((rank * 8 + file) as u8)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Special {
    Quiet,
    Double,
    EnPassant,
    Castle,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Move {
    pub from: Square,
    pub to: Square,
    pub promotion: Option<Kind>,
    pub special: Special,
}

impl Move {
    pub fn uci(&self) -> String {
        let mut text = square_name(self.from);
        text.push_str(&square_name(self.to));
        if let Some(kind) = self.promotion {
            text.push(kind.letter().to_ascii_lowercase());
        }
        text
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Uci {
    pub from: Square,
    pub to: Square,
    pub promotion: Option<Kind>,
}

impl Uci {
    pub fn parse(text: &str) -> Option<Self> {
        if !text.is_ascii() || !(4..=5).contains(&text.len()) {
            return None;
        }
        let from = parse_square(&text[0..2])?;
        let to = parse_square(&text[2..4])?;
        let promotion = match text.as_bytes().get(4) {
            None => None,
            Some(letter) => {
                let kind = Kind::from_letter(char::from(*letter))?;
                if !kind.promotable() || !letter.is_ascii_lowercase() {
                    return None;
                }
                Some(kind)
            }
        };
        (from != to).then_some(Self {
            from,
            to,
            promotion,
        })
    }

    pub fn matches(&self, mv: &Move) -> bool {
        self.from == mv.from && self.to == mv.to && self.promotion == mv.promotion
    }
}

pub const WHITE_KING_SIDE: u8 = 1;
pub const WHITE_QUEEN_SIDE: u8 = 2;
pub const BLACK_KING_SIDE: u8 = 4;
pub const BLACK_QUEEN_SIDE: u8 = 8;

pub const START_FEN: &str = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";

const KNIGHT_STEPS: [(i8, i8); 8] = [
    (1, 2),
    (2, 1),
    (2, -1),
    (1, -2),
    (-1, -2),
    (-2, -1),
    (-2, 1),
    (-1, 2),
];
const KING_STEPS: [(i8, i8); 8] = [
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
const PROMOTIONS: [Kind; 4] = [Kind::Queen, Kind::Rook, Kind::Bishop, Kind::Knight];

const fn rights_kept(square: Square) -> u8 {
    match square {
        0 => !WHITE_QUEEN_SIDE,
        4 => !(WHITE_KING_SIDE | WHITE_QUEEN_SIDE),
        7 => !WHITE_KING_SIDE,
        56 => !BLACK_QUEEN_SIDE,
        60 => !(BLACK_KING_SIDE | BLACK_QUEEN_SIDE),
        63 => !BLACK_KING_SIDE,
        _ => u8::MAX,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FenError {
    Fields,
    Board,
    Kings,
    PawnRank,
    Turn,
    Castling,
    EnPassant,
    Counters,
    Check,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Position {
    squares: [Option<Piece>; 64],
    turn: Color,
    castling: u8,
    ep: Option<Square>,
    halfmove: u32,
    fullmove: u32,
    kings: [Square; 2],
}

impl Default for Position {
    fn default() -> Self {
        Self::start()
    }
}

impl Position {
    pub fn start() -> Self {
        let mut squares = [None; 64];
        let back = [
            Kind::Rook,
            Kind::Knight,
            Kind::Bishop,
            Kind::Queen,
            Kind::King,
            Kind::Bishop,
            Kind::Knight,
            Kind::Rook,
        ];
        for (file, kind) in back.iter().enumerate() {
            let file = file as u8;
            squares[usize::from(square_at(file, 0))] = Some(Piece::new(Color::White, *kind));
            squares[usize::from(square_at(file, 1))] = Some(Piece::new(Color::White, Kind::Pawn));
            squares[usize::from(square_at(file, 6))] = Some(Piece::new(Color::Black, Kind::Pawn));
            squares[usize::from(square_at(file, 7))] = Some(Piece::new(Color::Black, *kind));
        }
        Self {
            squares,
            turn: Color::White,
            castling: WHITE_KING_SIDE | WHITE_QUEEN_SIDE | BLACK_KING_SIDE | BLACK_QUEEN_SIDE,
            ep: None,
            halfmove: 0,
            fullmove: 1,
            kings: [4, 60],
        }
    }

    pub fn from_fen(fen: &str) -> Result<Self, FenError> {
        let fields: Vec<&str> = fen.split_whitespace().collect();
        if fields.len() != 4 && fields.len() != 6 {
            return Err(FenError::Fields);
        }
        let mut squares = [None; 64];
        let ranks: Vec<&str> = fields[0].split('/').collect();
        if ranks.len() != 8 {
            return Err(FenError::Board);
        }
        for (row, text) in ranks.iter().enumerate() {
            let rank = 7 - row as u8;
            let mut file: u8 = 0;
            for letter in text.chars() {
                if let Some(run) = letter.to_digit(10) {
                    if !(1..=8).contains(&run) {
                        return Err(FenError::Board);
                    }
                    file += run as u8;
                } else {
                    let piece = Piece::from_fen_char(letter).ok_or(FenError::Board)?;
                    if file >= 8 {
                        return Err(FenError::Board);
                    }
                    squares[usize::from(square_at(file, rank))] = Some(piece);
                    file += 1;
                }
                if file > 8 {
                    return Err(FenError::Board);
                }
            }
            if file != 8 {
                return Err(FenError::Board);
            }
        }
        let mut kings = [None, None];
        for (index, cell) in squares.iter().enumerate() {
            let Some(piece) = cell else { continue };
            let square = index as u8;
            if piece.kind == Kind::King {
                if kings[piece.color.index()].is_some() {
                    return Err(FenError::Kings);
                }
                kings[piece.color.index()] = Some(square);
            }
            if piece.kind == Kind::Pawn && (rank_of(square) == 0 || rank_of(square) == 7) {
                return Err(FenError::PawnRank);
            }
        }
        let (Some(white_king), Some(black_king)) = (kings[0], kings[1]) else {
            return Err(FenError::Kings);
        };
        let turn = match fields[1] {
            "w" => Color::White,
            "b" => Color::Black,
            _ => return Err(FenError::Turn),
        };
        let castling = Self::parse_castling(fields[2], &squares)?;
        let ep = Self::parse_ep(fields[3], turn, &squares)?;
        let (halfmove, fullmove) = if fields.len() == 6 {
            let halfmove: u32 = fields[4].parse().map_err(|_| FenError::Counters)?;
            let fullmove: u32 = fields[5].parse().map_err(|_| FenError::Counters)?;
            if fullmove == 0 || halfmove > 10_000 || fullmove > 10_000 {
                return Err(FenError::Counters);
            }
            (halfmove, fullmove)
        } else {
            (0, 1)
        };
        let position = Self {
            squares,
            turn,
            castling,
            ep,
            halfmove,
            fullmove,
            kings: [white_king, black_king],
        };
        let waiting = turn.other();
        if position.attacked(position.kings[waiting.index()], turn) {
            return Err(FenError::Check);
        }
        Ok(position)
    }

    fn parse_castling(text: &str, squares: &[Option<Piece>; 64]) -> Result<u8, FenError> {
        if text == "-" {
            return Ok(0);
        }
        let mut rights = 0u8;
        let mut last = 0u8;
        for letter in text.chars() {
            let (right, color, king, rook) = match letter {
                'K' => (WHITE_KING_SIDE, Color::White, 4u8, 7u8),
                'Q' => (WHITE_QUEEN_SIDE, Color::White, 4, 0),
                'k' => (BLACK_KING_SIDE, Color::Black, 60, 63),
                'q' => (BLACK_QUEEN_SIDE, Color::Black, 60, 56),
                _ => return Err(FenError::Castling),
            };
            if right <= last {
                return Err(FenError::Castling);
            }
            last = right;
            let placed = squares[usize::from(king)] == Some(Piece::new(color, Kind::King))
                && squares[usize::from(rook)] == Some(Piece::new(color, Kind::Rook));
            if !placed {
                return Err(FenError::Castling);
            }
            rights |= right;
        }
        Ok(rights)
    }

    fn parse_ep(
        text: &str,
        turn: Color,
        squares: &[Option<Piece>; 64],
    ) -> Result<Option<Square>, FenError> {
        if text == "-" {
            return Ok(None);
        }
        let square = parse_square(text).ok_or(FenError::EnPassant)?;
        let mover = turn.other();
        let expected_rank = match turn {
            Color::White => 5,
            Color::Black => 2,
        };
        if rank_of(square) != expected_rank || squares[usize::from(square)].is_some() {
            return Err(FenError::EnPassant);
        }
        let pawn = offset(square, 0, mover.forward()).ok_or(FenError::EnPassant)?;
        if squares[usize::from(pawn)] != Some(Piece::new(mover, Kind::Pawn)) {
            return Err(FenError::EnPassant);
        }
        Ok(Some(square))
    }

    pub fn board_fen(&self) -> String {
        let mut text = String::with_capacity(72);
        for rank in (0..8u8).rev() {
            let mut empty = 0;
            for file in 0..8u8 {
                match self.squares[usize::from(square_at(file, rank))] {
                    Some(piece) => {
                        if empty > 0 {
                            let _ = write!(text, "{empty}");
                            empty = 0;
                        }
                        text.push(piece.fen_char());
                    }
                    None => empty += 1,
                }
            }
            if empty > 0 {
                let _ = write!(text, "{empty}");
            }
            if rank > 0 {
                text.push('/');
            }
        }
        text
    }

    fn castling_text(&self) -> String {
        let mut text = String::with_capacity(4);
        for (right, letter) in [
            (WHITE_KING_SIDE, 'K'),
            (WHITE_QUEEN_SIDE, 'Q'),
            (BLACK_KING_SIDE, 'k'),
            (BLACK_QUEEN_SIDE, 'q'),
        ] {
            if self.castling & right != 0 {
                text.push(letter);
            }
        }
        if text.is_empty() {
            text.push('-');
        }
        text
    }

    pub fn fen(&self) -> String {
        let ep = self.ep.map_or_else(|| "-".to_string(), square_name);
        format!(
            "{} {} {} {} {} {}",
            self.board_fen(),
            if self.turn == Color::White { 'w' } else { 'b' },
            self.castling_text(),
            ep,
            self.halfmove,
            self.fullmove
        )
    }

    pub fn repetition_key(&self) -> String {
        let ep = if self.ep_capturable() {
            self.ep.map_or_else(|| "-".to_string(), square_name)
        } else {
            "-".to_string()
        };
        format!(
            "{} {} {} {}",
            self.board_fen(),
            if self.turn == Color::White { 'w' } else { 'b' },
            self.castling_text(),
            ep
        )
    }

    fn ep_capturable(&self) -> bool {
        self.ep.is_some()
            && self
                .legal_moves()
                .iter()
                .any(|mv| mv.special == Special::EnPassant)
    }

    pub fn turn(&self) -> Color {
        self.turn
    }

    pub fn halfmove(&self) -> u32 {
        self.halfmove
    }

    pub fn fullmove(&self) -> u32 {
        self.fullmove
    }

    pub fn castling(&self) -> u8 {
        self.castling
    }

    pub fn en_passant(&self) -> Option<Square> {
        self.ep
    }

    pub fn piece_at(&self, square: Square) -> Option<Piece> {
        self.squares[usize::from(square)]
    }

    pub fn king(&self, color: Color) -> Square {
        self.kings[color.index()]
    }

    pub fn pieces(&self) -> impl Iterator<Item = (Square, Piece)> + '_ {
        self.squares
            .iter()
            .enumerate()
            .filter_map(|(index, cell)| cell.map(|piece| (index as Square, piece)))
    }

    pub fn attacked(&self, square: Square, by: Color) -> bool {
        let pawn = Piece::new(by, Kind::Pawn);
        for file_step in [-1i8, 1] {
            if let Some(from) = offset(square, file_step, -by.forward()) {
                if self.squares[usize::from(from)] == Some(pawn) {
                    return true;
                }
            }
        }
        let knight = Piece::new(by, Kind::Knight);
        for (file_step, rank_step) in KNIGHT_STEPS {
            if let Some(from) = offset(square, file_step, rank_step) {
                if self.squares[usize::from(from)] == Some(knight) {
                    return true;
                }
            }
        }
        let king = Piece::new(by, Kind::King);
        for (file_step, rank_step) in KING_STEPS {
            if let Some(from) = offset(square, file_step, rank_step) {
                if self.squares[usize::from(from)] == Some(king) {
                    return true;
                }
            }
        }
        self.ray_attacked(square, by, &ORTHOGONAL, Kind::Rook)
            || self.ray_attacked(square, by, &DIAGONAL, Kind::Bishop)
    }

    fn ray_attacked(&self, square: Square, by: Color, steps: &[(i8, i8)], slider: Kind) -> bool {
        for &(file_step, rank_step) in steps {
            let mut cursor = square;
            while let Some(next) = offset(cursor, file_step, rank_step) {
                cursor = next;
                if let Some(piece) = self.squares[usize::from(next)] {
                    if piece.color == by && (piece.kind == slider || piece.kind == Kind::Queen) {
                        return true;
                    }
                    break;
                }
            }
        }
        false
    }

    pub fn in_check(&self) -> bool {
        self.attacked(self.kings[self.turn.index()], self.turn.other())
    }

    fn pinned(&self) -> u64 {
        let us = self.turn;
        let king = self.kings[us.index()];
        let mut mask = 0u64;
        for (steps, slider) in [(&ORTHOGONAL, Kind::Rook), (&DIAGONAL, Kind::Bishop)] {
            for &(file_step, rank_step) in steps.iter() {
                let mut cursor = king;
                let mut shield: Option<Square> = None;
                while let Some(next) = offset(cursor, file_step, rank_step) {
                    cursor = next;
                    let Some(piece) = self.squares[usize::from(next)] else {
                        continue;
                    };
                    if piece.color == us {
                        if shield.is_some() {
                            break;
                        }
                        shield = Some(next);
                        continue;
                    }
                    if let Some(shielded) = shield {
                        if piece.kind == slider || piece.kind == Kind::Queen {
                            mask |= 1u64 << shielded;
                        }
                    }
                    break;
                }
            }
        }
        mask
    }

    fn push_pawn_move(out: &mut Vec<Move>, from: Square, to: Square, promote: bool) {
        if promote {
            for kind in PROMOTIONS {
                out.push(Move {
                    from,
                    to,
                    promotion: Some(kind),
                    special: Special::Quiet,
                });
            }
        } else {
            out.push(Move {
                from,
                to,
                promotion: None,
                special: Special::Quiet,
            });
        }
    }

    fn pawn_moves(&self, from: Square, out: &mut Vec<Move>) {
        let us = self.turn;
        let forward = us.forward();
        let (start, last) = match us {
            Color::White => (1, 7),
            Color::Black => (6, 0),
        };
        if let Some(one) = offset(from, 0, forward) {
            if self.squares[usize::from(one)].is_none() {
                Self::push_pawn_move(out, from, one, rank_of(one) == last);
                if rank_of(from) == start {
                    if let Some(two) = offset(one, 0, forward) {
                        if self.squares[usize::from(two)].is_none() {
                            out.push(Move {
                                from,
                                to: two,
                                promotion: None,
                                special: Special::Double,
                            });
                        }
                    }
                }
            }
        }
        for file_step in [-1i8, 1] {
            let Some(target) = offset(from, file_step, forward) else {
                continue;
            };
            match self.squares[usize::from(target)] {
                Some(piece) if piece.color != us => {
                    Self::push_pawn_move(out, from, target, rank_of(target) == last);
                }
                None if self.ep == Some(target) => out.push(Move {
                    from,
                    to: target,
                    promotion: None,
                    special: Special::EnPassant,
                }),
                _ => {}
            }
        }
    }

    fn leaper_moves(&self, from: Square, steps: &[(i8, i8)], out: &mut Vec<Move>) {
        for &(file_step, rank_step) in steps {
            if let Some(to) = offset(from, file_step, rank_step) {
                let free = match self.squares[usize::from(to)] {
                    Some(piece) => piece.color != self.turn,
                    None => true,
                };
                if free {
                    out.push(Move {
                        from,
                        to,
                        promotion: None,
                        special: Special::Quiet,
                    });
                }
            }
        }
    }

    fn slider_moves(&self, from: Square, steps: &[(i8, i8)], out: &mut Vec<Move>) {
        for &(file_step, rank_step) in steps {
            let mut cursor = from;
            while let Some(to) = offset(cursor, file_step, rank_step) {
                cursor = to;
                match self.squares[usize::from(to)] {
                    None => out.push(Move {
                        from,
                        to,
                        promotion: None,
                        special: Special::Quiet,
                    }),
                    Some(piece) => {
                        if piece.color != self.turn {
                            out.push(Move {
                                from,
                                to,
                                promotion: None,
                                special: Special::Quiet,
                            });
                        }
                        break;
                    }
                }
            }
        }
    }

    fn castle_moves(&self, out: &mut Vec<Move>) {
        let us = self.turn;
        let them = us.other();
        let (king_side, queen_side, home) = match us {
            Color::White => (WHITE_KING_SIDE, WHITE_QUEEN_SIDE, 4u8),
            Color::Black => (BLACK_KING_SIDE, BLACK_QUEEN_SIDE, 60u8),
        };
        if self.kings[us.index()] != home || self.castling & (king_side | queen_side) == 0 {
            return;
        }
        if self.attacked(home, them) {
            return;
        }
        let empty = |square: u8| self.squares[usize::from(square)].is_none();
        let rook = Some(Piece::new(us, Kind::Rook));
        if self.castling & king_side != 0
            && self.squares[usize::from(home + 3)] == rook
            && empty(home + 1)
            && empty(home + 2)
            && !self.attacked(home + 1, them)
            && !self.attacked(home + 2, them)
        {
            out.push(Move {
                from: home,
                to: home + 2,
                promotion: None,
                special: Special::Castle,
            });
        }
        if self.castling & queen_side != 0
            && self.squares[usize::from(home - 4)] == rook
            && empty(home - 1)
            && empty(home - 2)
            && empty(home - 3)
            && !self.attacked(home - 1, them)
            && !self.attacked(home - 2, them)
        {
            out.push(Move {
                from: home,
                to: home - 2,
                promotion: None,
                special: Special::Castle,
            });
        }
    }

    pub fn pseudo_moves(&self, out: &mut Vec<Move>) {
        for index in 0..64u8 {
            let Some(piece) = self.squares[usize::from(index)] else {
                continue;
            };
            if piece.color != self.turn {
                continue;
            }
            match piece.kind {
                Kind::Pawn => self.pawn_moves(index, out),
                Kind::Knight => self.leaper_moves(index, &KNIGHT_STEPS, out),
                Kind::Bishop => self.slider_moves(index, &DIAGONAL, out),
                Kind::Rook => self.slider_moves(index, &ORTHOGONAL, out),
                Kind::Queen => {
                    self.slider_moves(index, &ORTHOGONAL, out);
                    self.slider_moves(index, &DIAGONAL, out);
                }
                Kind::King => {
                    self.leaper_moves(index, &KING_STEPS, out);
                    self.castle_moves(out);
                }
            }
        }
    }

    pub fn legal_moves(&self) -> Vec<Move> {
        let mut moves = Vec::with_capacity(48);
        self.pseudo_moves(&mut moves);
        let us = self.turn;
        let king = self.kings[us.index()];
        let checked = self.attacked(king, us.other());
        let pinned = if checked { u64::MAX } else { self.pinned() };
        moves.retain(|mv| {
            let risky = checked
                || mv.from == king
                || mv.special == Special::EnPassant
                || (pinned >> mv.from) & 1 == 1;
            !risky || self.keeps_king_safe(*mv)
        });
        moves
    }

    fn keeps_king_safe(&self, mv: Move) -> bool {
        let mut next = self.clone();
        next.apply(mv);
        !next.attacked(next.kings[self.turn.index()], next.turn)
    }

    pub fn captured_by(&self, mv: Move) -> Option<Piece> {
        if mv.special == Special::EnPassant {
            return Some(Piece::new(self.turn.other(), Kind::Pawn));
        }
        self.squares[usize::from(mv.to)]
    }

    pub fn apply(&mut self, mv: Move) {
        let us = self.turn;
        let from = usize::from(mv.from);
        let to = usize::from(mv.to);
        let Some(piece) = self.squares[from] else {
            return;
        };
        let mut captured = self.squares[to];
        self.squares[from] = None;
        if mv.special == Special::EnPassant {
            if let Some(taken) = offset(mv.to, 0, -us.forward()) {
                captured = self.squares[usize::from(taken)];
                self.squares[usize::from(taken)] = None;
            }
        }
        self.squares[to] = Some(match mv.promotion {
            Some(kind) => Piece::new(us, kind),
            None => piece,
        });
        if piece.kind == Kind::King {
            self.kings[us.index()] = mv.to;
            if mv.special == Special::Castle {
                let (rook_from, rook_to) = if mv.to > mv.from {
                    (mv.from + 3, mv.from + 1)
                } else {
                    (mv.from - 4, mv.from - 1)
                };
                self.squares[usize::from(rook_to)] = self.squares[usize::from(rook_from)];
                self.squares[usize::from(rook_from)] = None;
            }
        }
        self.castling &= rights_kept(mv.from) & rights_kept(mv.to);
        self.ep = if mv.special == Special::Double {
            Some((mv.from + mv.to) / 2)
        } else {
            None
        };
        self.halfmove = if piece.kind == Kind::Pawn || captured.is_some() {
            0
        } else {
            self.halfmove.saturating_add(1)
        };
        if us == Color::Black {
            self.fullmove = self.fullmove.saturating_add(1);
        }
        self.turn = us.other();
    }

    pub fn after(&self, mv: Move) -> Self {
        let mut next = self.clone();
        next.apply(mv);
        next
    }

    pub fn find(&self, uci: Uci) -> Option<Move> {
        self.legal_moves()
            .into_iter()
            .find(|candidate| uci.matches(candidate))
    }

    pub fn insufficient_material(&self) -> bool {
        let mut minors = 0usize;
        let mut knights = 0usize;
        let mut bishop_shades = [false, false];
        for (square, piece) in self.pieces() {
            match piece.kind {
                Kind::King => {}
                Kind::Knight => {
                    minors += 1;
                    knights += 1;
                }
                Kind::Bishop => {
                    minors += 1;
                    bishop_shades[usize::from((file_of(square) + rank_of(square)) % 2)] = true;
                }
                Kind::Pawn | Kind::Rook | Kind::Queen => return false,
            }
        }
        minors <= 1 || (knights == 0 && !(bishop_shades[0] && bishop_shades[1]))
    }

    pub fn mates_on_time(&self, winner: Color) -> bool {
        let mut knights = 0usize;
        let mut bishops = 0usize;
        let mut bishop_shades = [false, false];
        let mut loser_has_material = false;
        for (square, piece) in self.pieces() {
            if piece.color != winner {
                loser_has_material |= piece.kind != Kind::King;
                continue;
            }
            match piece.kind {
                Kind::King => {}
                Kind::Knight => knights += 1,
                Kind::Bishop => {
                    bishops += 1;
                    bishop_shades[usize::from((file_of(square) + rank_of(square)) % 2)] = true;
                }
                Kind::Pawn | Kind::Rook | Kind::Queen => return true,
            }
        }
        if knights + bishops <= 1 {
            return false;
        }
        if knights == 0 {
            return bishop_shades[0] && bishop_shades[1];
        }
        if bishops == 0 {
            return loser_has_material;
        }
        true
    }

    pub fn perft(&self, depth: u32) -> u64 {
        if depth == 0 {
            return 1;
        }
        let moves = self.legal_moves();
        if depth == 1 {
            return moves.len() as u64;
        }
        let mut total = 0u64;
        for mv in moves {
            total += self.after(mv).perft(depth - 1);
        }
        total
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KIWIPETE: &str = "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq -";
    const POSITION_3: &str = "8/2p5/3p4/KP5r/1R3p1k/8/4P1P1/8 w - - 0 1";
    const POSITION_4: &str = "r3k2r/Pppp1ppp/1b3nbN/nP6/BBP1P3/q4N2/Pp1P2PP/R2Q1RK1 w kq - 0 1";
    const POSITION_4_MIRRORED: &str =
        "r2q1rk1/pP1p2pp/Q4n2/bbp1p3/Np6/1B3NBn/pPPP1PPP/R3K2R b KQ - 0 1";
    const POSITION_5: &str = "rnbq1k1r/pp1Pbppp/2p5/8/2B5/8/PPP1NnPP/RNBQK2R w KQ - 1 8";

    fn position(fen: &str) -> Position {
        Position::from_fen(fen).expect("valid fen")
    }

    fn play(position: &mut Position, uci: &str) {
        let mv = position
            .find(Uci::parse(uci).expect("uci"))
            .unwrap_or_else(|| panic!("{uci} is legal in {}", position.fen()));
        position.apply(mv);
    }

    fn legal(position: &Position, uci: &str) -> bool {
        Uci::parse(uci)
            .and_then(|parsed| position.find(parsed))
            .is_some()
    }

    #[test]
    fn perft_from_the_initial_position_matches_the_published_counts() {
        let start = Position::start();
        assert_eq!(start.fen(), START_FEN);
        assert_eq!(position(START_FEN), start);
        let expected = [20u64, 400, 8_902, 197_281];
        for (depth, nodes) in expected.iter().enumerate() {
            assert_eq!(start.perft(depth as u32 + 1), *nodes, "depth {}", depth + 1);
        }
    }

    #[test]
    fn perft_of_kiwipete_matches_the_published_counts() {
        let kiwipete = position(KIWIPETE);
        assert_eq!(kiwipete.perft(1), 48);
        assert_eq!(kiwipete.perft(2), 2_039);
        assert_eq!(kiwipete.perft(3), 97_862);
        assert_eq!(kiwipete.perft(4), 4_085_603);
    }

    #[test]
    fn perft_of_position_3_with_en_passant_pins_matches_the_published_counts() {
        let third = position(POSITION_3);
        let expected = [14u64, 191, 2_812, 43_238, 674_624];
        for (depth, nodes) in expected.iter().enumerate() {
            assert_eq!(third.perft(depth as u32 + 1), *nodes, "depth {}", depth + 1);
        }
    }

    #[test]
    fn perft_of_positions_4_and_5_with_promotions_and_castles_matches_the_published_counts() {
        for fen in [POSITION_4, POSITION_4_MIRRORED] {
            let fourth = position(fen);
            let expected = [6u64, 264, 9_467, 422_333];
            for (depth, nodes) in expected.iter().enumerate() {
                assert_eq!(
                    fourth.perft(depth as u32 + 1),
                    *nodes,
                    "{fen} depth {}",
                    depth + 1
                );
            }
        }
        let fifth = position(POSITION_5);
        let expected = [44u64, 1_486, 62_379, 2_103_487];
        for (depth, nodes) in expected.iter().enumerate() {
            assert_eq!(fifth.perft(depth as u32 + 1), *nodes, "depth {}", depth + 1);
        }
    }

    #[test]
    fn fen_round_trips_and_refuses_impossible_positions() {
        for fen in [
            START_FEN,
            POSITION_3,
            POSITION_4,
            POSITION_4_MIRRORED,
            POSITION_5,
        ] {
            assert_eq!(position(fen).fen(), fen);
        }
        assert_eq!(
            position(KIWIPETE).fen(),
            format!("{KIWIPETE} 0 1"),
            "four fields default the counters"
        );
        for (fen, error) in [
            ("", FenError::Fields),
            ("8/8/8/8/8/8/8/8 w - - 0 1", FenError::Kings),
            (
                "rnbqkbnr/pppppppp/9/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
                FenError::Board,
            ),
            (
                "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBN w KQkq - 0 1",
                FenError::Board,
            ),
            (
                "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNRR w KQkq - 0 1",
                FenError::Board,
            ),
            (
                "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR x KQkq - 0 1",
                FenError::Turn,
            ),
            (
                "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBN1 w KQkq - 0 1",
                FenError::Castling,
            ),
            (
                "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w QK - 0 1",
                FenError::Castling,
            ),
            (
                "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq e3 0 1",
                FenError::EnPassant,
            ),
            (
                "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - x 1",
                FenError::Counters,
            ),
            (
                "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 0",
                FenError::Counters,
            ),
            (
                "Pnbqkbnr/pppppppp/8/8/8/8/1PPPPPPP/RNBQKBNR w Kk - 0 1",
                FenError::PawnRank,
            ),
            ("4k3/8/8/8/8/8/4R3/4K3 w - - 0 1", FenError::Check),
            ("4k3/8/8/8/8/8/8/4KK2 w - - 0 1", FenError::Kings),
        ] {
            assert_eq!(Position::from_fen(fen), Err(error), "{fen}");
        }
    }

    #[test]
    fn castling_needs_rights_free_and_safe_squares() {
        let free = position("r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1");
        assert!(legal(&free, "e1g1"));
        assert!(legal(&free, "e1c1"));
        let castled = free.after(free.find(Uci::parse("e1g1").expect("uci")).expect("castle"));
        assert_eq!(
            castled.piece_at(5),
            Some(Piece::new(Color::White, Kind::Rook))
        );
        assert_eq!(castled.piece_at(7), None);
        assert_eq!(castled.castling(), BLACK_KING_SIDE | BLACK_QUEEN_SIDE);
        let long = free.after(free.find(Uci::parse("e1c1").expect("uci")).expect("castle"));
        assert_eq!(long.piece_at(3), Some(Piece::new(Color::White, Kind::Rook)));
        assert_eq!(long.piece_at(0), None);

        let checked = position("r3k2r/8/8/8/8/8/4q3/R3K2R w KQkq - 0 1");
        assert!(checked.in_check());
        assert!(!legal(&checked, "e1g1") && !legal(&checked, "e1c1"));
        let crossing = position("r3k2r/8/8/8/8/8/5q2/R3K2R w KQkq - 0 1");
        assert!(!legal(&crossing, "e1g1"), "f1 is attacked");
        let landing = position("r3k2r/8/8/8/8/8/6r1/R3K2R w KQkq - 0 1");
        assert!(!legal(&landing, "e1g1"), "g1 is attacked");
        let b_file = position("r3k2r/8/8/8/8/8/1r6/R3K2R w KQkq - 0 1");
        assert!(
            legal(&b_file, "e1c1"),
            "b1 may be attacked on the long side"
        );
        let blocked = position("r3k2r/8/8/8/8/8/8/RN2K1NR w KQkq - 0 1");
        assert!(!legal(&blocked, "e1g1") && !legal(&blocked, "e1c1"));

        let mut moved = free.clone();
        play(&mut moved, "e1f1");
        play(&mut moved, "e8f8");
        play(&mut moved, "f1e1");
        play(&mut moved, "f8e8");
        assert!(
            !legal(&moved, "e1g1") && !legal(&moved, "e1c1"),
            "the king moved"
        );

        let mut rook = free.clone();
        play(&mut rook, "h1h2");
        play(&mut rook, "a8a7");
        play(&mut rook, "h2h1");
        play(&mut rook, "a7a8");
        assert!(!legal(&rook, "e1g1") && legal(&rook, "e1c1"));
        assert!(!legal(
            &rook.after(rook.find(Uci::parse("e1d1").expect("uci")).expect("d1")),
            "e8c8"
        ));

        let mut captured = position("r3k2r/8/8/8/8/8/6b1/R3K2R b KQkq - 0 1");
        play(&mut captured, "g2h1");
        assert_eq!(
            captured.castling() & WHITE_KING_SIDE,
            0,
            "the rook was taken at home"
        );
        assert!(!legal(&captured, "e1g1"));
    }

    #[test]
    fn en_passant_lasts_one_move_and_respects_a_horizontal_pin() {
        let mut game = Position::start();
        for uci in ["e2e4", "a7a6", "e4e5", "d7d5"] {
            play(&mut game, uci);
        }
        assert_eq!(game.en_passant(), parse_square("d6"));
        assert!(legal(&game, "e5d6"));
        let taken = game.after(game.find(Uci::parse("e5d6").expect("uci")).expect("ep"));
        assert_eq!(taken.piece_at(parse_square("d5").expect("d5")), None);
        assert_eq!(
            taken.piece_at(parse_square("d6").expect("d6")),
            Some(Piece::new(Color::White, Kind::Pawn))
        );
        let mut waited = game.clone();
        play(&mut waited, "h2h3");
        play(&mut waited, "h7h6");
        assert!(!legal(&waited, "e5d6"), "only on the next move");

        let pinned = position("8/8/8/KPp4r/8/8/8/7k w - c6 0 2");
        assert!(
            !legal(&pinned, "b5c6"),
            "the capture would expose the king on the fifth rank"
        );
        let free = position("8/8/8/1Pp4r/K7/8/8/7k w - c6 0 2");
        assert!(legal(&free, "b5c6"));
        assert_eq!(pinned.repetition_key(), "8/8/8/KPp4r/8/8/8/7k w - -");
        assert_eq!(free.repetition_key(), "8/8/8/1Pp4r/K7/8/8/7k w - c6");
    }

    #[test]
    fn promotion_offers_four_pieces_and_replaces_the_pawn() {
        let board = position("7k/P7/8/8/8/8/8/K7 w - - 0 1");
        let promotions: Vec<String> = board
            .legal_moves()
            .iter()
            .filter(|mv| mv.from == parse_square("a7").expect("a7"))
            .map(Move::uci)
            .collect();
        assert_eq!(promotions, ["a7a8q", "a7a8r", "a7a8b", "a7a8n"]);
        assert!(Uci::parse("a7a8").and_then(|uci| board.find(uci)).is_none());
        assert!(Uci::parse("a7a8k").is_none() && Uci::parse("a7a8Q").is_none());
        let knight = board.after(board.find(Uci::parse("a7a8n").expect("uci")).expect("n"));
        assert_eq!(
            knight.piece_at(parse_square("a8").expect("a8")),
            Some(Piece::new(Color::White, Kind::Knight))
        );
    }

    #[test]
    fn insufficient_material_and_mating_material_are_told_apart() {
        for fen in [
            "8/8/8/4k3/8/8/8/4K3 w - - 0 1",
            "8/8/8/4k3/8/8/8/4KB2 w - - 0 1",
            "8/8/8/4k3/8/8/8/4KN2 w - - 0 1",
            "8/8/8/3bk3/8/8/8/4KB2 w - - 0 1",
        ] {
            assert!(position(fen).insufficient_material(), "{fen}");
        }
        for fen in [
            "8/8/8/2b1k3/8/8/8/4KB2 w - - 0 1",
            "8/8/8/4k3/8/8/8/3NKN2 w - - 0 1",
            "8/8/8/4k3/8/8/4P3/4K3 w - - 0 1",
            "8/8/8/4kn2/8/8/8/4KB2 w - - 0 1",
        ] {
            assert!(!position(fen).insufficient_material(), "{fen}");
        }
        let lone = position("8/8/8/4k3/8/8/8/4KN2 w - - 0 1");
        assert!(!lone.mates_on_time(Color::White) && !lone.mates_on_time(Color::Black));
        let minor_against_queen = position("8/8/8/4k3/8/8/3q4/4KN2 w - - 0 1");
        assert!(
            !minor_against_queen.mates_on_time(Color::White),
            "one minor never mates on time"
        );
        assert!(minor_against_queen.mates_on_time(Color::Black));
        let rook = position("8/8/8/4k3/8/8/8/4KR2 w - - 0 1");
        assert!(rook.mates_on_time(Color::White));
        let pair = position("8/8/8/4k3/8/8/8/2B1KB2 w - - 0 1");
        assert!(pair.mates_on_time(Color::White));
        let same_shade = position("8/8/8/4k3/8/8/8/3BKB2 w - - 0 1");
        assert!(!same_shade.mates_on_time(Color::White));
        let knights_against_king = position("8/8/8/4k3/8/8/8/3NKN2 w - - 0 1");
        assert!(
            !knights_against_king.mates_on_time(Color::White),
            "K+N+N against a lone king"
        );
        let knights_against_pawn = position("8/8/8/4k3/4p3/8/8/3NKN2 w - - 0 1");
        assert!(knights_against_pawn.mates_on_time(Color::White));
        let bishop_knight = position("8/8/8/4k3/8/8/8/3NKB2 w - - 0 1");
        assert!(bishop_knight.mates_on_time(Color::White));
    }
}
