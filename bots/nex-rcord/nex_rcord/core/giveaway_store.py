from __future__ import annotations

import random
import sqlite3
from collections.abc import Iterable
from dataclasses import dataclass
from typing import cast

from .community import WEIGHT_MAX, WEIGHT_MIN, weighted_draw
from .errors import InvalidArgument
from .store import Store

ACTIVE_MAX = 25
WINNERS_MAX = 50
PRIZE_MAX = 200
DURATION_MIN = 60
DURATION_MAX = 60 * 86_400
BONUSES_MAX = 5
LEVEL_MAX = 1_000
VOICE_MAX = 315_360_000
MESSAGES_MAX = 10_000_000
DAYS_MAX = 3_650
ROUNDS_MAX = 1_000
EDITABLE = frozenset({"prize", "winners", "duration_secs", "ends_at", "min_level", "min_voice_secs", "min_messages", "min_days", "required_role_id", "channel_id"})


@dataclass(frozen=True)
class Giveaway:
    giveaway_id: int
    guild_id: str
    channel_id: str
    message_id: str | None
    host_id: str
    prize: str
    winners: int
    duration_secs: int
    ends_at: int
    status: str
    min_level: int
    min_voice_secs: int
    min_messages: int
    min_days: int
    required_role_id: str | None
    message_lost: bool
    created_at: int
    ended_at: int | None
    bonuses: tuple[tuple[str, int], ...] = ()

    @property
    def has_conditions(self) -> bool:
        return bool(self.min_level or self.min_voice_secs or self.min_messages or self.min_days or self.required_role_id)


@dataclass(frozen=True)
class Draw:
    giveaway: Giveaway
    round: int
    winners: tuple[str, ...]
    entrants: int


def _optional_int(value: object) -> int | None:
    return None if value is None else int(cast("int", value))


def clean_prize(text: str) -> str:
    cleaned = " ".join(text.split())
    if not 1 <= len(cleaned) <= PRIZE_MAX:
        raise InvalidArgument("giveaways.bad_prize", maximum=PRIZE_MAX)
    return cleaned


def check_winners(count: int) -> int:
    if not 1 <= count <= WINNERS_MAX:
        raise InvalidArgument("errors.out_of_range", name="gagnants", low=1, high=WINNERS_MAX)
    return count


def check_duration(seconds: int) -> int:
    if not DURATION_MIN <= seconds <= DURATION_MAX:
        raise InvalidArgument("giveaways.bad_duration", minimum=DURATION_MIN // 60, maximum=DURATION_MAX // 86_400)
    return seconds


def check_bonuses(bonuses: Iterable[tuple[str, int]]) -> list[tuple[str, int]]:
    kept: dict[str, int] = {}
    for role_id, weight in bonuses:
        if not WEIGHT_MIN <= weight <= WEIGHT_MAX:
            raise InvalidArgument("giveaways.bad_weight", minimum=WEIGHT_MIN, maximum=WEIGHT_MAX)
        kept[role_id] = weight
    if len(kept) > BONUSES_MAX:
        raise InvalidArgument("giveaways.too_many_bonuses", maximum=BONUSES_MAX)
    return sorted(kept.items())


class GiveawayStore:
    def __init__(self, store: Store) -> None:
        self.store = store
        self.db = store.db

    def _giveaway(self, row: sqlite3.Row) -> Giveaway:
        giveaway_id = int(row["giveaway_id"])
        bonuses = tuple((str(entry["role_id"]), int(entry["weight"])) for entry in self.db.all("SELECT role_id, weight FROM giveaway_bonuses WHERE giveaway_id = ? ORDER BY role_id", (giveaway_id,)))
        return Giveaway(
            giveaway_id,
            str(row["guild_id"]),
            str(row["channel_id"]),
            cast("str | None", row["message_id"]),
            str(row["host_id"]),
            str(row["prize"]),
            int(row["winners"]),
            int(row["duration_secs"]),
            int(row["ends_at"]),
            str(row["status"]),
            int(row["min_level"]),
            int(row["min_voice_secs"]),
            int(row["min_messages"]),
            int(row["min_days"]),
            cast("str | None", row["required_role_id"]),
            bool(row["message_lost"]),
            int(row["created_at"]),
            _optional_int(row["ended_at"]),
            bonuses,
        )

    def giveaway(self, giveaway_id: int) -> Giveaway | None:
        row = self.db.one("SELECT * FROM giveaways WHERE giveaway_id = ?", (giveaway_id,))
        return None if row is None else self._giveaway(row)

    def of_guild(self, guild_id: str, giveaway_id: int) -> Giveaway | None:
        found = self.giveaway(giveaway_id)
        return found if found is not None and found.guild_id == guild_id else None

    def by_message(self, guild_id: str, message_id: str) -> Giveaway | None:
        row = self.db.one("SELECT * FROM giveaways WHERE guild_id = ? AND message_id = ?", (guild_id, message_id))
        return None if row is None else self._giveaway(row)

    def active_count(self, guild_id: str) -> int:
        row = self.db.one("SELECT COUNT(*) AS total FROM giveaways WHERE guild_id = ? AND status = 'active'", (guild_id,))
        return 0 if row is None else int(row["total"])

    def create_draft(
        self,
        guild_id: str,
        channel_id: str,
        host_id: str,
        prize: str,
        winners: int,
        duration_secs: int,
        *,
        min_level: int = 0,
        min_voice_secs: int = 0,
        min_messages: int = 0,
        min_days: int = 0,
        required_role_id: str | None = None,
    ) -> Giveaway:
        now = self.store.now()
        with self.db.transaction():
            self.store.ensure_guild(guild_id)
            self.db.execute("DELETE FROM giveaways WHERE guild_id = ? AND host_id = ? AND status = 'draft' AND created_at < ?", (guild_id, host_id, now - 3_600))
            cursor = self.db.execute(
                "INSERT INTO giveaways (guild_id, channel_id, host_id, prize, winners, duration_secs, ends_at, status, min_level, min_voice_secs, min_messages, min_days, required_role_id, created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?, ?, 'draft', ?, ?, ?, ?, ?, ?, ?)",
                (
                    guild_id,
                    channel_id,
                    host_id,
                    clean_prize(prize),
                    check_winners(winners),
                    check_duration(duration_secs),
                    now + duration_secs,
                    min_level,
                    min_voice_secs,
                    min_messages,
                    min_days,
                    required_role_id,
                    now,
                    now,
                ),
            )
        found = self.giveaway(int(cursor.lastrowid or 0))
        assert found is not None
        return found

    def update(self, giveaway_id: int, **values: object) -> Giveaway:
        unknown = set(values) - EDITABLE
        if unknown:
            raise ValueError(f"unknown giveaways columns: {', '.join(sorted(unknown))}")
        stored = dict(values)
        if isinstance(stored.get("prize"), str):
            stored["prize"] = clean_prize(str(stored["prize"]))
        if isinstance(stored.get("winners"), int):
            check_winners(int(cast("int", stored["winners"])))
        if isinstance(stored.get("duration_secs"), int):
            check_duration(int(cast("int", stored["duration_secs"])))
        columns = sorted(stored)
        assignments = "".join(f"{column} = ?, " for column in columns)
        cursor = self.db.execute(
            f"UPDATE giveaways SET {assignments}updated_at = ? WHERE giveaway_id = ? AND status IN ('draft', 'active')",
            (*[stored[column] for column in columns], self.store.now(), giveaway_id),
        )
        if cursor.rowcount == 0:
            raise InvalidArgument("giveaways.not_running")
        found = self.giveaway(giveaway_id)
        assert found is not None
        return found

    def set_bonuses(self, giveaway_id: int, bonuses: Iterable[tuple[str, int]]) -> Giveaway:
        kept = check_bonuses(bonuses)
        with self.db.transaction():
            found = self.giveaway(giveaway_id)
            if found is None or found.status not in ("draft", "active"):
                raise InvalidArgument("giveaways.not_running")
            self.db.execute("DELETE FROM giveaway_bonuses WHERE giveaway_id = ?", (giveaway_id,))
            for role_id, weight in kept:
                self.db.execute("INSERT INTO giveaway_bonuses (guild_id, giveaway_id, role_id, weight) VALUES (?, ?, ?, ?)", (found.guild_id, giveaway_id, role_id, weight))
        updated = self.giveaway(giveaway_id)
        assert updated is not None
        return updated

    def publish(self, giveaway_id: int, message_id: str) -> Giveaway:
        now = self.store.now()
        with self.db.transaction():
            found = self.giveaway(giveaway_id)
            if found is None or found.status != "draft":
                raise InvalidArgument("giveaways.not_draft")
            if self.active_count(found.guild_id) >= ACTIVE_MAX:
                raise InvalidArgument("giveaways.too_many", maximum=ACTIVE_MAX)
            self.db.execute(
                "UPDATE giveaways SET status = 'active', message_id = ?, ends_at = ?, updated_at = ? WHERE giveaway_id = ? AND status = 'draft'",
                (message_id, now + found.duration_secs, now, giveaway_id),
            )
        published = self.giveaway(giveaway_id)
        assert published is not None
        return published

    def move_message(self, giveaway_id: int, channel_id: str, message_id: str) -> None:
        self.db.execute("UPDATE giveaways SET channel_id = ?, message_id = ?, message_lost = 0, updated_at = ? WHERE giveaway_id = ?", (channel_id, message_id, self.store.now(), giveaway_id))

    def mark_lost(self, giveaway_id: int) -> None:
        self.db.execute("UPDATE giveaways SET message_lost = 1, updated_at = ? WHERE giveaway_id = ?", (self.store.now(), giveaway_id))

    def discard_draft(self, giveaway_id: int) -> bool:
        return self.db.execute("DELETE FROM giveaways WHERE giveaway_id = ? AND status = 'draft'", (giveaway_id,)).rowcount > 0

    def enter(self, giveaway_id: int, user_id: str, weight: int) -> bool:
        with self.db.transaction():
            row = self.db.one("SELECT guild_id, status, ends_at FROM giveaways WHERE giveaway_id = ?", (giveaway_id,))
            if row is None or str(row["status"]) != "active" or int(row["ends_at"]) <= self.store.now():
                raise InvalidArgument("giveaways.closed")
            cursor = self.db.execute(
                "INSERT INTO giveaway_entries (guild_id, giveaway_id, user_id, weight, entered_at) VALUES (?, ?, ?, ?, ?) ON CONFLICT (giveaway_id, user_id) DO NOTHING",
                (str(row["guild_id"]), giveaway_id, user_id, max(1, min(WEIGHT_MAX, weight)), self.store.now()),
            )
        return cursor.rowcount > 0

    def leave(self, giveaway_id: int, user_id: str) -> bool:
        with self.db.transaction():
            row = self.db.one("SELECT status FROM giveaways WHERE giveaway_id = ?", (giveaway_id,))
            if row is None or str(row["status"]) != "active":
                raise InvalidArgument("giveaways.closed")
            return self.db.execute("DELETE FROM giveaway_entries WHERE giveaway_id = ? AND user_id = ?", (giveaway_id, user_id)).rowcount > 0

    def entry(self, giveaway_id: int, user_id: str) -> int | None:
        row = self.db.one("SELECT weight FROM giveaway_entries WHERE giveaway_id = ? AND user_id = ?", (giveaway_id, user_id))
        return None if row is None else int(row["weight"])

    def entry_count(self, giveaway_id: int) -> int:
        row = self.db.one("SELECT COUNT(*) AS total FROM giveaway_entries WHERE giveaway_id = ?", (giveaway_id,))
        return 0 if row is None else int(row["total"])

    def entries(self, giveaway_id: int) -> list[tuple[str, int]]:
        rows = self.db.all("SELECT user_id, weight FROM giveaway_entries WHERE giveaway_id = ? ORDER BY entered_at, user_id", (giveaway_id,))
        return [(str(row["user_id"]), int(row["weight"])) for row in rows]

    def listing(self, guild_id: str, offset: int, limit: int) -> list[Giveaway]:
        rows = self.db.all(
            "SELECT * FROM giveaways WHERE guild_id = ? AND status IN ('active', 'ended') ORDER BY CASE status WHEN 'active' THEN 0 ELSE 1 END, CASE status WHEN 'active' THEN ends_at ELSE -ended_at END, giveaway_id LIMIT ? OFFSET ?",
            (guild_id, limit, offset),
        )
        return [self._giveaway(row) for row in rows]

    def listed_count(self, guild_id: str) -> int:
        row = self.db.one("SELECT COUNT(*) AS total FROM giveaways WHERE guild_id = ? AND status IN ('active', 'ended')", (guild_id,))
        return 0 if row is None else int(row["total"])

    def search(self, guild_id: str, text: str, statuses: tuple[str, ...], limit: int) -> list[Giveaway]:
        marks = ", ".join("?" for _ in statuses)
        rows = self.db.all(
            f"SELECT * FROM giveaways WHERE guild_id = ? AND status IN ({marks}) AND (prize LIKE ? OR CAST(giveaway_id AS TEXT) = ?) ORDER BY giveaway_id DESC LIMIT ?",
            (guild_id, *statuses, f"%{text.strip()}%", text.strip(), limit),
        )
        return [self._giveaway(row) for row in rows]

    def due(self, now: int) -> list[Giveaway]:
        rows = self.db.all("SELECT g.* FROM giveaways g JOIN guild_settings s ON s.guild_id = g.guild_id WHERE g.status = 'active' AND g.ends_at <= ? AND s.left_at IS NULL ORDER BY g.ends_at", (now,))
        return [self._giveaway(row) for row in rows]

    def _record(self, giveaway: Giveaway, round_number: int, winners: list[str], weights: dict[str, int], requested_by: str | None) -> None:
        self.db.execute(
            "INSERT INTO giveaway_draws (guild_id, giveaway_id, round, requested_by, drawn_at) VALUES (?, ?, ?, ?, ?)",
            (giveaway.guild_id, giveaway.giveaway_id, round_number, requested_by, self.store.now()),
        )
        for user_id in winners:
            self.db.execute(
                "INSERT INTO giveaway_winners (guild_id, giveaway_id, user_id, round, weight) VALUES (?, ?, ?, ?, ?)",
                (giveaway.guild_id, giveaway.giveaway_id, user_id, round_number, weights.get(user_id, 1)),
            )

    def draw(self, giveaway_id: int, eligible: dict[str, int], rng: random.Random, requested_by: str | None = None) -> Draw | None:
        with self.db.transaction():
            now = self.store.now()
            claimed = self.db.execute("UPDATE giveaways SET status = 'ended', ended_at = ?, updated_at = ? WHERE giveaway_id = ? AND status = 'active'", (now, now, giveaway_id))
            if claimed.rowcount == 0:
                return None
            found = self.giveaway(giveaway_id)
            assert found is not None
            for user_id, weight in eligible.items():
                self.db.execute("UPDATE giveaway_entries SET weight = ? WHERE giveaway_id = ? AND user_id = ?", (max(1, min(WEIGHT_MAX, weight)), giveaway_id, user_id))
            entries = [(user_id, weight) for user_id, weight in self.entries(giveaway_id) if user_id in eligible]
            winners = weighted_draw(entries, found.winners, rng)
            self._record(found, 0, winners, dict(entries), requested_by)
        return Draw(found, 0, tuple(winners), len(entries))

    def reroll(self, giveaway_id: int, eligible: set[str], count: int, rng: random.Random, requested_by: str) -> Draw:
        check_winners(count)
        with self.db.transaction():
            found = self.giveaway(giveaway_id)
            if found is None or found.status != "ended":
                raise InvalidArgument("giveaways.not_ended")
            row = self.db.one("SELECT COALESCE(MAX(round), -1) AS last FROM giveaway_draws WHERE giveaway_id = ?", (giveaway_id,))
            round_number = (-1 if row is None else int(row["last"])) + 1
            if round_number > ROUNDS_MAX:
                raise InvalidArgument("giveaways.too_many_rerolls")
            previous = frozenset(self.winners(giveaway_id))
            entries = [(user_id, weight) for user_id, weight in self.entries(giveaway_id) if user_id in eligible and user_id not in previous]
            if not entries:
                raise InvalidArgument("giveaways.nobody_left")
            winners = weighted_draw(entries, count, rng)
            self._record(found, round_number, winners, dict(entries), requested_by)
        return Draw(found, round_number, tuple(winners), len(entries))

    def winners(self, giveaway_id: int, round_number: int | None = None) -> list[str]:
        if round_number is None:
            rows = self.db.all("SELECT user_id FROM giveaway_winners WHERE giveaway_id = ? ORDER BY round, rowid", (giveaway_id,))
        else:
            rows = self.db.all("SELECT user_id FROM giveaway_winners WHERE giveaway_id = ? AND round = ? ORDER BY rowid", (giveaway_id, round_number))
        return [str(row["user_id"]) for row in rows]

    def last_round(self, giveaway_id: int) -> int | None:
        row = self.db.one("SELECT MAX(round) AS last FROM giveaway_draws WHERE giveaway_id = ?", (giveaway_id,))
        return None if row is None or row["last"] is None else int(row["last"])

    def pending_draws(self) -> list[tuple[int, int]]:
        rows = self.db.all("SELECT giveaway_id, round FROM giveaway_draws WHERE announced = 0 ORDER BY drawn_at, giveaway_id, round")
        return [(int(row["giveaway_id"]), int(row["round"])) for row in rows]

    def mark_announced(self, giveaway_id: int, round_number: int) -> None:
        self.db.execute("UPDATE giveaway_draws SET announced = 1 WHERE giveaway_id = ? AND round = ?", (giveaway_id, round_number))
