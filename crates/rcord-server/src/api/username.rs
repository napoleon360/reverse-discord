use super::auth::{confirm_fresh, fresh_name, lookalike_username, valid_username};
use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::patch;
use axum::{Json, Router};
use rcord_db::repos::users::{self, UsernameChange};
use rcord_proto::account::{
    cooldown_secs, ChangeUsernameRequest, UsernameChanged, UsernameCooldown,
    DEFAULT_USERNAME_COOLDOWN_DAYS, USERNAME_COOLDOWN, USERNAME_COOLDOWN_CODE,
    USERNAME_COOLDOWN_MAX_DAYS,
};
use rcord_proto::canonical::canonical_username;
use std::time::Duration;

pub const COOLDOWN_VAR: &str = "RCORD_USERNAME_COOLDOWN_DAYS";
const RENAME_LIMIT: u32 = 10;
const RENAME_WINDOW: Duration = Duration::from_secs(600);

pub fn routes() -> Router<AppState> {
    Router::new().route("/users/@me/username", patch(change_username))
}

pub fn parse_cooldown(raw: &str) -> anyhow::Result<u32> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Ok(DEFAULT_USERNAME_COOLDOWN_DAYS);
    }
    let days = raw
        .parse::<u32>()
        .map_err(|_| anyhow::anyhow!("{COOLDOWN_VAR} must be a number of days"))?;
    anyhow::ensure!(
        days <= USERNAME_COOLDOWN_MAX_DAYS,
        "{COOLDOWN_VAR} must be at most {USERNAME_COOLDOWN_MAX_DAYS} days"
    );
    Ok(days)
}

pub fn cooldown_from_env() -> anyhow::Result<u32> {
    parse_cooldown(&std::env::var(COOLDOWN_VAR).unwrap_or_default())
}

pub async fn change_username(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<ChangeUsernameRequest>,
) -> AppResult<Response> {
    let username = body.username;
    if !valid_username(&username) {
        return Err(AppError::BadRequest(
            "username: 2 to 32 letters, digits, '_', '-' or '.'".into(),
        ));
    }
    state.throttle(
        &format!("username:{}", user.id),
        RENAME_LIMIT,
        RENAME_WINDOW,
    )?;
    let pool = &state.db.pool;
    let current = users::find_by_id(pool, user.id)
        .await?
        .ok_or(AppError::Unauthorized)?;
    if current.username == username {
        return Err(AppError::BadRequest("this is already your username".into()));
    }
    if canonical_username(&current.username) != canonical_username(&username) {
        fresh_name(&username)?;
    }
    confirm_fresh(&state, &user, &body.password).await?;
    let now = AppState::now_secs() as i64;
    let cooldown = cooldown_secs(state.username_cooldown_days);
    match users::change_username(pool, user.id, &username, now, cooldown).await? {
        UsernameChange::Changed { changed_at } => {
            let renamed = users::find_by_id(pool, user.id)
                .await?
                .ok_or(AppError::NotFound)?;
            super::users::announce_profile(&state, &renamed).await?;
            Ok(Json(UsernameChanged {
                user: super::users::own_card(&state, renamed).await?,
                username_changed_at: changed_at,
                next_change_at: changed_at.saturating_add(cooldown),
            })
            .into_response())
        }
        UsernameChange::Cooldown { next_change_at } => Ok((
            StatusCode::BAD_REQUEST,
            Json(UsernameCooldown {
                code: USERNAME_COOLDOWN_CODE,
                message: format!("{USERNAME_COOLDOWN}: next change allowed at {next_change_at}"),
                next_change_at,
            }),
        )
            .into_response()),
        UsernameChange::Taken => Err(AppError::BadRequest("username already taken".into())),
        UsernameChange::Twin => Err(lookalike_username()),
        UsernameChange::Unknown => Err(AppError::Forbidden),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cooldown_defaults_to_seven_days_and_is_bounded() {
        assert_eq!(parse_cooldown("").expect("default"), 7);
        assert_eq!(parse_cooldown(" 0 ").expect("zero"), 0);
        assert_eq!(parse_cooldown("30").expect("thirty"), 30);
        assert!(parse_cooldown("366").is_err());
        assert!(parse_cooldown("-1").is_err());
        assert!(parse_cooldown("une semaine").is_err());
    }
}
