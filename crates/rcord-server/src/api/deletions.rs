use crate::error::{AppError, AppResult};
use crate::middleware::rate_limit::DELETION_TIER;
use crate::state::AppState;
use rcord_proto::ids::{GuildId, UserId};
use std::future::Future;

fn key(guild_id: GuildId, actor: UserId) -> String {
    format!("{}:{guild_id}:{actor}", DELETION_TIER.name)
}

pub(super) async fn paced<T>(
    state: &AppState,
    guild_id: GuildId,
    actor: UserId,
    delete: impl Future<Output = sqlx::Result<Option<T>>>,
) -> AppResult<T> {
    let key = key(guild_id, actor);
    state
        .rate_limiter
        .take(&key, DELETION_TIER.burst, DELETION_TIER.refill_per_sec)
        .map_err(|wait| AppError::DeletionsPaced((wait.as_secs_f64().ceil() as u64).max(1)))?;
    let deleted = delete.await;
    if !matches!(deleted, Ok(Some(_))) {
        state.rate_limiter.give_back(&key, DELETION_TIER.burst);
    }
    deleted?.ok_or(AppError::NotFound)
}
