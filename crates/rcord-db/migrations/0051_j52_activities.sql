ALTER TABLE applications ADD COLUMN activity_entry_url TEXT CHECK (
    activity_entry_url IS NULL
    OR (
        activity_entry_url LIKE 'https://%'
        AND length(activity_entry_url) <= 512
        AND instr(activity_entry_url, '#') = 0
    )
);

ALTER TABLE applications ADD COLUMN activity_description TEXT NOT NULL DEFAULT '' CHECK (length(activity_description) <= 800);

ALTER TABLE applications ADD COLUMN activity_max_players INTEGER NOT NULL DEFAULT 8 CHECK (activity_max_players BETWEEN 1 AND 25);

ALTER TABLE applications ADD COLUMN activity_enabled INTEGER NOT NULL DEFAULT 0 CHECK (activity_enabled IN (0, 1));

ALTER TABLE applications ADD COLUMN activity_approval TEXT NOT NULL DEFAULT 'none' CHECK (activity_approval IN ('none', 'pending', 'approved', 'rejected'));

ALTER TABLE applications ADD COLUMN activity_approved_url TEXT;

ALTER TABLE applications ADD COLUMN activity_reviewed_by INTEGER;

ALTER TABLE applications ADD COLUMN activity_reviewed_at INTEGER;

CREATE INDEX IF NOT EXISTS idx_applications_activity ON applications (activity_approval) WHERE activity_approval <> 'none';
