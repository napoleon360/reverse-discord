use super::arrivals::{self, Watch};
use super::guilds::{known_user, require_member};
use crate::auth::{generate_token, AuthUser, Caller};
use crate::error::{AppError, AppResult};
use crate::gateway::presence;
use crate::state::AppState;
use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::Json;
use rcord_db::repos::admission::Entry;
use rcord_db::repos::{guilds, invites, moderation, users};
use rcord_proto::ids::GuildId;
use rcord_proto::rest::{
    CreateInviteRequest, Invite, InviteAcceptance, InviteInfo, InvitePreview, User,
};
use rcord_proto::Permissions;
use std::time::Duration;

const CODE_CHARS: usize = 16;
const CODE_MAX_CHARS: usize = 64;
const MAX_USES_LIMIT: i64 = 10_000;
const MAX_TTL_SECS: i64 = 30 * 24 * 3600;
const CREATE_LIMIT: u32 = 20;
const CREATE_WINDOW: Duration = Duration::from_secs(600);
const JOIN_ATTEMPTS: u32 = 20;
const JOIN_WINDOW: Duration = Duration::from_secs(60);
const REVOKE_LIMIT: u32 = 60;
const REVOKE_WINDOW: Duration = Duration::from_secs(60);

fn invite_options(body: &[u8]) -> AppResult<CreateInviteRequest> {
    let options = if body.is_empty() {
        CreateInviteRequest {
            max_uses: None,
            ttl_secs: None,
        }
    } else {
        serde_json::from_slice::<CreateInviteRequest>(body)
            .map_err(|_| AppError::BadRequest("invalid invite options".into()))?
    };
    let uses_ok = options
        .max_uses
        .is_none_or(|uses| (1..=MAX_USES_LIMIT).contains(&uses));
    let ttl_ok = options
        .ttl_secs
        .is_none_or(|ttl| (1..=MAX_TTL_SECS).contains(&ttl));
    if uses_ok && ttl_ok {
        Ok(options)
    } else {
        Err(AppError::BadRequest(
            "max_uses must be 1 to 10000 and ttl_secs 1 to 2592000".into(),
        ))
    }
}

pub(super) fn well_formed_code(code: &str) -> bool {
    (1..=CODE_MAX_CHARS).contains(&code.len())
        && code
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
}

pub async fn create(
    State(state): State<AppState>,
    user: Caller,
    Path(guild_id): Path<u64>,
    body: Bytes,
) -> AppResult<Json<Invite>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_member(&state, guild_id, user.id).await?;
    super::moderation::require_participation(&state, guild_id, user.id).await?;
    let options = invite_options(&body)?;
    state.throttle(&format!("invite:{}", user.id), CREATE_LIMIT, CREATE_WINDOW)?;
    let code = generate_token()[..CODE_CHARS].to_string();
    invites::insert_with_limits(
        &state.db.pool,
        &code,
        guild_id,
        user.id,
        options.max_uses,
        options.ttl_secs,
    )
    .await?;
    Ok(Json(Invite { code, guild_id }))
}

pub async fn list(
    State(state): State<AppState>,
    user: Caller,
    Path(guild_id): Path<u64>,
) -> AppResult<Json<Vec<InviteInfo>>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_member(&state, guild_id, user.id).await?;
    let granted = guilds::member_permissions(&state.db.pool, guild_id, user.id).await?;
    let restriction = super::moderation::restriction(&state, guild_id, user.id, granted).await?;
    let manages = restriction.is_none() && granted.grants(Permissions::MANAGE_GUILD);
    let own_only = (!manages).then_some(user.id);
    Ok(Json(
        invites::list_active(&state.db.pool, guild_id, own_only).await?,
    ))
}

pub async fn revoke(
    State(state): State<AppState>,
    user: Caller,
    Path((guild_id, code)): Path<(u64, String)>,
) -> AppResult<&'static str> {
    let guild_id = GuildId::from_u64(guild_id);
    require_member(&state, guild_id, user.id).await?;
    if !well_formed_code(&code) {
        return Err(AppError::NotFound);
    }
    state.throttle(
        &format!("invite-revoke:{}", user.id),
        REVOKE_LIMIT,
        REVOKE_WINDOW,
    )?;
    let invite = invites::find(&state.db.pool, guild_id, &code)
        .await?
        .ok_or(AppError::NotFound)?;
    if invite.inviter_id != user.id {
        super::guilds::require_permission(&state, guild_id, user.id, Permissions::MANAGE_GUILD)
            .await?;
    }
    if !invites::delete(&state.db.pool, guild_id, &code).await? {
        return Err(AppError::NotFound);
    }
    Ok("ok")
}

fn shown_name(user: User) -> String {
    user.display_name
        .filter(|name| !name.trim().is_empty())
        .unwrap_or(user.username)
}

pub async fn usable_preview(state: &AppState, code: &str) -> AppResult<Option<InvitePreview>> {
    if !well_formed_code(code) {
        return Ok(None);
    }
    let door = invites::resolve(&state.db.pool, code).await?;
    let Some(door) = door.filter(|door| door.usable) else {
        return Ok(None);
    };
    let Some(guild) = guilds::get(&state.db.pool, door.guild_id).await? else {
        return Ok(None);
    };
    let members = guilds::member_ids(&state.db.pool, guild.id).await?;
    let inviter_name = match &door.invite {
        Some(invite) => users::find_by_id(&state.db.pool, invite.inviter_id)
            .await?
            .map(shown_name),
        None => None,
    };
    Ok(Some(InvitePreview {
        code: door.code,
        guild_id: guild.id,
        guild_name: guild.name,
        guild_icon_url: guild.icon_url,
        guild_banner_url: guild.banner_url,
        member_count: i64::try_from(members.len()).unwrap_or(i64::MAX),
        online_count: i64::try_from(presence::online_count(&members)).unwrap_or(i64::MAX),
        inviter_name,
        expires_at: door.invite.as_ref().and_then(|invite| invite.expires_at),
        max_uses: door.invite.as_ref().and_then(|invite| invite.max_uses),
        uses: door.invite.as_ref().map_or(0, |invite| invite.uses),
        paused: super::raid::invites_paused(state, guild.id).await?,
        applications: super::admission::reviews(state, guild.id).await?,
    }))
}

pub async fn preview(
    State(state): State<AppState>,
    Path(code): Path<String>,
) -> AppResult<Json<InvitePreview>> {
    usable_preview(&state, &code)
        .await?
        .map(Json)
        .ok_or(AppError::NotFound)
}

pub async fn join(
    State(state): State<AppState>,
    user: AuthUser,
    Path(code): Path<String>,
) -> AppResult<Json<InviteAcceptance>> {
    state.throttle(&format!("join:{}", user.id), JOIN_ATTEMPTS, JOIN_WINDOW)?;
    if !well_formed_code(&code) {
        return Err(AppError::NotFound);
    }
    let door = invites::resolve(&state.db.pool, &code)
        .await?
        .ok_or(AppError::NotFound)?;
    if moderation::is_banned(&state.db.pool, door.guild_id, user.id).await? {
        return Err(AppError::Forbidden);
    }
    let guild = guilds::get(&state.db.pool, door.guild_id)
        .await?
        .ok_or(AppError::NotFound)?;
    let member = known_user(&state, user.id).await?;
    let entry = if guilds::is_member(&state.db.pool, guild.id, user.id).await? {
        Entry::Already
    } else {
        super::raid::require_open(&state, guild.id).await?;
        invites::redeem(&state.db.pool, &code, user.id)
            .await?
            .filter(|redeemed| redeemed.guild_id == guild.id)
            .ok_or(AppError::NotFound)?
            .entry
    };
    let joined = arrivals::enter(&state, &guild, member, entry, Watch::Counted).await?;
    Ok(Json(InviteAcceptance {
        code: door.code,
        guild_id: guild.id,
        guild,
        joined,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invite_options_default_to_unlimited_and_are_bounded() {
        let open = invite_options(b"").expect("empty body");
        assert_eq!(open.max_uses, None);
        assert_eq!(open.ttl_secs, None);
        let limited = invite_options(br#"{"max_uses":5,"ttl_secs":3600}"#).expect("limited invite");
        assert_eq!(limited.max_uses, Some(5));
        assert_eq!(limited.ttl_secs, Some(3600));
        for invalid in [
            &br#"{"max_uses":0,"ttl_secs":null}"#[..],
            br#"{"max_uses":10001,"ttl_secs":null}"#,
            br#"{"max_uses":null,"ttl_secs":0}"#,
            br#"{"max_uses":null,"ttl_secs":2592001}"#,
            b"not json",
        ] {
            assert!(matches!(
                invite_options(invalid),
                Err(AppError::BadRequest(_))
            ));
        }
    }

    #[test]
    fn revocable_codes_are_short_url_safe_tokens() {
        assert!(well_formed_code("0123456789abcdef"));
        assert!(well_formed_code("A-b_9"));
        assert!(!well_formed_code(""));
        assert!(!well_formed_code("a b"));
        assert!(!well_formed_code("a/b"));
        assert!(!well_formed_code("é"));
        assert!(!well_formed_code(&"a".repeat(CODE_MAX_CHARS + 1)));
    }

    #[test]
    fn the_inviter_is_shown_by_display_name_when_there_is_one() {
        let mut inviter = User::named(rcord_proto::ids::UserId::from_u64(7), "alice");
        assert_eq!(shown_name(inviter.clone()), "alice");
        inviter.display_name = Some("   ".into());
        assert_eq!(shown_name(inviter.clone()), "alice");
        inviter.display_name = Some("Alice L.".into());
        assert_eq!(shown_name(inviter), "Alice L.");
    }
}
