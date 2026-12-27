use super::guilds::require_member;
use super::messages::hydrate;
use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use axum::extract::{Path, Query, State};
use axum::routing::get;
use axum::{Json, Router};
use rcord_db::repos::search::{Narrowing, Paging};
use rcord_db::repos::{roles, search};
use rcord_proto::ids::{GuildId, UserId};
use rcord_proto::rest::Message;
use rcord_proto::social::{SearchHit, SearchQuery, SearchResults, SEARCH_MAX_LIMIT};
use std::collections::HashMap;
use std::future::Future;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

const QUERY_MAX_CHARS: usize = 256;
pub(super) const OFFSET_MAX: u32 = 5000;
pub(super) const SEARCH_LIMIT: u32 = 30;
pub(super) const SEARCH_WINDOW: Duration = Duration::from_secs(10);

pub const SEARCH_SLOTS: usize = 3;
const SEARCH_WAIT: Duration = Duration::from_secs(5);

pub struct SearchGate {
    shared: Arc<Semaphore>,
    people: Mutex<HashMap<UserId, Arc<Semaphore>>>,
}

pub struct SearchPass {
    _own: OwnedSemaphorePermit,
    _shared: OwnedSemaphorePermit,
}

impl Default for SearchGate {
    fn default() -> Self {
        Self {
            shared: Arc::new(Semaphore::new(SEARCH_SLOTS)),
            people: Mutex::default(),
        }
    }
}

impl SearchGate {
    fn own(&self, user: UserId) -> Arc<Semaphore> {
        let mut people = self.people.lock().unwrap_or_else(PoisonError::into_inner);
        people.retain(|_, turn| Arc::strong_count(turn) > 1);
        let turn = people
            .entry(user)
            .or_insert_with(|| Arc::new(Semaphore::new(1)));
        Arc::clone(turn)
    }

    pub async fn pass(&self, user: UserId) -> AppResult<SearchPass> {
        let turn = async {
            let own = self.own(user).acquire_owned().await.ok()?;
            let shared = Arc::clone(&self.shared).acquire_owned().await.ok()?;
            Some(SearchPass {
                _own: own,
                _shared: shared,
            })
        };
        tokio::time::timeout(SEARCH_WAIT, turn)
            .await
            .ok()
            .flatten()
            .ok_or(AppError::Unavailable)
    }

    pub(super) async fn run<T: Send + 'static>(
        &self,
        user: UserId,
        work: impl Future<Output = sqlx::Result<T>> + Send + 'static,
    ) -> AppResult<T> {
        let pass = self.pass(user).await?;
        let reading = tokio::spawn(async move {
            let found = work.await;
            drop(pass);
            found
        });
        let found = reading.await.map_err(anyhow::Error::from)?;
        Ok(found?)
    }
}

pub(super) fn validated_query(raw: &str) -> AppResult<&str> {
    let query = raw.trim();
    if (1..=QUERY_MAX_CHARS).contains(&query.chars().count()) {
        Ok(query)
    } else {
        Err(AppError::BadRequest(format!(
            "q must contain between 1 and {QUERY_MAX_CHARS} characters"
        )))
    }
}

pub fn routes() -> Router<AppState> {
    Router::new().route("/guilds/{guild_id}/search", get(guild_messages))
}

pub async fn guild_messages(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
    Query(query): Query<SearchQuery>,
) -> AppResult<Json<SearchResults>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_member(&state, guild_id, user.id).await?;
    let narrowing = Narrowing::of(&query.filters());
    let text = if narrowing.is_empty() || !query.q.trim().is_empty() {
        Some(validated_query(&query.q)?)
    } else {
        None
    };
    if query.offset > OFFSET_MAX {
        return Err(AppError::BadRequest(format!(
            "offset cannot exceed {OFFSET_MAX}"
        )));
    }
    state.throttle(&format!("search:{}", user.id), SEARCH_LIMIT, SEARCH_WINDOW)?;
    let limit = query.limit.clamp(1, SEARCH_MAX_LIMIT);
    let mut channel_ids = roles::visible_channel_ids(&state.db.pool, guild_id, user.id)
        .await?
        .ok_or(AppError::NotFound)?;
    if let Some(channel_id) = query.channel_id {
        if !channel_ids.contains(&channel_id) {
            return Err(AppError::NotFound);
        }
        channel_ids = vec![channel_id];
    }
    let empty = SearchResults {
        total: 0,
        offset: query.offset,
        limit,
        hits: Vec::new(),
    };
    let expression = text.map(search::match_expression);
    if matches!(expression, Some(None)) {
        return Ok(Json(empty));
    }
    let paging = Paging {
        sort: query.sort,
        limit: i64::from(limit),
        offset: i64::from(query.offset),
    };
    let expression = expression.flatten();
    let pool = state.db.pool.clone();
    let reading = async move {
        search::filtered_messages(
            &pool,
            expression.as_deref(),
            &channel_ids,
            &narrowing,
            paging,
        )
        .await
    };
    let page = state.searches.run(user.id, reading).await?;
    let (mut messages, scores): (Vec<Message>, Vec<f64>) = page.hits.into_iter().unzip();
    hydrate(&state, &mut messages, user.id).await?;
    let hits = messages
        .into_iter()
        .zip(scores)
        .map(|(message, score)| SearchHit { message, score })
        .collect();
    Ok(Json(SearchResults {
        total: u64::try_from(page.total).unwrap_or_default(),
        hits,
        ..empty
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::sync::Notify;

    #[tokio::test]
    async fn one_person_holds_one_slot_and_the_others_still_search() {
        let gate = SearchGate::default();
        let [ana, bob] = [1, 2].map(UserId::from_u64);
        let held = gate.pass(ana).await.expect("a free slot");
        let second = tokio::time::timeout(Duration::from_millis(50), gate.pass(ana));
        assert!(
            second.await.is_err(),
            "her second search waits for the first"
        );
        drop(gate.pass(bob).await.expect("another person is served"));
        drop(held);
        drop(gate.pass(ana).await.expect("her turn is back"));
        assert_eq!(gate.shared.available_permits(), SEARCH_SLOTS);
        gate.own(bob);
        assert_eq!(gate.people.lock().expect("people").len(), 1);
    }

    #[tokio::test]
    async fn a_search_abandoned_by_its_reader_keeps_its_slot_until_the_database_is_done() {
        let gate = Arc::new(SearchGate::default());
        let ana = UserId::from_u64(1);
        let [started, finish] = [(); 2].map(|()| Arc::new(Notify::new()));
        let request = tokio::spawn({
            let (gate, started, finish) =
                (Arc::clone(&gate), Arc::clone(&started), Arc::clone(&finish));
            async move {
                let work = async move {
                    started.notify_one();
                    finish.notified().await;
                    Ok(())
                };
                gate.run(ana, work).await
            }
        });
        started.notified().await;
        request.abort();
        assert!(request.await.expect_err("abandoned").is_cancelled());
        assert_eq!(gate.shared.available_permits(), SEARCH_SLOTS - 1);
        finish.notify_one();
        drop(gate.pass(ana).await.expect("the database is done"));
        assert_eq!(gate.shared.available_permits(), SEARCH_SLOTS);
    }

    #[test]
    fn queries_are_trimmed_and_bounded() {
        assert_eq!(validated_query("  rust  ").unwrap(), "rust");
        assert_eq!(
            validated_query(&"é".repeat(QUERY_MAX_CHARS)).unwrap(),
            "é".repeat(QUERY_MAX_CHARS)
        );
        assert!(matches!(
            validated_query("   "),
            Err(AppError::BadRequest(_))
        ));
        assert!(matches!(
            validated_query(&"a".repeat(QUERY_MAX_CHARS + 1)),
            Err(AppError::BadRequest(_))
        ));
    }
}
