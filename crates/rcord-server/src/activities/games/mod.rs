pub mod bots;
pub mod chess;
pub mod clock;
pub mod connect4;
pub mod duel;
pub mod poker;
pub mod sketch;
pub mod trivia;

#[cfg(test)]
mod props;
#[cfg(test)]
mod solo;

use rcord_proto::activity::{
    ActivityPhase, GameError, CHESS_ACTIVITY, CONNECT4_ACTIVITY, POKER_ACTIVITY, SKETCH_ACTIVITY,
    TRIVIA_ACTIVITY,
};
use rcord_proto::ids::UserId;
use serde_json::Value;
use std::time::Instant;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Member {
    pub user_id: UserId,
    pub player: bool,
    pub connected: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Table {
    pub host_id: UserId,
    pub members: Vec<Member>,
    pub now: Instant,
    pub wall_ms: i64,
    pub coin: bool,
}

impl Table {
    pub fn players(&self) -> Vec<UserId> {
        self.members
            .iter()
            .filter(|member| member.player)
            .map(|member| member.user_id)
            .collect()
    }

    pub fn is_player(&self, user_id: UserId) -> bool {
        self.members
            .iter()
            .any(|member| member.player && member.user_id == user_id)
    }

    pub fn is_member(&self, user_id: UserId) -> bool {
        self.members.iter().any(|member| member.user_id == user_id)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum GameEffect {
    Public,
    Private(UserId),
    Journal,
    Phase(ActivityPhase),
    Settings(Value),
    Concluded(Value),
    Think(bots::BotRequest),
}

pub trait GameEngine: Send {
    fn apply(
        &mut self,
        user_id: UserId,
        action: &Value,
        table: &Table,
    ) -> Result<Vec<GameEffect>, GameError>;

    fn state_for(&self, viewer: UserId, journal_from: usize, table: &Table) -> Value;

    fn tick(&mut self, table: &Table) -> Vec<GameEffect>;

    fn roster(&mut self, table: &Table) -> Vec<GameEffect>;

    fn journal_len(&self) -> usize;

    fn journal_key(&self) -> u64;

    fn summary(&self, table: &Table) -> Value;

    fn options(&self) -> Value;

    fn phase(&self) -> ActivityPhase;

    fn holds(&self, user_id: UserId) -> bool;

    fn delta_for(&self, viewer: UserId, journal_from: usize, table: &Table) -> Value {
        self.state_for(viewer, journal_from, table)
    }

    fn thinking(&self) -> Option<u64> {
        None
    }

    fn bot_answer(
        &mut self,
        _token: u64,
        _answer: bots::BotAnswer,
        _table: &Table,
    ) -> Vec<GameEffect> {
        Vec::new()
    }

    fn import(
        &mut self,
        _user_id: UserId,
        _raw: &str,
        _table: &Table,
    ) -> Result<Vec<GameEffect>, GameError> {
        Err(GameError::Disabled)
    }
}

pub fn create(
    activity_id: &str,
    settings: &Value,
    engines: bots::Engines,
) -> Option<Box<dyn GameEngine>> {
    match activity_id {
        CONNECT4_ACTIVITY => Some(Box::new(duel::Duel::<connect4::Connect4>::new(
            settings, engines,
        ))),
        CHESS_ACTIVITY => Some(Box::new(duel::Duel::<chess::Chess>::new(settings, engines))),
        SKETCH_ACTIVITY => Some(Box::new(sketch::Sketch::new(settings))),
        TRIVIA_ACTIVITY => Some(Box::new(trivia::Trivia::new(settings))),
        POKER_ACTIVITY => Some(Box::new(poker::Poker::new(settings))),
        _ => None,
    }
}

pub fn wall_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}
