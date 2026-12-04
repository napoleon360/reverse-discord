from __future__ import annotations

import sqlite3
from dataclasses import dataclass
from typing import cast

from .store import Store

WELCOME_COLUMNS: frozenset[str] = frozenset(
    {
        "join_enabled",
        "join_channel_id",
        "join_mode",
        "join_text",
        "join_background",
        "leave_enabled",
        "leave_channel_id",
        "leave_mode",
        "leave_text",
        "leave_background",
        "dm_enabled",
        "dm_text",
    }
)
RULES_COLUMNS: frozenset[str] = frozenset({"channel_id", "message_id", "title", "body"})
PANEL_COLUMNS: frozenset[str] = frozenset({"title", "description", "style", "single_mode", "max_roles", "required_role_id", "channel_id", "message_id"})
AUTOROLE_MODES: tuple[str, ...] = ("immediate", "delayed", "captcha", "rules")
AUTOROLES_MAX = 10
PANELS_MAX = 25
PANEL_ROLES_MAX = 20


@dataclass(frozen=True)
class WelcomeSettings:
    guild_id: str
    join_enabled: bool = False
    join_channel_id: str | None = None
    join_mode: str = "text"
    join_text: str | None = None
    join_background: str | None = None
    leave_enabled: bool = False
    leave_channel_id: str | None = None
    leave_mode: str = "text"
    leave_text: str | None = None
    leave_background: str | None = None
    dm_enabled: bool = False
    dm_text: str | None = None


@dataclass(frozen=True)
class Autorole:
    role_id: str
    mode: str
    delay_secs: int = 0


@dataclass(frozen=True)
class PendingRole:
    guild_id: str
    user_id: str
    role_id: str
    due_at: int


@dataclass(frozen=True)
class RulesSettings:
    guild_id: str
    channel_id: str | None = None
    message_id: str | None = None
    title: str | None = None
    body: str | None = None


@dataclass(frozen=True)
class RolePanel:
    guild_id: str
    number: int
    title: str
    description: str | None
    style: str
    single_mode: bool
    max_roles: int
    required_role_id: str | None
    channel_id: str | None
    message_id: str | None
    roles: tuple[str, ...]


def _welcome(guild_id: str, row: sqlite3.Row | None) -> WelcomeSettings:
    if row is None:
        return WelcomeSettings(guild_id)
    return WelcomeSettings(
        guild_id,
        bool(row["join_enabled"]),
        cast("str | None", row["join_channel_id"]),
        str(row["join_mode"]),
        cast("str | None", row["join_text"]),
        cast("str | None", row["join_background"]),
        bool(row["leave_enabled"]),
        cast("str | None", row["leave_channel_id"]),
        str(row["leave_mode"]),
        cast("str | None", row["leave_text"]),
        cast("str | None", row["leave_background"]),
        bool(row["dm_enabled"]),
        cast("str | None", row["dm_text"]),
    )


class WelcomeStore:
    def __init__(self, store: Store) -> None:
        self.store = store
        self.db = store.db

    def _upsert(self, table: str, columns: frozenset[str], guild_id: str, values: dict[str, object]) -> None:
        unknown = set(values) - columns
        if unknown:
            raise ValueError(f"unknown {table} columns: {', '.join(sorted(unknown))}")
        with self.db.transaction():
            self.store.ensure_guild(guild_id)
            self.db.execute(f"INSERT INTO {table} (guild_id, updated_at) VALUES (?, ?) ON CONFLICT (guild_id) DO NOTHING", (guild_id, self.store.now()))
            for column, value in values.items():
                stored = int(value) if isinstance(value, bool) else value
                self.db.execute(f"UPDATE {table} SET {column} = ?, updated_at = ? WHERE guild_id = ?", (stored, self.store.now(), guild_id))

    def welcome(self, guild_id: str) -> WelcomeSettings:
        return _welcome(guild_id, self.db.one("SELECT * FROM welcome_settings WHERE guild_id = ?", (guild_id,)))

    def update_welcome(self, guild_id: str, **values: object) -> WelcomeSettings:
        self._upsert("welcome_settings", WELCOME_COLUMNS, guild_id, values)
        return self.welcome(guild_id)

    def autoroles(self, guild_id: str) -> list[Autorole]:
        rows = self.db.all("SELECT role_id, mode, delay_secs FROM autoroles WHERE guild_id = ? ORDER BY rowid", (guild_id,))
        return [Autorole(str(row["role_id"]), str(row["mode"]), int(row["delay_secs"])) for row in rows]

    def set_autorole(self, guild_id: str, autorole: Autorole) -> None:
        with self.db.transaction():
            self.store.ensure_guild(guild_id)
            self.db.execute(
                "INSERT INTO autoroles (guild_id, role_id, mode, delay_secs) VALUES (?, ?, ?, ?)"
                " ON CONFLICT (guild_id, role_id) DO UPDATE SET mode = excluded.mode, delay_secs = excluded.delay_secs",
                (guild_id, autorole.role_id, autorole.mode, autorole.delay_secs),
            )

    def remove_autorole(self, guild_id: str, role_id: str) -> bool:
        with self.db.transaction():
            removed = self.db.execute("DELETE FROM autoroles WHERE guild_id = ? AND role_id = ?", (guild_id, role_id)).rowcount > 0
            self.db.execute("DELETE FROM pending_autoroles WHERE guild_id = ? AND role_id = ?", (guild_id, role_id))
        return removed

    def add_pending(self, pending: PendingRole) -> None:
        with self.db.transaction():
            self.store.ensure_guild(pending.guild_id)
            self.db.execute(
                "INSERT INTO pending_autoroles (guild_id, user_id, role_id, due_at) VALUES (?, ?, ?, ?)"
                " ON CONFLICT (guild_id, user_id, role_id) DO UPDATE SET due_at = excluded.due_at",
                (pending.guild_id, pending.user_id, pending.role_id, pending.due_at),
            )

    def pending_of(self, guild_id: str, user_id: str) -> list[PendingRole]:
        rows = self.db.all("SELECT * FROM pending_autoroles WHERE guild_id = ? AND user_id = ? ORDER BY due_at", (guild_id, user_id))
        return [PendingRole(str(row["guild_id"]), str(row["user_id"]), str(row["role_id"]), int(row["due_at"])) for row in rows]

    def due_pending(self, now: int, limit: int = 50) -> list[PendingRole]:
        rows = self.db.all("SELECT * FROM pending_autoroles WHERE due_at <= ? ORDER BY due_at LIMIT ?", (now, limit))
        return [PendingRole(str(row["guild_id"]), str(row["user_id"]), str(row["role_id"]), int(row["due_at"])) for row in rows]

    def drop_pending(self, guild_id: str, user_id: str, role_id: str | None = None) -> int:
        if role_id is None:
            return self.db.execute("DELETE FROM pending_autoroles WHERE guild_id = ? AND user_id = ?", (guild_id, user_id)).rowcount
        return self.db.execute("DELETE FROM pending_autoroles WHERE guild_id = ? AND user_id = ? AND role_id = ?", (guild_id, user_id, role_id)).rowcount

    def rules(self, guild_id: str) -> RulesSettings:
        row = self.db.one("SELECT * FROM rules_settings WHERE guild_id = ?", (guild_id,))
        if row is None:
            return RulesSettings(guild_id)
        return RulesSettings(guild_id, cast("str | None", row["channel_id"]), cast("str | None", row["message_id"]), cast("str | None", row["title"]), cast("str | None", row["body"]))

    def update_rules(self, guild_id: str, **values: object) -> RulesSettings:
        self._upsert("rules_settings", RULES_COLUMNS, guild_id, values)
        return self.rules(guild_id)

    def _panel(self, row: sqlite3.Row) -> RolePanel:
        guild_id = str(row["guild_id"])
        number = int(row["number"])
        roles = tuple(str(entry["role_id"]) for entry in self.db.all("SELECT role_id FROM role_panel_entries WHERE guild_id = ? AND number = ? ORDER BY position", (guild_id, number)))
        return RolePanel(
            guild_id,
            number,
            str(row["title"]),
            cast("str | None", row["description"]),
            str(row["style"]),
            bool(row["single_mode"]),
            int(row["max_roles"]),
            cast("str | None", row["required_role_id"]),
            cast("str | None", row["channel_id"]),
            cast("str | None", row["message_id"]),
            roles,
        )

    def panels(self, guild_id: str) -> list[RolePanel]:
        return [self._panel(row) for row in self.db.all("SELECT * FROM role_panels WHERE guild_id = ? ORDER BY number", (guild_id,))]

    def panel(self, guild_id: str, number: int) -> RolePanel | None:
        row = self.db.one("SELECT * FROM role_panels WHERE guild_id = ? AND number = ?", (guild_id, number))
        return None if row is None else self._panel(row)

    def create_panel(self, guild_id: str, title: str) -> RolePanel:
        now = self.store.now()
        with self.db.transaction():
            self.store.ensure_guild(guild_id)
            self.db.execute("INSERT INTO role_panel_counters (guild_id, last_number) VALUES (?, 0) ON CONFLICT (guild_id) DO NOTHING", (guild_id,))
            self.db.execute("UPDATE role_panel_counters SET last_number = last_number + 1 WHERE guild_id = ?", (guild_id,))
            row = self.db.one("SELECT last_number FROM role_panel_counters WHERE guild_id = ?", (guild_id,))
            number = 1 if row is None else int(row["last_number"])
            self.db.execute("INSERT INTO role_panels (guild_id, number, title, created_at, updated_at) VALUES (?, ?, ?, ?, ?)", (guild_id, number, title, now, now))
        created = self.panel(guild_id, number)
        if created is None:
            raise RuntimeError("the role panel vanished right after its creation")
        return created

    def update_panel(self, guild_id: str, number: int, **values: object) -> RolePanel | None:
        unknown = set(values) - PANEL_COLUMNS
        if unknown:
            raise ValueError(f"unknown role panel columns: {', '.join(sorted(unknown))}")
        with self.db.transaction():
            for column, value in values.items():
                stored = int(value) if isinstance(value, bool) else value
                self.db.execute(f"UPDATE role_panels SET {column} = ?, updated_at = ? WHERE guild_id = ? AND number = ?", (stored, self.store.now(), guild_id, number))
        return self.panel(guild_id, number)

    def set_panel_roles(self, guild_id: str, number: int, role_ids: list[str]) -> RolePanel | None:
        with self.db.transaction():
            self.db.execute("DELETE FROM role_panel_entries WHERE guild_id = ? AND number = ?", (guild_id, number))
            for position, role_id in enumerate(dict.fromkeys(role_ids)):
                self.db.execute("INSERT INTO role_panel_entries (guild_id, number, role_id, position) VALUES (?, ?, ?, ?)", (guild_id, number, role_id, position))
            self.db.execute("UPDATE role_panels SET updated_at = ? WHERE guild_id = ? AND number = ?", (self.store.now(), guild_id, number))
        return self.panel(guild_id, number)

    def delete_panel(self, guild_id: str, number: int) -> bool:
        return self.db.execute("DELETE FROM role_panels WHERE guild_id = ? AND number = ?", (guild_id, number)).rowcount > 0
