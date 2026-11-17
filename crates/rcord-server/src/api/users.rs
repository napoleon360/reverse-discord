use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::gateway::dispatcher::GatewayEvent;
use crate::state::AppState;
use axum::extract::{Path, State};
use axum::Json;
use rcord_db::repos::{friends, guilds, users};
use rcord_proto::gateway::USER_UPDATE;
use rcord_proto::ids::UserId;
use rcord_proto::rest::User;
use rcord_proto::social::{
    UpdateProfileRequest, BIO_MAX_CHARS, CUSTOM_STATUS_MAX_CHARS, DISPLAY_NAME_MAX_CHARS,
    PROFILE_URL_MAX_CHARS,
};
use std::time::Duration;

const UPDATE_LIMIT: u32 = 10;
const UPDATE_WINDOW: Duration = Duration::from_secs(60);

pub(super) type Patch = Option<Option<String>>;

pub(super) fn bounded_text(
    field: &str,
    raw: Patch,
    max_chars: usize,
    multiline: bool,
) -> AppResult<Patch> {
    let Some(value) = raw else {
        return Ok(None);
    };
    let trimmed = value.as_deref().map(str::trim).unwrap_or_default();
    if trimmed.is_empty() {
        return Ok(Some(None));
    }
    let printable = trimmed
        .chars()
        .all(|c| !c.is_control() || (multiline && c == '\n'));
    if trimmed.chars().count() > max_chars || !printable {
        return Err(AppError::BadRequest(format!(
            "{field} must contain at most {max_chars} printable characters"
        )));
    }
    Ok(Some(Some(trimmed.to_string())))
}

pub(super) fn web_url(field: &str, raw: Patch) -> AppResult<Patch> {
    let Some(value) = raw else {
        return Ok(None);
    };
    let trimmed = value.as_deref().map(str::trim).unwrap_or_default();
    if trimmed.is_empty() {
        return Ok(Some(None));
    }
    let host = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"))
        .unwrap_or_default();
    let well_formed = !host.is_empty()
        && !host.starts_with('/')
        && trimmed.chars().count() <= PROFILE_URL_MAX_CHARS
        && trimmed
            .chars()
            .all(|c| !c.is_control() && !c.is_whitespace() && !matches!(c, '"' | '<' | '>'));
    if !well_formed {
        return Err(AppError::BadRequest(format!(
            "{field} must be an http or https URL of at most {PROFILE_URL_MAX_CHARS} characters"
        )));
    }
    Ok(Some(Some(trimmed.to_string())))
}

fn validated_profile(body: UpdateProfileRequest) -> AppResult<UpdateProfileRequest> {
    Ok(UpdateProfileRequest {
        display_name: bounded_text(
            "display_name",
            body.display_name,
            DISPLAY_NAME_MAX_CHARS,
            false,
        )?,
        avatar_url: web_url("avatar_url", body.avatar_url)?,
        banner_url: web_url("banner_url", body.banner_url)?,
        bio: bounded_text("bio", body.bio, BIO_MAX_CHARS, true)?,
        custom_status: bounded_text(
            "custom_status",
            body.custom_status,
            CUSTOM_STATUS_MAX_CHARS,
            false,
        )?,
    })
}

pub async fn me(State(state): State<AppState>, user: AuthUser) -> AppResult<Json<User>> {
    let user = users::find_by_id(&state.db.pool, user.id)
        .await?
        .ok_or(AppError::NotFound)?;
    Ok(Json(user))
}

pub async fn update_me(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<UpdateProfileRequest>,
) -> AppResult<Json<User>> {
    let update = validated_profile(body)?;
    state.throttle(&format!("profile:{}", user.id), UPDATE_LIMIT, UPDATE_WINDOW)?;
    let updated = users::update_profile(&state.db.pool, user.id, &update)
        .await?
        .ok_or(AppError::NotFound)?;
    if !update.is_empty() {
        announce_profile(&state, &updated).await?;
    }
    Ok(Json(updated))
}

pub(super) async fn announce_profile(state: &AppState, user: &User) -> AppResult<()> {
    let payload = GatewayEvent::payload(user);
    let _ = state
        .events
        .send(GatewayEvent::user(user.id, USER_UPDATE, payload.clone()));
    for guild in guilds::list_for_user(&state.db.pool, user.id).await? {
        let _ = state
            .events
            .send(GatewayEvent::guild(guild.id, USER_UPDATE, payload.clone()));
    }
    let friend_ids = friends::friend_ids(&state.db.pool, user.id).await?;
    for event in GatewayEvent::users(&friend_ids, USER_UPDATE, &payload) {
        let _ = state.events.send(event);
    }
    Ok(())
}

pub async fn get(
    State(state): State<AppState>,
    _viewer: AuthUser,
    Path(user_id): Path<u64>,
) -> AppResult<Json<User>> {
    let user = users::find_by_id(&state.db.pool, UserId::from_u64(user_id))
        .await?
        .ok_or(AppError::NotFound)?;
    Ok(Json(user))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(value: &str) -> Patch {
        Some(Some(value.to_string()))
    }

    fn rejected(result: AppResult<Patch>) -> bool {
        matches!(result, Err(AppError::BadRequest(_)))
    }

    #[test]
    fn text_fields_are_trimmed_cleared_and_bounded() {
        assert_eq!(bounded_text("bio", None, 190, true).unwrap(), None);
        assert_eq!(
            bounded_text("bio", Some(None), 190, true).unwrap(),
            Some(None)
        );
        assert_eq!(
            bounded_text("bio", set("  \n "), 190, true).unwrap(),
            Some(None)
        );
        assert_eq!(
            bounded_text("bio", set("  salut\nà tous "), 190, true).unwrap(),
            set("salut\nà tous")
        );
        assert_eq!(
            bounded_text("bio", set(&"é".repeat(190)), BIO_MAX_CHARS, true).unwrap(),
            set(&"é".repeat(190))
        );
        assert!(rejected(bounded_text(
            "bio",
            set(&"é".repeat(191)),
            BIO_MAX_CHARS,
            true
        )));
        assert!(rejected(bounded_text(
            "custom_status",
            set(&"a".repeat(129)),
            CUSTOM_STATUS_MAX_CHARS,
            false
        )));
        assert!(rejected(bounded_text(
            "custom_status",
            set("en\npause"),
            CUSTOM_STATUS_MAX_CHARS,
            false
        )));
    }

    #[test]
    fn profile_urls_must_be_plain_http_links() {
        assert_eq!(web_url("avatar_url", None).unwrap(), None);
        assert_eq!(web_url("avatar_url", set(" ")).unwrap(), Some(None));
        assert_eq!(
            web_url("avatar_url", set(" https://cdn.example.org/a.png ")).unwrap(),
            set("https://cdn.example.org/a.png")
        );
        assert!(rejected(web_url("avatar_url", set("javascript:alert(1)"))));
        assert!(rejected(web_url("avatar_url", set("https://"))));
        assert!(rejected(web_url("avatar_url", set("https:///nohost"))));
        assert!(rejected(web_url(
            "avatar_url",
            set("https://example.org/a b.png")
        )));
        assert!(rejected(web_url(
            "avatar_url",
            set("https://example.org/\"onerror=\"x")
        )));
        let long = format!("https://example.org/{}", "a".repeat(PROFILE_URL_MAX_CHARS));
        assert!(rejected(web_url("avatar_url", set(&long))));
    }

    #[test]
    fn untouched_fields_stay_untouched_after_validation() {
        let update = validated_profile(UpdateProfileRequest {
            bio: set(" bonjour "),
            custom_status: Some(None),
            ..UpdateProfileRequest::default()
        })
        .unwrap();
        assert_eq!(update.display_name, None);
        assert_eq!(update.avatar_url, None);
        assert_eq!(update.banner_url, None);
        assert_eq!(update.bio, set("bonjour"));
        assert_eq!(update.custom_status, Some(None));
    }
}
