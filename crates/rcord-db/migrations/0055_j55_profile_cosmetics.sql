ALTER TABLE users ADD COLUMN profile_effect TEXT CHECK (profile_effect IS NULL OR length(profile_effect) BETWEEN 1 AND 32);

ALTER TABLE users ADD COLUMN nameplate TEXT CHECK (nameplate IS NULL OR length(nameplate) BETWEEN 1 AND 32);

ALTER TABLE guild_members ADD COLUMN theme_primary INTEGER CHECK (theme_primary IS NULL OR theme_primary BETWEEN 0 AND 16777215);

ALTER TABLE guild_members ADD COLUMN theme_accent INTEGER CHECK (theme_accent IS NULL OR theme_accent BETWEEN 0 AND 16777215);

ALTER TABLE guild_members ADD COLUMN avatar_decoration TEXT CHECK (avatar_decoration IS NULL OR length(avatar_decoration) BETWEEN 1 AND 32);

ALTER TABLE guild_members ADD COLUMN profile_effect TEXT CHECK (profile_effect IS NULL OR length(profile_effect) BETWEEN 1 AND 32);

ALTER TABLE guild_members ADD COLUMN nameplate TEXT CHECK (nameplate IS NULL OR length(nameplate) BETWEEN 1 AND 32);
