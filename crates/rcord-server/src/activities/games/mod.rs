pub mod chess;
pub mod clock;
pub mod connect4;
pub mod duel;

#[cfg(test)]
mod props;

use rcord_proto::activity::{ActivityPhase, GameError, CHESS_ACTIVITY, CONNECT4_ACTIVITY};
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
    Phase(ActivityPhase),
    Settings(Value),
    Concluded(Value),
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
}

pub fn create(activity_id: &str, settings: &Value) -> Option<Box<dyn GameEngine>> {
    match activity_id {
        CONNECT4_ACTIVITY => Some(Box::new(duel::Duel::<connect4::Connect4>::new(settings))),
        CHESS_ACTIVITY => Some(Box::new(duel::Duel::<chess::Chess>::new(settings))),
        _ => None,
    }
}

pub fn wall_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}
