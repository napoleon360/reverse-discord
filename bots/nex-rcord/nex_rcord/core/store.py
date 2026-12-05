from __future__ import annotations

import sqlite3
import time
from collections.abc import Callable, Iterable
from dataclasses import dataclass
from typing import Literal, cast

from .db import Database
from .parsers import Threshold, ThresholdAction

RETENTION_DAYS = 30
SETTING_COLUMNS = frozenset({"locale", "log_channel_id", "warn_expiry_days", "sanction_dm", "sanction_dm_template", "translation_provider"})
DmStatus = Literal["sent", "failed", "disabled"]
GUILD_TABLES: tuple[str, ...] = (
    "guild_settings",
    "moderator_roles",
    "warn_thresholds",
    "case_counters",
    "mod_cases",
    "temp_bans",
    "channel_locks",
    "automod_rules",
    "automod_exemptions",
    "automod_entries",
    "security_settings",
    "raid_lockdowns",
    "nuke_trusted",
    "captcha_challenges",
    "welcome_settings",
    "autoroles",
    "pending_autoroles",
    "rules_settings",
    "role_panels",
    "role_panel_entries",
    "role_panel_counters",
    "xp_settings",
    "xp_profiles",
    "xp_multipliers",
    "xp_exclusions",
    "xp_rewards",
    "xp_backgrounds",
    "eco_settings",
    "eco_accounts",
    "eco_transactions",
    "shop_items",
    "shop_inventory",
    "temp_roles",
    "market_assets",
    "market_history",
    "market_holdings",
    "casino_stats",
    "casino_games",
    "music_settings",
    "music_playlists",
    "music_tracks",
    "music_likes",
    "ticket_settings",
    "ticket_categories",
    "ticket_questions",
    "ticket_counters",
    "tickets",
    "community_settings",
    "giveaways",
    "giveaway_bonuses",
    "giveaway_entries",
    "giveaway_draws",
    "giveaway_winners",
    "events",
    "event_rsvps",
    "event_reminders",
    "suggestion_settings",
    "suggestion_counters",
    "suggestions",
    "suggestion_votes",
    "birthday_settings",
    "birthdays",
    "birthday_announcements",
    "birthday_roles",
    "tempvoice_settings",
    "tempvoice_hubs",
    "tempvoice_channels",
    "fun_polls",
    "fun_poll_votes",
    "custom_commands",
    "theme_deployments",
    "guild_themes",
    "stats_settings",
    "stats_channels",
    "companion_settings",
    "afk_mentions",
    "activity_counts",
    "voice_seconds",
    "companion_timers",
    "companion_reminders",
)


@dataclass(frozen=True)
class GuildSettings:
    guild_id: str
    locale: str = "fr"
    log_channel_id: str | None = None
    warn_expiry_days: int = 0
    sanction_dm: bool = True
    sanction_dm_template: str | None = None
    translation_provider: str = "none"
    left_at: int | None = None
    moderator_roles: tuple[str, ...] = ()
    thresholds: tuple[Threshold, ...] = ()


@dataclass(frozen=True)
class Case:
    guild_id: str
    number: int
    kind: str
    target_id: str
    moderator_id: str
    reason: str | None
    duration_secs: int | None
    active: bool
    automatic: bool
    dm_status: str | None
    related_case: int | None
    created_at: int
    updated_at: int


@dataclass(frozen=True)
class TempBan:
    guild_id: str
    user_id: str
    expires_at: int
    case_number: int
    attempts: int


@dataclass(frozen=True)
class ChannelLock:
    channel_id: str
    guild_id: str
    had_overwrite: bool
    previous_allow: int
    previous_deny: int
    locked_by: str
    locked_at: int
    origin: str = "manual"


def _lock(row: sqlite3.Row) -> ChannelLock:
    return ChannelLock(
        str(row["channel_id"]),
        str(row["guild_id"]),
        bool(row["had_overwrite"]),
        int(row["previous_allow"]),
        int(row["previous_deny"]),
        str(row["locked_by"]),
        int(row["locked_at"]),
        str(row["origin"]),
    )


def _case(row: sqlite3.Row) -> Case:
    return Case(
        guild_id=str(row["guild_id"]),
        number=int(row["number"]),
        kind=str(row["kind"]),
        target_id=str(row["target_id"]),
        moderator_id=str(row["moderator_id"]),
        reason=cast("str | None", row["reason"]),
        duration_secs=cast("int | None", row["duration_secs"]),
        active=bool(row["active"]),
        automatic=bool(row["automatic"]),
        dm_status=cast("str | None", row["dm_status"]),
        related_case=cast("int | None", row["related_case"]),
        created_at=int(row["created_at"]),
        updated_at=int(row["updated_at"]),
    )


class Store:
    def __init__(self, db: Database, clock: Callable[[], float] = time.time) -> None:
        self.db = db
        self._clock = clock

    def now(self) -> int:
        return int(self._clock())

    def ensure_guild(self, guild_id: str) -> None:
        now = self.now()
        self.db.execute(
            "INSERT INTO guild_settings (guild_id, created_at, updated_at) VALUES (?, ?, ?) ON CONFLICT (guild_id) DO NOTHING",
            (guild_id, now, now),
        )

    def settings(self, guild_id: str) -> GuildSettings:
        row = self.db.one("SELECT * FROM guild_settings WHERE guild_id = ?", (guild_id,))
        roles = tuple(str(entry["role_id"]) for entry in self.db.all("SELECT role_id FROM moderator_roles WHERE guild_id = ? ORDER BY role_id", (guild_id,)))
        thresholds = tuple(
            Threshold(int(entry["warn_count"]), cast("ThresholdAction", str(entry["action"])), cast("int | None", entry["duration_secs"]))
            for entry in self.db.all("SELECT warn_count, action, duration_secs FROM warn_thresholds WHERE guild_id = ? ORDER BY warn_count", (guild_id,))
        )
        if row is None:
            return GuildSettings(guild_id, moderator_roles=roles, thresholds=thresholds)
        return GuildSettings(
            guild_id=guild_id,
            locale=str(row["locale"]),
            log_channel_id=cast("str | None", row["log_channel_id"]),
            warn_expiry_days=int(row["warn_expiry_days"]),
            sanction_dm=bool(row["sanction_dm"]),
            sanction_dm_template=cast("str | None", row["sanction_dm_template"]),
            translation_provider=str(row["translation_provider"]),
            left_at=cast("int | None", row["left_at"]),
            moderator_roles=roles,
            thresholds=thresholds,
        )

    def update_settings(self, guild_id: str, **values: object) -> GuildSettings:
        unknown = set(values) - SETTING_COLUMNS
        if unknown:
            raise ValueError(f"unknown settings: {', '.join(sorted(unknown))}")
        with self.db.transaction():
            self.ensure_guild(guild_id)
            for column, value in values.items():
                stored = int(value) if isinstance(value, bool) else value
                self.db.execute(f"UPDATE guild_settings SET {column} = ?, updated_at = ? WHERE guild_id = ?", (stored, self.now(), guild_id))
        return self.settings(guild_id)

    def set_thresholds(self, guild_id: str, thresholds: Iterable[Threshold]) -> GuildSettings:
        with self.db.transaction():
            self.ensure_guild(guild_id)
            self.db.execute("DELETE FROM warn_thresholds WHERE guild_id = ?", (guild_id,))
            for entry in thresholds:
                self.db.execute(
                    "INSERT INTO warn_thresholds (guild_id, warn_count, action, duration_secs) VALUES (?, ?, ?, ?)",
                    (guild_id, entry.count, entry.action, entry.duration),
                )
        return self.settings(guild_id)

    def add_moderator_role(self, guild_id: str, role_id: str) -> bool:
        with self.db.transaction():
            self.ensure_guild(guild_id)
            cursor = self.db.execute("INSERT INTO moderator_roles (guild_id, role_id) VALUES (?, ?) ON CONFLICT DO NOTHING", (guild_id, role_id))
            return cursor.rowcount > 0

    def remove_moderator_role(self, guild_id: str, role_id: str) -> bool:
        cursor = self.db.execute("DELETE FROM moderator_roles WHERE guild_id = ? AND role_id = ?", (guild_id, role_id))
        return cursor.rowcount > 0

    def user_locale(self, user_id: str) -> str | None:
        row = self.db.one("SELECT locale FROM user_settings WHERE user_id = ?", (user_id,))
        return None if row is None else cast("str | None", row["locale"])

    def set_user_locale(self, user_id: str, locale: str | None) -> None:
        if locale is None:
            self.db.execute("DELETE FROM user_settings WHERE user_id = ?", (user_id,))
            return
        self.db.execute(
            "INSERT INTO user_settings (user_id, locale, updated_at) VALUES (?, ?, ?) ON CONFLICT (user_id) DO UPDATE SET locale = excluded.locale, updated_at = excluded.updated_at",
            (user_id, locale, self.now()),
        )

    def create_case(
        self,
        guild_id: str,
        kind: str,
        target_id: str,
        moderator_id: str,
        reason: str | None,
        *,
        duration_secs: int | None = None,
        active: bool = False,
        automatic: bool = False,
        dm_status: DmStatus | None = None,
        related_case: int | None = None,
    ) -> Case:
        now = self.now()
        with self.db.transaction():
            self.ensure_guild(guild_id)
            self.db.execute(
                "INSERT INTO case_counters (guild_id, last_number) VALUES (?, 1) ON CONFLICT (guild_id) DO UPDATE SET last_number = last_number + 1",
                (guild_id,),
            )
            counter = self.db.one("SELECT last_number FROM case_counters WHERE guild_id = ?", (guild_id,))
            if counter is None:
                raise RuntimeError("the case counter vanished inside its transaction")
            number = int(counter["last_number"])
            self.db.execute(
                "INSERT INTO mod_cases (guild_id, number, kind, target_id, moderator_id, reason, duration_secs, active, automatic, dm_status, related_case, created_at, updated_at)"
                " VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                (guild_id, number, kind, target_id, moderator_id, reason, duration_secs, int(active), int(automatic), dm_status, related_case, now, now),
            )
        created = self.case(guild_id, number)
        if created is None:
            raise RuntimeError("a case was not stored")
        return created

    def case(self, guild_id: str, number: int) -> Case | None:
        row = self.db.one("SELECT * FROM mod_cases WHERE guild_id = ? AND number = ?", (guild_id, number))
        return None if row is None else _case(row)

    def last_case_number(self, guild_id: str) -> int:
        row = self.db.one("SELECT last_number FROM case_counters WHERE guild_id = ?", (guild_id,))
        return 0 if row is None else int(row["last_number"])

    def update_case_reason(self, guild_id: str, number: int, reason: str | None) -> Case | None:
        self.db.execute("UPDATE mod_cases SET reason = ?, updated_at = ? WHERE guild_id = ? AND number = ?", (reason, self.now(), guild_id, number))
        return self.case(guild_id, number)

    def delete_case(self, guild_id: str, number: int) -> bool:
        with self.db.transaction():
            self.db.execute("DELETE FROM temp_bans WHERE guild_id = ? AND case_number = ?", (guild_id, number))
            cursor = self.db.execute("DELETE FROM mod_cases WHERE guild_id = ? AND number = ?", (guild_id, number))
            return cursor.rowcount > 0

    def cases_for(self, guild_id: str, target_id: str, *, offset: int = 0, limit: int = 5, include_notes: bool = True) -> list[Case]:
        notes = "" if include_notes else " AND kind != 'note'"
        rows = self.db.all(
            f"SELECT * FROM mod_cases WHERE guild_id = ? AND target_id = ?{notes} ORDER BY number DESC LIMIT ? OFFSET ?",
            (guild_id, target_id, limit, offset),
        )
        return [_case(row) for row in rows]

    def count_cases_for(self, guild_id: str, target_id: str, *, include_notes: bool = True) -> int:
        notes = "" if include_notes else " AND kind != 'note'"
        row = self.db.one(f"SELECT COUNT(*) AS total FROM mod_cases WHERE guild_id = ? AND target_id = ?{notes}", (guild_id, target_id))
        return 0 if row is None else int(row["total"])

    def _warn_horizon(self, now: int, expiry_days: int) -> int:
        return 0 if expiry_days <= 0 else now - expiry_days * 86_400

    def active_warns(self, guild_id: str, target_id: str, expiry_days: int) -> list[Case]:
        horizon = self._warn_horizon(self.now(), expiry_days)
        rows = self.db.all(
            "SELECT * FROM mod_cases WHERE guild_id = ? AND target_id = ? AND kind = 'warn' AND active = 1 AND created_at >= ? ORDER BY number DESC",
            (guild_id, target_id, horizon),
        )
        return [_case(row) for row in rows]

    def recent_active_warns(self, guild_id: str, expiry_days: int, limit: int = 25) -> list[Case]:
        horizon = self._warn_horizon(self.now(), expiry_days)
        rows = self.db.all(
            "SELECT * FROM mod_cases WHERE guild_id = ? AND kind = 'warn' AND active = 1 AND created_at >= ? ORDER BY number DESC LIMIT ?",
            (guild_id, horizon, limit),
        )
        return [_case(row) for row in rows]

    def deactivate_warn(self, guild_id: str, number: int) -> bool:
        cursor = self.db.execute(
            "UPDATE mod_cases SET active = 0, updated_at = ? WHERE guild_id = ? AND number = ? AND kind = 'warn' AND active = 1",
            (self.now(), guild_id, number),
        )
        return cursor.rowcount > 0

    def deactivate_warns(self, guild_id: str, target_id: str) -> int:
        cursor = self.db.execute(
            "UPDATE mod_cases SET active = 0, updated_at = ? WHERE guild_id = ? AND target_id = ? AND kind = 'warn' AND active = 1",
            (self.now(), guild_id, target_id),
        )
        return cursor.rowcount

    def add_temp_ban(self, guild_id: str, user_id: str, expires_at: int, case_number: int) -> None:
        with self.db.transaction():
            self.ensure_guild(guild_id)
            self.db.execute(
                "INSERT INTO temp_bans (guild_id, user_id, expires_at, case_number) VALUES (?, ?, ?, ?)"
                " ON CONFLICT (guild_id, user_id) DO UPDATE SET expires_at = excluded.expires_at, case_number = excluded.case_number, attempts = 0, next_attempt_at = 0",
                (guild_id, user_id, expires_at, case_number),
            )

    def remove_temp_ban(self, guild_id: str, user_id: str) -> bool:
        cursor = self.db.execute("DELETE FROM temp_bans WHERE guild_id = ? AND user_id = ?", (guild_id, user_id))
        return cursor.rowcount > 0

    def temp_ban(self, guild_id: str, user_id: str) -> TempBan | None:
        row = self.db.one("SELECT * FROM temp_bans WHERE guild_id = ? AND user_id = ?", (guild_id, user_id))
        return None if row is None else TempBan(str(row["guild_id"]), str(row["user_id"]), int(row["expires_at"]), int(row["case_number"]), int(row["attempts"]))

    def due_temp_bans(self, limit: int = 20) -> list[TempBan]:
        now = self.now()
        rows = self.db.all(
            "SELECT t.* FROM temp_bans t JOIN guild_settings g ON g.guild_id = t.guild_id"
            " WHERE t.expires_at <= ? AND t.next_attempt_at <= ? AND g.left_at IS NULL ORDER BY t.expires_at LIMIT ?",
            (now, now, limit),
        )
        return [TempBan(str(row["guild_id"]), str(row["user_id"]), int(row["expires_at"]), int(row["case_number"]), int(row["attempts"])) for row in rows]

    def defer_temp_ban(self, guild_id: str, user_id: str, wait: int) -> None:
        self.db.execute(
            "UPDATE temp_bans SET attempts = attempts + 1, next_attempt_at = ? WHERE guild_id = ? AND user_id = ?",
            (self.now() + wait, guild_id, user_id),
        )

    def save_lock(self, lock: ChannelLock) -> None:
        with self.db.transaction():
            self.ensure_guild(lock.guild_id)
            self.db.execute(
                "INSERT INTO channel_locks (channel_id, guild_id, had_overwrite, previous_allow, previous_deny, locked_by, locked_at, origin) VALUES (?, ?, ?, ?, ?, ?, ?, ?)"
                " ON CONFLICT (channel_id) DO NOTHING",
                (lock.channel_id, lock.guild_id, int(lock.had_overwrite), lock.previous_allow, lock.previous_deny, lock.locked_by, lock.locked_at, lock.origin),
            )

    def lock_of(self, channel_id: str) -> ChannelLock | None:
        row = self.db.one("SELECT * FROM channel_locks WHERE channel_id = ?", (channel_id,))
        return None if row is None else _lock(row)

    def locks_of(self, guild_id: str, origin: str) -> list[ChannelLock]:
        return [_lock(row) for row in self.db.all("SELECT * FROM channel_locks WHERE guild_id = ? AND origin = ? ORDER BY channel_id", (guild_id, origin))]

    def remove_lock(self, channel_id: str) -> bool:
        cursor = self.db.execute("DELETE FROM channel_locks WHERE channel_id = ?", (channel_id,))
        return cursor.rowcount > 0

    def command_digest(self, application_id: str) -> str | None:
        row = self.db.one("SELECT digest FROM command_sync WHERE application_id = ?", (application_id,))
        return None if row is None else str(row["digest"])

    def save_command_digest(self, application_id: str, digest: str) -> None:
        self.db.execute(
            "INSERT INTO command_sync (application_id, digest, synced_at) VALUES (?, ?, ?) ON CONFLICT (application_id) DO UPDATE SET digest = excluded.digest, synced_at = excluded.synced_at",
            (application_id, digest, self.now()),
        )

    def present_guilds(self) -> list[str]:
        return [str(row["guild_id"]) for row in self.db.all("SELECT guild_id FROM guild_settings WHERE left_at IS NULL ORDER BY guild_id")]

    def known_guilds(self) -> list[str]:
        return [str(row["guild_id"]) for row in self.db.all("SELECT guild_id FROM guild_settings ORDER BY guild_id")]

    def mark_left(self, guild_id: str) -> None:
        self.db.execute("UPDATE guild_settings SET left_at = ? WHERE guild_id = ? AND left_at IS NULL", (self.now(), guild_id))

    def mark_present(self, guild_id: str) -> None:
        self.db.execute("UPDATE guild_settings SET left_at = NULL WHERE guild_id = ? AND left_at IS NOT NULL", (guild_id,))

    def reconcile_presence(self, present: Iterable[str]) -> list[str]:
        visible = set(present)
        departed: list[str] = []
        with self.db.transaction():
            for guild_id in self.known_guilds():
                if guild_id in visible:
                    self.mark_present(guild_id)
                else:
                    settings = self.settings(guild_id)
                    if settings.left_at is None:
                        self.mark_left(guild_id)
                        departed.append(guild_id)
        return departed

    def purge_departed(self, days: int = RETENTION_DAYS) -> list[str]:
        horizon = self.now() - days * 86_400
        rows = self.db.all("SELECT guild_id FROM guild_settings WHERE left_at IS NOT NULL AND left_at <= ?", (horizon,))
        purged = [str(row["guild_id"]) for row in rows]
        with self.db.transaction():
            for guild_id in purged:
                self.erase_guild(guild_id)
        return purged

    def erase_guild(self, guild_id: str) -> None:
        with self.db.transaction():
            self.db.execute("DELETE FROM guild_settings WHERE guild_id = ?", (guild_id,))

    def guild_row_count(self, guild_id: str) -> int:
        total = 0
        for table in GUILD_TABLES:
            row = self.db.one(f"SELECT COUNT(*) AS total FROM {table} WHERE guild_id = ?", (guild_id,))
            total += 0 if row is None else int(row["total"])
        return total
