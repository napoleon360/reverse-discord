ALTER TABLE user_ui_preferences ADD COLUMN avatar_motion TEXT CHECK (avatar_motion IS NULL OR avatar_motion IN ('hover', 'always'));
