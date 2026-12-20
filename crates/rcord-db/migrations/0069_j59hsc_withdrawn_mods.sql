ALTER TABLE marketplace_mods ADD COLUMN withdrawn_at INTEGER CHECK (withdrawn_at IS NULL OR withdrawn_at >= 0);
