use crate::gateway::dispatcher::GatewayEvent;
use crate::gateway::voice_verdict::Sight;
use crate::state::AppState;
use rcord_proto::ids::{ChannelId, GuildId, UserId};
use rcord_proto::whiteboard::{
    validated_op, OpIssue, WhiteboardItem, WhiteboardOp, WhiteboardOpEvent, WhiteboardOpRequest,
    WhiteboardPresenceEvent, WhiteboardRejectedEvent, WhiteboardSnapshot, WHITEBOARD_CURSOR_LIMIT,
    WHITEBOARD_CURSOR_WINDOW_SECS, WHITEBOARD_DRAW_LIMIT, WHITEBOARD_DRAW_WINDOW_SECS,
    WHITEBOARD_IDLE_SECS, WHITEBOARD_ITEMS_MAX, WHITEBOARD_OP, WHITEBOARD_POINTS_MAX,
    WHITEBOARD_POINTS_PER_STROKE, WHITEBOARD_PRESENCE, WHITEBOARD_REJECTED, WHITEBOARD_VIEWERS_MAX,
};
use std::collections::{BTreeMap, HashMap};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use tracing::warn;

pub const BOARDS_PER_USER: usize = 3;
const REJECTION_WINDOW: Duration = Duration::from_secs(2);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Seat {
    pub can_draw: bool,
    pub can_moderate: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rejection {
    NotJoined,
    ReadOnly,
    Invalid(OpIssue),
    Foreign,
    BoardFull,
    Forbidden,
    RateLimited,
}

impl Rejection {
    pub fn reason(self) -> &'static str {
        match self {
            Self::NotJoined => "not_joined",
            Self::ReadOnly => "read_only",
            Self::Invalid(issue) => issue.reason(),
            Self::Foreign => "foreign_item",
            Self::BoardFull => "board_full",
            Self::Forbidden => "forbidden",
            Self::RateLimited => "rate_limited",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JoinRefusal {
    Crowded,
    TooManyBoards,
}

struct Board {
    guild_id: Option<GuildId>,
    opened_by: UserId,
    viewers: BTreeMap<UserId, Seat>,
    items: Vec<WhiteboardItem>,
    points: usize,
    touched: Instant,
}

impl Board {
    fn snapshot(&self, channel_id: ChannelId, user_id: UserId) -> WhiteboardSnapshot {
        let seat = self.viewers.get(&user_id).copied().unwrap_or(Seat {
            can_draw: false,
            can_moderate: false,
        });
        WhiteboardSnapshot {
            channel_id,
            guild_id: self.guild_id,
            opened_by: self.opened_by,
            items: self.items.clone(),
            viewers: self.viewers.keys().copied().collect(),
            can_draw: seat.can_draw,
            can_moderate: seat.can_moderate || self.opened_by == user_id,
        }
    }

    fn others(&self, user_id: UserId) -> Vec<UserId> {
        self.viewers
            .keys()
            .copied()
            .filter(|viewer| *viewer != user_id)
            .collect()
    }

    fn position(&self, id: &str) -> Option<usize> {
        self.items
            .iter()
            .position(|item| item.op.item_id() == Some(id))
    }

    fn room_for(&self, added_points: usize, added_items: usize) -> Result<(), Rejection> {
        if self.points + added_points > WHITEBOARD_POINTS_MAX
            || self.items.len() + added_items > WHITEBOARD_ITEMS_MAX
        {
            Err(Rejection::BoardFull)
        } else {
            Ok(())
        }
    }

    fn append_stroke(
        &mut self,
        index: usize,
        user_id: UserId,
        incoming: &[[i32; 2]],
        finished: bool,
    ) -> Result<(), Rejection> {
        if self.items[index].author_id != user_id {
            return Err(Rejection::Foreign);
        }
        self.room_for(incoming.len(), 0)?;
        let WhiteboardOp::Stroke { points, done, .. } = &mut self.items[index].op else {
            return Err(Rejection::Foreign);
        };
        if *done || points.len() + incoming.len() > WHITEBOARD_POINTS_PER_STROKE {
            return Err(Rejection::Foreign);
        }
        points.extend_from_slice(incoming);
        *done = finished;
        self.points += incoming.len();
        Ok(())
    }

    fn place(&mut self, user_id: UserId, op: &WhiteboardOp) -> Result<(), Rejection> {
        let Some(id) = op.item_id() else {
            return Err(Rejection::Forbidden);
        };
        if let WhiteboardOp::Stroke { points, done, .. } = op {
            if let Some(index) = self.position(id) {
                return self.append_stroke(index, user_id, points, *done);
            }
        }
        match self.position(id) {
            Some(index) => {
                let existing = &self.items[index];
                let same_kind = std::mem::discriminant(&existing.op) == std::mem::discriminant(op);
                if existing.author_id != user_id || !same_kind {
                    return Err(Rejection::Foreign);
                }
                let previous = existing.op.point_count();
                let next = op.point_count();
                if next > previous {
                    self.room_for(next - previous, 0)?;
                }
                self.points = self.points + next - previous;
                self.items[index].op = op.clone();
            }
            None => {
                self.room_for(op.point_count(), 1)?;
                self.points += op.point_count();
                self.items.push(WhiteboardItem {
                    author_id: user_id,
                    op: op.clone(),
                });
            }
        }
        Ok(())
    }

    fn apply(&mut self, user_id: UserId, op: &WhiteboardOp) -> Result<bool, Rejection> {
        let seat = *self.viewers.get(&user_id).ok_or(Rejection::NotJoined)?;
        validated_op(op).map_err(Rejection::Invalid)?;
        if op.is_cursor() {
            return Ok(true);
        }
        if !seat.can_draw {
            return Err(Rejection::ReadOnly);
        }
        let moderates = seat.can_moderate || self.opened_by == user_id;
        self.touched = Instant::now();
        match op {
            WhiteboardOp::Remove { id } => {
                let Some(index) = self.position(id) else {
                    return Ok(false);
                };
                if self.items[index].author_id != user_id && !moderates {
                    return Err(Rejection::Forbidden);
                }
                let removed = self.items.remove(index);
                self.points -= removed.op.point_count();
                Ok(true)
            }
            WhiteboardOp::Clear => {
                if !moderates {
                    return Err(Rejection::Forbidden);
                }
                self.items.clear();
                self.points = 0;
                Ok(true)
            }
            _ => self.place(user_id, op).map(|()| true),
        }
    }
}

#[derive(Default)]
pub struct WhiteboardHub {
    boards: Mutex<HashMap<ChannelId, Board>>,
}

pub type Departures = Vec<(ChannelId, Vec<UserId>)>;

impl WhiteboardHub {
    fn boards(&self) -> MutexGuard<'_, HashMap<ChannelId, Board>> {
        self.boards.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn join(
        &self,
        channel_id: ChannelId,
        guild_id: Option<GuildId>,
        user_id: UserId,
        seat: Seat,
    ) -> Result<(WhiteboardSnapshot, Vec<UserId>), JoinRefusal> {
        let mut boards = self.boards();
        let joined_elsewhere = boards
            .iter()
            .filter(|(id, board)| **id != channel_id && board.viewers.contains_key(&user_id))
            .count();
        if joined_elsewhere >= BOARDS_PER_USER {
            return Err(JoinRefusal::TooManyBoards);
        }
        let board = boards.entry(channel_id).or_insert_with(|| Board {
            guild_id,
            opened_by: user_id,
            viewers: BTreeMap::new(),
            items: Vec::new(),
            points: 0,
            touched: Instant::now(),
        });
        if !board.viewers.contains_key(&user_id) && board.viewers.len() >= WHITEBOARD_VIEWERS_MAX {
            return Err(JoinRefusal::Crowded);
        }
        board.viewers.insert(user_id, seat);
        board.touched = Instant::now();
        Ok((board.snapshot(channel_id, user_id), board.others(user_id)))
    }

    pub fn snapshot(&self, channel_id: ChannelId, user_id: UserId) -> Option<WhiteboardSnapshot> {
        let boards = self.boards();
        let board = boards.get(&channel_id)?;
        board
            .viewers
            .contains_key(&user_id)
            .then(|| board.snapshot(channel_id, user_id))
    }

    pub fn only_watches(&self, channel_id: ChannelId, user_id: UserId) {
        if let Some(seat) = self
            .boards()
            .get_mut(&channel_id)
            .and_then(|board| board.viewers.get_mut(&user_id))
        {
            seat.can_draw = false;
        }
    }

    pub fn follow_rights(&self, channel_id: ChannelId, user_id: UserId, rights: Seat) {
        if let Some(seat) = self
            .boards()
            .get_mut(&channel_id)
            .and_then(|board| board.viewers.get_mut(&user_id))
        {
            *seat = rights;
        }
    }

    pub fn viewers(&self, channel_id: ChannelId) -> Vec<UserId> {
        self.boards()
            .get(&channel_id)
            .map(|board| board.viewers.keys().copied().collect())
            .unwrap_or_default()
    }

    pub fn leave(&self, channel_id: ChannelId, user_id: UserId) -> Option<Vec<UserId>> {
        let mut boards = self.boards();
        let board = boards.get_mut(&channel_id)?;
        board.viewers.remove(&user_id)?;
        let remaining: Vec<UserId> = board.viewers.keys().copied().collect();
        if remaining.is_empty() {
            boards.remove(&channel_id);
        }
        Some(remaining)
    }

    pub fn forget(&self, user_id: UserId) -> Departures {
        self.retain_viewers(|viewer| viewer != user_id, None)
    }

    pub fn evict(&self, channel_id: ChannelId, user_id: UserId) -> Departures {
        match self.leave(channel_id, user_id) {
            Some(remaining) if !remaining.is_empty() => vec![(channel_id, remaining)],
            _ => Departures::new(),
        }
    }

    pub fn evict_guild_member(&self, guild_id: GuildId, user_id: UserId) -> Vec<ChannelId> {
        let mut boards = self.boards();
        let mut left = Vec::new();
        boards.retain(|channel_id, board| {
            if board.guild_id == Some(guild_id) && board.viewers.remove(&user_id).is_some() {
                left.push(*channel_id);
            }
            !board.viewers.is_empty()
        });
        left
    }

    pub fn sights(&self) -> Vec<Sight> {
        let boards = self.boards();
        boards
            .iter()
            .filter_map(|(channel_id, board)| Some((*channel_id, board.guild_id?, board)))
            .flat_map(|(channel_id, guild_id, board)| {
                board.viewers.keys().map(move |user_id| Sight {
                    user_id: *user_id,
                    guild_id,
                    channel_id,
                    connects: false,
                })
            })
            .collect()
    }

    pub fn shows(&self, channel_id: ChannelId, user_id: UserId) -> bool {
        self.boards()
            .get(&channel_id)
            .is_some_and(|board| board.viewers.contains_key(&user_id))
    }

    pub fn sweep(&self, connected: impl Fn(UserId) -> bool, idle: Duration) -> Departures {
        self.retain_viewers(connected, Some(idle))
    }

    fn retain_viewers(&self, keep: impl Fn(UserId) -> bool, idle: Option<Duration>) -> Departures {
        let mut boards = self.boards();
        let now = Instant::now();
        let mut departures = Departures::new();
        boards.retain(|channel_id, board| {
            let expired =
                idle.is_some_and(|limit| now.saturating_duration_since(board.touched) >= limit);
            let previous: Vec<UserId> = board.viewers.keys().copied().collect();
            if expired {
                board.viewers.clear();
            } else {
                board.viewers.retain(|viewer, _| keep(*viewer));
            }
            if board.viewers.len() != previous.len() {
                let notified = if expired {
                    previous
                } else {
                    board.viewers.keys().copied().collect()
                };
                if !notified.is_empty() {
                    departures.push((*channel_id, notified));
                }
            }
            !board.viewers.is_empty()
        });
        departures
    }

    pub fn apply(
        &self,
        channel_id: ChannelId,
        user_id: UserId,
        op: &WhiteboardOp,
    ) -> Result<Vec<UserId>, Rejection> {
        let mut boards = self.boards();
        let board = boards.get_mut(&channel_id).ok_or(Rejection::NotJoined)?;
        if board.apply(user_id, op)? {
            Ok(board.others(user_id))
        } else {
            Ok(Vec::new())
        }
    }

    pub fn board_count(&self) -> usize {
        self.boards().len()
    }
}

pub fn announce_presence(state: &AppState, channel_id: ChannelId, recipients: &[UserId]) {
    let event = WhiteboardPresenceEvent {
        channel_id,
        viewers: state.whiteboards.viewers(channel_id),
    };
    let payload = GatewayEvent::payload(&event);
    for delivery in GatewayEvent::users(recipients, WHITEBOARD_PRESENCE, &payload) {
        let _ = state.events.send(delivery);
    }
}

pub fn announce_departures(state: &AppState, departures: &Departures) {
    for (channel_id, remaining) in departures {
        announce_presence(state, *channel_id, remaining);
    }
}

fn reject(state: &AppState, user_id: UserId, request: &WhiteboardOpRequest, rejection: Rejection) {
    if state
        .throttle(
            &format!("whiteboard-rejected:{user_id}"),
            1,
            REJECTION_WINDOW,
        )
        .is_err()
    {
        return;
    }
    let event = WhiteboardRejectedEvent {
        channel_id: request.channel_id,
        seq: request.seq,
        reason: rejection.reason().into(),
    };
    let _ = state.events.send(GatewayEvent::user(
        user_id,
        WHITEBOARD_REJECTED,
        GatewayEvent::payload(&event),
    ));
}

pub fn relay(state: &AppState, user_id: UserId, data: Option<serde_json::Value>) {
    let Some(request) =
        data.and_then(|value| serde_json::from_value::<WhiteboardOpRequest>(value).ok())
    else {
        warn!("invalid whiteboard op");
        return;
    };
    let cursor = request.op.is_cursor();
    let (key, limit, window) = if cursor {
        (
            format!("whiteboard-cursor:{user_id}"),
            WHITEBOARD_CURSOR_LIMIT,
            WHITEBOARD_CURSOR_WINDOW_SECS,
        )
    } else {
        (
            format!("whiteboard-draw:{user_id}"),
            WHITEBOARD_DRAW_LIMIT,
            WHITEBOARD_DRAW_WINDOW_SECS,
        )
    };
    if state
        .throttle(&key, limit, Duration::from_secs(window))
        .is_err()
    {
        if !cursor {
            reject(state, user_id, &request, Rejection::RateLimited);
        }
        return;
    }
    match state
        .whiteboards
        .apply(request.channel_id, user_id, &request.op)
    {
        Ok(recipients) => {
            if recipients.is_empty() {
                return;
            }
            let event = WhiteboardOpEvent {
                channel_id: request.channel_id,
                user_id,
                op: request.op,
            };
            let payload = GatewayEvent::payload(&event);
            for delivery in GatewayEvent::users(&recipients, WHITEBOARD_OP, &payload) {
                let _ = state.events.send(delivery);
            }
        }
        Err(rejection) => {
            if !cursor {
                reject(state, user_id, &request, rejection);
            }
        }
    }
}

pub fn sweep(state: &AppState) -> usize {
    let departures = state.whiteboards.sweep(
        crate::gateway::presence::is_connected,
        Duration::from_secs(WHITEBOARD_IDLE_SECS),
    );
    announce_departures(state, &departures);
    departures.len()
}

pub fn forget(state: &AppState, user_id: UserId) {
    let departures = state.whiteboards.forget(user_id);
    announce_departures(state, &departures);
}

pub fn evict(state: &AppState, channel_id: ChannelId, user_id: UserId) {
    let departures = state.whiteboards.evict(channel_id, user_id);
    announce_departures(state, &departures);
    announce_presence(state, channel_id, &[user_id]);
}

pub fn evict_guild_member(state: &AppState, guild_id: GuildId, user_id: UserId) {
    for channel_id in state.whiteboards.evict_guild_member(guild_id, user_id) {
        let mut recipients = state.whiteboards.viewers(channel_id);
        recipients.push(user_id);
        announce_presence(state, channel_id, &recipients);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rcord_proto::whiteboard::{ShapeKind, Tool};

    const OWNER: UserId = UserId::from_u64(1);
    const GUEST: UserId = UserId::from_u64(2);
    const VIEWER: UserId = UserId::from_u64(3);
    const BOARD: ChannelId = ChannelId::from_u64(50);
    const DRAW: Seat = Seat {
        can_draw: true,
        can_moderate: false,
    };

    fn stroke(id: &str, points: Vec<[i32; 2]>, done: bool) -> WhiteboardOp {
        WhiteboardOp::Stroke {
            id: id.into(),
            tool: Tool::Pen,
            color: "#ff0000".into(),
            width: 3,
            points,
            done,
        }
    }

    fn rect(id: &str, to: [i32; 2]) -> WhiteboardOp {
        WhiteboardOp::Shape {
            id: id.into(),
            shape: ShapeKind::Rect,
            color: "#00ff00".into(),
            width: 2,
            from: [0, 0],
            to,
        }
    }

    fn hub() -> WhiteboardHub {
        let hub = WhiteboardHub::default();
        hub.join(BOARD, None, OWNER, DRAW).expect("owner joins");
        hub.join(BOARD, None, GUEST, DRAW).expect("guest joins");
        hub.join(
            BOARD,
            None,
            VIEWER,
            Seat {
                can_draw: false,
                can_moderate: false,
            },
        )
        .expect("viewer joins");
        hub
    }

    #[test]
    fn strokes_grow_by_segments_and_reach_the_other_viewers_only() {
        let hub = hub();
        assert_eq!(
            hub.apply(BOARD, GUEST, &stroke("g-1", vec![[1, 1], [2, 2]], false)),
            Ok(vec![OWNER, VIEWER])
        );
        hub.apply(BOARD, GUEST, &stroke("g-1", vec![[3, 3]], true))
            .expect("segment");
        let snapshot = hub.snapshot(BOARD, VIEWER).expect("snapshot");
        assert_eq!(snapshot.items.len(), 1);
        assert_eq!(snapshot.items[0].op.point_count(), 3);
        assert!(!snapshot.can_draw);
        assert_eq!(
            hub.apply(BOARD, GUEST, &stroke("g-1", vec![[4, 4]], false)),
            Err(Rejection::Foreign)
        );
        assert_eq!(
            hub.apply(BOARD, OWNER, &stroke("g-1", vec![[4, 4]], false)),
            Err(Rejection::Foreign)
        );
        assert_eq!(
            hub.apply(BOARD, VIEWER, &stroke("v-1", vec![[4, 4]], false)),
            Err(Rejection::ReadOnly)
        );
        assert_eq!(
            hub.apply(BOARD, VIEWER, &WhiteboardOp::Cursor { x: 5, y: 5 }),
            Ok(vec![OWNER, GUEST])
        );
        assert_eq!(
            hub.apply(ChannelId::from_u64(99), GUEST, &WhiteboardOp::Clear),
            Err(Rejection::NotJoined)
        );
        assert_eq!(
            hub.apply(BOARD, GUEST, &stroke("bad", vec![[-5, 0]], false)),
            Err(Rejection::Invalid(OpIssue::Coordinates))
        );
    }

    #[test]
    fn shapes_are_replaced_by_their_author_and_removed_or_cleared_by_the_right_people() {
        let hub = hub();
        hub.apply(BOARD, GUEST, &rect("g-r", [10, 10]))
            .expect("rect");
        hub.apply(BOARD, GUEST, &rect("g-r", [300, 200]))
            .expect("resized");
        assert_eq!(
            hub.apply(BOARD, OWNER, &rect("g-r", [1, 1])),
            Err(Rejection::Foreign)
        );
        let snapshot = hub.snapshot(BOARD, OWNER).expect("snapshot");
        assert_eq!(snapshot.items.len(), 1);
        assert_eq!(snapshot.items[0].op, rect("g-r", [300, 200]));
        assert!(snapshot.can_moderate);
        hub.apply(BOARD, OWNER, &stroke("o-1", vec![[9, 9]], true))
            .expect("owner stroke");
        assert_eq!(
            hub.apply(BOARD, GUEST, &WhiteboardOp::Remove { id: "o-1".into() }),
            Err(Rejection::Forbidden)
        );
        assert_eq!(
            hub.apply(BOARD, GUEST, &WhiteboardOp::Clear),
            Err(Rejection::Forbidden)
        );
        assert_eq!(
            hub.apply(BOARD, GUEST, &WhiteboardOp::Remove { id: "g-r".into() }),
            Ok(vec![OWNER, VIEWER])
        );
        assert_eq!(
            hub.apply(BOARD, GUEST, &WhiteboardOp::Remove { id: "g-r".into() }),
            Ok(Vec::new())
        );
        assert_eq!(
            hub.apply(BOARD, OWNER, &WhiteboardOp::Clear),
            Ok(vec![GUEST, VIEWER])
        );
        assert!(hub
            .snapshot(BOARD, GUEST)
            .expect("snapshot")
            .items
            .is_empty());
    }

    #[test]
    fn a_board_is_bounded_and_disappears_with_its_last_viewer() {
        let hub = hub();
        for index in 0..WHITEBOARD_ITEMS_MAX {
            hub.apply(
                BOARD,
                GUEST,
                &stroke(&format!("s{index}"), vec![[1, 1]], true),
            )
            .expect("within the item budget");
        }
        assert_eq!(
            hub.apply(BOARD, GUEST, &stroke("one-more", vec![[1, 1]], true)),
            Err(Rejection::BoardFull)
        );
        assert_eq!(hub.leave(BOARD, VIEWER), Some(vec![OWNER, GUEST]));
        assert_eq!(hub.leave(BOARD, VIEWER), None);
        assert_eq!(hub.forget(GUEST), vec![(BOARD, vec![OWNER])]);
        assert_eq!(hub.board_count(), 1);
        assert_eq!(hub.leave(BOARD, OWNER), Some(Vec::new()));
        assert_eq!(hub.board_count(), 0);
        assert!(hub.snapshot(BOARD, OWNER).is_none());
    }

    #[test]
    fn viewers_are_capped_per_board_and_boards_per_viewer() {
        let hub = WhiteboardHub::default();
        for index in 0..WHITEBOARD_VIEWERS_MAX as u64 {
            hub.join(BOARD, None, UserId::from_u64(100 + index), DRAW)
                .expect("room left");
        }
        assert_eq!(
            hub.join(BOARD, None, UserId::from_u64(999), DRAW)
                .map(|_| ()),
            Err(JoinRefusal::Crowded)
        );
        assert!(hub.join(BOARD, None, UserId::from_u64(100), DRAW).is_ok());
        for index in 0..BOARDS_PER_USER as u64 {
            hub.join(ChannelId::from_u64(60 + index), None, OWNER, DRAW)
                .expect("own board");
        }
        assert_eq!(
            hub.join(ChannelId::from_u64(70), None, OWNER, DRAW)
                .map(|_| ()),
            Err(JoinRefusal::TooManyBoards)
        );
        let departures = hub.sweep(|viewer| viewer != OWNER, Duration::from_secs(3_600));
        assert!(departures.is_empty());
        assert_eq!(hub.board_count(), 1);
        let closed = hub.sweep(|_| true, Duration::ZERO);
        assert_eq!(closed.len(), 1);
        assert_eq!(closed[0].1.len(), WHITEBOARD_VIEWERS_MAX);
        assert_eq!(hub.board_count(), 0);
    }
}
