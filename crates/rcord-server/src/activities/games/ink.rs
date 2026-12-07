use rcord_proto::activity::GameError;
use rcord_proto::whiteboard::{
    is_board_color, validated_op, WhiteboardOp, WHITEBOARD_POINTS_PER_STROKE,
};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InkLimits {
    pub per_action: usize,
    pub points: usize,
    pub items: usize,
    pub ops: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ink {
    pub ops: usize,
    pub strokes: HashMap<String, usize>,
    pub removed: HashSet<String>,
    pub points: usize,
    pub background: String,
}

impl Ink {
    pub fn new(background: &str) -> Self {
        Self {
            ops: 0,
            strokes: HashMap::new(),
            removed: HashSet::new(),
            points: 0,
            background: background.to_string(),
        }
    }

    pub fn absorb(
        &mut self,
        raw: Option<&Value>,
        limits: InkLimits,
    ) -> Result<Vec<Value>, GameError> {
        let ops = raw
            .and_then(Value::as_array)
            .filter(|ops| !ops.is_empty() && ops.len() <= limits.per_action)
            .ok_or(GameError::Malformed)?;
        let mut accepted: Vec<Value> = Vec::with_capacity(ops.len());
        let mut points = self.points;
        let mut strokes = self.strokes.clone();
        let mut removed = self.removed.clone();
        let mut background = None;
        for raw in ops {
            if raw.get("kind").and_then(Value::as_str) == Some("restore") {
                let id = raw
                    .get("id")
                    .and_then(Value::as_str)
                    .filter(|id| removed.contains(*id))
                    .ok_or(GameError::Malformed)?;
                removed.remove(id);
                accepted.push(json!({ "kind": "restore", "id": id }));
                continue;
            }
            if raw.get("kind").and_then(Value::as_str) == Some("background") {
                let color = raw
                    .get("color")
                    .and_then(Value::as_str)
                    .filter(|color| is_board_color(color))
                    .ok_or(GameError::Malformed)?;
                background = Some(color.to_ascii_lowercase());
                accepted.push(json!({ "kind": "background", "color": color.to_ascii_lowercase() }));
                continue;
            }
            let op: WhiteboardOp =
                serde_json::from_value(raw.clone()).map_err(|_| GameError::Malformed)?;
            validated_op(&op).map_err(|_| GameError::Malformed)?;
            match &op {
                WhiteboardOp::Stroke {
                    id, points: chunk, ..
                } => {
                    if removed.contains(id) {
                        return Err(GameError::Malformed);
                    }
                    let known = strokes.len();
                    let drawn = strokes.entry(id.clone()).or_insert(0);
                    if *drawn == 0 && known >= limits.items {
                        return Err(GameError::CanvasFull);
                    }
                    *drawn += chunk.len();
                    if *drawn > WHITEBOARD_POINTS_PER_STROKE {
                        return Err(GameError::CanvasFull);
                    }
                    points += chunk.len();
                    if points > limits.points {
                        return Err(GameError::CanvasFull);
                    }
                }
                WhiteboardOp::Remove { id } => {
                    if !strokes.contains_key(id) || !removed.insert(id.clone()) {
                        return Err(GameError::Malformed);
                    }
                }
                WhiteboardOp::Clear => removed.clear(),
                WhiteboardOp::Shape { .. }
                | WhiteboardOp::Text { .. }
                | WhiteboardOp::Cursor { .. } => {
                    return Err(GameError::Malformed);
                }
            }
            accepted.push(serde_json::to_value(&op).map_err(|_| GameError::Malformed)?);
        }
        if self.ops + accepted.len() > limits.ops {
            return Err(GameError::CanvasFull);
        }
        self.points = points;
        self.strokes = strokes;
        self.removed = removed;
        if let Some(color) = background {
            self.background = color;
        }
        self.ops += accepted.len();
        Ok(accepted)
    }
}
