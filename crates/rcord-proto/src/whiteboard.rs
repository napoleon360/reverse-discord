use crate::ids::{ChannelId, GuildId, UserId};
use serde::{Deserialize, Serialize};

pub const WHITEBOARD_OP: &str = "WHITEBOARD_OP";
pub const WHITEBOARD_PRESENCE: &str = "WHITEBOARD_PRESENCE";
pub const WHITEBOARD_REJECTED: &str = "WHITEBOARD_REJECTED";
pub const WHITEBOARD_WIDTH: i32 = 1600;
pub const WHITEBOARD_HEIGHT: i32 = 900;
pub const WHITEBOARD_POINTS_PER_OP: usize = 256;
pub const WHITEBOARD_POINTS_PER_STROKE: usize = 4_096;
pub const WHITEBOARD_ITEMS_MAX: usize = 2_000;
pub const WHITEBOARD_POINTS_MAX: usize = 120_000;
pub const WHITEBOARD_TEXT_MAX_CHARS: usize = 200;
pub const WHITEBOARD_ID_MAX_CHARS: usize = 32;
pub const WHITEBOARD_LINE_WIDTH_MAX: u16 = 48;
pub const WHITEBOARD_TEXT_SIZE_MIN: u16 = 8;
pub const WHITEBOARD_TEXT_SIZE_MAX: u16 = 96;
pub const WHITEBOARD_VIEWERS_MAX: usize = 25;
pub const WHITEBOARD_DRAW_LIMIT: u32 = 240;
pub const WHITEBOARD_DRAW_WINDOW_SECS: u64 = 10;
pub const WHITEBOARD_CURSOR_LIMIT: u32 = 120;
pub const WHITEBOARD_CURSOR_WINDOW_SECS: u64 = 10;
pub const WHITEBOARD_IDLE_SECS: u64 = 7_200;

pub type Point = [i32; 2];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tool {
    Pen,
    Highlighter,
    Eraser,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShapeKind {
    Line,
    Arrow,
    Rect,
    Ellipse,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum WhiteboardOp {
    Stroke {
        id: String,
        tool: Tool,
        color: String,
        width: u16,
        points: Vec<Point>,
        #[serde(default)]
        done: bool,
    },
    Shape {
        id: String,
        shape: ShapeKind,
        color: String,
        width: u16,
        from: Point,
        to: Point,
    },
    Text {
        id: String,
        color: String,
        size: u16,
        at: Point,
        text: String,
    },
    Remove {
        id: String,
    },
    Clear,
    Cursor {
        x: i32,
        y: i32,
    },
}

impl WhiteboardOp {
    pub fn is_cursor(&self) -> bool {
        matches!(self, Self::Cursor { .. })
    }

    pub fn item_id(&self) -> Option<&str> {
        match self {
            Self::Stroke { id, .. }
            | Self::Shape { id, .. }
            | Self::Text { id, .. }
            | Self::Remove { id } => Some(id),
            Self::Clear | Self::Cursor { .. } => None,
        }
    }

    pub fn point_count(&self) -> usize {
        match self {
            Self::Stroke { points, .. } => points.len(),
            Self::Shape { .. } => 2,
            Self::Text { .. } => 1,
            Self::Remove { .. } | Self::Clear | Self::Cursor { .. } => 0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WhiteboardOpRequest {
    pub channel_id: ChannelId,
    pub op: WhiteboardOp,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seq: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WhiteboardOpEvent {
    pub channel_id: ChannelId,
    pub user_id: UserId,
    pub op: WhiteboardOp,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WhiteboardRejectedEvent {
    pub channel_id: ChannelId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seq: Option<u64>,
    pub reason: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WhiteboardPresenceEvent {
    pub channel_id: ChannelId,
    pub viewers: Vec<UserId>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WhiteboardItem {
    pub author_id: UserId,
    pub op: WhiteboardOp,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WhiteboardSnapshot {
    pub channel_id: ChannelId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guild_id: Option<GuildId>,
    pub opened_by: UserId,
    pub items: Vec<WhiteboardItem>,
    pub viewers: Vec<UserId>,
    pub can_draw: bool,
    pub can_moderate: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpIssue {
    Id,
    Color,
    Width,
    Points,
    Coordinates,
    Text,
    Size,
}

impl OpIssue {
    pub fn reason(self) -> &'static str {
        match self {
            Self::Id => "invalid_id",
            Self::Color => "invalid_color",
            Self::Width => "invalid_width",
            Self::Points => "invalid_points",
            Self::Coordinates => "out_of_bounds",
            Self::Text => "invalid_text",
            Self::Size => "invalid_size",
        }
    }
}

pub fn is_board_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= WHITEBOARD_ID_MAX_CHARS
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
}

pub fn is_board_color(color: &str) -> bool {
    let bytes = color.as_bytes();
    bytes.len() == 7 && bytes[0] == b'#' && bytes[1..].iter().all(u8::is_ascii_hexdigit)
}

pub fn on_board(point: Point) -> bool {
    (0..=WHITEBOARD_WIDTH).contains(&point[0]) && (0..=WHITEBOARD_HEIGHT).contains(&point[1])
}

fn check_line(id: &str, color: &str, width: u16) -> Result<(), OpIssue> {
    if !is_board_id(id) {
        return Err(OpIssue::Id);
    }
    if !is_board_color(color) {
        return Err(OpIssue::Color);
    }
    if !(1..=WHITEBOARD_LINE_WIDTH_MAX).contains(&width) {
        return Err(OpIssue::Width);
    }
    Ok(())
}

pub fn validated_op(op: &WhiteboardOp) -> Result<(), OpIssue> {
    match op {
        WhiteboardOp::Stroke {
            id,
            color,
            width,
            points,
            done,
            ..
        } => {
            check_line(id, color, *width)?;
            if points.len() > WHITEBOARD_POINTS_PER_OP || (points.is_empty() && !done) {
                return Err(OpIssue::Points);
            }
            if !points.iter().copied().all(on_board) {
                return Err(OpIssue::Coordinates);
            }
            Ok(())
        }
        WhiteboardOp::Shape {
            id,
            color,
            width,
            from,
            to,
            ..
        } => {
            check_line(id, color, *width)?;
            if !on_board(*from) || !on_board(*to) {
                return Err(OpIssue::Coordinates);
            }
            Ok(())
        }
        WhiteboardOp::Text {
            id,
            color,
            size,
            at,
            text,
        } => {
            if !is_board_id(id) {
                return Err(OpIssue::Id);
            }
            if !is_board_color(color) {
                return Err(OpIssue::Color);
            }
            if !(WHITEBOARD_TEXT_SIZE_MIN..=WHITEBOARD_TEXT_SIZE_MAX).contains(size) {
                return Err(OpIssue::Size);
            }
            if !on_board(*at) {
                return Err(OpIssue::Coordinates);
            }
            let length = text.chars().count();
            if text.trim().is_empty()
                || length > WHITEBOARD_TEXT_MAX_CHARS
                || text.chars().any(char::is_control)
            {
                return Err(OpIssue::Text);
            }
            Ok(())
        }
        WhiteboardOp::Remove { id } => {
            if is_board_id(id) {
                Ok(())
            } else {
                Err(OpIssue::Id)
            }
        }
        WhiteboardOp::Clear => Ok(()),
        WhiteboardOp::Cursor { x, y } => {
            if on_board([*x, *y]) {
                Ok(())
            } else {
                Err(OpIssue::Coordinates)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn stroke(points: Vec<Point>) -> WhiteboardOp {
        WhiteboardOp::Stroke {
            id: "a-1".into(),
            tool: Tool::Pen,
            color: "#ff8800".into(),
            width: 4,
            points,
            done: false,
        }
    }

    #[test]
    fn ops_travel_as_light_tagged_json() {
        let op: WhiteboardOp = serde_json::from_value(json!({
            "kind": "stroke", "id": "u1-7", "tool": "highlighter", "color": "#00ff00",
            "width": 12, "points": [[10, 20], [30, 40]]
        }))
        .expect("stroke");
        assert_eq!(op.point_count(), 2);
        assert_eq!(op.item_id(), Some("u1-7"));
        let cursor = serde_json::to_value(WhiteboardOp::Cursor { x: 5, y: 6 }).expect("cursor");
        assert_eq!(cursor, json!({ "kind": "cursor", "x": 5, "y": 6 }));
        let request: WhiteboardOpRequest = serde_json::from_value(json!({
            "channel_id": "42", "op": { "kind": "clear" }
        }))
        .expect("request");
        assert_eq!(request.op, WhiteboardOp::Clear);
        assert!(serde_json::from_value::<WhiteboardOp>(json!({ "kind": "fill" })).is_err());
    }

    #[test]
    fn strokes_are_bounded_in_points_coordinates_colour_and_width() {
        assert_eq!(validated_op(&stroke(vec![[0, 0], [1600, 900]])), Ok(()));
        assert_eq!(validated_op(&stroke(Vec::new())), Err(OpIssue::Points));
        assert_eq!(
            validated_op(&stroke(vec![[1, 1]; WHITEBOARD_POINTS_PER_OP + 1])),
            Err(OpIssue::Points)
        );
        assert_eq!(
            validated_op(&stroke(vec![[-1, 0]])),
            Err(OpIssue::Coordinates)
        );
        assert_eq!(
            validated_op(&stroke(vec![[0, 901]])),
            Err(OpIssue::Coordinates)
        );
        let finished = WhiteboardOp::Stroke {
            id: "a-1".into(),
            tool: Tool::Eraser,
            color: "#000000".into(),
            width: 20,
            points: Vec::new(),
            done: true,
        };
        assert_eq!(validated_op(&finished), Ok(()));
        for (color, width, issue) in [
            ("red", 4, OpIssue::Color),
            ("#12345g", 4, OpIssue::Color),
            ("#123456", 0, OpIssue::Width),
            ("#123456", WHITEBOARD_LINE_WIDTH_MAX + 1, OpIssue::Width),
        ] {
            let op = WhiteboardOp::Shape {
                id: "s".into(),
                shape: ShapeKind::Rect,
                color: color.into(),
                width,
                from: [0, 0],
                to: [10, 10],
            };
            assert_eq!(validated_op(&op), Err(issue), "{color} {width}");
        }
    }

    #[test]
    fn text_ids_and_cursors_are_checked() {
        let text = |value: &str, size: u16| WhiteboardOp::Text {
            id: "t-1".into(),
            color: "#ffffff".into(),
            size,
            at: [100, 100],
            text: value.into(),
        };
        assert_eq!(validated_op(&text("Bonjour", 24)), Ok(()));
        assert_eq!(validated_op(&text("   ", 24)), Err(OpIssue::Text));
        assert_eq!(validated_op(&text("a\u{0}b", 24)), Err(OpIssue::Text));
        assert_eq!(
            validated_op(&text(&"é".repeat(WHITEBOARD_TEXT_MAX_CHARS + 1), 24)),
            Err(OpIssue::Text)
        );
        assert_eq!(validated_op(&text("ok", 4)), Err(OpIssue::Size));
        assert_eq!(
            validated_op(&WhiteboardOp::Remove {
                id: "bad id".into()
            }),
            Err(OpIssue::Id)
        );
        assert_eq!(
            validated_op(&WhiteboardOp::Remove {
                id: "x".repeat(WHITEBOARD_ID_MAX_CHARS + 1)
            }),
            Err(OpIssue::Id)
        );
        assert_eq!(
            validated_op(&WhiteboardOp::Cursor { x: 1600, y: 900 }),
            Ok(())
        );
        assert_eq!(
            validated_op(&WhiteboardOp::Cursor { x: 1601, y: 0 }),
            Err(OpIssue::Coordinates)
        );
        assert!(WhiteboardOp::Cursor { x: 0, y: 0 }.is_cursor());
        assert_eq!(OpIssue::Coordinates.reason(), "out_of_bounds");
    }
}
