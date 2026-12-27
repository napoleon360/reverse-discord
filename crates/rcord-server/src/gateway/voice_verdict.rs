use crate::api::moderation::{check_restriction, restriction_of, Restriction};
use crate::api::stage::moderates_stage;
use crate::error::AppError;
use crate::gateway::voice_state::{CallSeat, SeatRights, VoiceState};
use rcord_db::repos::moderation::Participation;
use rcord_db::repos::voice::Moderation;
use rcord_db::repos::voice_rights::{Damaged, Facts, Read, Wanted};
use rcord_proto::bot_voice::{BOT_VOICE_REFUSED, BOT_VOICE_REFUSED_CODE};
use rcord_proto::error::{VOICE_ENTRY_ENDED, VOICE_ENTRY_ENDED_CODE};
use rcord_proto::ids::{ChannelId, GuildId, SessionId, UserId};
use rcord_proto::rest::ChannelType;
use rcord_proto::social::SAVED_NOTES_NO_CALLS;
use rcord_proto::stage::StageRole;
use rcord_proto::voice::VoiceTarget;
use rcord_proto::{Permissions, ProtoError};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Place {
    pub guild_id: Option<GuildId>,
    pub channel_id: ChannelId,
    pub session: Option<SessionId>,
    pub bot: bool,
}

impl Place {
    pub fn of(seat: &VoiceState) -> Self {
        Self {
            guild_id: seat.guild_id,
            channel_id: seat.channel_id,
            session: seat.session,
            bot: seat.bot,
        }
    }

    pub fn at(target: VoiceTarget, session: Option<SessionId>, bot: bool) -> Self {
        Self {
            guild_id: target.guild_id(),
            channel_id: target.channel_id(),
            session,
            bot,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Sight {
    pub user_id: UserId,
    pub guild_id: GuildId,
    pub channel_id: ChannelId,
    pub connects: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Want {
    Seat(UserId, Place),
    Sight(Sight),
    Session(UserId, SessionId),
    Bot(UserId, String),
}

impl Want {
    pub fn add_to(&self, wanted: &mut Wanted) {
        match self {
            Self::Seat(user_id, place) => {
                if let Some(session) = place.session {
                    wanted.session(session);
                }
                match place.guild_id {
                    Some(guild_id) => wanted.room(guild_id, place.channel_id, *user_id),
                    None => wanted.call(place.channel_id),
                }
            }
            Self::Sight(sight) => wanted.room(sight.guild_id, sight.channel_id, sight.user_id),
            Self::Session(_, session) => wanted.session(*session),
            Self::Bot(_, token_hash) => wanted.bot(token_hash),
        }
    }

    pub fn user_id(&self) -> UserId {
        match self {
            Self::Seat(user_id, _) | Self::Session(user_id, _) | Self::Bot(user_id, _) => *user_id,
            Self::Sight(sight) => sight.user_id,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    Session,
    Unknown,
    Forbidden,
    Bot,
    Restricted(Restriction),
    NotVoice,
    SystemDm,
    SavedNotes,
    Encrypted,
    Left,
}

impl Refusal {
    pub fn error(self) -> AppError {
        match self {
            Self::Session => AppError::Unauthorized,
            Self::Unknown => AppError::NotFound,
            Self::Forbidden => AppError::Forbidden,
            Self::Bot => bot_refusal(),
            Self::Restricted(restriction) => restriction.error(),
            Self::NotVoice => {
                AppError::BadRequest("channel_id must reference a voice channel".into())
            }
            Self::SystemDm => crate::system::read_only(),
            Self::SavedNotes => AppError::BadRequest(SAVED_NOTES_NO_CALLS.into()),
            Self::Encrypted => AppError::BadRequest(rcord_proto::e2ee::E2EE_NO_CALLS.into()),
            Self::Left => {
                AppError::Proto(ProtoError::new(VOICE_ENTRY_ENDED_CODE, VOICE_ENTRY_ENDED))
            }
        }
    }
}

#[derive(Clone, Debug)]
pub enum Verdict {
    Granted(Box<SeatRights>),
    Refused(Refusal),
    Unreadable,
}

pub fn bot_refusal() -> AppError {
    AppError::Refused(ProtoError::new(BOT_VOICE_REFUSED_CODE, BOT_VOICE_REFUSED))
}

pub fn speech_denied(kind: ChannelType, granted: Permissions) -> bool {
    kind != ChannelType::Stage && !granted.grants(Permissions::SPEAK)
}

type Decision = Read<Result<SeatRights, Refusal>>;

pub fn decide(facts: &Facts, want: &Want, now: i64) -> Verdict {
    let decision = match want {
        Want::Seat(user_id, place) => seat(facts, *user_id, *place, now),
        Want::Sight(wanted) => sight(facts, wanted),
        Want::Session(user_id, session) => facts.session(*session, *user_id, now).map(standing),
        Want::Bot(user_id, token_hash) => facts
            .bot(token_hash)
            .map(|found| standing(found == Some(*user_id))),
    };
    match decision {
        Ok(Ok(rights)) => Verdict::Granted(Box::new(rights)),
        Ok(Err(refusal)) => Verdict::Refused(refusal),
        Err(Damaged) => Verdict::Unreadable,
    }
}

fn standing(alive: bool) -> Result<SeatRights, Refusal> {
    alive.then(SeatRights::default).ok_or(Refusal::Session)
}

fn seat(facts: &Facts, user_id: UserId, place: Place, now: i64) -> Decision {
    if let Some(session) = place.session {
        if !facts.session(session, user_id, now)? {
            return Ok(Err(Refusal::Session));
        }
    }
    match place.guild_id {
        Some(guild_id) => in_guild(facts, user_id, guild_id, place, now),
        None => in_call(facts, user_id, place.channel_id),
    }
}

fn sight(facts: &Facts, wanted: &Sight) -> Decision {
    let room = facts.room(wanted.channel_id)?;
    let member = facts.member(wanted.guild_id, wanted.user_id)?;
    let (Some(room), Some(member)) = (room, member) else {
        return Ok(Err(Refusal::Unknown));
    };
    if room.guild_id != wanted.guild_id {
        return Ok(Err(Refusal::Unknown));
    }
    let granted = facts.permissions(wanted.channel_id, &room, member, wanted.user_id)?;
    let required = if wanted.connects {
        Permissions::VIEW_CHANNEL | Permissions::CONNECT
    } else {
        Permissions::VIEW_CHANNEL
    };
    Ok(if granted.contains(required) {
        Ok(SeatRights::default())
    } else {
        Err(Refusal::Forbidden)
    })
}

fn in_guild(facts: &Facts, user_id: UserId, guild_id: GuildId, place: Place, now: i64) -> Decision {
    let channel_id = place.channel_id;
    let Some(room) = facts
        .room(channel_id)?
        .filter(|room| room.guild_id == guild_id)
    else {
        return Ok(Err(Refusal::Unknown));
    };
    let Some(member) = facts.member(guild_id, user_id)? else {
        return Ok(Err(Refusal::Unknown));
    };
    let granted = facts.permissions(channel_id, &room, member, user_id)?;
    let refusal = if place.bot {
        Refusal::Bot
    } else {
        Refusal::Forbidden
    };
    if !granted.contains(Permissions::VIEW_CHANNEL) {
        return Ok(Err(refusal));
    }
    if !granted.contains(Permissions::ADMINISTRATOR) {
        let found = Participation {
            timed_out_until: member.timed_out_until?,
            screening_pending: member.screening_pending?,
            held_until: member.held_until?,
        };
        let restriction = restriction_of(found, now);
        if let (Some(restriction), Err(_)) = (
            restriction,
            check_restriction(restriction, Permissions::CONNECT),
        ) {
            return Ok(Err(Refusal::Restricted(restriction)));
        }
    }
    let required = if place.bot {
        Permissions::CONNECT | Permissions::SPEAK
    } else {
        Permissions::CONNECT
    };
    if !granted.contains(required) {
        return Ok(Err(refusal));
    }
    if place.bot && (room.kind != ChannelType::Voice || room.generator) {
        return Ok(Err(Refusal::Bot));
    }
    if !room.kind.is_voice() {
        return Ok(Err(Refusal::NotVoice));
    }
    let stage = if room.kind == ChannelType::Stage {
        let speaks = moderates_stage(granted) || facts.speaks(channel_id, user_id)?;
        Some(if speaks {
            StageRole::Speaker
        } else {
            StageRole::Listener
        })
    } else {
        None
    };
    let limited = room.user_limit > 0 && !granted.grants(Permissions::MOVE_MEMBERS);
    Ok(Ok(SeatRights {
        moderation: Moderation {
            server_mute: member.server_mute?,
            server_deaf: member.server_deaf?,
        },
        speak_denied: !place.bot && speech_denied(room.kind, granted),
        stream: granted.contains(Permissions::STREAM),
        priority: granted.grants(Permissions::PRIORITY_SPEAKER),
        stage,
        limit: usize::try_from(room.user_limit).ok().filter(|_| limited),
        generator: room.generator && room.kind == ChannelType::Voice,
        encrypted: room.kind == ChannelType::Voice && room.sealed?,
        call: None,
    }))
}

fn in_call(facts: &Facts, user_id: UserId, dm_id: ChannelId) -> Decision {
    let Some(call) = facts
        .call(dm_id)?
        .filter(|call| call.recipients.contains(&user_id))
    else {
        return if facts.astray(user_id) {
            Err(Damaged)
        } else {
            Ok(Err(Refusal::Unknown))
        };
    };
    if !call.group && call.recipients.len() < 2 && facts.any_astray() {
        return Err(Damaged);
    }
    if !call.group && call.with_system {
        return Ok(Err(Refusal::SystemDm));
    }
    if call.saved_notes {
        return Ok(Err(Refusal::SavedNotes));
    }
    if call.encrypted {
        return Ok(Err(Refusal::Encrypted));
    }
    let others = || {
        call.recipients
            .iter()
            .copied()
            .filter(|other| *other != user_id)
    };
    let blocked = |other: &UserId| call.blocked_between(user_id, *other);
    if !call.group && others().any(|other| blocked(&other)) {
        return Ok(Err(Refusal::Forbidden));
    }
    Ok(Ok(SeatRights {
        stream: true,
        encrypted: call.sealed,
        call: Some(CallSeat {
            recipients: call.recipients.clone(),
            group: call.group,
            ring: others().filter(|other| !blocked(other)).collect(),
        }),
        ..SeatRights::default()
    }))
}

#[cfg(test)]
mod tests;
