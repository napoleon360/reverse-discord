CREATE TRIGGER channel_summaries_text_goes_when_stale AFTER UPDATE OF stale ON channel_summaries
WHEN NEW.stale = 1
BEGIN
    UPDATE channel_summaries SET topic = '-', summary = '-' WHERE id = NEW.id;
END;

CREATE TRIGGER channel_summaries_stale_from_the_start AFTER INSERT ON channel_summaries
WHEN NEW.stale = 1
BEGIN
    UPDATE channel_summaries SET topic = '-', summary = '-' WHERE id = NEW.id;
END;

UPDATE channel_summaries SET topic = '-', summary = '-' WHERE stale = 1;

CREATE TABLE erasures (
    name TEXT PRIMARY KEY CHECK (length(name) BETWEEN 1 AND 64),
    finished_at INTEGER NOT NULL
) WITHOUT ROWID;
