CREATE TABLE chess_game_reviews (
    result_id INTEGER PRIMARY KEY REFERENCES activity_results (id) ON DELETE CASCADE,
    status TEXT NOT NULL CHECK (status IN ('queued', 'running', 'ready', 'failed', 'engine_unavailable')),
    algorithm INTEGER NOT NULL CHECK (algorithm >= 1),
    profile TEXT NOT NULL CHECK (profile IN ('quick', 'deep')),
    depth INTEGER NOT NULL CHECK (depth BETWEEN 0 AND 64),
    movetime_ms INTEGER NOT NULL CHECK (movetime_ms BETWEEN 0 AND 60000),
    engine TEXT CHECK (engine IS NULL OR length(engine) BETWEEN 1 AND 80),
    pgn TEXT NOT NULL CHECK (length(pgn) <= 65536),
    eco TEXT CHECK (eco IS NULL OR length(eco) = 3),
    opening TEXT CHECK (opening IS NULL OR length(opening) BETWEEN 1 AND 160),
    white_accuracy REAL CHECK (white_accuracy IS NULL OR white_accuracy BETWEEN 0 AND 100),
    black_accuracy REAL CHECK (black_accuracy IS NULL OR black_accuracy BETWEEN 0 AND 100),
    white_acpl REAL CHECK (white_acpl IS NULL OR white_acpl BETWEEN 0 AND 1000),
    black_acpl REAL CHECK (black_acpl IS NULL OR black_acpl BETWEEN 0 AND 1000),
    total_plies INTEGER NOT NULL CHECK (total_plies >= 0),
    analyzed_plies INTEGER NOT NULL CHECK (analyzed_plies BETWEEN 0 AND 300 AND analyzed_plies <= total_plies),
    evals TEXT CHECK (evals IS NULL OR (json_valid(evals) AND json_type(evals) = 'array' AND length(evals) <= 262144)),
    report TEXT CHECK (report IS NULL OR (json_valid(report) AND json_type(report) = 'object' AND length(report) <= 1048576)),
    error TEXT CHECK (error IS NULL OR length(error) BETWEEN 1 AND 64),
    created_at INTEGER NOT NULL CHECK (created_at >= 0),
    started_at INTEGER CHECK (started_at IS NULL OR started_at >= created_at),
    completed_at INTEGER CHECK (completed_at IS NULL OR completed_at >= 0),
    updated_at INTEGER NOT NULL CHECK (updated_at >= 0)
);

CREATE INDEX chess_game_reviews_pending ON chess_game_reviews (status) WHERE status IN ('queued', 'running');
