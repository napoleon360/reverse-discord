from __future__ import annotations

import sqlite3
from dataclasses import dataclass
from typing import Final, Literal, cast

from .companion import REMINDERS_MAX, SLOT_SECONDS, TIMERS_MAX
from .convert import RATES_MAX
from .errors import InvalidArgument
from .store import Store

KEEP_DAYS: Final = 35
MENTION_DAYS: Final = 30
MENTIONS_SHOWN: Final = 25
TimerKind = Literal["timer", "pomodoro"]
Phase = Literal["work", "rest"]
SETTING_FIELDS: Final = frozenset({"afk_notices", "notice_seconds", "activity", "channel_alerts"})
USER_TABLES: Final[tuple[str, ...]] = ("afk_status", "afk_mentions", "activity_counts", "voice_seconds", "echo_voice_days", "companion_prefs", "exchange_rates", "companion_timers", "companion_reminders")


@dataclass(frozen=True)
class CompanionSettings:
    guild_id: str
    afk_notices: bool = True
    notice_seconds: int = 30
    activity: bool = True
    channel_alerts: bool = True


@dataclass(frozen=True)
class Absence:
    user_id: str
    reason: str
    since: int
    until: int | None
    absence_id: int


@dataclass(frozen=True)
class Mention:
    guild_id: str
    channel_id: str
    message_id: str
    author_id: str
    created_at: int


@dataclass(frozen=True)
class Timer:
    timer_id: int
    user_id: str
    guild_id: str | None
    channel_id: str | None
    kind: TimerKind
    label: str
    duration: int
    ends_at: int | None
    remaining: int | None
    phase: Phase | None
    cycle: int
    cycles: int
    rest: int
    created_at: int

    @property
    def paused(self) -> bool:
        return self.ends_at is None

    def left(self, now: int) -> int:
        return self.remaining if self.remaining is not None else max(0, (self.ends_at or now) - now)


@dataclass(frozen=True)
class Reminder:
    reminder_id: int
    user_id: str
    guild_id: str | None
    channel_id: str | None
    body: str
    due_at: int
    created_at: int


def _timer(row: sqlite3.Row) -> Timer:
    return Timer(
        int(row["timer_id"]),
        str(row["user_id"]),
        cast("str | None", row["guild_id"]),
        cast("str | None", row["channel_id"]),
        cast("TimerKind", row["kind"]),
        str(row["label"]),
        int(row["duration"]),
        cast("int | None", row["ends_at"]),
        cast("int | None", row["remaining"]),
        cast("Phase | None", row["phase"]),
        int(row["cycle"]),
        int(row["cycles"]),
        int(row["rest"]),
        int(row["created_at"]),
    )


def _reminder(row: sqlite3.Row) -> Reminder:
    return Reminder(int(row["reminder_id"]), str(row["user_id"]), cast("str | None", row["guild_id"]), cast("str | None", row["channel_id"]), str(row["body"]), int(row["due_at"]), int(row["created_at"]))


def _absence(row: sqlite3.Row) -> Absence:
    return Absence(str(row["user_id"]), str(row["reason"]), int(row["since"]), cast("int | None", row["until"]), int(row["absence_id"]))


class CompanionStore:
    def __init__(self, store: Store) -> None:
        self.store = store
        self.db = store.db

    def now(self) -> int:
        return self.store.now()

    def settings(self, guild_id: str) -> CompanionSettings:
        row = self.db.one("SELECT * FROM companion_settings WHERE guild_id = ?", (guild_id,))
        if row is None:
            return CompanionSettings(guild_id)
        return CompanionSettings(guild_id, bool(row["afk_notices"]), int(row["notice_seconds"]), bool(row["activity"]), bool(row["channel_alerts"]))

    def update(self, guild_id: str, **values: int | bool) -> CompanionSettings:
        unknown = set(values) - SETTING_FIELDS
        if unknown:
            raise ValueError(f"unknown companion settings {sorted(unknown)}")
        current = self.settings(guild_id)
        merged = {"afk_notices": current.afk_notices, "notice_seconds": current.notice_seconds, "activity": current.activity, "channel_alerts": current.channel_alerts, **values}
        with self.db.transaction():
            self.store.ensure_guild(guild_id)
            self.db.execute(
                "INSERT INTO companion_settings (guild_id, afk_notices, notice_seconds, activity, channel_alerts, updated_at) VALUES (?, ?, ?, ?, ?, ?) "
                "ON CONFLICT (guild_id) DO UPDATE SET afk_notices = excluded.afk_notices, notice_seconds = excluded.notice_seconds, activity = excluded.activity, channel_alerts = excluded.channel_alerts, updated_at = excluded.updated_at",
                (guild_id, int(bool(merged["afk_notices"])), int(merged["notice_seconds"]), int(bool(merged["activity"])), int(bool(merged["channel_alerts"])), self.now()),
            )
        return self.settings(guild_id)

    def absence(self, user_id: str) -> Absence | None:
        row = self.db.one("SELECT * FROM afk_status WHERE user_id = ?", (user_id,))
        return None if row is None else _absence(row)

    def has_absences(self) -> bool:
        return self.db.one("SELECT 1 FROM afk_status LIMIT 1") is not None

    def absences(self, user_ids: list[str]) -> dict[str, Absence]:
        if not user_ids:
            return {}
        marks = ", ".join("?" for _ in user_ids)
        return {str(row["user_id"]): _absence(row) for row in self.db.all(f"SELECT * FROM afk_status WHERE user_id IN ({marks})", tuple(user_ids))}

    def start_absence(self, user_id: str, reason: str, until: int | None, since: int | None = None) -> Absence:
        started = self.now() if since is None else since
        with self.db.transaction():
            previous = self.db.one("SELECT MAX(absence_id) AS last FROM afk_mentions WHERE user_id = ?", (user_id,))
            last = 0 if previous is None or previous["last"] is None else int(previous["last"])
            absence_id = max(started, last + 1)
            self.db.execute(
                "INSERT INTO afk_status (user_id, reason, since, until, absence_id) VALUES (?, ?, ?, ?, ?) "
                "ON CONFLICT (user_id) DO UPDATE SET reason = excluded.reason, since = excluded.since, until = excluded.until, absence_id = excluded.absence_id",
                (user_id, reason, started, until, absence_id),
            )
        found = self.absence(user_id)
        assert found is not None
        return found

    def end_absence(self, user_id: str) -> Absence | None:
        with self.db.transaction():
            found = self.absence(user_id)
            if found is not None:
                self.db.execute("DELETE FROM afk_status WHERE user_id = ?", (user_id,))
        return found

    def add_mention(self, user_id: str, absence_id: int, guild_id: str, channel_id: str, message_id: str, author_id: str, created_at: int | None = None) -> bool:
        with self.db.transaction():
            self.store.ensure_guild(guild_id)
            cursor = self.db.execute(
                "INSERT OR IGNORE INTO afk_mentions (user_id, message_id, guild_id, channel_id, author_id, absence_id, created_at) VALUES (?, ?, ?, ?, ?, ?, ?)",
                (user_id, message_id, guild_id, channel_id, author_id, absence_id, self.now() if created_at is None else created_at),
            )
        return cursor.rowcount > 0

    def latest_absence_id(self, user_id: str) -> int | None:
        current = self.absence(user_id)
        if current is not None:
            return current.absence_id
        row = self.db.one("SELECT MAX(absence_id) AS last FROM afk_mentions WHERE user_id = ?", (user_id,))
        return None if row is None or row["last"] is None else int(row["last"])

    def mention_count(self, user_id: str, absence_id: int) -> int:
        row = self.db.one("SELECT COUNT(*) AS total FROM afk_mentions WHERE user_id = ? AND absence_id = ?", (user_id, absence_id))
        return 0 if row is None else int(row["total"])

    def mentions(self, user_id: str, absence_id: int, limit: int = MENTIONS_SHOWN) -> list[Mention]:
        rows = self.db.all(
            "SELECT guild_id, channel_id, message_id, author_id, created_at FROM afk_mentions WHERE user_id = ? AND absence_id = ? ORDER BY created_at DESC, message_id DESC LIMIT ?",
            (user_id, absence_id, limit),
        )
        return [Mention(str(row["guild_id"]), str(row["channel_id"]), str(row["message_id"]), str(row["author_id"]), int(row["created_at"])) for row in rows]

    def count_message(self, guild_id: str, channel_id: str, user_id: str, at: float) -> None:
        with self.db.transaction():
            self.store.ensure_guild(guild_id)
            self.db.execute(
                "INSERT INTO activity_counts (guild_id, channel_id, user_id, slot, messages) VALUES (?, ?, ?, ?, 1) "
                "ON CONFLICT (guild_id, channel_id, user_id, slot) DO UPDATE SET messages = messages + 1",
                (guild_id, channel_id, user_id, int(at) // SLOT_SECONDS),
            )

    def add_voice(self, guild_id: str, user_id: str, parts: list[tuple[int, int]]) -> None:
        if not parts:
            return
        with self.db.transaction():
            self.store.ensure_guild(guild_id)
            for slot, seconds in parts:
                self.db.execute(
                    "INSERT INTO voice_seconds (guild_id, user_id, slot, seconds) VALUES (?, ?, ?, ?) "
                    "ON CONFLICT (guild_id, user_id, slot) DO UPDATE SET seconds = MIN(900, seconds + excluded.seconds)",
                    (guild_id, user_id, slot, min(SLOT_SECONDS, seconds)),
                )

    def user_messages(self, user_id: str, since_slot: int) -> list[tuple[int, int]]:
        rows = self.db.all("SELECT slot, SUM(messages) AS total FROM activity_counts WHERE user_id = ? AND slot >= ? GROUP BY slot", (user_id, since_slot))
        return [(int(row["slot"]), int(row["total"])) for row in rows]

    def user_voice(self, user_id: str, since_slot: int) -> list[tuple[int, int]]:
        rows = self.db.all("SELECT slot, SUM(seconds) AS total FROM voice_seconds WHERE user_id = ? AND slot >= ? GROUP BY slot", (user_id, since_slot))
        return [(int(row["slot"]), int(row["total"])) for row in rows]

    def echo_voice(self, user_id: str, since_day: int) -> list[tuple[int, int]]:
        rows = self.db.all("SELECT day, seconds FROM echo_voice_days WHERE user_id = ? AND day >= ?", (user_id, since_day))
        return [(int(row["day"]), int(row["seconds"])) for row in rows]

    def channel_activity(self, guild_id: str, channel_id: str, since_slot: int) -> list[tuple[int, str, int]]:
        rows = self.db.all("SELECT slot, user_id, messages FROM activity_counts WHERE guild_id = ? AND channel_id = ? AND slot >= ?", (guild_id, channel_id, since_slot))
        return [(int(row["slot"]), str(row["user_id"]), int(row["messages"])) for row in rows]

    def guild_activity(self, guild_id: str, since_slot: int) -> list[tuple[int, str, str, int]]:
        rows = self.db.all("SELECT slot, channel_id, user_id, messages FROM activity_counts WHERE guild_id = ? AND slot >= ?", (guild_id, since_slot))
        return [(int(row["slot"]), str(row["channel_id"]), str(row["user_id"]), int(row["messages"])) for row in rows]

    def guild_voice(self, guild_id: str, since_slot: int) -> list[tuple[str, int]]:
        rows = self.db.all("SELECT user_id, SUM(seconds) AS total FROM voice_seconds WHERE guild_id = ? AND slot >= ? GROUP BY user_id", (guild_id, since_slot))
        return [(str(row["user_id"]), int(row["total"])) for row in rows]

    def zone(self, user_id: str) -> str | None:
        row = self.db.one("SELECT zone FROM companion_prefs WHERE user_id = ?", (user_id,))
        return None if row is None or row["zone"] is None else str(row["zone"])

    def set_zone(self, user_id: str, zone: str | None) -> None:
        if zone is None:
            self.db.execute("DELETE FROM companion_prefs WHERE user_id = ?", (user_id,))
            return
        self.db.execute(
            "INSERT INTO companion_prefs (user_id, zone, updated_at) VALUES (?, ?, ?) ON CONFLICT (user_id) DO UPDATE SET zone = excluded.zone, updated_at = excluded.updated_at",
            (user_id, zone, self.now()),
        )

    def rates(self, user_id: str) -> dict[tuple[str, str], tuple[float, int]]:
        rows = self.db.all("SELECT base, quote, rate, updated_at FROM exchange_rates WHERE user_id = ? ORDER BY base, quote", (user_id,))
        return {(str(row["base"]), str(row["quote"])): (float(row["rate"]), int(row["updated_at"])) for row in rows}

    def set_rate(self, user_id: str, base: str, quote: str, rate: float) -> None:
        with self.db.transaction():
            self.db.execute("DELETE FROM exchange_rates WHERE user_id = ? AND base = ? AND quote = ?", (user_id, quote, base))
            row = self.db.one("SELECT COUNT(*) AS total FROM exchange_rates WHERE user_id = ? AND NOT (base = ? AND quote = ?)", (user_id, base, quote))
            if row is not None and int(row["total"]) >= RATES_MAX:
                raise InvalidArgument("companion.rates_full", limit=RATES_MAX)
            self.db.execute(
                "INSERT INTO exchange_rates (user_id, base, quote, rate, updated_at) VALUES (?, ?, ?, ?, ?) ON CONFLICT (user_id, base, quote) DO UPDATE SET rate = excluded.rate, updated_at = excluded.updated_at",
                (user_id, base, quote, rate, self.now()),
            )

    def clear_rates(self, user_id: str, pair: tuple[str, str] | None = None) -> int:
        if pair is None:
            return self.db.execute("DELETE FROM exchange_rates WHERE user_id = ?", (user_id,)).rowcount
        base, quote = pair
        return self.db.execute("DELETE FROM exchange_rates WHERE user_id = ? AND ((base = ? AND quote = ?) OR (base = ? AND quote = ?))", (user_id, base, quote, quote, base)).rowcount

    def timers(self, user_id: str) -> list[Timer]:
        return [_timer(row) for row in self.db.all("SELECT * FROM companion_timers WHERE user_id = ? ORDER BY created_at, timer_id", (user_id,))]

    def timer(self, timer_id: int) -> Timer | None:
        row = self.db.one("SELECT * FROM companion_timers WHERE timer_id = ?", (timer_id,))
        return None if row is None else _timer(row)

    def timer_named(self, user_id: str, label: str) -> Timer | None:
        row = self.db.one("SELECT * FROM companion_timers WHERE user_id = ? AND label = ? COLLATE NOCASE", (user_id, label))
        return None if row is None else _timer(row)

    def start_timer(self, user_id: str, guild_id: str | None, channel_id: str | None, kind: TimerKind, label: str, duration: int, *, rest: int = 0, cycles: int = 1) -> Timer:
        now = self.now()
        with self.db.transaction():
            row = self.db.one("SELECT COUNT(*) AS total FROM companion_timers WHERE user_id = ?", (user_id,))
            if row is not None and int(row["total"]) >= TIMERS_MAX:
                raise InvalidArgument("companion.timers_full", limit=TIMERS_MAX)
            if self.timer_named(user_id, label) is not None:
                raise InvalidArgument("companion.timer_exists", label=label)
            if guild_id is not None:
                self.store.ensure_guild(guild_id)
            cursor = self.db.execute(
                "INSERT INTO companion_timers (user_id, guild_id, channel_id, kind, label, duration, ends_at, phase, cycle, cycles, rest, created_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, 1, ?, ?, ?)",
                (user_id, guild_id, channel_id, kind, label, duration, now + duration, "work" if kind == "pomodoro" else None, cycles, rest, now),
            )
        created = self.timer(int(cursor.lastrowid or 0))
        assert created is not None
        return created

    def pause(self, timer: Timer) -> Timer:
        if timer.paused:
            raise InvalidArgument("companion.timer_already_paused", label=timer.label)
        left = max(1, timer.left(self.now()))
        self.db.execute("UPDATE companion_timers SET ends_at = NULL, remaining = ? WHERE timer_id = ?", (left, timer.timer_id))
        found = self.timer(timer.timer_id)
        assert found is not None
        return found

    def resume(self, timer: Timer) -> Timer:
        if not timer.paused:
            raise InvalidArgument("companion.timer_not_paused", label=timer.label)
        self.db.execute("UPDATE companion_timers SET ends_at = ?, remaining = NULL WHERE timer_id = ?", (self.now() + (timer.remaining or 1), timer.timer_id))
        found = self.timer(timer.timer_id)
        assert found is not None
        return found

    def extend(self, timer: Timer, seconds: int) -> Timer:
        if timer.left(self.now()) + seconds > 86_400:
            raise InvalidArgument("companion.timer_range")
        if timer.paused:
            self.db.execute("UPDATE companion_timers SET remaining = remaining + ? WHERE timer_id = ?", (seconds, timer.timer_id))
        else:
            self.db.execute("UPDATE companion_timers SET ends_at = MAX(ends_at, ?) + ? WHERE timer_id = ?", (self.now(), seconds, timer.timer_id))
        found = self.timer(timer.timer_id)
        assert found is not None
        return found

    def next_phase(self, timer: Timer) -> Timer | None:
        if timer.kind != "pomodoro" or timer.phase is None:
            return None
        if timer.phase == "work":
            if timer.cycle >= timer.cycles:
                return None
            phase, cycle, length = ("rest", timer.cycle, timer.rest) if timer.rest > 0 else ("work", timer.cycle + 1, timer.duration)
        else:
            phase, cycle, length = "work", timer.cycle + 1, timer.duration
        self.db.execute("UPDATE companion_timers SET phase = ?, cycle = ?, ends_at = ?, remaining = NULL WHERE timer_id = ?", (phase, cycle, self.now() + length, timer.timer_id))
        return self.timer(timer.timer_id)

    def stop_timer(self, timer_id: int) -> bool:
        return self.db.execute("DELETE FROM companion_timers WHERE timer_id = ?", (timer_id,)).rowcount > 0

    def due_timers(self, now: int, limit: int = 20) -> list[Timer]:
        return [_timer(row) for row in self.db.all("SELECT * FROM companion_timers WHERE ends_at IS NOT NULL AND ends_at <= ? ORDER BY ends_at LIMIT ?", (now, limit))]

    def reminders(self, user_id: str) -> list[Reminder]:
        return [_reminder(row) for row in self.db.all("SELECT * FROM companion_reminders WHERE user_id = ? ORDER BY due_at, reminder_id", (user_id,))]

    def reminder(self, reminder_id: int) -> Reminder | None:
        row = self.db.one("SELECT * FROM companion_reminders WHERE reminder_id = ?", (reminder_id,))
        return None if row is None else _reminder(row)

    def add_reminder(self, user_id: str, guild_id: str | None, channel_id: str | None, body: str, due_at: int) -> Reminder:
        with self.db.transaction():
            row = self.db.one("SELECT COUNT(*) AS total FROM companion_reminders WHERE user_id = ?", (user_id,))
            if row is not None and int(row["total"]) >= REMINDERS_MAX:
                raise InvalidArgument("companion.reminders_full", limit=REMINDERS_MAX)
            if guild_id is not None:
                self.store.ensure_guild(guild_id)
            cursor = self.db.execute(
                "INSERT INTO companion_reminders (user_id, guild_id, channel_id, body, due_at, created_at) VALUES (?, ?, ?, ?, ?, ?)",
                (user_id, guild_id, channel_id, body, due_at, self.now()),
            )
        created = self.reminder(int(cursor.lastrowid or 0))
        assert created is not None
        return created

    def delete_reminder(self, user_id: str, reminder_id: int) -> bool:
        return self.db.execute("DELETE FROM companion_reminders WHERE reminder_id = ? AND user_id = ?", (reminder_id, user_id)).rowcount > 0

    def due_reminders(self, now: int, limit: int = 20) -> list[Reminder]:
        return [_reminder(row) for row in self.db.all("SELECT * FROM companion_reminders WHERE due_at <= ? ORDER BY due_at LIMIT ?", (now, limit))]

    def remove_reminder(self, reminder_id: int) -> None:
        self.db.execute("DELETE FROM companion_reminders WHERE reminder_id = ?", (reminder_id,))

    def erase_user(self, user_id: str) -> int:
        removed = 0
        with self.db.transaction():
            for table in USER_TABLES:
                removed += self.db.execute(f"DELETE FROM {table} WHERE user_id = ?", (user_id,)).rowcount
        return removed

    def user_row_count(self, user_id: str) -> int:
        total = 0
        for table in USER_TABLES:
            row = self.db.one(f"SELECT COUNT(*) AS total FROM {table} WHERE user_id = ?", (user_id,))
            total += 0 if row is None else int(row["total"])
        return total

    def purge(self) -> int:
        now = self.now()
        horizon = (now - KEEP_DAYS * 86_400) // SLOT_SECONDS
        mentions = now - MENTION_DAYS * 86_400
        removed = 0
        with self.db.transaction():
            removed += self.db.execute("DELETE FROM activity_counts WHERE slot < ?", (horizon,)).rowcount
            removed += self.db.execute("DELETE FROM voice_seconds WHERE slot < ?", (horizon,)).rowcount
            removed += self.db.execute("DELETE FROM echo_voice_days WHERE day < ?", ((now - KEEP_DAYS * 86_400) // 86_400,)).rowcount
            removed += self.db.execute("DELETE FROM afk_mentions WHERE created_at < ? AND absence_id NOT IN (SELECT absence_id FROM afk_status WHERE afk_status.user_id = afk_mentions.user_id)", (mentions,)).rowcount
            removed += self.db.execute("DELETE FROM afk_status WHERE since < ?", (mentions,)).rowcount
        return removed

    def imported(self, source: str, item: str) -> bool:
        return self.db.one("SELECT 1 FROM echo_imports WHERE source = ? AND item = ?", (source, item)) is not None

    def mark_imported(self, source: str, item: str) -> None:
        self.db.execute("INSERT OR IGNORE INTO echo_imports (source, item, imported_at) VALUES (?, ?, ?)", (source, item, self.now()))
