from __future__ import annotations

from dataclasses import dataclass
from typing import cast

from .community import DEFAULT_ZONE
from .store import Store

COMMUNITY_COLUMNS = frozenset({"timezone", "giveaway_role_id", "organizer_role_id"})


@dataclass(frozen=True)
class CommunitySettings:
    guild_id: str
    timezone: str = DEFAULT_ZONE
    giveaway_role_id: str | None = None
    organizer_role_id: str | None = None


class CommunityStore:
    def __init__(self, store: Store) -> None:
        self.store = store
        self.db = store.db

    def settings(self, guild_id: str) -> CommunitySettings:
        row = self.db.one("SELECT * FROM community_settings WHERE guild_id = ?", (guild_id,))
        if row is None:
            return CommunitySettings(guild_id)
        return CommunitySettings(guild_id, str(row["timezone"]), cast("str | None", row["giveaway_role_id"]), cast("str | None", row["organizer_role_id"]))

    def update(self, guild_id: str, **values: object) -> CommunitySettings:
        unknown = set(values) - COMMUNITY_COLUMNS
        if unknown:
            raise ValueError(f"unknown community_settings columns: {', '.join(sorted(unknown))}")
        columns = sorted(values)
        assignments = "".join(f"{column} = ?, " for column in columns)
        with self.db.transaction():
            self.store.ensure_guild(guild_id)
            self.db.execute("INSERT INTO community_settings (guild_id, updated_at) VALUES (?, ?) ON CONFLICT (guild_id) DO NOTHING", (guild_id, self.store.now()))
            self.db.execute(f"UPDATE community_settings SET {assignments}updated_at = ? WHERE guild_id = ?", (*[values[column] for column in columns], self.store.now(), guild_id))
        return self.settings(guild_id)
