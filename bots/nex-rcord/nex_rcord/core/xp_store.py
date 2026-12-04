from __future__ import annotations

import sqlite3
from collections.abc import Iterable, Sequence
from dataclasses import dataclass
from typing import cast

from .levels import XP_MAX, Curve, Reward, clamp_xp, level_for, month_key, week_key
from .store import Store

XP_COLUMNS: frozenset[str] = frozenset(
    {
        "enabled",
        "formula",
        "base",
        "factor_pct",
        "gain_min",
        "gain_max",
        "cooldown_secs",
        "voice_enabled",
        "voice_xp",
        "antifarm",
        "announce_mode",
        "announce_channel_id",
        "announce_style",
        "announce_text",
        "reward_mode",
        "rewards_dirty",
        "booster_role_id",
        "board_channel_id",
        "board_message_id",
        "board_digest",
        "board_edited_at",
    }
)
REWARDS_MAX = 25
EXCLUSIONS_MAX = 25
BOARD_COLUMNS: dict[tuple[str, str], str] = {
    ("xp", "total"): "total_xp",
    ("xp", "semaine"): "week_xp",
    ("xp", "mois"): "month_xp",
    ("vocal", "total"): "voice_seconds",
    ("vocal", "semaine"): "week_voice",
    ("vocal", "mois"): "month_voice",
    ("messages", "total"): "messages",
    ("messages", "semaine"): "week_messages",
    ("messages", "mois"): "month_messages",
}


@dataclass(frozen=True)
class XpSettings:
    guild_id: str
    enabled: bool = False
    formula: str = "linear"
    base: int = 300
    factor_pct: int = 110
    gain_min: int = 15
    gain_max: int = 25
    cooldown_secs: int = 60
    voice_enabled: bool = True
    voice_xp: int = 10
    antifarm: bool = True
    announce_mode: str = "current"
    announce_channel_id: str | None = None
    announce_style: str = "text"
    announce_text: str | None = None
    reward_mode: str = "stack"
    rewards_dirty: bool = False
    booster_role_id: str | None = None
    board_channel_id: str | None = None
    board_message_id: str | None = None
    board_digest: str | None = None
    board_edited_at: int = 0

    @property
    def curve(self) -> Curve:
        return Curve(self.formula, self.base, self.factor_pct)


@dataclass(frozen=True)
class Profile:
    guild_id: str
    user_id: str
    total_xp: int = 0
    level: int = 0
    messages: int = 0
    voice_seconds: int = 0
    week_xp: int = 0
    week_messages: int = 0
    week_voice: int = 0
    month_xp: int = 0
    month_messages: int = 0
    month_voice: int = 0
    left_at: int | None = None


@dataclass(frozen=True)
class Change:
    guild_id: str
    user_id: str
    old_total: int
    new_total: int
    old_level: int
    new_level: int

    @property
    def leveled_up(self) -> bool:
        return self.new_level > self.old_level

    @property
    def level_changed(self) -> bool:
        return self.new_level != self.old_level


@dataclass(frozen=True)
class Gain:
    user_id: str
    xp: int
    messages: int = 0
    voice_seconds: int = 0


@dataclass(frozen=True)
class Multiplier:
    kind: str
    target_id: str
    percent: int


@dataclass(frozen=True)
class Exclusions:
    roles: frozenset[str] = frozenset()
    channels: frozenset[str] = frozenset()


@dataclass(frozen=True)
class Background:
    kind: str
    value: str
    image: bytes | None
    updated_at: int


@dataclass(frozen=True)
class Standing:
    user_id: str
    value: int


def _settings(guild_id: str, row: sqlite3.Row | None) -> XpSettings:
    if row is None:
        return XpSettings(guild_id)
    return XpSettings(
        guild_id,
        bool(row["enabled"]),
        str(row["formula"]),
        int(row["base"]),
        int(row["factor_pct"]),
        int(row["gain_min"]),
        int(row["gain_max"]),
        int(row["cooldown_secs"]),
        bool(row["voice_enabled"]),
        int(row["voice_xp"]),
        bool(row["antifarm"]),
        str(row["announce_mode"]),
        cast("str | None", row["announce_channel_id"]),
        str(row["announce_style"]),
        cast("str | None", row["announce_text"]),
        str(row["reward_mode"]),
        bool(row["rewards_dirty"]),
        cast("str | None", row["booster_role_id"]),
        cast("str | None", row["board_channel_id"]),
        cast("str | None", row["board_message_id"]),
        cast("str | None", row["board_digest"]),
        int(row["board_edited_at"]),
    )


def _rolled(row: sqlite3.Row, week: int, month: int) -> tuple[int, int, int, int, int, int]:
    same_week = int(row["week_key"]) == week
    same_month = int(row["month_key"]) == month
    return (
        int(row["week_xp"]) if same_week else 0,
        int(row["week_messages"]) if same_week else 0,
        int(row["week_voice"]) if same_week else 0,
        int(row["month_xp"]) if same_month else 0,
        int(row["month_messages"]) if same_month else 0,
        int(row["month_voice"]) if same_month else 0,
    )


def _numeric_order(column: str) -> str:
    return f"{column} DESC, length(user_id) ASC, user_id ASC"


def _stored(value: object) -> object:
    return int(value) if isinstance(value, bool) else value


class XpStore:
    def __init__(self, store: Store) -> None:
        self.store = store
        self.db = store.db

    def settings(self, guild_id: str) -> XpSettings:
        return _settings(guild_id, self.db.one("SELECT * FROM xp_settings WHERE guild_id = ?", (guild_id,)))

    def _ensure_settings(self, guild_id: str) -> None:
        self.store.ensure_guild(guild_id)
        self.db.execute("INSERT INTO xp_settings (guild_id, updated_at) VALUES (?, ?) ON CONFLICT (guild_id) DO NOTHING", (guild_id, self.store.now()))

    def update(self, guild_id: str, **values: object) -> XpSettings:
        unknown = set(values) - XP_COLUMNS
        if unknown:
            raise ValueError(f"unknown xp_settings columns: {', '.join(sorted(unknown))}")
        columns = sorted(values)
        stored = [_stored(values[column]) for column in columns]
        assignments = "".join(f"{column} = ?, " for column in columns)
        with self.db.transaction():
            self._ensure_settings(guild_id)
            self.db.execute(f"UPDATE xp_settings SET {assignments}updated_at = ? WHERE guild_id = ?", (*stored, self.store.now(), guild_id))
        return self.settings(guild_id)

    def enabled_guilds(self) -> list[str]:
        rows = self.db.all("SELECT x.guild_id FROM xp_settings x JOIN guild_settings g ON g.guild_id = x.guild_id WHERE x.enabled = 1 AND g.left_at IS NULL ORDER BY x.guild_id")
        return [str(row["guild_id"]) for row in rows]

    def board_guilds(self) -> list[str]:
        rows = self.db.all(
            "SELECT x.guild_id FROM xp_settings x JOIN guild_settings g ON g.guild_id = x.guild_id WHERE x.enabled = 1 AND x.board_channel_id IS NOT NULL AND g.left_at IS NULL ORDER BY x.guild_id"
        )
        return [str(row["guild_id"]) for row in rows]

    def dirty_guilds(self) -> list[str]:
        rows = self.db.all("SELECT x.guild_id FROM xp_settings x JOIN guild_settings g ON g.guild_id = x.guild_id WHERE x.rewards_dirty = 1 AND g.left_at IS NULL ORDER BY x.guild_id")
        return [str(row["guild_id"]) for row in rows]

    def profile(self, guild_id: str, user_id: str, now: float | None = None) -> Profile:
        row = self.db.one("SELECT * FROM xp_profiles WHERE guild_id = ? AND user_id = ?", (guild_id, user_id))
        if row is None:
            return Profile(guild_id, user_id)
        moment = self.store.now() if now is None else now
        week = _rolled(row, week_key(moment), month_key(moment))
        return Profile(
            guild_id,
            user_id,
            int(row["total_xp"]),
            int(row["level"]),
            int(row["messages"]),
            int(row["voice_seconds"]),
            *week,
            left_at=cast("int | None", row["left_at"]),
        )

    def totals(self, guild_id: str) -> dict[str, int]:
        rows = self.db.all("SELECT user_id, total_xp FROM xp_profiles WHERE guild_id = ?", (guild_id,))
        return {str(row["user_id"]): int(row["total_xp"]) for row in rows}

    def levels(self, guild_id: str) -> dict[str, int]:
        rows = self.db.all("SELECT user_id, level FROM xp_profiles WHERE guild_id = ?", (guild_id,))
        return {str(row["user_id"]): int(row["level"]) for row in rows}

    def _apply(self, guild_id: str, gain: Gain, curve: Curve, now: float, period: bool) -> Change:
        stamp = int(now)
        self.db.execute("INSERT INTO xp_profiles (guild_id, user_id, updated_at) VALUES (?, ?, ?) ON CONFLICT (guild_id, user_id) DO NOTHING", (guild_id, gain.user_id, stamp))
        row = self.db.one("SELECT * FROM xp_profiles WHERE guild_id = ? AND user_id = ?", (guild_id, gain.user_id))
        if row is None:
            raise RuntimeError("an xp profile vanished inside its transaction")
        old_total = int(row["total_xp"])
        old_level = int(row["level"])
        new_total = clamp_xp(old_total + gain.xp)
        new_level = level_for(curve, new_total)
        applied = new_total - old_total
        week = week_key(now)
        month = month_key(now)
        week_xp, week_messages, week_voice, month_xp, month_messages, month_voice = _rolled(row, week, month)
        if period:
            week_xp = max(0, week_xp + applied)
            month_xp = max(0, month_xp + applied)
            week_messages += gain.messages
            month_messages += gain.messages
            week_voice += gain.voice_seconds
            month_voice += gain.voice_seconds
        self.db.execute(
            "UPDATE xp_profiles SET total_xp = ?, level = ?, messages = messages + ?, voice_seconds = voice_seconds + ?,"
            " week_key = ?, week_xp = ?, week_messages = ?, week_voice = ?, month_key = ?, month_xp = ?, month_messages = ?, month_voice = ?,"
            " left_at = NULL, updated_at = ? WHERE guild_id = ? AND user_id = ?",
            (new_total, new_level, gain.messages, gain.voice_seconds, week, min(week_xp, XP_MAX), week_messages, week_voice, month, min(month_xp, XP_MAX), month_messages, month_voice, stamp, guild_id, gain.user_id),
        )
        return Change(guild_id, gain.user_id, old_total, new_total, old_level, new_level)

    def grant(self, guild_id: str, user_id: str, xp: int, *, messages: int = 0, voice_seconds: int = 0, now: float | None = None, period: bool = True) -> Change:
        moment = float(self.store.now()) if now is None else now
        with self.db.transaction():
            self._ensure_settings(guild_id)
            curve = self.settings(guild_id).curve
            return self._apply(guild_id, Gain(user_id, xp, messages, voice_seconds), curve, moment, period)

    def grant_many(self, guild_id: str, gains: Sequence[Gain], now: float | None = None) -> list[Change]:
        moment = float(self.store.now()) if now is None else now
        with self.db.transaction():
            self._ensure_settings(guild_id)
            curve = self.settings(guild_id).curve
            return [self._apply(guild_id, gain, curve, moment, True) for gain in gains]

    def set_total(self, guild_id: str, user_id: str, total: int, now: float | None = None) -> Change:
        moment = float(self.store.now()) if now is None else now
        with self.db.transaction():
            self._ensure_settings(guild_id)
            curve = self.settings(guild_id).curve
            current = self.db.one("SELECT total_xp FROM xp_profiles WHERE guild_id = ? AND user_id = ?", (guild_id, user_id))
            before = 0 if current is None else int(current["total_xp"])
            return self._apply(guild_id, Gain(user_id, clamp_xp(total) - before), curve, moment, False)

    def reset_member(self, guild_id: str, user_id: str) -> Change:
        with self.db.transaction():
            row = self.db.one("SELECT total_xp, level FROM xp_profiles WHERE guild_id = ? AND user_id = ?", (guild_id, user_id))
            self.db.execute("DELETE FROM xp_profiles WHERE guild_id = ? AND user_id = ?", (guild_id, user_id))
        if row is None:
            return Change(guild_id, user_id, 0, 0, 0, 0)
        return Change(guild_id, user_id, int(row["total_xp"]), 0, int(row["level"]), 0)

    def reset_guild(self, guild_id: str) -> int:
        with self.db.transaction():
            removed = self.db.execute("DELETE FROM xp_profiles WHERE guild_id = ?", (guild_id,)).rowcount
            self._ensure_settings(guild_id)
            self.db.execute("UPDATE xp_settings SET rewards_dirty = 1, updated_at = ? WHERE guild_id = ?", (self.store.now(), guild_id))
        return removed

    def transfer(self, guild_id: str, source_id: str, target_id: str, now: float | None = None) -> tuple[Change, Change]:
        if source_id == target_id:
            raise ValueError("an xp transfer needs two members")
        moment = float(self.store.now()) if now is None else now
        with self.db.transaction():
            self._ensure_settings(guild_id)
            curve = self.settings(guild_id).curve
            row = self.db.one("SELECT total_xp, level, messages, voice_seconds FROM xp_profiles WHERE guild_id = ? AND user_id = ?", (guild_id, source_id))
            if row is None:
                empty = Change(guild_id, source_id, 0, 0, 0, 0)
                target = self._apply(guild_id, Gain(target_id, 0), curve, moment, False)
                return empty, target
            total = int(row["total_xp"])
            self.db.execute("DELETE FROM xp_profiles WHERE guild_id = ? AND user_id = ?", (guild_id, source_id))
            target = self._apply(guild_id, Gain(target_id, total, int(row["messages"]), int(row["voice_seconds"])), curve, moment, False)
            return Change(guild_id, source_id, total, 0, int(row["level"]), 0), target

    def apply_curve(self, guild_id: str, curve: Curve) -> int:
        changed = 0
        with self.db.transaction():
            self._ensure_settings(guild_id)
            self.db.execute(
                "UPDATE xp_settings SET formula = ?, base = ?, factor_pct = ?, rewards_dirty = 1, updated_at = ? WHERE guild_id = ?",
                (curve.formula, curve.base, curve.factor_pct, self.store.now(), guild_id),
            )
            for row in self.db.all("SELECT user_id, total_xp, level FROM xp_profiles WHERE guild_id = ?", (guild_id,)):
                level = level_for(curve, int(row["total_xp"]))
                if level != int(row["level"]):
                    self.db.execute("UPDATE xp_profiles SET level = ? WHERE guild_id = ? AND user_id = ?", (level, guild_id, str(row["user_id"])))
                    changed += 1
        return changed

    def mark_left(self, guild_id: str, user_id: str) -> None:
        self.db.execute("UPDATE xp_profiles SET left_at = ? WHERE guild_id = ? AND user_id = ? AND left_at IS NULL", (self.store.now(), guild_id, user_id))

    def mark_back(self, guild_id: str, user_id: str) -> None:
        self.db.execute("UPDATE xp_profiles SET left_at = NULL WHERE guild_id = ? AND user_id = ? AND left_at IS NOT NULL", (guild_id, user_id))

    def _board_filter(self, kind: str, period: str, now: float) -> tuple[str, str, tuple[object, ...]]:
        column = BOARD_COLUMNS.get((kind, period))
        if column is None:
            raise ValueError(f"unknown leaderboard {kind}/{period}")
        if period == "semaine":
            return column, f"guild_id = ? AND left_at IS NULL AND week_key = ? AND {column} > 0", (week_key(now),)
        if period == "mois":
            return column, f"guild_id = ? AND left_at IS NULL AND month_key = ? AND {column} > 0", (month_key(now),)
        return column, f"guild_id = ? AND left_at IS NULL AND {column} > 0", ()

    def leaderboard(self, guild_id: str, kind: str, period: str, offset: int, limit: int, now: float | None = None) -> tuple[list[Standing], int]:
        moment = float(self.store.now()) if now is None else now
        column, where, extra = self._board_filter(kind, period, moment)
        count = self.db.one(f"SELECT COUNT(*) AS total FROM xp_profiles WHERE {where}", (guild_id, *extra))
        rows = self.db.all(f"SELECT user_id, {column} AS value FROM xp_profiles WHERE {where} ORDER BY {_numeric_order(column)} LIMIT ? OFFSET ?", (guild_id, *extra, limit, max(0, offset)))
        standings = [Standing(str(row["user_id"]), int(row["value"])) for row in rows]
        return standings, 0 if count is None else int(count["total"])

    def rank(self, guild_id: str, user_id: str, kind: str = "xp", period: str = "total", now: float | None = None) -> tuple[int, int] | None:
        moment = float(self.store.now()) if now is None else now
        column, where, extra = self._board_filter(kind, period, moment)
        mine = self.db.one(f"SELECT {column} AS value FROM xp_profiles WHERE {where} AND user_id = ?", (guild_id, *extra, user_id))
        count = self.db.one(f"SELECT COUNT(*) AS total FROM xp_profiles WHERE {where}", (guild_id, *extra))
        if mine is None or count is None:
            return None
        value = int(mine["value"])
        ahead = self.db.one(
            f"SELECT COUNT(*) AS total FROM xp_profiles WHERE {where} AND ({column} > ? OR ({column} = ? AND (length(user_id) < ? OR (length(user_id) = ? AND user_id < ?))))",
            (guild_id, *extra, value, value, len(user_id), len(user_id), user_id),
        )
        return (1 + (0 if ahead is None else int(ahead["total"])), int(count["total"]))

    def multipliers(self, guild_id: str) -> list[Multiplier]:
        rows = self.db.all("SELECT kind, target_id, percent FROM xp_multipliers WHERE guild_id = ? ORDER BY kind, percent DESC, target_id", (guild_id,))
        return [Multiplier(str(row["kind"]), str(row["target_id"]), int(row["percent"])) for row in rows]

    def set_multipliers(self, guild_id: str, entries: Iterable[Multiplier], limit: int) -> int:
        with self.db.transaction():
            self.store.ensure_guild(guild_id)
            for entry in entries:
                self.db.execute(
                    "INSERT INTO xp_multipliers (guild_id, kind, target_id, percent) VALUES (?, ?, ?, ?) ON CONFLICT (guild_id, kind, target_id) DO UPDATE SET percent = excluded.percent",
                    (guild_id, entry.kind, entry.target_id, entry.percent),
                )
            row = self.db.one("SELECT COUNT(*) AS total FROM xp_multipliers WHERE guild_id = ?", (guild_id,))
            total = 0 if row is None else int(row["total"])
            if total > limit:
                raise OverflowError(total)
        return total

    def remove_multiplier(self, guild_id: str, kind: str, target_id: str) -> bool:
        return self.db.execute("DELETE FROM xp_multipliers WHERE guild_id = ? AND kind = ? AND target_id = ?", (guild_id, kind, target_id)).rowcount > 0

    def clear_multipliers(self, guild_id: str) -> int:
        return self.db.execute("DELETE FROM xp_multipliers WHERE guild_id = ?", (guild_id,)).rowcount

    def exclusions(self, guild_id: str) -> Exclusions:
        rows = self.db.all("SELECT kind, target_id FROM xp_exclusions WHERE guild_id = ?", (guild_id,))
        roles = frozenset(str(row["target_id"]) for row in rows if row["kind"] == "role")
        channels = frozenset(str(row["target_id"]) for row in rows if row["kind"] == "channel")
        return Exclusions(roles, channels)

    def set_exclusions(self, guild_id: str, kind: str, target_ids: Sequence[str]) -> None:
        with self.db.transaction():
            self.store.ensure_guild(guild_id)
            self.db.execute("DELETE FROM xp_exclusions WHERE guild_id = ? AND kind = ?", (guild_id, kind))
            for target_id in list(dict.fromkeys(target_ids))[:EXCLUSIONS_MAX]:
                self.db.execute("INSERT INTO xp_exclusions (guild_id, kind, target_id) VALUES (?, ?, ?)", (guild_id, kind, target_id))

    def rewards(self, guild_id: str) -> list[Reward]:
        rows = self.db.all("SELECT level, role_id FROM xp_rewards WHERE guild_id = ? ORDER BY level", (guild_id,))
        return [Reward(int(row["level"]), str(row["role_id"])) for row in rows]

    def set_reward(self, guild_id: str, level: int, role_id: str) -> None:
        with self.db.transaction():
            self._ensure_settings(guild_id)
            self.db.execute("DELETE FROM xp_rewards WHERE guild_id = ? AND (level = ? OR role_id = ?)", (guild_id, level, role_id))
            self.db.execute("INSERT INTO xp_rewards (guild_id, level, role_id) VALUES (?, ?, ?)", (guild_id, level, role_id))
            self.db.execute("UPDATE xp_settings SET rewards_dirty = 1, updated_at = ? WHERE guild_id = ?", (self.store.now(), guild_id))

    def remove_reward(self, guild_id: str, level: int) -> bool:
        with self.db.transaction():
            removed = self.db.execute("DELETE FROM xp_rewards WHERE guild_id = ? AND level = ?", (guild_id, level)).rowcount > 0
            if removed:
                self._ensure_settings(guild_id)
                self.db.execute("UPDATE xp_settings SET rewards_dirty = 1, updated_at = ? WHERE guild_id = ?", (self.store.now(), guild_id))
        return removed

    def background(self, guild_id: str, user_id: str) -> Background | None:
        row = self.db.one("SELECT kind, value, image, updated_at FROM xp_backgrounds WHERE guild_id = ? AND user_id = ?", (guild_id, user_id))
        if row is None:
            return None
        image = cast("bytes | None", row["image"])
        return Background(str(row["kind"]), str(row["value"]), None if image is None else bytes(image), int(row["updated_at"]))

    def set_background(self, guild_id: str, user_id: str, kind: str, value: str, image: bytes | None) -> None:
        with self.db.transaction():
            self.store.ensure_guild(guild_id)
            self.db.execute(
                "INSERT INTO xp_backgrounds (guild_id, user_id, kind, value, image, updated_at) VALUES (?, ?, ?, ?, ?, ?)"
                " ON CONFLICT (guild_id, user_id) DO UPDATE SET kind = excluded.kind, value = excluded.value, image = excluded.image, updated_at = excluded.updated_at",
                (guild_id, user_id, kind, value, image, self.store.now()),
            )

    def clear_background(self, guild_id: str, user_id: str) -> bool:
        return self.db.execute("DELETE FROM xp_backgrounds WHERE guild_id = ? AND user_id = ?", (guild_id, user_id)).rowcount > 0
