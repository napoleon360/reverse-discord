use super::guilds::{announce_arrival, announce_membership};
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use rcord_db::repos::admission::Entry;
use rcord_db::repos::family::Moment;
use rcord_proto::admission::{APPLICATION_REQUIRED, APPLICATION_REQUIRED_CODE};
use rcord_proto::rest::{Guild, User};
use rcord_proto::ProtoError;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Watch {
    Counted,
    Vetted,
}

pub(super) fn application_required() -> AppError {
    AppError::Refused(ProtoError::new(
        APPLICATION_REQUIRED_CODE,
        APPLICATION_REQUIRED,
    ))
}

pub(super) async fn enter(
    state: &AppState,
    guild: &Guild,
    member: User,
    entry: Entry,
    watch: Watch,
) -> AppResult<bool> {
    if entry == Entry::ApplicationRequired {
        return Err(application_required());
    }
    if entry == Entry::Banned {
        return Err(AppError::Forbidden);
    }
    let user_id = member.id;
    announce_membership(state, user_id, guild).await;
    if entry == Entry::Already {
        return Ok(false);
    }
    announce_arrival(state, guild.id, member).await;
    super::moderation::announce_kept_sanctions(state, guild.id, user_id).await;
    super::automation_engine::member_joined(state, guild.id, user_id);
    super::family::witness(state, user_id, Moment::Guild(guild.id)).await;
    if watch == Watch::Counted {
        super::raid::after_join(state, guild.id, user_id).await;
    }
    super::admission::settled_by_entry(state, guild.id, user_id).await;
    Ok(true)
}
