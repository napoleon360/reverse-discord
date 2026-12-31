use crate::auth::{AuthUser, Caller};
use crate::discretion::Discretion;
use crate::error::{AppError, AppResult};
use crate::gateway::dispatcher::GatewayEvent;
use crate::gateway::presence::{self, Viewer};
use crate::state::AppState;
use axum::extract::{Path, Query, State};
use axum::Json;
use rcord_db::repos::{dms, friends, guilds, notes, roles, user_apps, users};
use rcord_proto::full_profile::ProfileQuery;
use rcord_proto::gateway::USER_UPDATE;
use rcord_proto::ids::UserId;
use rcord_proto::rest::User;
use rcord_proto::social::{
    Mutuals, RelationshipKind, UpdateNoteRequest, UpdateProfileRequest, UserNote, UserProfile,
    BIO_MAX_CHARS, CUSTOM_STATUS_MAX_CHARS, DISPLAY_NAME_MAX_CHARS, USER_NOTE_MAX_CHARS,
};
use rcord_proto::Permissions;
use std::time::Duration;

const NOTE_LIMIT: u32 = 30;
const NOTE_WINDOW: Duration = Duration::from_secs(60);
const AUTHORED_CHANNELS_CHECKED: i64 = 64;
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

pub(super) fn removal_only(field: &str, raw: Patch) -> AppResult<Patch> {
    let Some(value) = raw else {
        return Ok(None);
    };
    let trimmed = value.as_deref().map(str::trim).unwrap_or_default();
    if trimmed.is_empty() {
        return Ok(Some(None));
    }
    Err(AppError::BadRequest(format!(
        "{field} only accepts null: images are uploaded as files, never linked from another site"
    )))
}

fn validated_profile(body: UpdateProfileRequest) -> AppResult<UpdateProfileRequest> {
    Ok(UpdateProfileRequest {
        display_name: bounded_text(
            "display_name",
            body.display_name,
            DISPLAY_NAME_MAX_CHARS,
            false,
        )?,
        avatar_url: removal_only("avatar_url", body.avatar_url)?,
        banner_url: removal_only("banner_url", body.banner_url)?,
        bio: bounded_text("bio", body.bio, BIO_MAX_CHARS, true)?,
        custom_status: bounded_text(
            "custom_status",
            body.custom_status,
            CUSTOM_STATUS_MAX_CHARS,
            false,
        )?,
    })
}

pub async fn me(State(state): State<AppState>, user: Caller) -> AppResult<Json<User>> {
    let user = users::find_by_id(&state.db.pool, user.id)
        .await?
        .ok_or(AppError::NotFound)?;
    Ok(Json(own_card(&state, user).await?))
}

pub(crate) async fn own_card(state: &AppState, user: User) -> AppResult<User> {
    let user = users::with_cosmetics(&state.db.pool, user).await?;
    Ok(users::with_own_status(&state.db.pool, user).await?)
}

pub async fn update_me(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<UpdateProfileRequest>,
) -> AppResult<Json<User>> {
    let update = validated_profile(body)?;
    if let Some(Some(name)) = &update.display_name {
        crate::system::refuse_reserved(name)?;
    }
    state.throttle(&format!("profile:{}", user.id), UPDATE_LIMIT, UPDATE_WINDOW)?;
    let before = users::find_by_id(&state.db.pool, user.id).await?;
    let updated = users::update_profile(&state.db.pool, user.id, &update)
        .await?
        .ok_or(AppError::NotFound)?;
    if before.as_ref() != Some(&updated) {
        announce_profile(&state, &updated).await?;
    } else if update.custom_status.is_some() {
        announce_own_card(&state, updated.clone()).await?;
    }
    if update.custom_status.is_some() {
        let stored = users::custom_status(&state.db.pool, user.id).await?;
        if presence::set_custom(user.id, stored) {
            presence::broadcast(&state, user.id).await;
        }
    }
    Ok(Json(own_card(&state, updated).await?))
}

pub(crate) async fn announce_own_card(state: &AppState, user: User) -> AppResult<()> {
    let card = own_card(state, user).await?;
    let _ = state.events.send(GatewayEvent::user(
        card.id,
        USER_UPDATE,
        GatewayEvent::payload(&card),
    ));
    Ok(())
}

pub(crate) async fn announce_profile(state: &AppState, user: &User) -> AppResult<()> {
    let user = User {
        custom_status: None,
        ..users::with_cosmetics(&state.db.pool, user.clone()).await?
    };
    let payload = GatewayEvent::payload(&user);
    announce_own_card(state, user.clone()).await?;
    for guild in guilds::list_for_user(&state.db.pool, user.id).await? {
        let _ = state
            .events
            .send(GatewayEvent::guild(guild.id, USER_UPDATE, payload.clone()));
    }
    let mut contacts = friends::friend_ids(&state.db.pool, user.id).await?;
    contacts.extend(dms::partner_ids(&state.db.pool, user.id).await?);
    contacts.sort_unstable();
    contacts.dedup();
    for event in GatewayEvent::users(&contacts, USER_UPDATE, &payload) {
        let _ = state.events.send(event);
    }
    Ok(())
}

async fn visible_profile(state: &AppState, viewer: UserId, target: UserId) -> AppResult<User> {
    let pool = &state.db.pool;
    let full = users::profile_visible(pool, viewer, target).await?;
    if !full && !reads_messages_of(state, viewer, target).await? {
        return Err(AppError::NotFound);
    }
    let user = users::find_by_id(pool, target)
        .await?
        .ok_or(AppError::NotFound)?;
    Ok(if full {
        users::with_cosmetics(pool, user).await?
    } else {
        author_card(user)
    })
}

pub async fn get(
    State(state): State<AppState>,
    viewer: AuthUser,
    Path(user_id): Path<u64>,
    Query(query): Query<ProfileQuery>,
) -> AppResult<Json<UserProfile>> {
    let target = UserId::from_u64(user_id);
    let pool = &state.db.pool;
    let user = visible_profile(&state, viewer.id, target).await?;
    let note = notes::get(pool, viewer.id, target).await?;
    let full = users::profile_visible(pool, viewer.id, target).await?;
    let friend = full
        && target != viewer.id
        && friends::kind(pool, viewer.id, target).await? == Some(RelationshipKind::Friend);
    let presence = if target == viewer.id {
        Some(presence::view(target, Viewer::Owner, presence::now_secs()))
    } else if full {
        let relation = if friend {
            Viewer::Friend
        } else {
            Viewer::Member
        };
        let discretion = Discretion::load(pool, viewer.id).await?;
        Some(discretion.quiet_view(
            target,
            presence::view(target, relation, presence::now_secs()),
        ))
        .filter(|view| *view != rcord_proto::presence::PresenceView::offline())
    } else {
        None
    };
    let details = if full {
        super::full_profile::details_for(&state, viewer.id, target, friend, query.guild_id).await?
    } else {
        None
    };
    Ok(Json(UserProfile {
        user,
        note,
        presence,
        details,
    }))
}

fn validated_note(raw: Option<&str>) -> AppResult<Option<String>> {
    let note = raw.map(str::trim).unwrap_or_default();
    if note.is_empty() {
        return Ok(None);
    }
    let printable = note.chars().all(|c| !c.is_control() || c == '\n');
    if note.chars().count() > USER_NOTE_MAX_CHARS || !printable {
        return Err(AppError::BadRequest(format!(
            "note must contain at most {USER_NOTE_MAX_CHARS} printable characters"
        )));
    }
    Ok(Some(note.to_string()))
}

pub async fn set_note(
    State(state): State<AppState>,
    viewer: AuthUser,
    Path(user_id): Path<u64>,
    Json(body): Json<UpdateNoteRequest>,
) -> AppResult<Json<UserNote>> {
    let target = UserId::from_u64(user_id);
    let note = validated_note(body.note.as_deref())?;
    visible_profile(&state, viewer.id, target).await?;
    state.throttle(&format!("note:{}", viewer.id), NOTE_LIMIT, NOTE_WINDOW)?;
    let now = i64::try_from(AppState::now_secs()).unwrap_or(i64::MAX);
    if !notes::set(&state.db.pool, viewer.id, target, note.as_deref(), now).await? {
        return Err(AppError::BadRequest(format!(
            "an account cannot keep more than {} notes",
            notes::MAX_NOTES_PER_USER
        )));
    }
    Ok(Json(UserNote {
        target_id: target,
        note,
    }))
}

pub async fn mutuals(
    State(state): State<AppState>,
    viewer: AuthUser,
    Path(user_id): Path<u64>,
) -> AppResult<Json<Mutuals>> {
    let target = UserId::from_u64(user_id);
    let pool = &state.db.pool;
    if target == viewer.id {
        return Ok(Json(Mutuals::default()));
    }
    if !users::profile_visible(pool, viewer.id, target).await? {
        return Err(AppError::NotFound);
    }
    Ok(Json(Mutuals {
        guilds: users::mutual_guilds(pool, viewer.id, target).await?,
        friends: users::mutual_friends(pool, viewer.id, target).await?,
    }))
}

fn author_card(user: User) -> User {
    User {
        banner_url: None,
        bio: None,
        ..user
    }
}

async fn reads_messages_of(state: &AppState, viewer: UserId, author: UserId) -> AppResult<bool> {
    let pool = &state.db.pool;
    for (guild_id, channel_id) in
        users::authored_channels(pool, viewer, author, AUTHORED_CHANNELS_CHECKED).await?
    {
        let granted = roles::channel_permissions(pool, guild_id, channel_id, viewer).await?;
        if granted.is_some_and(|permissions| permissions.contains(Permissions::VIEW_CHANNEL)) {
            return Ok(true);
        }
    }
    met_through_an_app(state, viewer, author).await
}

async fn met_through_an_app(state: &AppState, viewer: UserId, person: UserId) -> AppResult<bool> {
    let pool = &state.db.pool;
    if user_apps::met_directly(pool, viewer, person).await? {
        return Ok(true);
    }
    for (guild_id, channel_id) in
        user_apps::launched_channels(pool, viewer, person, AUTHORED_CHANNELS_CHECKED).await?
    {
        let granted = roles::channel_permissions(pool, guild_id, channel_id, viewer).await?;
        if granted.is_some_and(|permissions| permissions.contains(Permissions::VIEW_CHANNEL)) {
            return Ok(true);
        }
    }
    Ok(false)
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
    fn profile_images_can_only_be_removed_never_linked() {
        assert_eq!(removal_only("avatar_url", None).unwrap(), None);
        assert_eq!(removal_only("avatar_url", set(" ")).unwrap(), Some(None));
        assert_eq!(removal_only("banner_url", Some(None)).unwrap(), Some(None));
        for linked in [
            " https://cdn.example.org/a.png ",
            "http://127.0.0.1:8080/a.png",
            "/api/v1/avatars/7_00ff00ff00ff00ff",
            "//cdn.example.org/a.png",
            "javascript:alert(1)",
        ] {
            assert!(
                rejected(removal_only("avatar_url", set(linked))),
                "{linked}"
            );
        }
    }

    #[test]
    fn notes_are_trimmed_bounded_and_cleared_when_blank() {
        assert_eq!(validated_note(None).unwrap(), None);
        assert_eq!(validated_note(Some("  \n ")).unwrap(), None);
        assert_eq!(
            validated_note(Some("  collègue\ndu lundi ")).unwrap(),
            Some("collègue\ndu lundi".to_string())
        );
        assert_eq!(
            validated_note(Some(&"é".repeat(USER_NOTE_MAX_CHARS)))
                .unwrap()
                .map(|note| note.chars().count()),
            Some(USER_NOTE_MAX_CHARS)
        );
        assert!(matches!(
            validated_note(Some(&"é".repeat(USER_NOTE_MAX_CHARS + 1))),
            Err(AppError::BadRequest(_))
        ));
        assert!(matches!(
            validated_note(Some("bip\u{7}")),
            Err(AppError::BadRequest(_))
        ));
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
