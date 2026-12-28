use super::audit::Audit;
use super::guilds::require_member;
use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::gateway::dispatcher::GatewayEvent;
use crate::state::AppState;
use axum::extract::{Path, State};
use axum::routing::get;
use axum::{Json, Router};
use rcord_db::repos::boosts::{self, Placement};
use rcord_proto::boosts::{
    parsed_thresholds, BoostLimits, BoostPolicy, GuildBoosts, GuildBoostsEvent, PlaceBoostsRequest,
    BOOSTS_PER_USER_MAX, BOOST_ACCOUNT_AGE, BOOST_ACCOUNT_AGE_CODE, BOOST_ACCOUNT_AGE_HOURS_MAX,
    BOOST_LIMITS, BOOST_NONE_LEFT, BOOST_NONE_LEFT_CODE, GUILD_BOOSTS_UPDATE,
};
use rcord_proto::ids::{GuildId, UserId};
use rcord_proto::moderation::AuditActionType;
use rcord_proto::ProtoError;
use std::time::Duration;

pub const PER_USER_VAR: &str = "RCORD_BOOSTS_PER_USER";
pub const ACCOUNT_AGE_VAR: &str = "RCORD_BOOST_MIN_ACCOUNT_AGE_HOURS";
pub const TIERS_VAR: &str = "RCORD_BOOST_TIERS";
pub const UNLOCK_VAR: &str = "RCORD_BOOST_UNLOCK_ALL";
const CHANGE_LIMIT: u32 = 20;
const MINUTE: Duration = Duration::from_secs(60);

pub fn routes() -> Router<AppState> {
    Router::new().route("/guilds/{guild_id}/boosts", get(show).put(place))
}

fn bounded(name: &str, raw: &str, default: u32, max: u32) -> anyhow::Result<u32> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Ok(default);
    }
    raw.parse()
        .ok()
        .filter(|value| *value <= max)
        .ok_or_else(|| anyhow::anyhow!("{name} must be a whole number between 0 and {max}"))
}

fn parsed_policy(
    per_user: &str,
    account_age: &str,
    tiers: &str,
    unlock: &str,
) -> anyhow::Result<BoostPolicy> {
    let default = BoostPolicy::default();
    let thresholds = match tiers.trim() {
        "" => default.thresholds,
        raw => parsed_thresholds(raw).ok_or_else(|| {
            anyhow::anyhow!("{TIERS_VAR} must be three rising numbers such as 2,5,10")
        })?,
    };
    let everything_open = match unlock.trim().to_ascii_lowercase().as_str() {
        "" | "0" | "false" | "no" | "off" => false,
        "1" | "true" | "yes" | "on" => true,
        other => anyhow::bail!("{UNLOCK_VAR} must be 0 or 1, not {other:?}"),
    };
    Ok(BoostPolicy {
        per_user: bounded(
            PER_USER_VAR,
            per_user,
            default.per_user,
            BOOSTS_PER_USER_MAX,
        )?,
        thresholds,
        account_age_hours: bounded(
            ACCOUNT_AGE_VAR,
            account_age,
            default.account_age_hours,
            BOOST_ACCOUNT_AGE_HOURS_MAX,
        )?,
        everything_open,
    })
}

pub fn policy_from_env() -> anyhow::Result<BoostPolicy> {
    let read = |name| std::env::var(name).unwrap_or_default();
    parsed_policy(
        &read(PER_USER_VAR),
        &read(ACCOUNT_AGE_VAR),
        &read(TIERS_VAR),
        &read(UNLOCK_VAR),
    )
}

fn now() -> i64 {
    i64::try_from(AppState::now_secs()).unwrap_or(i64::MAX)
}

pub(super) async fn limits(state: &AppState, guild_id: GuildId) -> AppResult<BoostLimits> {
    let count = boosts::count(&state.db.pool, guild_id).await?;
    Ok(state.boosts.limits(count))
}

async fn view(state: &AppState, guild_id: GuildId, user_id: UserId) -> AppResult<GuildBoosts> {
    let pool = &state.db.pool;
    let policy = &state.boosts;
    let count = boosts::count(pool, guild_id).await?;
    Ok(GuildBoosts {
        guild_id,
        count,
        tier: u32::try_from(policy.tier(count)).unwrap_or_default(),
        everything_open: policy.everything_open,
        thresholds: policy.thresholds.to_vec(),
        tiers: BOOST_LIMITS.to_vec(),
        limits: policy.limits(count),
        used: boosts::used(pool, guild_id).await?,
        own: boosts::own(pool, guild_id, user_id, policy, now()).await?,
    })
}

pub(super) fn announce(state: &AppState, guild_id: GuildId) {
    let _ = state.events.send(GatewayEvent::guild(
        guild_id,
        GUILD_BOOSTS_UPDATE,
        GatewayEvent::payload(&GuildBoostsEvent { guild_id }),
    ));
}

pub async fn show(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
) -> AppResult<Json<GuildBoosts>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_member(&state, guild_id, user.id).await?;
    Ok(Json(view(&state, guild_id, user.id).await?))
}

pub async fn place(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
    Json(body): Json<PlaceBoostsRequest>,
) -> AppResult<Json<GuildBoosts>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_member(&state, guild_id, user.id).await?;
    state.throttle(&format!("boosts:{}", user.id), CHANGE_LIMIT, MINUTE)?;
    let placed = boosts::place(
        &state.db.pool,
        guild_id,
        user.id,
        body.slots,
        &state.boosts,
        now(),
    )
    .await?;
    match placed {
        Placement::Kept => {}
        Placement::Placed { before } => {
            announce(&state, guild_id);
            Audit::new(guild_id, user.id, AuditActionType::BoostUpdate)
                .target(user.id)
                .changes(serde_json::json!({
                    "slots": { "old": before, "new": body.slots },
                }))
                .record(&state)
                .await;
        }
        Placement::Unknown => return Err(AppError::NotFound),
        Placement::TooYoung(_) => {
            return Err(AppError::Refused(ProtoError::new(
                BOOST_ACCOUNT_AGE_CODE,
                BOOST_ACCOUNT_AGE,
            )))
        }
        Placement::NoneLeft(_) => {
            return Err(AppError::Refused(ProtoError::new(
                BOOST_NONE_LEFT_CODE,
                BOOST_NONE_LEFT,
            )))
        }
    }
    Ok(Json(view(&state, guild_id, user.id).await?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_policy_of_the_instance_is_read_and_bounded() {
        assert_eq!(
            parsed_policy("", "", "", "").expect("defaults"),
            BoostPolicy::default()
        );
        let chosen = parsed_policy("0", "0", "1,2,3", "on").expect("chosen");
        assert_eq!((chosen.per_user, chosen.account_age_hours), (0, 0));
        assert_eq!(chosen.thresholds, [1, 2, 3]);
        assert!(chosen.everything_open);
        for (per_user, age, tiers, unlock) in [
            ("21", "", "", ""),
            ("-1", "", "", ""),
            ("", "8761", "", ""),
            ("", "", "5,2,1", ""),
            ("", "", "", "peut-être"),
        ] {
            assert!(parsed_policy(per_user, age, tiers, unlock).is_err());
        }
    }
}
