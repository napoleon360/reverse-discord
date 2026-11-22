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
use rcord_proto::ids::GuildId;
use rcord_proto::rest::Message;
use rcord_proto::social::{SearchHit, SearchQuery, SearchResults, SEARCH_MAX_LIMIT};
use std::time::Duration;

const QUERY_MAX_CHARS: usize = 256;
pub(super) const OFFSET_MAX: u32 = 5000;
pub(super) const SEARCH_LIMIT: u32 = 30;
pub(super) const SEARCH_WINDOW: Duration = Duration::from_secs(10);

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
    let page = search::filtered_messages(
        &state.db.pool,
        expression.flatten().as_deref(),
        &channel_ids,
        &narrowing,
        Paging {
            sort: query.sort,
            limit: i64::from(limit),
            offset: i64::from(query.offset),
        },
    )
    .await?;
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
