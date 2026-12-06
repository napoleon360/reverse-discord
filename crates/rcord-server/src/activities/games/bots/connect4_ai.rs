use super::{Connect4Bot, Limits};
use crate::activities::games::connect4::{COLUMNS, ROWS};
use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};
use std::sync::OnceLock;

pub type Cells = [[Option<usize>; ROWS]; COLUMNS];

pub const NODES_MAX: u64 = 3_000_000;
pub const HARD_DEPTH: u32 = 7;
pub const MEDIUM_DEPTH: u32 = 3;
pub const MASTER_DEPTH_MAX: u32 = 42;
const STRIDE: usize = ROWS + 1;
const ORDER: [usize; COLUMNS] = [3, 2, 4, 1, 5, 0, 6];
const WEIGHTS: [u32; COLUMNS] = [1, 2, 4, 6, 4, 2, 1];
const WIN: i32 = 1_000_000;
const MEDIUM_MARGIN: i32 = 12;

const fn bottom(column: usize) -> u64 {
    1 << (column * STRIDE)
}

const fn top(column: usize) -> u64 {
    1 << (column * STRIDE + ROWS - 1)
}

const fn column_mask(column: usize) -> u64 {
    ((1 << ROWS) - 1) << (column * STRIDE)
}

fn aligned(stones: u64) -> bool {
    for shift in [1, STRIDE, STRIDE - 1, STRIDE + 1] {
        let pairs = stones & (stones >> shift);
        if pairs & (pairs >> (2 * shift)) != 0 {
            return true;
        }
    }
    false
}

fn windows() -> &'static [u64] {
    static WINDOWS: OnceLock<Vec<u64>> = OnceLock::new();
    WINDOWS.get_or_init(|| {
        let mut found = Vec::with_capacity(69);
        let cell = |column: isize, row: isize| -> Option<u64> {
            let inside =
                (0..COLUMNS as isize).contains(&column) && (0..ROWS as isize).contains(&row);
            inside.then(|| 1u64 << (column as usize * STRIDE + row as usize))
        };
        for column in 0..COLUMNS as isize {
            for row in 0..ROWS as isize {
                for (dc, dr) in [(1isize, 0isize), (0, 1), (1, 1), (1, -1)] {
                    let cells: Option<Vec<u64>> = (0..4)
                        .map(|step| cell(column + dc * step, row + dr * step))
                        .collect();
                    if let Some(cells) = cells {
                        found.push(cells.iter().fold(0, |mask, bit| mask | bit));
                    }
                }
            }
        }
        found
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Board {
    current: u64,
    mask: u64,
    moves: u32,
}

impl Board {
    pub fn from_cells(cells: &Cells, to_move: usize) -> Self {
        let mut current = 0;
        let mut mask = 0;
        let mut moves = 0;
        for (column, stack) in cells.iter().enumerate() {
            for (row, owner) in stack.iter().enumerate() {
                if let Some(seat) = owner {
                    let bit = 1u64 << (column * STRIDE + row);
                    mask |= bit;
                    moves += 1;
                    if *seat == to_move {
                        current |= bit;
                    }
                }
            }
        }
        Self {
            current,
            mask,
            moves,
        }
    }

    pub fn can_play(&self, column: usize) -> bool {
        column < COLUMNS && self.mask & top(column) == 0
    }

    pub fn play(&mut self, column: usize) {
        self.current ^= self.mask;
        self.mask |= self.mask + bottom(column);
        self.moves += 1;
    }

    pub fn wins_with(&self, column: usize) -> bool {
        self.can_play(column)
            && aligned(self.current | ((self.mask + bottom(column)) & column_mask(column)))
    }

    fn full(&self) -> bool {
        self.moves as usize == COLUMNS * ROWS
    }

    fn playable(&self) -> Vec<usize> {
        ORDER
            .iter()
            .copied()
            .filter(|column| self.can_play(*column))
            .collect()
    }

    fn opponent_wins_after(&self, column: usize) -> bool {
        let mut next = *self;
        next.play(column);
        next.playable()
            .into_iter()
            .any(|reply| next.wins_with(reply))
    }

    fn heuristic(&self) -> i32 {
        let mine = self.current;
        let theirs = self.current ^ self.mask;
        let mut score = 0;
        for window in windows() {
            let ours = (mine & window).count_ones();
            let others = (theirs & window).count_ones();
            match (ours, others) {
                (count, 0) => score += [0, 1, 8, 50, 0][count as usize],
                (0, count) => score -= [0, 1, 8, 50, 0][count as usize],
                _ => {}
            }
        }
        let center = column_mask(3);
        score += 4 * (mine & center).count_ones() as i32;
        score -= 4 * (theirs & center).count_ones() as i32;
        score
    }
}

struct Search<'a, 'b> {
    limits: &'a Limits<'b>,
    nodes: u64,
    stopped: bool,
}

impl Search<'_, '_> {
    fn negamax(&mut self, board: &Board, depth: u32, mut alpha: i32, beta: i32) -> i32 {
        self.nodes += 1;
        if self.limits.exhausted(self.nodes) {
            self.stopped = true;
            return board.heuristic();
        }
        if board.full() {
            return 0;
        }
        let columns = board.playable();
        if columns.iter().any(|column| board.wins_with(*column)) {
            return WIN - board.moves as i32;
        }
        if depth == 0 {
            return board.heuristic();
        }
        let mut best = -WIN * 2;
        for column in columns {
            let mut next = *board;
            next.play(column);
            let score = -self.negamax(&next, depth - 1, -beta, -alpha);
            best = best.max(score);
            alpha = alpha.max(best);
            if alpha >= beta || self.stopped {
                break;
            }
        }
        best
    }

    fn rank(&mut self, board: &Board, depth: u32) -> Vec<(usize, i32)> {
        let mut scored = Vec::new();
        for column in board.playable() {
            if board.wins_with(column) {
                scored.push((column, WIN));
                continue;
            }
            let mut next = *board;
            next.play(column);
            let score = -self.negamax(&next, depth.saturating_sub(1), -WIN * 2, WIN * 2);
            if self.stopped {
                break;
            }
            scored.push((column, score));
        }
        scored
    }
}

fn weighted(board: &Board, rng: &mut StdRng, columns: &[usize]) -> Option<usize> {
    let total: u32 = columns.iter().map(|column| WEIGHTS[*column]).sum();
    if total == 0 {
        return None;
    }
    let mut pick = rng.gen_range(0..total);
    for column in columns {
        if pick < WEIGHTS[*column] {
            return Some(*column);
        }
        pick -= WEIGHTS[*column];
    }
    board.playable().first().copied()
}

fn threat(board: &Board) -> Option<usize> {
    let mut flipped = *board;
    flipped.current ^= flipped.mask;
    flipped
        .playable()
        .into_iter()
        .find(|column| flipped.wins_with(*column))
}

fn easy(board: &Board, rng: &mut StdRng) -> Option<usize> {
    let columns = board.playable();
    if let Some(win) = columns
        .iter()
        .copied()
        .find(|column| board.wins_with(*column))
    {
        if rng.gen_bool(0.5) {
            return Some(win);
        }
    }
    if let Some(block) = threat(board) {
        if rng.gen_bool(0.4) {
            return Some(block);
        }
    }
    weighted(board, rng, &columns)
}

fn medium(board: &Board, rng: &mut StdRng, limits: &Limits<'_>) -> Option<usize> {
    let columns = board.playable();
    if let Some(win) = columns
        .iter()
        .copied()
        .find(|column| board.wins_with(*column))
    {
        return Some(win);
    }
    if let Some(block) = threat(board) {
        return Some(block);
    }
    let safe: Vec<usize> = columns
        .iter()
        .copied()
        .filter(|column| !board.opponent_wins_after(*column))
        .collect();
    let pool = if safe.is_empty() { columns } else { safe };
    let mut search = Search {
        limits,
        nodes: 0,
        stopped: false,
    };
    let scored = search.rank(board, MEDIUM_DEPTH);
    let kept: Vec<(usize, i32)> = scored
        .into_iter()
        .filter(|(column, _)| pool.contains(column))
        .collect();
    let Some(best) = kept.iter().map(|(_, score)| *score).max() else {
        return weighted(board, rng, &pool);
    };
    let near: Vec<usize> = kept
        .iter()
        .filter(|(_, score)| *score >= best - MEDIUM_MARGIN)
        .map(|(column, _)| *column)
        .collect();
    near.get(rng.gen_range(0..near.len().max(1))).copied()
}

fn best_of(scored: &[(usize, i32)]) -> Option<usize> {
    let mut best: Option<(usize, i32)> = None;
    for (column, score) in scored {
        if best.is_none_or(|(_, kept)| *score > kept) {
            best = Some((*column, *score));
        }
    }
    best.map(|(column, _)| column)
}

fn forced(board: &Board) -> Option<usize> {
    board
        .playable()
        .into_iter()
        .find(|column| board.wins_with(*column))
        .or_else(|| threat(board))
}

fn hard(board: &Board, limits: &Limits<'_>) -> Option<usize> {
    if let Some(column) = forced(board) {
        return Some(column);
    }
    let mut search = Search {
        limits,
        nodes: 0,
        stopped: false,
    };
    best_of(&search.rank(board, HARD_DEPTH)).or_else(|| board.playable().first().copied())
}

fn master(board: &Board, limits: &Limits<'_>) -> Option<usize> {
    if let Some(column) = forced(board) {
        return Some(column);
    }
    let mut search = Search {
        limits,
        nodes: 0,
        stopped: false,
    };
    let mut chosen = board.playable().first().copied();
    let remaining = (COLUMNS * ROWS) as u32 - board.moves;
    for depth in 1..=MASTER_DEPTH_MAX.min(remaining.max(1)) {
        let scored = search.rank(board, depth);
        if search.stopped {
            break;
        }
        chosen = best_of(&scored).or(chosen);
        if scored.iter().any(|(_, score)| score.abs() >= WIN - 64) {
            break;
        }
    }
    chosen
}

pub fn choose(
    cells: &Cells,
    seat: usize,
    bot: Connect4Bot,
    seed: u64,
    limits: &Limits<'_>,
) -> Option<usize> {
    let board = Board::from_cells(cells, seat);
    if board.playable().is_empty() {
        return None;
    }
    let mut rng = StdRng::seed_from_u64(seed);
    match bot {
        Connect4Bot::Easy => easy(&board, &mut rng),
        Connect4Bot::Medium => medium(&board, &mut rng, limits),
        Connect4Bot::Hard => hard(&board, limits),
        Connect4Bot::Master => master(&board, limits),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicBool;

    const LEVELS: [Connect4Bot; 4] = [
        Connect4Bot::Easy,
        Connect4Bot::Medium,
        Connect4Bot::Hard,
        Connect4Bot::Master,
    ];

    fn limits(cancel: &AtomicBool, nodes: u64) -> Limits<'_> {
        Limits {
            nodes,
            deadline: None,
            cancel,
        }
    }

    fn drop_in(cells: &mut Cells, column: usize, seat: usize) -> bool {
        match cells[column].iter().position(Option::is_none) {
            Some(row) => {
                cells[column][row] = Some(seat);
                true
            }
            None => false,
        }
    }

    fn won(cells: &Cells, seat: usize) -> bool {
        let mut stones = 0u64;
        for (column, stack) in cells.iter().enumerate() {
            for (row, owner) in stack.iter().enumerate() {
                if *owner == Some(seat) {
                    stones |= 1 << (column * STRIDE + row);
                }
            }
        }
        aligned(stones)
    }

    #[test]
    fn every_level_drops_into_an_open_column() {
        let cancel = AtomicBool::new(false);
        for game in 0..6u64 {
            let mut cells: Cells = [[None; ROWS]; COLUMNS];
            let mut seat = 0;
            for turn in 0..(COLUMNS * ROWS) as u64 {
                let level = LEVELS[((game + turn) % 4) as usize];
                let column = choose(
                    &cells,
                    seat,
                    level,
                    game * 100 + turn,
                    &limits(&cancel, 3_000),
                )
                .expect("a column");
                assert!(
                    drop_in(&mut cells, column, seat),
                    "{level:?} chose the full column {column}"
                );
                if won(&cells, seat) {
                    break;
                }
                seat = 1 - seat;
            }
        }
    }

    #[test]
    fn strong_levels_take_a_win_and_block_a_threat() {
        let cancel = AtomicBool::new(false);
        let mut winning: Cells = [[None; ROWS]; COLUMNS];
        for seat in [0, 1, 0, 1, 0] {
            drop_in(&mut winning, if seat == 0 { 1 } else { 5 }, seat);
        }
        drop_in(&mut winning, 6, 1);
        let mut blocking: Cells = [[None; ROWS]; COLUMNS];
        for seat in [1, 0, 1, 0, 1] {
            drop_in(&mut blocking, if seat == 1 { 5 } else { 0 }, seat);
        }
        drop_in(&mut blocking, 3, 0);
        for level in [Connect4Bot::Medium, Connect4Bot::Hard, Connect4Bot::Master] {
            for seed in 0..4 {
                assert_eq!(
                    choose(&winning, 0, level, seed, &limits(&cancel, 5_000)),
                    Some(1),
                    "{level:?} win"
                );
                assert_eq!(
                    choose(&blocking, 0, level, seed, &limits(&cancel, 5_000)),
                    Some(5),
                    "{level:?} block"
                );
            }
        }
    }

    fn game(master_first: bool, seed: u64) -> Option<bool> {
        let cancel = AtomicBool::new(false);
        let mut cells: Cells = [[None; ROWS]; COLUMNS];
        let master_seat = if master_first { 0 } else { 1 };
        let mut seat = 0;
        for turn in 0..(COLUMNS * ROWS) as u64 {
            let level = if seat == master_seat {
                Connect4Bot::Master
            } else {
                Connect4Bot::Easy
            };
            let column = choose(
                &cells,
                seat,
                level,
                seed * 97 + turn,
                &limits(&cancel, 8_000),
            )?;
            drop_in(&mut cells, column, seat);
            if won(&cells, seat) {
                return Some(seat == master_seat);
            }
            seat = 1 - seat;
        }
        None
    }

    #[test]
    fn the_master_clearly_beats_the_easy_level() {
        let results: Vec<Option<bool>> = (0..6).map(|index| game(index % 2 == 0, index)).collect();
        let wins = results
            .iter()
            .filter(|result| **result == Some(true))
            .count();
        assert!(wins >= 5, "{results:?}");
    }

    #[test]
    fn a_full_board_gives_no_column() {
        let cancel = AtomicBool::new(false);
        let cells: Cells = [[Some(0); ROWS]; COLUMNS];
        assert_eq!(
            choose(&cells, 0, Connect4Bot::Master, 1, &limits(&cancel, 1_000)),
            None
        );
    }
}
