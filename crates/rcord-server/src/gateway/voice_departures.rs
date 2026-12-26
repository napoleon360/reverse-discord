use crate::state::AppState;
use anyhow::Context;
use axum::extract::{Request, State};
use axum::middleware::Next;
use axum::response::Response;
use rcord_db::repos::voice_departures;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use tokio::sync::Mutex;
use tokio::time::MissedTickBehavior;
use tracing::warn;

const KEPT_SECS: i64 = 300;
const WAIT_LIMIT: Duration = Duration::from_secs(5);
const TICK: Duration = Duration::from_secs(1);
const TICKS_BEFORE_A_RETRY: u32 = 30;

pub struct DepartureBook {
    opened_at: i64,
    turn: Mutex<()>,
    read: AtomicBool,
}

impl Default for DepartureBook {
    fn default() -> Self {
        Self {
            opened_at: i64::try_from(AppState::now_secs()).unwrap_or_default(),
            turn: Mutex::default(),
            read: AtomicBool::new(false),
        }
    }
}

pub async fn recall(state: &AppState) -> anyhow::Result<()> {
    let book = &state.departures;
    if book.read.load(Ordering::Acquire) {
        return Ok(());
    }
    let reading = async {
        let _turn = book.turn.lock().await;
        if book.read.load(Ordering::Acquire) {
            return Ok(());
        }
        let stored = voice_departures::all(&state.db.pool).await?;
        let since = book.opened_at - KEPT_SECS;
        state.voice.recall_departures(&stored, since);
        book.read.store(true, Ordering::Release);
        Ok(())
    };
    tokio::time::timeout(WAIT_LIMIT, reading)
        .await
        .context("the voice departures took too long to read")?
}

pub async fn keep(state: &AppState) {
    if state.voice.departures_to_write().is_empty() {
        return;
    }
    let state = state.clone();
    let writing = tokio::spawn(async move {
        let _turn = state.departures.turn.lock().await;
        let changes = state.voice.departures_to_write();
        if changes.is_empty() {
            return;
        }
        match voice_departures::store(&state.db.pool, &changes).await {
            Ok(()) => state.voice.departures_written(&changes),
            Err(error) => {
                warn!(%error, count = changes.len(), "voice departures could not be written");
                state.voice.departures_missed(&changes);
            }
        }
    });
    if tokio::time::timeout(WAIT_LIMIT, writing).await.is_err() {
        warn!("voice departures are still being written: the answer does not wait for them");
    }
}

pub async fn before_the_answer(
    State(state): State<AppState>,
    req: Request,
    next: Next,
) -> Response {
    let may_end_a_seat = !req.method().is_safe();
    let response = next.run(req).await;
    if may_end_a_seat {
        keep(&state).await;
    }
    response
}

pub async fn run(state: AppState) {
    let mut timer = tokio::time::interval(TICK);
    timer.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut ticks = 0;
    loop {
        timer.tick().await;
        let again = ticks % TICKS_BEFORE_A_RETRY == 0;
        ticks += 1;
        if again {
            if let Err(error) = recall(&state).await {
                warn!(%error, "voice departures cannot be read: nobody comes back on their own");
            }
            state.voice.retry_departures();
        }
        state.voice.expire_departures(Instant::now());
        keep(&state).await;
    }
}
