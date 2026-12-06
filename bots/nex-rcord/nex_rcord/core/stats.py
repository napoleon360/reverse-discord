from __future__ import annotations

import sqlite3
from collections import deque
from collections.abc import Callable
from dataclasses import dataclass
from typing import Final, Literal, cast

from .errors import InvalidArgument
from .guilds import GuildPort
from .store import Store

RENAMES_PER_WINDOW: Final = 2
RENAME_WINDOW: Final = 600.0
GOAL_MAX: Final = 10_000_000
ONLINE_POLL: Final = 300.0
STAT_ORDER: Final[tuple[str, ...]] = ("members", "humans", "online", "bots", "voice", "goal")
STAT_EMOJIS: Final[dict[str, str]] = {"members": "👥", "humans": "🧑", "online": "🟢", "bots": "🤖", "voice": "🔊", "goal": "🎯"}
GOAL_REACHED: Final = "🎉"

StatKind = Literal["members", "humans", "online", "bots", "voice", "goal"]


class RenameLimiter:
    def __init__(self, clock: Callable[[], float], limit: int = RENAMES_PER_WINDOW, window: float = RENAME_WINDOW) -> None:
        self._clock = clock
        self._limit = limit
        self._window = window
        self._history: dict[str, deque[float]] = {}

    def _recent(self, channel_id: str) -> deque[float]:
        history = self._history.setdefault(channel_id, deque())
        cutoff = self._clock() - self._window
        while history and history[0] <= cutoff:
            history.popleft()
        return history

    def allowed(self, channel_id: str) -> bool:
        return len(self._recent(channel_id)) < self._limit

    def record(self, channel_id: str, at: float | None = None) -> None:
        self._recent(channel_id).append(self._clock() if at is None else at)

    def seed(self, channel_id: str, at: float) -> None:
        if channel_id not in self._history and at > self._clock() - self._window:
            self._history[channel_id] = deque([at])

    def wait(self, channel_id: str) -> float:
        history = self._recent(channel_id)
        if len(history) < self._limit:
            return 0.0
        return max(0.0, history[0] + self._window - self._clock())

    def forget(self, channel_id: str) -> None:
        self._history.pop(channel_id, None)


@dataclass(frozen=True)
class Counts:
    members: int
    humans: int
    bots: int
    voice: int
    online: int | None = None

    def value(self, kind: str) -> int:
        if kind == "humans":
            return self.humans
        if kind == "online":
            return self.online or 0
        if kind == "bots":
            return self.bots
        if kind == "voice":
            return self.voice
        return self.members


async def count_members(guilds: GuildPort, guild_id: str, *, online: bool = True) -> Counts:
    roster = await guilds.roster(guild_id)
    bots = sum(1 for entry in roster if entry.bot)
    voice = sum(1 for entry in await guilds.voice_members(guild_id) if not entry.bot)
    return Counts(len(roster), len(roster) - bots, bots, voice, await guilds.online_count(guild_id) if online else None)


@dataclass(frozen=True)
class StatChannel:
    channel_id: str
    guild_id: str
    kind: StatKind
    goal: int | None
    last_value: int | None
    last_name: str | None
    renamed_at: int | None


def _stat(row: sqlite3.Row) -> StatChannel:
    raw = str(row["kind"])
    kind: StatKind = raw if raw in STAT_ORDER else "members"
    return StatChannel(str(row["channel_id"]), str(row["guild_id"]), kind, cast("int | None", row["goal"]), cast("int | None", row["last_value"]), cast("str | None", row["last_name"]), cast("int | None", row["renamed_at"]))


def counter_name(label: str, kind: str, value: int, goal: int | None) -> str:
    if kind == "goal" and goal is not None:
        emoji = GOAL_REACHED if value >= goal else STAT_EMOJIS["goal"]
        return f"{emoji} • {label} : {value}/{goal}"
    return f"{STAT_EMOJIS.get(kind, '📊')} • {label} : {value}"


class StatsStore:
    def __init__(self, store: Store) -> None:
        self.store = store
        self.db = store.db

    def channels(self, guild_id: str) -> list[StatChannel]:
        rows = self.db.all("SELECT * FROM stats_channels WHERE guild_id = ?", (guild_id,))
        found = [_stat(row) for row in rows]
        return sorted(found, key=lambda entry: STAT_ORDER.index(entry.kind))

    def channel(self, channel_id: str) -> StatChannel | None:
        row = self.db.one("SELECT * FROM stats_channels WHERE channel_id = ?", (channel_id,))
        return None if row is None else _stat(row)

    def of_kind(self, guild_id: str, kind: str) -> StatChannel | None:
        row = self.db.one("SELECT * FROM stats_channels WHERE guild_id = ? AND kind = ?", (guild_id, kind))
        return None if row is None else _stat(row)

    def guilds_of_kind(self, kind: str) -> list[str]:
        rows = self.db.all("SELECT DISTINCT s.guild_id FROM stats_channels s JOIN guild_settings g ON g.guild_id = s.guild_id WHERE g.left_at IS NULL AND s.kind = ? ORDER BY s.guild_id", (kind,))
        return [str(row["guild_id"]) for row in rows]

    def guilds(self) -> list[str]:
        rows = self.db.all("SELECT DISTINCT s.guild_id FROM stats_channels s JOIN guild_settings g ON g.guild_id = s.guild_id WHERE g.left_at IS NULL ORDER BY s.guild_id")
        return [str(row["guild_id"]) for row in rows]

    def category(self, guild_id: str) -> str | None:
        row = self.db.one("SELECT category_id FROM stats_settings WHERE guild_id = ?", (guild_id,))
        return None if row is None else cast("str | None", row["category_id"])

    def set_category(self, guild_id: str, category_id: str | None) -> None:
        with self.db.transaction():
            self.store.ensure_guild(guild_id)
            self.db.execute(
                "INSERT INTO stats_settings (guild_id, category_id, updated_at) VALUES (?, ?, ?) ON CONFLICT (guild_id) DO UPDATE SET category_id = excluded.category_id, updated_at = excluded.updated_at",
                (guild_id, category_id, self.store.now()),
            )

    def add(self, guild_id: str, channel_id: str, kind: str, goal: int | None, name: str, value: int) -> StatChannel:
        if kind not in STAT_ORDER:
            raise InvalidArgument("stats.kind_unknown")
        if kind == "goal" and (goal is None or not 1 <= goal <= GOAL_MAX):
            raise InvalidArgument("stats.goal_invalid", limit=GOAL_MAX)
        now = self.store.now()
        with self.db.transaction():
            self.store.ensure_guild(guild_id)
            self.db.execute(
                "INSERT INTO stats_channels (channel_id, guild_id, kind, goal, last_value, last_name, renamed_at, created_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
                (channel_id, guild_id, kind, goal if kind == "goal" else None, value, name, now, now),
            )
        created = self.channel(channel_id)
        assert created is not None
        return created

    def set_goal(self, channel_id: str, goal: int) -> None:
        if not 1 <= goal <= GOAL_MAX:
            raise InvalidArgument("stats.goal_invalid", limit=GOAL_MAX)
        self.db.execute("UPDATE stats_channels SET goal = ?, last_name = NULL WHERE channel_id = ? AND kind = 'goal'", (goal, channel_id))

    def renamed(self, channel_id: str, name: str, value: int) -> None:
        self.db.execute("UPDATE stats_channels SET last_name = ?, last_value = ?, renamed_at = ? WHERE channel_id = ?", (name, value, self.store.now(), channel_id))

    def remove(self, channel_id: str) -> bool:
        return self.db.execute("DELETE FROM stats_channels WHERE channel_id = ?", (channel_id,)).rowcount > 0
