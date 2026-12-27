use crate::state::AppState;
use anyhow::Context;
use axum::extract::{Request, State};
use axum::middleware::Next;
use axum::response::Response;
use rcord_db::repos::voice_places;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tokio::sync::Mutex;
use tokio::time::MissedTickBehavior;
use tracing::warn;

const WAIT_LIMIT: Duration = Duration::from_secs(5);
const TICK: Duration = Duration::from_secs(1);
const TICKS_BEFORE_A_RETRY: u32 = 30;

#[derive(Default)]
pub struct PlaceBook {
    turn: Mutex<()>,
    read: AtomicBool,
}

pub async fn recall(state: &AppState) -> anyhow::Result<()> {
    let book = &state.places;
    if book.read.load(Ordering::Acquire) {
        return Ok(());
    }
    let reading = async {
        let _turn = book.turn.lock().await;
        if book.read.load(Ordering::Acquire) {
            return Ok(());
        }
        let stored = voice_places::all(&state.db.pool).await?;
        state.voice.recall_places(&stored);
        book.read.store(true, Ordering::Release);
        Ok(())
    };
    tokio::time::timeout(WAIT_LIMIT, reading)
        .await
        .context("the voice places took too long to read")?
}

async fn write(state: AppState) {
    let _turn = state.places.turn.lock().await;
    let changes = state.voice.take_place_changes();
    if changes.is_empty() {
        return;
    }
    if let Err(error) = voice_places::store(&state.db.pool, &changes).await {
        warn!(%error, count = changes.len(), "voice places could not be written");
        state.voice.places_missed(&changes);
    }
}

pub async fn keep(state: &AppState) {
    let Some(closes_a_return) = state.voice.places_wait() else {
        return;
    };
    let writing = tokio::spawn(write(state.clone()));
    if closes_a_return && tokio::time::timeout(WAIT_LIMIT, writing).await.is_err() {
        warn!("voice places are still being written: the answer does not wait for them");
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

pub async fn wind_down(state: &AppState) {
    state.voice.retry_places();
    if tokio::time::timeout(WAIT_LIMIT, write(state.clone()))
        .await
        .is_err()
    {
        warn!("the last voice places could not be written before the stop");
    }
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
                warn!(%error, "voice places cannot be read: nobody comes back on their own");
            }
            state.voice.retry_places();
        }
        state.voice.tear_the_late();
        keep(&state).await;
    }
}
