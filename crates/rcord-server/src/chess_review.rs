use crate::activities::games::bots::stockfish::{Analyst, PvLine, Score, Stockfish};
use crate::activities::games::chess::board::{Position, Uci};
use crate::activities::games::chess::review::game::ReviewGame;
use crate::activities::games::chess::review::model::Eval;
use crate::activities::games::chess::review::{
    analysed_plies, build, EngineInfo, EngineLine, PositionReview,
};
use crate::error::{AppError, AppResult};
use crate::gateway::dispatcher::GatewayEvent;
use crate::state::AppState;
use rcord_db::repos::activity_results;
use rcord_db::repos::chess_reviews::{self, Finished, Queued};
use rcord_proto::chess_review::{
    ChessReport, ChessReviewProfile, ChessReviewProgress, ChessReviewStatus, ReviewEval,
    CHESS_REVIEW_ALGORITHM, CHESS_REVIEW_ENGINE_FAILED, CHESS_REVIEW_ENGINE_MISSING,
    CHESS_REVIEW_ENGINE_MISSING_CODE, CHESS_REVIEW_INTERRUPTED, CHESS_REVIEW_LINES,
    CHESS_REVIEW_PERSONAL_FULL, CHESS_REVIEW_PERSONAL_FULL_CODE, CHESS_REVIEW_QUEUE_FULL,
    CHESS_REVIEW_QUEUE_FULL_CODE, CHESS_REVIEW_UPDATE,
};
use rcord_proto::ids::{Snowflake, UserId};
use rcord_proto::ProtoError;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::{watch, Notify, Semaphore};
use tracing::{info, warn};

pub const CONCURRENCY_VAR: &str = "RCORD_CHESS_REVIEW_CONCURRENCY";
pub const DEPTH_VAR: &str = "RCORD_CHESS_REVIEW_DEPTH";
pub const MOVETIME_VAR: &str = "RCORD_CHESS_REVIEW_MOVETIME_MS";
pub const DEFAULT_CONCURRENCY: usize = 1;
pub const CONCURRENCY_MAX: usize = 4;
pub const DEFAULT_DEPTH: u32 = 14;
pub const DEPTH_MIN: u32 = 4;
pub const DEPTH_MAX: u32 = 24;
pub const DEFAULT_MOVETIME_MS: u64 = 120;
pub const MOVETIME_MIN_MS: u64 = 20;
pub const MOVETIME_MAX_MS: u64 = 2_000;
pub const DEEP_EXTRA_DEPTH: u32 = 6;
pub const DEEP_TIME_FACTOR: u64 = 4;
pub const QUEUE_MAX: usize = 16;
pub const PERSONAL_MAX: usize = 4;
pub const PGN_STORED_MAX: usize = 65_536;
pub const REPORT_STORED_MAX: usize = 1_048_576;
pub const BOT_PATIENCE: Duration = Duration::from_secs(5);
pub const PROGRESS_PACE: Duration = Duration::from_millis(250);
pub const STOP_GRACE: Duration = Duration::from_secs(3);
pub const ENGINE_ATTEMPTS: usize = 2;
pub const ENGINE_LABEL: &str = "Stockfish";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReviewSettings {
    pub concurrency: usize,
    pub depth: u32,
    pub movetime_ms: u64,
}

impl Default for ReviewSettings {
    fn default() -> Self {
        Self {
            concurrency: DEFAULT_CONCURRENCY,
            depth: DEFAULT_DEPTH,
            movetime_ms: DEFAULT_MOVETIME_MS,
        }
    }
}

fn bounded<T>(name: &str, raw: &str, fallback: T, min: T, max: T) -> anyhow::Result<T>
where
    T: std::str::FromStr + PartialOrd + std::fmt::Display + Copy,
{
    let raw = raw.trim();
    if raw.is_empty() {
        return Ok(fallback);
    }
    let value = raw
        .parse::<T>()
        .map_err(|_| anyhow::anyhow!("{name} must be a whole number"))?;
    anyhow::ensure!(
        value >= min && value <= max,
        "{name} must be between {min} and {max}"
    );
    Ok(value)
}

impl ReviewSettings {
    pub fn parse(concurrency: &str, depth: &str, movetime_ms: &str) -> anyhow::Result<Self> {
        Ok(Self {
            concurrency: bounded(
                CONCURRENCY_VAR,
                concurrency,
                DEFAULT_CONCURRENCY,
                1,
                CONCURRENCY_MAX,
            )?,
            depth: bounded(DEPTH_VAR, depth, DEFAULT_DEPTH, DEPTH_MIN, DEPTH_MAX)?,
            movetime_ms: bounded(
                MOVETIME_VAR,
                movetime_ms,
                DEFAULT_MOVETIME_MS,
                MOVETIME_MIN_MS,
                MOVETIME_MAX_MS,
            )?,
        })
    }

    pub fn from_env() -> anyhow::Result<Self> {
        let read = |name: &str| std::env::var(name).unwrap_or_default();
        Self::parse(
            &read(CONCURRENCY_VAR),
            &read(DEPTH_VAR),
            &read(MOVETIME_VAR),
        )
    }

    pub fn budget(&self, profile: ChessReviewProfile) -> (u32, u64) {
        match profile {
            ChessReviewProfile::Quick => (self.depth, self.movetime_ms),
            ChessReviewProfile::Deep => (
                (self.depth + DEEP_EXTRA_DEPTH).min(DEPTH_MAX),
                (self.movetime_ms * DEEP_TIME_FACTOR).min(MOVETIME_MAX_MS),
            ),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredLine {
    pub eval: ReviewEval,
    pub pv: Vec<String>,
}

struct Job {
    progress: ChessReviewProgress,
    watchers: HashSet<UserId>,
    published: Option<Instant>,
    owner: UserId,
    cancel: watch::Sender<bool>,
    stored: bool,
}

struct Halting {
    stopping: watch::Receiver<bool>,
    cancelled: watch::Receiver<bool>,
}

impl Halting {
    fn now(&self) -> bool {
        *self.stopping.borrow() || *self.cancelled.borrow()
    }

    async fn signalled(&mut self) {
        tokio::select! {
            _ = self.stopping.wait_for(|stop| *stop) => {}
            _ = self.cancelled.wait_for(|cancel| *cancel) => {}
        }
    }
}

struct Alive<'a>(&'a ReviewService);

impl Drop for Alive<'_> {
    fn drop(&mut self) {
        if self.0.alive.fetch_sub(1, Ordering::AcqRel) == 1 {
            self.0.drained.notify_waiters();
        }
    }
}

pub struct ReviewService {
    settings: ReviewSettings,
    slots: Arc<Semaphore>,
    jobs: Mutex<HashMap<Snowflake, Job>>,
    stopping: watch::Sender<bool>,
    alive: AtomicUsize,
    drained: Notify,
}

impl Default for ReviewService {
    fn default() -> Self {
        Self::new(ReviewSettings::default())
    }
}

enum Halt {
    Stopped,
    Engine,
}

fn now_secs() -> i64 {
    i64::try_from(AppState::now_secs()).unwrap_or(i64::MAX)
}

fn queue_full() -> AppError {
    AppError::Proto(ProtoError::new(
        CHESS_REVIEW_QUEUE_FULL_CODE,
        CHESS_REVIEW_QUEUE_FULL,
    ))
}

fn personal_full() -> AppError {
    AppError::Proto(ProtoError::new(
        CHESS_REVIEW_PERSONAL_FULL_CODE,
        CHESS_REVIEW_PERSONAL_FULL,
    ))
}

impl ReviewService {
    pub fn new(settings: ReviewSettings) -> Self {
        Self {
            settings,
            slots: Arc::new(Semaphore::new(settings.concurrency.max(1))),
            jobs: Mutex::new(HashMap::new()),
            stopping: watch::channel(false).0,
            alive: AtomicUsize::new(0),
            drained: Notify::new(),
        }
    }

    pub fn settings(&self) -> ReviewSettings {
        self.settings
    }

    fn jobs(&self) -> std::sync::MutexGuard<'_, HashMap<Snowflake, Job>> {
        self.jobs
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    pub fn pending(&self) -> usize {
        self.jobs().len()
    }

    pub fn stopping(&self) -> bool {
        *self.stopping.borrow()
    }

    pub fn watch(&self, result_id: Snowflake, user_id: UserId) -> Option<ChessReviewProgress> {
        let mut jobs = self.jobs();
        let job = jobs.get_mut(&result_id)?;
        job.watchers.insert(user_id);
        Some(job.progress.clone())
    }

    fn unwatch(&self, result_id: Snowflake, user_id: UserId) {
        if let Some(job) = self.jobs().get_mut(&result_id) {
            job.watchers.remove(&user_id);
        }
    }

    fn mark_stored(&self, result_id: Snowflake) {
        if let Some(job) = self.jobs().get_mut(&result_id) {
            job.stored = true;
        }
    }

    fn halting(&self, result_id: Snowflake) -> Option<Halting> {
        let cancelled = self.jobs().get(&result_id)?.cancel.subscribe();
        Some(Halting {
            stopping: self.stopping.subscribe(),
            cancelled,
        })
    }

    fn stored_jobs(&self) -> Vec<Snowflake> {
        self.jobs()
            .iter()
            .filter(|(_, job)| job.stored)
            .map(|(result_id, _)| *result_id)
            .collect()
    }

    fn cancel(&self, result_id: Snowflake) {
        if let Some(job) = self.jobs().get(&result_id) {
            job.cancel.send_replace(true);
        }
    }

    fn enter(&self) -> Alive<'_> {
        self.alive.fetch_add(1, Ordering::AcqRel);
        Alive(self)
    }

    fn advance(
        &self,
        result_id: Snowflake,
        change: impl FnOnce(&mut ChessReviewProgress),
        force: bool,
    ) -> Option<(ChessReviewProgress, Vec<UserId>)> {
        let mut jobs = self.jobs();
        let job = jobs.get_mut(&result_id)?;
        change(&mut job.progress);
        job.progress.updated_at = now_secs();
        let due = job.published.is_none_or(|at| at.elapsed() >= PROGRESS_PACE);
        if !force && !due {
            return None;
        }
        job.published = Some(Instant::now());
        Some((job.progress.clone(), job.watchers.iter().copied().collect()))
    }

    fn close(
        &self,
        result_id: Snowflake,
        change: impl FnOnce(&mut ChessReviewProgress),
    ) -> Option<(ChessReviewProgress, Vec<UserId>)> {
        let mut job = self.jobs().remove(&result_id)?;
        change(&mut job.progress);
        job.progress.updated_at = now_secs();
        Some((job.progress, job.watchers.into_iter().collect()))
    }

    pub async fn stop(&self, state: &AppState) {
        self.stopping.send_replace(true);
        let deadline = tokio::time::Instant::now() + STOP_GRACE;
        loop {
            let drained = self.drained.notified();
            tokio::pin!(drained);
            drained.as_mut().enable();
            if self.alive.load(Ordering::Acquire) == 0 {
                break;
            }
            if tokio::time::timeout_at(deadline, drained).await.is_err() {
                break;
            }
        }
        settle(state).await;
    }
}

pub async fn settle(state: &AppState) {
    match chess_reviews::settle_interrupted(&state.db.pool, CHESS_REVIEW_INTERRUPTED, now_secs())
        .await
    {
        Ok(0) => {}
        Ok(settled) => info!(settled, "chess reviews left pending are marked interrupted"),
        Err(error) => warn!(%error, "pending chess reviews could not be marked interrupted"),
    }
}

pub async fn forget_erased(state: &AppState) {
    for result_id in state.reviews.stored_jobs() {
        match chess_reviews::stored(&state.db.pool, result_id).await {
            Ok(Some(_)) => {}
            Ok(None) => state.reviews.cancel(result_id),
            Err(error) => warn!(%error, %result_id, "an erased chess review could not be checked"),
        }
    }
}

async fn publish(state: &AppState, update: Option<(ChessReviewProgress, Vec<UserId>)>) {
    let Some((progress, watchers)) = update else {
        return;
    };
    let Ok(data) = serde_json::to_value(&progress) else {
        return;
    };
    let result = match activity_results::get(&state.db.pool, progress.result_id).await {
        Ok(result) => result,
        Err(error) => {
            warn!(%error, result_id = %progress.result_id, "a reviewed game could not be read back");
            None
        }
    };
    for user_id in watchers {
        let allowed = match &result {
            Some(result) => crate::api::chess_review::may_follow(state, result, user_id).await,
            None => false,
        };
        if !allowed {
            state.reviews.unwatch(progress.result_id, user_id);
            continue;
        }
        let _ = state.events.send(GatewayEvent::user(
            user_id,
            CHESS_REVIEW_UPDATE,
            data.clone(),
        ));
    }
}

fn target_of(total: usize) -> u32 {
    u32::try_from(analysed_plies(total)).unwrap_or(u32::MAX)
}

pub fn progress_of(stored: chess_reviews::Stored) -> ChessReviewProgress {
    let mut progress = stored.progress;
    progress.total_plies = target_of(usize::try_from(progress.total_plies).unwrap_or(usize::MAX));
    progress
}

async fn kept_report(
    state: &AppState,
    stored: &chess_reviews::Stored,
    depth: u32,
    engine: bool,
) -> AppResult<Option<ChessReviewProgress>> {
    let current = &stored.progress;
    if current.status != ChessReviewStatus::Failed
        || !stored.has_report
        || current.algorithm != CHESS_REVIEW_ALGORITHM
    {
        return Ok(None);
    }
    let Some(report) = chess_reviews::report(&state.db.pool, current.result_id).await? else {
        return Ok(None);
    };
    let Ok(report) = serde_json::from_str::<ChessReport>(&report) else {
        return Ok(None);
    };
    let analysed = report.engine.is_some();
    let kept_depth = report.depth.unwrap_or_default();
    let usable = if analysed {
        kept_depth >= depth
    } else {
        !engine
    };
    if !usable {
        return Ok(None);
    }
    let (deep_depth, _) = state.reviews.settings.budget(ChessReviewProfile::Deep);
    let restored = chess_reviews::Restored {
        result_id: current.result_id,
        status: if analysed {
            ChessReviewStatus::Ready
        } else {
            ChessReviewStatus::EngineUnavailable
        },
        profile: if analysed && kept_depth >= deep_depth {
            ChessReviewProfile::Deep
        } else {
            ChessReviewProfile::Quick
        },
        depth: kept_depth,
        analyzed_plies: report.analyzed_plies,
        now: now_secs(),
    };
    if !chess_reviews::restore(&state.db.pool, &restored).await? {
        return Ok(None);
    }
    Ok(chess_reviews::stored(&state.db.pool, current.result_id)
        .await?
        .map(progress_of))
}

fn engine_missing() -> AppError {
    AppError::Proto(ProtoError::new(
        CHESS_REVIEW_ENGINE_MISSING_CODE,
        CHESS_REVIEW_ENGINE_MISSING,
    ))
}

pub async fn request(
    state: &AppState,
    result_id: Snowflake,
    game: ReviewGame,
    profile: ChessReviewProfile,
    user_id: UserId,
    seats: &[(UserId, String)],
) -> AppResult<Option<ChessReviewProgress>> {
    let service = Arc::clone(&state.reviews);
    if let Some(progress) = service.watch(result_id, user_id) {
        return Ok(Some(progress));
    }
    if service.stopping() {
        return Err(AppError::Unavailable);
    }
    let engine = state.engines.stockfish();
    let (depth, movetime_ms) = match engine {
        Some(_) => service.settings.budget(profile),
        None => (0, 0),
    };
    if let Some(stored) = chess_reviews::stored(&state.db.pool, result_id).await? {
        let current = &stored.progress;
        let reusable = stored.has_report
            && current.algorithm == CHESS_REVIEW_ALGORITHM
            && match current.status {
                ChessReviewStatus::Ready => current.depth >= depth,
                ChessReviewStatus::EngineUnavailable => {
                    engine.is_none() && profile == ChessReviewProfile::Quick
                }
                ChessReviewStatus::Queued
                | ChessReviewStatus::Running
                | ChessReviewStatus::Failed => false,
            };
        if reusable {
            return Ok(Some(progress_of(stored)));
        }
        if profile == ChessReviewProfile::Quick {
            if let Some(progress) = kept_report(state, &stored, depth, engine.is_some()).await? {
                return Ok(Some(progress));
            }
        }
    }
    if engine.is_none() && profile == ChessReviewProfile::Deep {
        return Err(engine_missing());
    }
    let total = game.plies();
    let progress = ChessReviewProgress {
        result_id,
        status: ChessReviewStatus::Queued,
        profile,
        depth,
        analyzed_plies: 0,
        total_plies: target_of(total),
        algorithm: CHESS_REVIEW_ALGORITHM,
        error: None,
        updated_at: now_secs(),
    };
    {
        let mut jobs = service.jobs();
        if let Some(job) = jobs.get_mut(&result_id) {
            job.watchers.insert(user_id);
            return Ok(Some(job.progress.clone()));
        }
        if jobs.values().filter(|job| job.owner == user_id).count() >= PERSONAL_MAX {
            return Err(personal_full());
        }
        if jobs.len() >= QUEUE_MAX {
            return Err(queue_full());
        }
        jobs.insert(
            result_id,
            Job {
                progress: progress.clone(),
                watchers: HashSet::from([user_id]),
                published: None,
                owner: user_id,
                cancel: watch::channel(false).0,
                stored: false,
            },
        );
    }
    let pgn = game.stored_pgn(PGN_STORED_MAX);
    let seats: Vec<(UserId, &str)> = seats
        .iter()
        .map(|(seat, name)| (*seat, name.as_str()))
        .collect();
    let queued = chess_reviews::queue(
        &state.db.pool,
        &Queued {
            result_id,
            algorithm: CHESS_REVIEW_ALGORITHM,
            profile,
            depth,
            movetime_ms,
            pgn: &pgn,
            total_plies: u32::try_from(total).unwrap_or(u32::MAX),
            now: progress.updated_at,
        },
        &seats,
    )
    .await;
    match queued {
        Ok(true) => {}
        Ok(false) => {
            service.jobs().remove(&result_id);
            return Ok(None);
        }
        Err(error) => {
            service.jobs().remove(&result_id);
            return Err(error.into());
        }
    }
    service.mark_stored(result_id);
    tokio::spawn(run(state.clone(), result_id, game, depth, movetime_ms));
    Ok(Some(progress))
}

fn convert(position: &Position, lines: &[PvLine]) -> Option<PositionReview> {
    let mover = position.turn();
    let mut found: Vec<EngineLine> = Vec::new();
    for line in lines.iter().take(CHESS_REVIEW_LINES) {
        let eval = match line.score {
            Score::Cp(cp) => Eval::from_mover(mover, Some(cp), None),
            Score::Mate(moves) => Eval::from_mover(mover, None, Some(moves)),
        }?;
        let mut current = position.clone();
        let mut moves = Vec::new();
        for uci in &line.moves {
            let Some(mv) = Uci::parse(uci).and_then(|parsed| current.find(parsed)) else {
                break;
            };
            moves.push(mv);
            current = current.after(mv);
        }
        let Some(first) = moves.first() else {
            continue;
        };
        if found.iter().any(|known| known.moves.first() == Some(first)) {
            continue;
        }
        found.push(EngineLine { eval, moves });
    }
    (!found.is_empty()).then_some(PositionReview { lines: found })
}

pub fn stored_lines(analysis: &[PositionReview]) -> Vec<Vec<StoredLine>> {
    analysis
        .iter()
        .map(|review| {
            review
                .lines
                .iter()
                .map(|line| StoredLine {
                    eval: line.eval.to_review(),
                    pv: line.moves.iter().map(|mv| mv.uci()).collect(),
                })
                .collect()
        })
        .collect()
}

async fn analyse_one(
    engine: &Stockfish,
    analyst: &mut Option<Analyst>,
    position: &Position,
    depth: u32,
    movetime_ms: u64,
    halting: &mut Halting,
) -> Result<PositionReview, Halt> {
    let fen = position.fen();
    for _ in 0..ENGINE_ATTEMPTS {
        if analyst.is_none() {
            *analyst = engine.analyst(CHESS_REVIEW_LINES).await.ok();
        }
        let outcome = match analyst.as_mut() {
            Some(running) => {
                tokio::select! {
                    outcome = running.analyse(&fen, depth, movetime_ms) => outcome.ok(),
                    () = halting.signalled() => return Err(Halt::Stopped),
                }
            }
            None => None,
        };
        if let Some(review) = outcome.and_then(|lines| convert(position, &lines)) {
            return Ok(review);
        }
        if let Some(broken) = analyst.take() {
            broken.close().await;
        }
    }
    Err(Halt::Engine)
}

async fn analyse_game(
    state: &AppState,
    engine: &Stockfish,
    game: &ReviewGame,
    result_id: Snowflake,
    depth: u32,
    movetime_ms: u64,
    halting: &mut Halting,
) -> Result<Vec<PositionReview>, Halt> {
    let target = analysed_plies(game.plies());
    let mut analyst: Option<Analyst> = None;
    let mut reviews = Vec::with_capacity(target + 1);
    for (index, position) in game.positions.iter().enumerate().take(target + 1) {
        if halting.now() {
            if let Some(running) = analyst.take() {
                running.close().await;
            }
            return Err(Halt::Stopped);
        }
        let review = match PositionReview::terminal(position) {
            Some(terminal) => terminal,
            None => {
                state.engines.bots_idle(BOT_PATIENCE).await;
                match analyse_one(engine, &mut analyst, position, depth, movetime_ms, halting).await
                {
                    Ok(review) => review,
                    Err(halt) => {
                        if let Some(running) = analyst.take() {
                            running.close().await;
                        }
                        return Err(halt);
                    }
                }
            }
        };
        reviews.push(review);
        let analyzed = u32::try_from(index).unwrap_or(u32::MAX);
        publish(
            state,
            state.reviews.advance(
                result_id,
                |progress| progress.analyzed_plies = analyzed,
                false,
            ),
        )
        .await;
    }
    if let Some(running) = analyst.take() {
        running.close().await;
    }
    Ok(reviews)
}

async fn abandon(state: &AppState, result_id: Snowflake, error: &str) {
    if let Err(failure) = chess_reviews::fail(&state.db.pool, result_id, error, now_secs()).await {
        warn!(%failure, %result_id, "a chess review failure could not be recorded");
    }
    publish(
        state,
        state.reviews.close(result_id, |progress| {
            progress.status = ChessReviewStatus::Failed;
            progress.error = Some(error.to_string());
        }),
    )
    .await;
}

struct Built {
    report: ChessReport,
    report_json: String,
    evals_json: Option<String>,
}

fn fitted(mut report: ChessReport, cap: usize) -> Option<(ChessReport, String)> {
    let whole = serde_json::to_string(&report).ok()?;
    if whole.len() <= cap {
        return Some((report, whole));
    }
    let plies = std::mem::take(&mut report.plies);
    report.truncated = true;
    let frame = serde_json::to_string(&report).ok()?.len();
    let floor = usize::try_from(report.analyzed_plies)
        .unwrap_or(usize::MAX)
        .min(plies.len());
    let mut used = frame;
    let mut kept = 0;
    for (index, ply) in plies.iter().enumerate() {
        let size = serde_json::to_string(ply).ok()?.len() + usize::from(index > 0);
        if index >= floor && used + size > cap {
            break;
        }
        used += size;
        kept = index + 1;
    }
    report.plies = plies;
    report.plies.truncate(kept);
    let json = serde_json::to_string(&report).ok()?;
    (json.len() <= cap).then_some((report, json))
}

fn assemble(
    game: &ReviewGame,
    analysis: Option<&[PositionReview]>,
    info: Option<&EngineInfo>,
) -> Option<Built> {
    let (report, report_json) = fitted(
        build(game, analysis.unwrap_or(&[]), info),
        REPORT_STORED_MAX,
    )?;
    let evals_json = match analysis {
        Some(analysis) => Some(serde_json::to_string(&stored_lines(analysis)).ok()?),
        None => None,
    };
    Some(Built {
        report,
        report_json,
        evals_json,
    })
}

async fn run(
    state: AppState,
    result_id: Snowflake,
    game: ReviewGame,
    depth: u32,
    movetime_ms: u64,
) {
    let service = Arc::clone(&state.reviews);
    let _alive = service.enter();
    let Some(mut halting) = service.halting(result_id) else {
        return;
    };
    let permit = tokio::select! {
        permit = Arc::clone(&service.slots).acquire_owned() => permit.ok(),
        () = halting.signalled() => None,
    };
    let Some(_permit) = permit else {
        abandon(&state, result_id, CHESS_REVIEW_INTERRUPTED).await;
        return;
    };
    match chess_reviews::start(&state.db.pool, result_id, now_secs()).await {
        Ok(true) => {}
        Ok(false) => {
            abandon(&state, result_id, CHESS_REVIEW_INTERRUPTED).await;
            return;
        }
        Err(error) => warn!(%error, %result_id, "a chess review could not be marked running"),
    }
    publish(
        &state,
        service.advance(
            result_id,
            |progress| progress.status = ChessReviewStatus::Running,
            true,
        ),
    )
    .await;
    let engine = state.engines.stockfish();
    let analysis = match engine {
        Some(engine) => {
            match analyse_game(
                &state,
                engine,
                &game,
                result_id,
                depth,
                movetime_ms,
                &mut halting,
            )
            .await
            {
                Ok(analysis) => Some(analysis),
                Err(Halt::Stopped) => {
                    abandon(&state, result_id, CHESS_REVIEW_INTERRUPTED).await;
                    return;
                }
                Err(Halt::Engine) => {
                    warn!(%result_id, "the chess engine failed twice in a row during a review");
                    abandon(&state, result_id, CHESS_REVIEW_ENGINE_FAILED).await;
                    return;
                }
            }
        }
        None => None,
    };
    let info = engine.zip(analysis.as_ref()).map(|(engine, _)| EngineInfo {
        name: engine.name().unwrap_or(ENGINE_LABEL).to_string(),
        depth,
    });
    let built = tokio::task::spawn_blocking(move || {
        let built = assemble(&game, analysis.as_deref(), info.as_ref());
        (built, analysis.is_some())
    })
    .await;
    let Ok((Some(built), analysed)) = built else {
        abandon(&state, result_id, CHESS_REVIEW_ENGINE_FAILED).await;
        return;
    };
    let status = if analysed {
        ChessReviewStatus::Ready
    } else {
        ChessReviewStatus::EngineUnavailable
    };
    let report = &built.report;
    let opening = report.opening.as_ref();
    let finished = chess_reviews::finish(
        &state.db.pool,
        &Finished {
            result_id,
            status,
            engine: report.engine.as_deref(),
            eco: opening.map(|opening| opening.eco.as_str()),
            opening: opening.map(|opening| opening.name.as_str()),
            white_accuracy: report.white.accuracy,
            black_accuracy: report.black.accuracy,
            white_acpl: report.white.acpl,
            black_acpl: report.black.acpl,
            analyzed_plies: report.analyzed_plies,
            evals: built.evals_json.as_deref(),
            report: &built.report_json,
            now: now_secs(),
        },
    )
    .await;
    match finished {
        Ok(true) => {}
        Ok(false) => {
            abandon(&state, result_id, CHESS_REVIEW_INTERRUPTED).await;
            return;
        }
        Err(error) => {
            warn!(%error, %result_id, "a chess review could not be stored");
            abandon(&state, result_id, CHESS_REVIEW_ENGINE_FAILED).await;
            return;
        }
    }
    if status == ChessReviewStatus::Ready {
        match activity_results::get(&state.db.pool, result_id).await {
            Ok(Some(result)) => {
                crate::api::chess_exercises::remember(&state, &result, report, None).await;
            }
            Ok(None) => {}
            Err(error) => warn!(%error, %result_id, "the reviewed game could not be read back"),
        }
    }
    let analyzed = report.analyzed_plies;
    publish(
        &state,
        service.close(result_id, |progress| {
            progress.status = status;
            progress.analyzed_plies = analyzed;
        }),
    )
    .await;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_report_beyond_its_cap_keeps_its_first_plies_and_says_it_was_cut() {
        let shuffle = ["Nf3", "Nf6", "Ng1", "Ng8"];
        let sans: Vec<&str> = shuffle.iter().copied().cycle().take(300).collect();
        let summary = serde_json::json!({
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
                "clocks": sans.iter().map(|_| Some(290_000)).collect::<Vec<_>>(),
                "termination": "agreement",
                "winner": null,
            }
        });
        let names = ["alice".to_string(), "bob".to_string()];
        let game = ReviewGame::from_summary(&summary, &names).expect("replayed");
        let report = build(&game, &[], None);
        let whole = serde_json::to_string(&report).expect("json").len();
        let (kept, json) = fitted(report.clone(), whole).expect("fits");
        assert!(!kept.truncated && kept.plies.len() == 300 && json.len() == whole);
        let cap = whole / 3;
        let (cut, json) = fitted(report, cap).expect("cut");
        assert!(json.len() <= cap, "{} > {cap}", json.len());
        assert!(cut.truncated);
        assert_eq!(cut.total_plies, 300);
        assert!(
            cut.plies.len() > 50 && cut.plies.len() < 300,
            "{}",
            cut.plies.len()
        );
        assert_eq!(cut.plies[0].san, "Nf3");
        let reread: ChessReport = serde_json::from_str(&json).expect("stored report reads back");
        assert_eq!(reread.plies.len(), cut.plies.len());
    }

    #[test]
    fn settings_default_to_one_review_at_depth_fourteen_and_refuse_out_of_bounds_values() {
        let defaults = ReviewSettings::parse("", " ", "").expect("defaults");
        assert_eq!(defaults, ReviewSettings::default());
        assert_eq!(defaults.concurrency, 1);
        assert_eq!(defaults.budget(ChessReviewProfile::Quick), (14, 120));
        assert_eq!(defaults.budget(ChessReviewProfile::Deep), (20, 480));
        let tuned = ReviewSettings::parse("2", "22", "1500").expect("tuned");
        assert_eq!(
            tuned.budget(ChessReviewProfile::Deep),
            (DEPTH_MAX, MOVETIME_MAX_MS)
        );
        for (concurrency, depth, movetime) in [
            ("0", "", ""),
            ("5", "", ""),
            ("", "3", ""),
            ("", "25", ""),
            ("", "", "19"),
            ("", "", "2001"),
            ("deux", "", ""),
            ("", "-1", ""),
        ] {
            let refused =
                ReviewSettings::parse(concurrency, depth, movetime).expect_err("out of bounds");
            assert!(
                refused.to_string().contains("RCORD_CHESS_REVIEW_"),
                "{refused}"
            );
        }
    }

    #[test]
    fn engine_lines_are_turned_to_white_scores_and_checked_against_the_rules() {
        let position =
            Position::from_fen("r1bqkbnr/pppp1ppp/2n5/4p3/2B1P3/8/PPPP1PPP/RNBQK1NR w KQkq - 2 3")
                .expect("fen");
        let line = |rank: usize, score: Score, moves: &[&str]| PvLine {
            rank,
            depth: 12,
            score,
            moves: moves.iter().map(|uci| (*uci).to_string()).collect(),
        };
        let review = convert(
            &position,
            &[
                line(1, Score::Cp(40), &["g1f3", "g8f6", "e1e8"]),
                line(2, Score::Cp(35), &["g1f3"]),
                line(3, Score::Mate(-2), &["e1e3"]),
                line(4, Score::Cp(10), &["d2d3"]),
            ],
        )
        .expect("review");
        assert_eq!(review.lines.len(), 1);
        assert_eq!(review.lines[0].moves.len(), 2);
        assert_eq!(review.lines[0].eval, Eval::Cp(40));
        let black =
            Position::from_fen("rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1")
                .expect("fen");
        let review = convert(&black, &[line(1, Score::Mate(3), &["e7e5"])]).expect("review");
        assert_eq!(review.lines[0].eval, Eval::Mate(-3));
        assert!(convert(&black, &[line(1, Score::Cp(0), &["e2e4"])]).is_none());
        let stored = stored_lines(&[review]);
        assert_eq!(
            serde_json::to_string(&stored).expect("json"),
            r#"[[{"eval":{"mate":-3},"pv":["e7e5"]}]]"#
        );
    }

    #[tokio::test]
    async fn a_watcher_joins_a_running_job_and_progress_is_paced() {
        let service = ReviewService::default();
        let result_id = Snowflake::from_u64(7);
        service.jobs().insert(
            result_id,
            Job {
                progress: ChessReviewProgress {
                    result_id,
                    status: ChessReviewStatus::Queued,
                    profile: ChessReviewProfile::Quick,
                    depth: 14,
                    analyzed_plies: 0,
                    total_plies: 40,
                    algorithm: CHESS_REVIEW_ALGORITHM,
                    error: None,
                    updated_at: 0,
                },
                watchers: HashSet::from([UserId::from_u64(1)]),
                published: None,
                owner: UserId::from_u64(1),
                cancel: watch::channel(false).0,
                stored: true,
            },
        );
        let joined = service.watch(result_id, UserId::from_u64(2)).expect("job");
        assert_eq!(joined.status, ChessReviewStatus::Queued);
        assert!(service
            .watch(Snowflake::from_u64(8), UserId::from_u64(2))
            .is_none());
        let first = service
            .advance(result_id, |progress| progress.analyzed_plies = 1, false)
            .expect("first update goes out");
        assert_eq!(first.1.len(), 2);
        assert!(service
            .advance(result_id, |progress| progress.analyzed_plies = 2, false)
            .is_none());
        let forced = service
            .advance(
                result_id,
                |progress| progress.status = ChessReviewStatus::Running,
                true,
            )
            .expect("forced");
        assert_eq!(forced.0.analyzed_plies, 2);
        let closed = service
            .close(result_id, |progress| {
                progress.status = ChessReviewStatus::Ready
            })
            .expect("closed");
        assert_eq!(closed.0.status, ChessReviewStatus::Ready);
        assert_eq!(service.pending(), 0);
    }
}
