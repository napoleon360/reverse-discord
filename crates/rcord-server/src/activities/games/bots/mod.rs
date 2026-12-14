pub mod connect4_ai;
pub mod house_chess;
pub mod stockfish;

use crate::activities::games::chess::board::{Color, Position, Uci};
use crate::activities::games::poker::ai::{self as poker_ai, BotView, Level};
use crate::activities::games::poker::hand::Move;
use crate::state::AppState;
use rcord_proto::ids::Snowflake;
use serde::Serialize;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::{Notify, Semaphore};
use tracing::{info, warn};

pub const CPU_SLOTS: usize = 2;
pub const PAUSE_MIN: Duration = Duration::from_millis(250);
pub const PAUSE_SPREAD_MS: u64 = 250;
pub const PAUSE_MAX: Duration = Duration::from_millis(500);
pub const DRAW_ACCEPT_CP: i32 = -150;
pub const DRAW_SEARCH: Duration = Duration::from_millis(200);
pub const HOUSE_NODES: u64 = 4_000_000;
pub const POKER_PAUSE_MIN: Duration = Duration::from_millis(350);
pub const POKER_PAUSE_SPREAD_MS: u64 = 550;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Engines {
    pub stockfish: Option<stockfish::EloRange>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChessBot {
    House(u16),
    Stockfish(u16),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Connect4Bot {
    Easy,
    Medium,
    Hard,
    Master,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BotJob {
    ChessMove {
        fen: String,
        bot: ChessBot,
        budget: Duration,
    },
    ChessDraw {
        fen: String,
        bot: ChessBot,
        color: Color,
    },
    Connect4 {
        cells: Box<connect4_ai::Cells>,
        seat: usize,
        bot: Connect4Bot,
        budget: Duration,
    },
    Poker {
        view: Box<BotView>,
        level: Level,
        delay: Duration,
    },
}

impl ChessBot {
    pub fn parse(level: &str) -> Option<Self> {
        let elo: u16 = level.parse().ok()?;
        if elo == house_chess::BEGINNER || elo == house_chess::NOVICE {
            return Some(Self::House(elo));
        }
        stockfish::LEVELS
            .contains(&elo)
            .then_some(Self::Stockfish(elo))
    }

    pub fn levels(engines: &Engines) -> Vec<LevelInfo> {
        let mut levels: Vec<LevelInfo> = [house_chess::BEGINNER, house_chess::NOVICE]
            .into_iter()
            .map(|elo| LevelInfo {
                key: elo.to_string(),
                label: format!("Bot rcord ({elo} Elo)"),
                engine: "house",
                available: true,
                note: None,
            })
            .collect();
        for elo in stockfish::LEVELS {
            let (available, note) = match engines.stockfish {
                Some(range) if range.contains(elo) => (true, None),
                Some(_) => (false, Some("out_of_range")),
                None => (false, Some("stockfish_missing")),
            };
            levels.push(LevelInfo {
                key: elo.to_string(),
                label: format!("Bot rcord ({elo} Elo)"),
                engine: "stockfish",
                available,
                note,
            });
        }
        levels
    }
}

impl Connect4Bot {
    pub const ALL: [Self; 4] = [Self::Easy, Self::Medium, Self::Hard, Self::Master];

    pub const fn key(self) -> &'static str {
        match self {
            Self::Easy => "easy",
            Self::Medium => "medium",
            Self::Hard => "hard",
            Self::Master => "master",
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Easy => "Facile",
            Self::Medium => "Moyen",
            Self::Hard => "Difficile",
            Self::Master => "Maître",
        }
    }

    pub const fn budget(self) -> Duration {
        match self {
            Self::Easy => Duration::from_millis(100),
            Self::Medium => Duration::from_millis(300),
            Self::Hard => Duration::from_millis(800),
            Self::Master => Duration::from_millis(1_500),
        }
    }

    pub fn parse(level: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|bot| bot.key() == level)
    }

    pub fn levels() -> Vec<LevelInfo> {
        Self::ALL
            .into_iter()
            .map(|bot| LevelInfo {
                key: bot.key().to_string(),
                label: format!("Bot rcord ({})", bot.name()),
                engine: "house",
                available: true,
                note: None,
            })
            .collect()
    }
}

impl BotJob {
    pub fn key(&self) -> String {
        match self {
            Self::ChessMove { fen, .. } => format!("move:{fen}"),
            Self::ChessDraw { fen, .. } => format!("draw:{fen}"),
            Self::Connect4 { cells, seat, .. } => {
                let mut key = format!("drop:{seat}:");
                for column in cells.iter() {
                    for cell in column {
                        key.push(match cell {
                            Some(0) => 'a',
                            Some(_) => 'b',
                            None => '.',
                        });
                    }
                }
                key
            }
            Self::Poker { view, .. } => view.key(),
        }
    }

    pub const fn budget(&self) -> Duration {
        match self {
            Self::ChessMove { budget, .. } | Self::Connect4 { budget, .. } => *budget,
            Self::ChessDraw { .. } => DRAW_SEARCH,
            Self::Poker { .. } => PAUSE_MAX,
        }
    }

    pub const fn pause_cap(&self) -> Duration {
        match self {
            Self::ChessMove { budget, .. } => *budget,
            Self::ChessDraw { .. } | Self::Connect4 { .. } | Self::Poker { .. } => PAUSE_MAX,
        }
    }

    pub fn pause(&self, seed: u64) -> Duration {
        match self {
            Self::Poker { delay, .. } => poker_pause(seed) + *delay,
            _ => natural_pause(seed, self.pause_cap()),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BotRequest {
    pub token: u64,
    pub seed: u64,
    pub job: BotJob,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BotAnswer {
    Move(String),
    Column(usize),
    Draw(bool),
    Poker(Move),
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct LevelInfo {
    pub key: String,
    pub label: String,
    pub engine: &'static str,
    pub available: bool,
    pub note: Option<&'static str>,
}

pub struct Limits<'a> {
    pub nodes: u64,
    pub deadline: Option<Instant>,
    pub cancel: &'a AtomicBool,
}

impl Limits<'_> {
    pub fn exhausted(&self, spent: u64) -> bool {
        if spent >= self.nodes {
            return true;
        }
        if !spent.is_multiple_of(1024) {
            return false;
        }
        self.cancel.load(Ordering::Relaxed)
            || self
                .deadline
                .is_some_and(|deadline| Instant::now() >= deadline)
    }
}

struct CancelOnDrop(Arc<AtomicBool>);

impl Drop for CancelOnDrop {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

struct Thinking<'a> {
    busy: &'a AtomicUsize,
    idle: &'a Notify,
}

impl<'a> Thinking<'a> {
    fn start(busy: &'a AtomicUsize, idle: &'a Notify) -> Self {
        busy.fetch_add(1, Ordering::AcqRel);
        Self { busy, idle }
    }
}

impl Drop for Thinking<'_> {
    fn drop(&mut self) {
        if self.busy.fetch_sub(1, Ordering::AcqRel) == 1 {
            self.idle.notify_waiters();
        }
    }
}

pub struct BotService {
    stockfish: Option<stockfish::Stockfish>,
    cpu: Arc<Semaphore>,
    busy: AtomicUsize,
    idle: Notify,
}

impl Default for BotService {
    fn default() -> Self {
        Self::house_only()
    }
}

impl BotService {
    pub fn house_only() -> Self {
        Self {
            stockfish: None,
            cpu: Arc::new(Semaphore::new(CPU_SLOTS)),
            busy: AtomicUsize::new(0),
            idle: Notify::new(),
        }
    }

    pub fn with_stockfish(stockfish: stockfish::Stockfish) -> Self {
        Self {
            stockfish: Some(stockfish),
            ..Self::house_only()
        }
    }

    pub fn thinking(&self) -> usize {
        self.busy.load(Ordering::Acquire)
    }

    pub async fn bots_idle(&self, patience: Duration) -> bool {
        let deadline = tokio::time::Instant::now() + patience;
        loop {
            let notified = self.idle.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            if self.thinking() == 0 {
                return true;
            }
            if tokio::time::timeout_at(deadline, notified).await.is_err() {
                return false;
            }
        }
    }

    pub async fn detect() -> Self {
        let Some(command) = stockfish::Stockfish::locate() else {
            info!("no stockfish binary found: chess bots stop at 800 Elo (house engine)");
            return Self::house_only();
        };
        let shown = command.program().display().to_string();
        match stockfish::Stockfish::probe(command).await {
            Ok(found) => {
                match found.range() {
                    Some(range) => {
                        info!(path = %shown, min = range.min, max = range.max, "stockfish answers: chess bots from 1350 Elo and game reviews use it");
                    }
                    None => {
                        warn!(path = %shown, "this chess engine has no UCI_LimitStrength or UCI_Elo option: stockfish levels stay disabled, game reviews still use it");
                    }
                }
                Self::with_stockfish(found)
            }
            Err(error) => {
                warn!(path = %shown, ?error, "stockfish did not answer the UCI handshake: stockfish levels stay disabled");
                Self::house_only()
            }
        }
    }

    pub fn engines(&self) -> Engines {
        Engines {
            stockfish: self
                .stockfish
                .as_ref()
                .and_then(stockfish::Stockfish::range),
        }
    }

    pub fn stockfish(&self) -> Option<&stockfish::Stockfish> {
        self.stockfish.as_ref()
    }

    async fn blocking<T, F>(&self, work: F) -> Option<T>
    where
        T: Send + 'static,
        F: FnOnce() -> T + Send + 'static,
    {
        let permit = Arc::clone(&self.cpu).acquire_owned().await.ok()?;
        tokio::task::spawn_blocking(move || {
            let held = permit;
            let answer = work();
            drop(held);
            answer
        })
        .await
        .ok()
    }
}

pub fn natural_pause(seed: u64, budget: Duration) -> Duration {
    let wanted = PAUSE_MIN + Duration::from_millis(seed % (PAUSE_SPREAD_MS + 1));
    wanted.min(budget)
}

pub fn poker_pause(seed: u64) -> Duration {
    POKER_PAUSE_MIN + Duration::from_millis(seed % (POKER_PAUSE_SPREAD_MS + 1))
}

pub fn movetime(budget: Duration) -> u64 {
    let millis = u64::try_from(budget.as_millis()).unwrap_or(u64::MAX);
    millis.clamp(stockfish::MOVETIME_MIN_MS, stockfish::MOVETIME_MAX_MS)
}

fn legal_uci(fen: &str, uci: &str) -> Option<String> {
    let position = Position::from_fen(fen).ok()?;
    let parsed = Uci::parse(uci)?;
    position.find(parsed).map(|mv| mv.uci())
}

fn bot_view(score: Option<stockfish::Score>, fen: &str, color: Color) -> Option<i32> {
    let mover = Position::from_fen(fen).ok()?.turn();
    let mover_view = match score? {
        stockfish::Score::Cp(value) => value,
        stockfish::Score::Mate(plies) if plies > 0 => house_chess::MATE,
        stockfish::Score::Mate(_) => -house_chess::MATE,
    };
    Some(if mover == color {
        mover_view
    } else {
        -mover_view
    })
}

async fn compute(
    service: &BotService,
    job: BotJob,
    seed: u64,
    cancel: Arc<AtomicBool>,
) -> BotAnswer {
    let _thinking = Thinking::start(&service.busy, &service.idle);
    match job {
        BotJob::ChessMove {
            fen,
            bot: ChessBot::House(elo),
            budget,
        } => {
            let deadline = Instant::now() + budget.max(Duration::from_millis(50));
            let flag = Arc::clone(&cancel);
            service
                .blocking(move || {
                    let limits = Limits {
                        nodes: HOUSE_NODES,
                        deadline: Some(deadline),
                        cancel: &flag,
                    };
                    house_chess::choose_fen(&fen, elo, seed, &limits)
                })
                .await
                .flatten()
                .map_or(BotAnswer::Failed, BotAnswer::Move)
        }
        BotJob::ChessMove {
            fen,
            bot: ChessBot::Stockfish(elo),
            budget,
        } => {
            let Some(engine) = service.stockfish() else {
                return BotAnswer::Failed;
            };
            match engine.best_move(&fen, Some(elo), movetime(budget)).await {
                Ok(search) => {
                    legal_uci(&fen, &search.best).map_or(BotAnswer::Failed, BotAnswer::Move)
                }
                Err(error) => {
                    warn!(?error, "stockfish did not give a move");
                    BotAnswer::Failed
                }
            }
        }
        BotJob::ChessDraw { fen, bot, color } => {
            let score = match bot {
                ChessBot::House(_) => {
                    let flag = Arc::clone(&cancel);
                    service
                        .blocking(move || {
                            let limits = Limits {
                                nodes: HOUSE_NODES,
                                deadline: Some(Instant::now() + DRAW_SEARCH),
                                cancel: &flag,
                            };
                            house_chess::assess_fen(&fen, color, &limits)
                        })
                        .await
                        .flatten()
                }
                ChessBot::Stockfish(elo) => match service.stockfish() {
                    Some(engine) => engine
                        .best_move(&fen, Some(elo), movetime(DRAW_SEARCH))
                        .await
                        .ok()
                        .and_then(|search| bot_view(search.score, &fen, color)),
                    None => None,
                },
            };
            BotAnswer::Draw(score.is_some_and(|score| score <= DRAW_ACCEPT_CP))
        }
        BotJob::Connect4 {
            cells,
            seat,
            bot,
            budget,
        } => {
            let deadline = Instant::now() + budget.max(Duration::from_millis(50));
            let flag = Arc::clone(&cancel);
            service
                .blocking(move || {
                    let limits = Limits {
                        nodes: connect4_ai::NODES_MAX,
                        deadline: Some(deadline),
                        cancel: &flag,
                    };
                    connect4_ai::choose(&cells, seat, bot, seed, &limits)
                })
                .await
                .flatten()
                .map_or(BotAnswer::Failed, BotAnswer::Column)
        }
        BotJob::Poker { view, level, .. } => service
            .blocking(move || poker_ai::decide(&view, level, seed))
            .await
            .map_or(BotAnswer::Failed, BotAnswer::Poker),
    }
}

pub async fn think(state: AppState, session_id: Snowflake, request: BotRequest) {
    let cancel = Arc::new(AtomicBool::new(false));
    let guard = CancelOnDrop(Arc::clone(&cancel));
    let started = Instant::now();
    let pause = request.job.pause(request.seed);
    let answer = compute(&state.engines, request.job, request.seed, cancel).await;
    let elapsed = started.elapsed();
    if elapsed < pause {
        tokio::time::sleep(pause - elapsed).await;
    }
    let effects = state
        .activities
        .bot_answer(session_id, request.token, answer, Instant::now());
    crate::gateway::activities::publish(&state, effects);
    drop(guard);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_poker_bot_waits_between_350_and_900_ms_plus_the_deal() {
        let mut seen = std::collections::HashSet::new();
        for seed in 0..2_000 {
            let pause = poker_pause(seed);
            assert!(pause >= Duration::from_millis(350) && pause <= Duration::from_millis(900));
            seen.insert(pause.as_millis());
        }
        assert_eq!(seen.len(), 551);
        let job = BotJob::ChessDraw {
            fen: String::new(),
            bot: ChessBot::House(400),
            color: Color::White,
        };
        assert_eq!(job.pause(7), natural_pause(7, PAUSE_MAX));
    }

    #[test]
    fn the_natural_pause_stays_between_a_quarter_and_half_a_second_within_the_budget() {
        for seed in 0..600 {
            let pause = natural_pause(seed, Duration::from_secs(5));
            assert!(pause >= Duration::from_millis(250) && pause <= Duration::from_millis(500));
        }
        assert_eq!(
            natural_pause(400, Duration::from_millis(80)),
            Duration::from_millis(80)
        );
    }

    #[test]
    fn the_movetime_follows_the_clock_inside_the_raspberry_pi_bounds() {
        assert_eq!(movetime(Duration::from_millis(10)), 50);
        assert_eq!(movetime(Duration::from_millis(320)), 320);
        assert_eq!(movetime(Duration::from_secs(30)), 500);
    }

    #[test]
    fn a_bestmove_is_only_kept_when_the_authoritative_generator_finds_it() {
        let start = Position::start().fen();
        assert_eq!(legal_uci(&start, "e2e4").as_deref(), Some("e2e4"));
        assert_eq!(legal_uci(&start, "e2e5"), None);
        assert_eq!(legal_uci(&start, "zz"), None);
        assert_eq!(legal_uci("not a fen", "e2e4"), None);
    }

    #[test]
    fn an_engine_score_is_read_from_the_side_of_the_bot() {
        let white_to_move = Position::start().fen();
        assert_eq!(
            bot_view(
                Some(stockfish::Score::Cp(-200)),
                &white_to_move,
                Color::White
            ),
            Some(-200)
        );
        assert_eq!(
            bot_view(
                Some(stockfish::Score::Cp(-200)),
                &white_to_move,
                Color::Black
            ),
            Some(200)
        );
        assert_eq!(
            bot_view(
                Some(stockfish::Score::Mate(-2)),
                &white_to_move,
                Color::White
            ),
            Some(-house_chess::MATE)
        );
        assert_eq!(bot_view(None, &white_to_move, Color::White), None);
    }

    #[tokio::test]
    async fn a_review_waits_while_a_bot_thinks_and_resumes_when_it_is_done() {
        let service = Arc::new(BotService::house_only());
        assert!(service.bots_idle(Duration::from_millis(10)).await);
        let thinking = Thinking::start(&service.busy, &service.idle);
        assert_eq!(service.thinking(), 1);
        assert!(!service.bots_idle(Duration::from_millis(30)).await);
        let waiter = {
            let service = Arc::clone(&service);
            tokio::spawn(async move { service.bots_idle(Duration::from_secs(5)).await })
        };
        tokio::time::sleep(Duration::from_millis(20)).await;
        drop(thinking);
        assert!(waiter.await.expect("waiter"));
        assert_eq!(service.thinking(), 0);
        let answer = compute(
            &service,
            BotJob::Connect4 {
                cells: Box::default(),
                seat: 0,
                bot: Connect4Bot::Easy,
                budget: Duration::from_millis(50),
            },
            3,
            Arc::new(AtomicBool::new(false)),
        )
        .await;
        assert!(matches!(answer, BotAnswer::Column(_)));
        assert_eq!(service.thinking(), 0);
    }

    #[test]
    fn spent_budgets_stop_a_search() {
        let cancel = AtomicBool::new(false);
        let limits = Limits {
            nodes: 10,
            deadline: None,
            cancel: &cancel,
        };
        assert!(!limits.exhausted(3));
        assert!(limits.exhausted(10));
        let late = Limits {
            nodes: u64::MAX,
            deadline: Some(Instant::now()),
            cancel: &cancel,
        };
        assert!(late.exhausted(1024));
        cancel.store(true, Ordering::Relaxed);
        let cancelled = Limits {
            nodes: u64::MAX,
            deadline: None,
            cancel: &cancel,
        };
        assert!(cancelled.exhausted(2048));
    }
}
