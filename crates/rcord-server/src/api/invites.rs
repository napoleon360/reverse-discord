use super::guilds::{announce_arrival, announce_membership, known_user, require_member};
use crate::auth::{generate_token, AuthUser};
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::Json;
use rcord_db::repos::{channels, guilds, invites, moderation};
use rcord_proto::ids::GuildId;
use rcord_proto::rest::{CreateInviteRequest, Invite, InviteInfo};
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

fn well_formed_code(code: &str) -> bool {
    (1..=CODE_MAX_CHARS).contains(&code.len())
        && code
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
}

pub async fn create(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
    body: Bytes,
) -> AppResult<Json<Invite>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_member(&state, guild_id, user.id).await?;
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
    user: AuthUser,
    Path(guild_id): Path<u64>,
) -> AppResult<Json<Vec<InviteInfo>>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_member(&state, guild_id, user.id).await?;
    let granted = guilds::member_permissions(&state.db.pool, guild_id, user.id).await?;
    let own_only = (!granted.grants(Permissions::MANAGE_GUILD)).then_some(user.id);
    Ok(Json(
        invites::list_active(&state.db.pool, guild_id, own_only).await?,
    ))
}

pub async fn revoke(
    State(state): State<AppState>,
    user: AuthUser,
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
        let granted = guilds::member_permissions(&state.db.pool, guild_id, user.id).await?;
        if !granted.grants(Permissions::MANAGE_GUILD) {
            return Err(AppError::Forbidden);
        }
    }
    if !invites::delete(&state.db.pool, guild_id, &code).await? {
        return Err(AppError::NotFound);
    }
    Ok("ok")
}

pub async fn join(
    State(state): State<AppState>,
    user: AuthUser,
    Path(code): Path<String>,
) -> AppResult<Json<Invite>> {
    state.throttle(&format!("join:{}", user.id), JOIN_ATTEMPTS, JOIN_WINDOW)?;
    if let Some(known) = invites::get(&state.db.pool, &code).await? {
        if moderation::is_banned(&state.db.pool, known.guild_id, user.id).await? {
            return Err(AppError::Forbidden);
        }
    }
    let redeemed = invites::redeem(&state.db.pool, &code, user.id)
        .await?
        .ok_or(AppError::NotFound)?;
    let invite = redeemed.invite;
    if let Some(guild) = guilds::get(&state.db.pool, invite.guild_id).await? {
        let listed = channels::list_guild(&state.db.pool, guild.id).await?;
        announce_membership(&state, user.id, &guild, listed).await?;
        if redeemed.joined {
            let member = known_user(&state, user.id).await?;
            announce_arrival(&state, guild.id, member);
        }
    }
    Ok(Json(invite))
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
}
