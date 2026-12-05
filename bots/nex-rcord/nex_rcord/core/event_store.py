from __future__ import annotations

import sqlite3
from dataclasses import dataclass
from typing import Final, cast

from .errors import InvalidArgument
from .store import Store

EVENTS_MAX: Final = 100
CAPACITY_MAX: Final = 1_000
TITLE_MAX: Final = 100
DESCRIPTION_MAX: Final = 1_000
LOCATION_MAX: Final = 100
REASON_MAX: Final = 300
AHEAD_MAX: Final = 366 * 86_400
FIRST_REMINDER: Final = 3_600
LAST_REMINDER: Final = 600
CHOICES: Final[tuple[str, ...]] = ("going", "maybe", "declined")


@dataclass(frozen=True)
class Event:
    event_id: int
    guild_id: str
    channel_id: str
    message_id: str | None
    organizer_id: str
    title: str
    description: str | None
    location: str | None
    starts_at: int
    timezone: str
    capacity: int | None
    status: str
    cancel_reason: str | None
    created_at: int


@dataclass(frozen=True)
class Rsvp:
    user_id: str
    status: str
    queue: int | None


@dataclass(frozen=True)
class Tally:
    going: int = 0
    maybe: int = 0
    declined: int = 0
    waiting: int = 0


@dataclass(frozen=True)
class RsvpOutcome:
    status: str | None
    previous: str | None
    position: int | None
    promoted: tuple[str, ...]


@dataclass(frozen=True)
class Reminder:
    event: Event
    user_id: str
    kind: int


def _clean(text: str | None, limit: int, key: str) -> str | None:
    if text is None:
        return None
    cleaned = " ".join(text.split()) if "\n" not in text else text.strip()
    if not cleaned:
        return None
    if len(cleaned) > limit:
        raise InvalidArgument(key, maximum=limit)
    return cleaned


def _event(row: sqlite3.Row) -> Event:
    capacity = row["capacity"]
    return Event(
        int(row["event_id"]),
        str(row["guild_id"]),
        str(row["channel_id"]),
        cast("str | None", row["message_id"]),
        str(row["organizer_id"]),
        str(row["title"]),
        cast("str | None", row["description"]),
        cast("str | None", row["location"]),
        int(row["starts_at"]),
        str(row["timezone"]),
        None if capacity is None else int(capacity),
        str(row["status"]),
        cast("str | None", row["cancel_reason"]),
        int(row["created_at"]),
    )


class EventStore:
    def __init__(self, store: Store) -> None:
        self.store = store
        self.db = store.db

    def event(self, event_id: int) -> Event | None:
        row = self.db.one("SELECT * FROM events WHERE event_id = ?", (event_id,))
        return None if row is None else _event(row)

    def of_guild(self, guild_id: str, event_id: int) -> Event | None:
        found = self.event(event_id)
        return found if found is not None and found.guild_id == guild_id else None

    def scheduled_count(self, guild_id: str) -> int:
        row = self.db.one("SELECT COUNT(*) AS total FROM events WHERE guild_id = ? AND status = 'scheduled'", (guild_id,))
        return 0 if row is None else int(row["total"])

    def create(
        self,
        guild_id: str,
        channel_id: str,
        organizer_id: str,
        title: str,
        starts_at: int,
        timezone: str,
        *,
        description: str | None = None,
        location: str | None = None,
        capacity: int | None = None,
    ) -> Event:
        now = self.store.now()
        cleaned_title = _clean(title, TITLE_MAX, "events.bad_title")
        if cleaned_title is None:
            raise InvalidArgument("events.bad_title", maximum=TITLE_MAX)
        if starts_at <= now:
            raise InvalidArgument("events.in_the_past")
        if starts_at - now > AHEAD_MAX:
            raise InvalidArgument("events.too_far", days=AHEAD_MAX // 86_400)
        if capacity is not None and not 1 <= capacity <= CAPACITY_MAX:
            raise InvalidArgument("errors.out_of_range", name="places", low=1, high=CAPACITY_MAX)
        with self.db.transaction():
            self.store.ensure_guild(guild_id)
            if self.scheduled_count(guild_id) >= EVENTS_MAX:
                raise InvalidArgument("events.too_many", maximum=EVENTS_MAX)
            cursor = self.db.execute(
                "INSERT INTO events (guild_id, channel_id, organizer_id, title, description, location, starts_at, timezone, capacity, status, created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, 'scheduled', ?, ?)",
                (
                    guild_id,
                    channel_id,
                    organizer_id,
                    cleaned_title,
                    _clean(description, DESCRIPTION_MAX, "events.bad_description"),
                    _clean(location, LOCATION_MAX, "events.bad_location"),
                    starts_at,
                    timezone,
                    capacity,
                    now,
                    now,
                ),
            )
        found = self.event(int(cursor.lastrowid or 0))
        assert found is not None
        return found

    def attach(self, event_id: int, message_id: str | None) -> None:
        self.db.execute("UPDATE events SET message_id = ?, updated_at = ? WHERE event_id = ?", (message_id, self.store.now(), event_id))

    def discard(self, event_id: int) -> None:
        self.db.execute("DELETE FROM events WHERE event_id = ? AND message_id IS NULL", (event_id,))

    def rsvp(self, event_id: int, user_id: str) -> Rsvp | None:
        row = self.db.one("SELECT user_id, status, queue FROM event_rsvps WHERE event_id = ? AND user_id = ?", (event_id, user_id))
        return None if row is None else Rsvp(str(row["user_id"]), str(row["status"]), None if row["queue"] is None else int(row["queue"]))

    def _count(self, event_id: int, status: str) -> int:
        row = self.db.one("SELECT COUNT(*) AS total FROM event_rsvps WHERE event_id = ? AND status = ?", (event_id, status))
        return 0 if row is None else int(row["total"])

    def _position(self, event_id: int, queue: int) -> int:
        row = self.db.one("SELECT COUNT(*) AS ahead FROM event_rsvps WHERE event_id = ? AND status = 'waiting' AND queue <= ?", (event_id, queue))
        return 1 if row is None else int(row["ahead"])

    def _set(self, event: Event, user_id: str, status: str, queue: int | None) -> None:
        self.db.execute(
            "INSERT INTO event_rsvps (guild_id, event_id, user_id, status, queue, updated_at) VALUES (?, ?, ?, ?, ?, ?)"
            " ON CONFLICT (event_id, user_id) DO UPDATE SET status = excluded.status, queue = excluded.queue, updated_at = excluded.updated_at",
            (event.guild_id, event.event_id, user_id, status, queue, self.store.now()),
        )

    def _promote(self, event: Event) -> list[str]:
        promoted: list[str] = []
        if event.capacity is None:
            return promoted
        while self._count(event.event_id, "going") < event.capacity:
            row = self.db.one("SELECT user_id FROM event_rsvps WHERE event_id = ? AND status = 'waiting' ORDER BY queue LIMIT 1", (event.event_id,))
            if row is None:
                break
            user_id = str(row["user_id"])
            self.db.execute("UPDATE event_rsvps SET status = 'going', queue = NULL, updated_at = ? WHERE event_id = ? AND user_id = ?", (self.store.now(), event.event_id, user_id))
            promoted.append(user_id)
        return promoted

    def respond(self, event_id: int, user_id: str, choice: str) -> RsvpOutcome:
        if choice not in CHOICES:
            raise InvalidArgument("errors.bad_choice", value=choice, choices=", ".join(CHOICES))
        with self.db.transaction():
            event = self.event(event_id)
            if event is None or event.status != "scheduled" or event.starts_at <= self.store.now():
                raise InvalidArgument("events.closed")
            current = self.rsvp(event_id, user_id)
            previous = None if current is None else current.status
            status: str | None
            position: int | None = None
            if previous == choice or (previous == "waiting" and choice == "going"):
                self.db.execute("DELETE FROM event_rsvps WHERE event_id = ? AND user_id = ?", (event_id, user_id))
                status = None
            elif choice == "going" and event.capacity is not None and self._count(event_id, "going") >= event.capacity:
                self.db.execute("UPDATE events SET queue_seq = queue_seq + 1 WHERE event_id = ?", (event_id,))
                row = self.db.one("SELECT queue_seq FROM events WHERE event_id = ?", (event_id,))
                queue = 1 if row is None else int(row["queue_seq"])
                self._set(event, user_id, "waiting", queue)
                status = "waiting"
                position = self._position(event_id, queue)
            else:
                self._set(event, user_id, choice, None)
                status = choice
            promoted = self._promote(event) if previous == "going" and status != "going" else []
        return RsvpOutcome(status, previous, position, tuple(promoted))

    def forget_member(self, guild_id: str, user_id: str) -> list[tuple[Event, list[str]]]:
        changed: list[tuple[Event, list[str]]] = []
        with self.db.transaction():
            rows = self.db.all(
                "SELECT e.* FROM events e JOIN event_rsvps r ON r.event_id = e.event_id WHERE e.guild_id = ? AND e.status = 'scheduled' AND r.user_id = ?",
                (guild_id, user_id),
            )
            for row in rows:
                event = _event(row)
                self.db.execute("DELETE FROM event_rsvps WHERE event_id = ? AND user_id = ?", (event.event_id, user_id))
                changed.append((event, self._promote(event)))
        return changed

    def tally(self, event_id: int) -> Tally:
        rows = self.db.all("SELECT status, COUNT(*) AS total FROM event_rsvps WHERE event_id = ? GROUP BY status", (event_id,))
        counts = {str(row["status"]): int(row["total"]) for row in rows}
        return Tally(counts.get("going", 0), counts.get("maybe", 0), counts.get("declined", 0), counts.get("waiting", 0))

    def attendees(self, event_id: int) -> list[Rsvp]:
        rows = self.db.all(
            "SELECT user_id, status, queue FROM event_rsvps WHERE event_id = ? ORDER BY CASE status WHEN 'going' THEN 0 WHEN 'maybe' THEN 1 WHEN 'waiting' THEN 2 ELSE 3 END, queue, updated_at, user_id",
            (event_id,),
        )
        return [Rsvp(str(row["user_id"]), str(row["status"]), None if row["queue"] is None else int(row["queue"])) for row in rows]

    def cancel(self, event_id: int, reason: str | None) -> list[Rsvp]:
        cleaned = _clean(reason, REASON_MAX, "events.bad_reason")
        with self.db.transaction():
            cursor = self.db.execute("UPDATE events SET status = 'cancelled', cancel_reason = ?, updated_at = ? WHERE event_id = ? AND status = 'scheduled'", (cleaned, self.store.now(), event_id))
            if cursor.rowcount == 0:
                raise InvalidArgument("events.not_scheduled")
            return [entry for entry in self.attendees(event_id) if entry.status in ("going", "maybe", "waiting")]

    def start_due(self, now: int) -> list[Event]:
        started: list[Event] = []
        rows = self.db.all("SELECT e.* FROM events e JOIN guild_settings g ON g.guild_id = e.guild_id WHERE e.status = 'scheduled' AND e.starts_at <= ? AND g.left_at IS NULL ORDER BY e.starts_at", (now,))
        for row in rows:
            event = _event(row)
            claimed = self.db.execute("UPDATE events SET status = 'started', updated_at = ? WHERE event_id = ? AND status = 'scheduled'", (now, event.event_id))
            if claimed.rowcount:
                started.append(self.event(event.event_id) or event)
        return started

    def due_reminders(self, now: int) -> list[Reminder]:
        rows = self.db.all(
            "SELECT e.* FROM events e JOIN guild_settings g ON g.guild_id = e.guild_id WHERE e.status = 'scheduled' AND e.starts_at > ? AND e.starts_at <= ? AND g.left_at IS NULL ORDER BY e.starts_at",
            (now, now + FIRST_REMINDER),
        )
        found: list[Reminder] = []
        for row in rows:
            event = _event(row)
            kind = 60 if event.starts_at - now > LAST_REMINDER else 10
            targets = self.db.all(
                "SELECT r.user_id FROM event_rsvps r WHERE r.event_id = ? AND r.status IN ('going', 'maybe')"
                " AND NOT EXISTS (SELECT 1 FROM event_reminders m WHERE m.event_id = r.event_id AND m.user_id = r.user_id AND m.kind = ?) ORDER BY r.user_id",
                (event.event_id, kind),
            )
            found.extend(Reminder(event, str(target["user_id"]), kind) for target in targets)
        return found

    def claim_reminder(self, reminder: Reminder) -> bool:
        cursor = self.db.execute(
            "INSERT INTO event_reminders (guild_id, event_id, user_id, kind, sent_at) VALUES (?, ?, ?, ?, ?) ON CONFLICT (event_id, user_id, kind) DO NOTHING",
            (reminder.event.guild_id, reminder.event.event_id, reminder.user_id, reminder.kind, self.store.now()),
        )
        return cursor.rowcount > 0

    def upcoming(self, guild_id: str, offset: int, limit: int) -> list[Event]:
        rows = self.db.all("SELECT * FROM events WHERE guild_id = ? AND status = 'scheduled' AND message_id IS NOT NULL ORDER BY starts_at, event_id LIMIT ? OFFSET ?", (guild_id, limit, offset))
        return [_event(row) for row in rows]

    def upcoming_count(self, guild_id: str) -> int:
        row = self.db.one("SELECT COUNT(*) AS total FROM events WHERE guild_id = ? AND status = 'scheduled' AND message_id IS NOT NULL", (guild_id,))
        return 0 if row is None else int(row["total"])

    def search(self, guild_id: str, text: str, limit: int) -> list[Event]:
        rows = self.db.all(
            "SELECT * FROM events WHERE guild_id = ? AND status = 'scheduled' AND message_id IS NOT NULL AND (title LIKE ? OR CAST(event_id AS TEXT) = ?) ORDER BY starts_at LIMIT ?",
            (guild_id, f"%{text.strip()}%", text.strip(), limit),
        )
        return [_event(row) for row in rows]
