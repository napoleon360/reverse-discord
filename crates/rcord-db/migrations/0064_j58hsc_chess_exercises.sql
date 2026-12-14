CREATE INDEX IF NOT EXISTS idx_activity_results_session ON activity_results (session_id, id);

CREATE TABLE chess_exercises (
    user_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    result_id INTEGER NOT NULL REFERENCES activity_results (id) ON DELETE CASCADE,
    ply INTEGER NOT NULL CHECK (ply BETWEEN 1 AND 300),
    move_number INTEGER NOT NULL CHECK (move_number >= 1),
    side TEXT NOT NULL CHECK (side IN ('white', 'black')),
    fen TEXT NOT NULL CHECK (length(fen) BETWEEN 15 AND 100),
    played_uci TEXT NOT NULL CHECK (length(played_uci) BETWEEN 4 AND 5),
    played_san TEXT NOT NULL CHECK (length(played_san) BETWEEN 2 AND 12),
    class TEXT NOT NULL CHECK (class IN ('mistake', 'miss', 'blunder')),
    lines TEXT NOT NULL CHECK (json_valid(lines) AND json_type(lines) = 'array' AND length(lines) <= 4096),
    attempts INTEGER NOT NULL DEFAULT 0 CHECK (attempts BETWEEN 0 AND 100000),
    successes INTEGER NOT NULL DEFAULT 0 CHECK (successes BETWEEN 0 AND attempts),
    streak INTEGER NOT NULL DEFAULT 0 CHECK (streak BETWEEN 0 AND 4),
    due_at INTEGER NOT NULL CHECK (due_at >= 0),
    last_attempt_at INTEGER CHECK (last_attempt_at IS NULL OR last_attempt_at >= 0),
    dismissed INTEGER NOT NULL DEFAULT 0 CHECK (dismissed IN (0, 1)),
    created_at INTEGER NOT NULL CHECK (created_at >= 0),
    PRIMARY KEY (user_id, result_id, ply)
);

CREATE INDEX chess_exercises_due ON chess_exercises (user_id, dismissed, due_at);
