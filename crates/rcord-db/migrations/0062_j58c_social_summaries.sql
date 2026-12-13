ALTER TABLE dm_messages ADD COLUMN group_event TEXT
    CHECK (group_event IS NULL OR group_event IN ('leave'));

CREATE TABLE user_online_alerts (
    user_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    friend_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    created_at INTEGER NOT NULL,
    PRIMARY KEY (user_id, friend_id),
    CHECK (user_id <> friend_id)
) WITHOUT ROWID;

CREATE INDEX user_online_alerts_friend ON user_online_alerts (friend_id);

ALTER TABLE user_ui_preferences ADD COLUMN friend_online_alerts INTEGER NOT NULL DEFAULT 1
    CHECK (friend_online_alerts IN (0, 1));

ALTER TABLE user_ui_preferences ADD COLUMN missed_digest INTEGER NOT NULL DEFAULT 1
    CHECK (missed_digest IN (0, 1));

ALTER TABLE guilds ADD COLUMN summaries_enabled INTEGER NOT NULL DEFAULT 0
    CHECK (summaries_enabled IN (0, 1));

ALTER TABLE channels ADD COLUMN summaries_disabled INTEGER NOT NULL DEFAULT 0
    CHECK (summaries_disabled IN (0, 1));

CREATE TABLE channel_summaries (
    id INTEGER PRIMARY KEY,
    guild_id INTEGER NOT NULL REFERENCES guilds (id) ON DELETE CASCADE,
    channel_id INTEGER NOT NULL REFERENCES channels (id) ON DELETE CASCADE,
    topic TEXT NOT NULL CHECK (length(topic) BETWEEN 1 AND 80),
    summary TEXT NOT NULL CHECK (length(summary) BETWEEN 1 AND 600),
    first_message_id INTEGER NOT NULL,
    last_message_id INTEGER NOT NULL,
    message_count INTEGER NOT NULL CHECK (message_count > 0),
    participant_count INTEGER NOT NULL CHECK (participant_count > 0),
    model TEXT NOT NULL CHECK (length(model) BETWEEN 1 AND 64),
    created_at INTEGER NOT NULL,
    stale INTEGER NOT NULL DEFAULT 0 CHECK (stale IN (0, 1)),
    CHECK (first_message_id <= last_message_id)
);

CREATE INDEX channel_summaries_channel ON channel_summaries (channel_id, last_message_id DESC);

CREATE INDEX channel_summaries_stale ON channel_summaries (stale) WHERE stale = 1;

CREATE TABLE channel_summary_cursors (
    channel_id INTEGER PRIMARY KEY REFERENCES channels (id) ON DELETE CASCADE,
    last_message_id INTEGER NOT NULL
);

CREATE TABLE channel_summary_reports (
    summary_id INTEGER NOT NULL REFERENCES channel_summaries (id) ON DELETE CASCADE,
    user_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    created_at INTEGER NOT NULL,
    PRIMARY KEY (summary_id, user_id)
) WITHOUT ROWID;

CREATE TRIGGER channel_summaries_stale_on_update AFTER UPDATE OF content, deleted, spoiler, channel_id, thread_id ON messages
WHEN OLD.thread_id IS NULL
    AND (NEW.content IS NOT OLD.content
        OR NEW.deleted IS NOT OLD.deleted
        OR NEW.spoiler IS NOT OLD.spoiler
        OR NEW.channel_id IS NOT OLD.channel_id
        OR NEW.thread_id IS NOT OLD.thread_id)
BEGIN
    UPDATE channel_summaries SET stale = 1
    WHERE channel_id = OLD.channel_id
      AND stale = 0
      AND OLD.id BETWEEN first_message_id AND last_message_id;
END;

CREATE TRIGGER channel_summaries_stale_on_delete AFTER DELETE ON messages
WHEN OLD.thread_id IS NULL
BEGIN
    UPDATE channel_summaries SET stale = 1
    WHERE channel_id = OLD.channel_id
      AND stale = 0
      AND OLD.id BETWEEN first_message_id AND last_message_id;
END;
