from __future__ import annotations

import sqlite3
from dataclasses import dataclass
from typing import Final, cast

from .community import check_template
from .errors import InvalidArgument
from .store import Store

HUBS_MAX: Final = 5
LIMIT_MAX: Final = 99
DEFAULT_TEMPLATE: Final = "Salon de {user}"
SETTINGS_COLUMNS: Final = frozenset({"name_template", "user_limit", "private_text", "category_id"})
FLAGS: Final = frozenset({"locked", "hidden", "muted"})


@dataclass(frozen=True)
class TempVoiceSettings:
    guild_id: str
    name_template: str = DEFAULT_TEMPLATE
    user_limit: int = 0
    private_text: bool = False
    category_id: str | None = None


@dataclass(frozen=True)
class TempChannel:
    temp_id: int
    guild_id: str
    hub_id: str
    owner_id: str
    channel_id: str | None
    text_channel_id: str | None
    panel_channel_id: str | None
    panel_message_id: str | None
    status: str
    user_limit: int
    locked: bool
    hidden: bool
    muted: bool
    created_at: int


def _temp(row: sqlite3.Row) -> TempChannel:
    return TempChannel(
        int(row["temp_id"]),
        str(row["guild_id"]),
        str(row["hub_id"]),
        str(row["owner_id"]),
        cast("str | None", row["channel_id"]),
        cast("str | None", row["text_channel_id"]),
        cast("str | None", row["panel_channel_id"]),
        cast("str | None", row["panel_message_id"]),
        str(row["status"]),
        int(row["user_limit"]),
        bool(row["locked"]),
        bool(row["hidden"]),
        bool(row["muted"]),
        int(row["created_at"]),
    )


class TempVoiceStore:
    def __init__(self, store: Store) -> None:
        self.store = store
        self.db = store.db

    def settings(self, guild_id: str) -> TempVoiceSettings:
        row = self.db.one("SELECT * FROM tempvoice_settings WHERE guild_id = ?", (guild_id,))
        if row is None:
            return TempVoiceSettings(guild_id)
        return TempVoiceSettings(guild_id, str(row["name_template"]), int(row["user_limit"]), bool(row["private_text"]), cast("str | None", row["category_id"]))

    def update(self, guild_id: str, **values: object) -> TempVoiceSettings:
        unknown = set(values) - SETTINGS_COLUMNS
        if unknown:
            raise ValueError(f"unknown tempvoice_settings columns: {', '.join(sorted(unknown))}")
        stored = dict(values)
        if isinstance(stored.get("name_template"), str):
            stored["name_template"] = check_template(str(stored["name_template"]))
        limit = stored.get("user_limit")
        if isinstance(limit, int) and not 0 <= limit <= LIMIT_MAX:
            raise InvalidArgument("errors.out_of_range", name="limite", low=0, high=LIMIT_MAX)
        columns = sorted(stored)
        assignments = "".join(f"{column} = ?, " for column in columns)
        with self.db.transaction():
            self.store.ensure_guild(guild_id)
            self.db.execute("INSERT INTO tempvoice_settings (guild_id, updated_at) VALUES (?, ?) ON CONFLICT (guild_id) DO NOTHING", (guild_id, self.store.now()))
            self.db.execute(f"UPDATE tempvoice_settings SET {assignments}updated_at = ? WHERE guild_id = ?", (*[stored[column] for column in columns], self.store.now(), guild_id))
        return self.settings(guild_id)

    def hubs(self, guild_id: str) -> list[str]:
        rows = self.db.all("SELECT channel_id FROM tempvoice_hubs WHERE guild_id = ? ORDER BY created_at, channel_id", (guild_id,))
        return [str(row["channel_id"]) for row in rows]

    def set_hubs(self, guild_id: str, channel_ids: list[str]) -> list[str]:
        kept = list(dict.fromkeys(channel_ids))
        if len(kept) > HUBS_MAX:
            raise InvalidArgument("tempvoice.too_many_hubs", maximum=HUBS_MAX)
        with self.db.transaction():
            self.store.ensure_guild(guild_id)
            self.db.execute("DELETE FROM tempvoice_hubs WHERE guild_id = ?", (guild_id,))
            for channel_id in kept:
                self.db.execute("INSERT INTO tempvoice_hubs (guild_id, channel_id, created_at) VALUES (?, ?, ?)", (guild_id, channel_id, self.store.now()))
        return self.hubs(guild_id)

    def is_hub(self, guild_id: str, channel_id: str) -> bool:
        return self.db.one("SELECT 1 FROM tempvoice_hubs WHERE guild_id = ? AND channel_id = ?", (guild_id, channel_id)) is not None

    def temp(self, temp_id: int) -> TempChannel | None:
        row = self.db.one("SELECT * FROM tempvoice_channels WHERE temp_id = ?", (temp_id,))
        return None if row is None else _temp(row)

    def by_channel(self, channel_id: str) -> TempChannel | None:
        row = self.db.one("SELECT * FROM tempvoice_channels WHERE channel_id = ? OR text_channel_id = ?", (channel_id, channel_id))
        return None if row is None else _temp(row)

    def by_owner(self, guild_id: str, owner_id: str) -> TempChannel | None:
        row = self.db.one("SELECT * FROM tempvoice_channels WHERE guild_id = ? AND owner_id = ?", (guild_id, owner_id))
        return None if row is None else _temp(row)

    def of_guild(self, guild_id: str) -> list[TempChannel]:
        rows = self.db.all("SELECT * FROM tempvoice_channels WHERE guild_id = ? ORDER BY temp_id", (guild_id,))
        return [_temp(row) for row in rows]

    def guilds(self) -> list[str]:
        rows = self.db.all("SELECT DISTINCT t.guild_id FROM tempvoice_channels t JOIN guild_settings g ON g.guild_id = t.guild_id WHERE g.left_at IS NULL ORDER BY t.guild_id")
        return [str(row["guild_id"]) for row in rows]

    def count(self, guild_id: str) -> int:
        row = self.db.one("SELECT COUNT(*) AS total FROM tempvoice_channels WHERE guild_id = ? AND status = 'active'", (guild_id,))
        return 0 if row is None else int(row["total"])

    def reserve(self, guild_id: str, hub_id: str, owner_id: str, user_limit: int) -> TempChannel | None:
        with self.db.transaction():
            self.store.ensure_guild(guild_id)
            cursor = self.db.execute(
                "INSERT INTO tempvoice_channels (guild_id, hub_id, owner_id, status, user_limit, created_at, updated_at) VALUES (?, ?, ?, 'creating', ?, ?, ?) ON CONFLICT (guild_id, owner_id) DO NOTHING",
                (guild_id, hub_id, owner_id, user_limit, self.store.now(), self.store.now()),
            )
        return self.temp(int(cursor.lastrowid or 0)) if cursor.rowcount else None

    def set_channel(self, temp_id: int, channel_id: str) -> None:
        self.db.execute("UPDATE tempvoice_channels SET channel_id = ?, updated_at = ? WHERE temp_id = ?", (channel_id, self.store.now(), temp_id))

    def set_text(self, temp_id: int, text_channel_id: str | None) -> None:
        self.db.execute("UPDATE tempvoice_channels SET text_channel_id = ?, updated_at = ? WHERE temp_id = ?", (text_channel_id, self.store.now(), temp_id))

    def set_panel(self, temp_id: int, channel_id: str | None, message_id: str | None) -> None:
        self.db.execute("UPDATE tempvoice_channels SET panel_channel_id = ?, panel_message_id = ?, updated_at = ? WHERE temp_id = ?", (channel_id, message_id, self.store.now(), temp_id))

    def activate(self, temp_id: int) -> TempChannel:
        self.db.execute("UPDATE tempvoice_channels SET status = 'active', updated_at = ? WHERE temp_id = ? AND channel_id IS NOT NULL", (self.store.now(), temp_id))
        found = self.temp(temp_id)
        assert found is not None
        return found

    def set_flag(self, temp_id: int, flag: str, value: bool) -> TempChannel:
        if flag not in FLAGS:
            raise ValueError(f"unknown temporary voice flag {flag}")
        self.db.execute(f"UPDATE tempvoice_channels SET {flag} = ?, updated_at = ? WHERE temp_id = ?", (int(value), self.store.now(), temp_id))
        found = self.temp(temp_id)
        assert found is not None
        return found

    def set_limit(self, temp_id: int, user_limit: int) -> TempChannel:
        if not 0 <= user_limit <= LIMIT_MAX:
            raise InvalidArgument("errors.out_of_range", name="limite", low=0, high=LIMIT_MAX)
        self.db.execute("UPDATE tempvoice_channels SET user_limit = ?, updated_at = ? WHERE temp_id = ?", (user_limit, self.store.now(), temp_id))
        found = self.temp(temp_id)
        assert found is not None
        return found

    def transfer(self, temp_id: int, owner_id: str) -> TempChannel:
        with self.db.transaction():
            found = self.temp(temp_id)
            if found is None:
                raise InvalidArgument("tempvoice.gone")
            if self.by_owner(found.guild_id, owner_id) is not None:
                raise InvalidArgument("tempvoice.target_owns_one", member=f"<@{owner_id}>")
            self.db.execute("UPDATE tempvoice_channels SET owner_id = ?, updated_at = ? WHERE temp_id = ?", (owner_id, self.store.now(), temp_id))
        moved = self.temp(temp_id)
        assert moved is not None
        return moved

    def forget(self, temp_id: int) -> bool:
        return self.db.execute("DELETE FROM tempvoice_channels WHERE temp_id = ?", (temp_id,)).rowcount > 0

    def stale_creating(self, before: int) -> list[TempChannel]:
        rows = self.db.all("SELECT * FROM tempvoice_channels WHERE status = 'creating' AND updated_at < ? ORDER BY temp_id", (before,))
        return [_temp(row) for row in rows]
