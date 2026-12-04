from __future__ import annotations

import json
import sqlite3
from dataclasses import dataclass
from typing import cast

from .errors import InvalidArgument
from .store import Store

CATEGORIES_MAX = 10
QUESTIONS_MAX = 5
QUESTION_MAX = 45
CATEGORY_NAME_MAX = 40
DESCRIPTION_MAX = 100
REASON_MAX = 300
NUMBER_MAX = 999_999
REOPEN_SECONDS = 600
ANSWER_MAX = 1000
OPENING_STALE_SECONDS = 120
TICKET_COLUMNS = frozenset({"log_channel_id", "panel_channel_id", "panel_message_id"})
CATEGORY_COLUMNS = frozenset({"name", "emoji", "description", "staff_role_id", "parent_id", "enabled"})


@dataclass(frozen=True)
class TicketSettings:
    guild_id: str
    log_channel_id: str | None = None
    panel_channel_id: str | None = None
    panel_message_id: str | None = None


@dataclass(frozen=True)
class TicketCategory:
    category_id: int
    guild_id: str
    name: str
    emoji: str | None
    description: str | None
    staff_role_id: str | None
    parent_id: str | None
    enabled: bool
    questions: tuple[str, ...]


@dataclass(frozen=True)
class Ticket:
    ticket_id: int
    guild_id: str
    number: int
    category_id: int | None
    category_name: str
    opener_id: str
    channel_id: str | None
    status: str
    claimed_by: str | None
    claimed_at: int | None
    first_response_at: int | None
    first_responder_id: str | None
    created_at: int
    closed_at: int | None
    closed_by: str | None
    close_reason: str | None
    transcript_sent: bool
    delete_at: int | None
    attempts: int
    notice_message_id: str | None
    answers: tuple[tuple[str, str], ...] = ()

    @property
    def label(self) -> str:
        return f"#{self.number:04d}"

    @property
    def channel_name(self) -> str:
        return f"ticket-{self.number:04d}"


@dataclass(frozen=True)
class StaffLine:
    user_id: str
    answered: int
    average_response: int | None
    claimed: int
    closed: int


@dataclass(frozen=True)
class CategoryLine:
    name: str
    opened: int
    still_open: int
    average_response: int | None


@dataclass(frozen=True)
class TicketStats:
    opened: int
    still_open: int
    closed: int
    average_response: int | None
    average_resolution: int | None
    staff: tuple[StaffLine, ...]
    categories: tuple[CategoryLine, ...]


def _optional_int(value: object) -> int | None:
    return None if value is None else int(cast("int", value))


def _answers(raw: object) -> tuple[tuple[str, str], ...]:
    try:
        parsed = json.loads(str(raw or "[]"))
    except ValueError:
        return ()
    found: list[tuple[str, str]] = []
    for entry in cast("list[object]", parsed) if isinstance(parsed, list) else []:
        if isinstance(entry, list) and len(cast("list[object]", entry)) == 2:
            label, answer = cast("list[object]", entry)
            found.append((str(label), str(answer)))
    return tuple(found[:QUESTIONS_MAX])


def _ticket(row: sqlite3.Row) -> Ticket:
    return Ticket(
        int(row["ticket_id"]),
        str(row["guild_id"]),
        int(row["number"]),
        _optional_int(row["category_id"]),
        str(row["category_name"]),
        str(row["opener_id"]),
        cast("str | None", row["channel_id"]),
        str(row["status"]),
        cast("str | None", row["claimed_by"]),
        _optional_int(row["claimed_at"]),
        _optional_int(row["first_response_at"]),
        cast("str | None", row["first_responder_id"]),
        int(row["created_at"]),
        _optional_int(row["closed_at"]),
        cast("str | None", row["closed_by"]),
        cast("str | None", row["close_reason"]),
        bool(row["transcript_sent"]),
        _optional_int(row["delete_at"]),
        int(row["attempts"]),
        cast("str | None", row["notice_message_id"]),
        _answers(row["answers"]),
    )


def _key(name: str) -> str:
    return " ".join(name.split()).casefold()


def clean_category_name(name: str) -> str:
    cleaned = " ".join(name.split())
    if not 1 <= len(cleaned) <= CATEGORY_NAME_MAX:
        raise InvalidArgument("tickets.bad_name", maximum=CATEGORY_NAME_MAX)
    return cleaned


def clean_questions(labels: list[str]) -> tuple[str, ...]:
    cleaned = tuple(" ".join(label.split()) for label in labels if label.strip())
    if len(cleaned) > QUESTIONS_MAX:
        raise InvalidArgument("tickets.too_many_questions", maximum=QUESTIONS_MAX)
    for label in cleaned:
        if len(label) > QUESTION_MAX:
            raise InvalidArgument("tickets.question_too_long", maximum=QUESTION_MAX)
    return cleaned


def _average(total: object, count: object) -> int | None:
    counted = int(cast("int", count or 0))
    if counted == 0 or total is None:
        return None
    return int(cast("float", total)) // counted


class TicketStore:
    def __init__(self, store: Store) -> None:
        self.store = store
        self.db = store.db

    def settings(self, guild_id: str) -> TicketSettings:
        row = self.db.one("SELECT * FROM ticket_settings WHERE guild_id = ?", (guild_id,))
        if row is None:
            return TicketSettings(guild_id)
        return TicketSettings(guild_id, cast("str | None", row["log_channel_id"]), cast("str | None", row["panel_channel_id"]), cast("str | None", row["panel_message_id"]))

    def update(self, guild_id: str, **values: object) -> TicketSettings:
        unknown = set(values) - TICKET_COLUMNS
        if unknown:
            raise ValueError(f"unknown ticket_settings columns: {', '.join(sorted(unknown))}")
        columns = sorted(values)
        assignments = "".join(f"{column} = ?, " for column in columns)
        with self.db.transaction():
            self.store.ensure_guild(guild_id)
            self.db.execute("INSERT INTO ticket_settings (guild_id, updated_at) VALUES (?, ?) ON CONFLICT (guild_id) DO NOTHING", (guild_id, self.store.now()))
            self.db.execute(f"UPDATE ticket_settings SET {assignments}updated_at = ? WHERE guild_id = ?", (*[values[column] for column in columns], self.store.now(), guild_id))
        return self.settings(guild_id)

    def _category(self, row: sqlite3.Row) -> TicketCategory:
        category_id = int(row["category_id"])
        questions = tuple(str(entry["label"]) for entry in self.db.all("SELECT label FROM ticket_questions WHERE category_id = ? ORDER BY position", (category_id,)))
        return TicketCategory(
            category_id,
            str(row["guild_id"]),
            str(row["name"]),
            cast("str | None", row["emoji"]),
            cast("str | None", row["description"]),
            cast("str | None", row["staff_role_id"]),
            cast("str | None", row["parent_id"]),
            bool(row["enabled"]),
            questions,
        )

    def categories(self, guild_id: str, *, enabled_only: bool = False) -> list[TicketCategory]:
        clause = " AND enabled = 1" if enabled_only else ""
        rows = self.db.all(f"SELECT * FROM ticket_categories WHERE guild_id = ?{clause} ORDER BY category_id", (guild_id,))
        return [self._category(row) for row in rows]

    def category(self, guild_id: str, category_id: int) -> TicketCategory | None:
        row = self.db.one("SELECT * FROM ticket_categories WHERE guild_id = ? AND category_id = ?", (guild_id, category_id))
        return None if row is None else self._category(row)

    def add_category(self, guild_id: str, name: str, emoji: str | None = None, description: str | None = None) -> TicketCategory:
        cleaned = clean_category_name(name)
        if description is not None and len(description) > DESCRIPTION_MAX:
            raise InvalidArgument("tickets.bad_description", maximum=DESCRIPTION_MAX)
        now = self.store.now()
        with self.db.transaction():
            self.store.ensure_guild(guild_id)
            row = self.db.one("SELECT COUNT(*) AS total FROM ticket_categories WHERE guild_id = ?", (guild_id,))
            if row is not None and int(row["total"]) >= CATEGORIES_MAX:
                raise InvalidArgument("tickets.categories_full", maximum=CATEGORIES_MAX)
            try:
                cursor = self.db.execute(
                    "INSERT INTO ticket_categories (guild_id, name, name_key, emoji, description, created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?, ?)",
                    (guild_id, cleaned, _key(cleaned), emoji or None, description or None, now, now),
                )
            except sqlite3.IntegrityError as error:
                raise InvalidArgument("tickets.category_exists", name=cleaned) from error
        found = self.category(guild_id, int(cursor.lastrowid or 0))
        assert found is not None
        return found

    def edit_category(self, guild_id: str, category_id: int, **values: object) -> TicketCategory:
        unknown = set(values) - CATEGORY_COLUMNS
        if unknown:
            raise ValueError(f"unknown ticket_categories columns: {', '.join(sorted(unknown))}")
        stored = dict(values)
        name = stored.get("name")
        if isinstance(name, str):
            stored["name"] = clean_category_name(name)
            stored["name_key"] = _key(stored["name"])
        description = stored.get("description")
        if isinstance(description, str) and len(description) > DESCRIPTION_MAX:
            raise InvalidArgument("tickets.bad_description", maximum=DESCRIPTION_MAX)
        if "enabled" in stored:
            stored["enabled"] = 1 if stored["enabled"] else 0
        columns = sorted(stored)
        assignments = "".join(f"{column} = ?, " for column in columns)
        try:
            cursor = self.db.execute(
                f"UPDATE ticket_categories SET {assignments}updated_at = ? WHERE guild_id = ? AND category_id = ?",
                (*[stored[column] for column in columns], self.store.now(), guild_id, category_id),
            )
        except sqlite3.IntegrityError as error:
            raise InvalidArgument("tickets.category_exists", name=str(stored.get("name", ""))) from error
        if cursor.rowcount == 0:
            raise InvalidArgument("tickets.unknown_category")
        found = self.category(guild_id, category_id)
        assert found is not None
        return found

    def set_questions(self, guild_id: str, category_id: int, labels: list[str]) -> TicketCategory:
        cleaned = clean_questions(labels)
        with self.db.transaction():
            if self.category(guild_id, category_id) is None:
                raise InvalidArgument("tickets.unknown_category")
            self.db.execute("DELETE FROM ticket_questions WHERE category_id = ?", (category_id,))
            for position, label in enumerate(cleaned):
                self.db.execute("INSERT INTO ticket_questions (guild_id, category_id, position, label) VALUES (?, ?, ?, ?)", (guild_id, category_id, position, label))
        found = self.category(guild_id, category_id)
        assert found is not None
        return found

    def delete_category(self, guild_id: str, category_id: int) -> bool:
        return self.db.execute("DELETE FROM ticket_categories WHERE guild_id = ? AND category_id = ?", (guild_id, category_id)).rowcount > 0

    def ticket(self, ticket_id: int) -> Ticket | None:
        row = self.db.one("SELECT * FROM tickets WHERE ticket_id = ?", (ticket_id,))
        return None if row is None else _ticket(row)

    def by_channel(self, channel_id: str) -> Ticket | None:
        row = self.db.one("SELECT * FROM tickets WHERE channel_id = ? AND status IN ('open', 'closed') ORDER BY ticket_id DESC LIMIT 1", (channel_id,))
        return None if row is None else _ticket(row)

    def open_for(self, guild_id: str, category_id: int, opener_id: str) -> Ticket | None:
        row = self.db.one(
            "SELECT * FROM tickets WHERE guild_id = ? AND category_id = ? AND opener_id = ? AND status IN ('opening', 'open')",
            (guild_id, category_id, opener_id),
        )
        return None if row is None else _ticket(row)

    def reserve(self, category: TicketCategory, opener_id: str) -> Ticket:
        guild_id = category.guild_id
        now = self.store.now()
        try:
            with self.db.transaction():
                self.store.ensure_guild(guild_id)
                self.db.execute(
                    "INSERT INTO ticket_counters (guild_id, last_number) VALUES (?, 1) ON CONFLICT (guild_id) DO UPDATE SET last_number = last_number + 1",
                    (guild_id,),
                )
                row = self.db.one("SELECT last_number FROM ticket_counters WHERE guild_id = ?", (guild_id,))
                number = 1 if row is None else int(row["last_number"])
                cursor = self.db.execute(
                    "INSERT INTO tickets (guild_id, number, category_id, category_name, opener_id, status, created_at) VALUES (?, ?, ?, ?, ?, 'opening', ?)",
                    (guild_id, number, category.category_id, category.name, opener_id, now),
                )
        except sqlite3.IntegrityError as error:
            existing = self.open_for(guild_id, category.category_id, opener_id)
            if existing is not None and existing.channel_id is not None:
                raise InvalidArgument("tickets.already_open", channel=f"<#{existing.channel_id}>") from error
            raise InvalidArgument("tickets.already_opening") from error
        found = self.ticket(int(cursor.lastrowid or 0))
        assert found is not None
        return found

    def attach(self, ticket_id: int, channel_id: str) -> None:
        self.db.execute("UPDATE tickets SET channel_id = ? WHERE ticket_id = ? AND status = 'opening'", (channel_id, ticket_id))

    def activate(self, ticket_id: int, answers: list[tuple[str, str]] | None = None) -> Ticket:
        stored = json.dumps([[label[:QUESTION_MAX], answer[:ANSWER_MAX]] for label, answer in (answers or [])[:QUESTIONS_MAX]], ensure_ascii=False)
        self.db.execute("UPDATE tickets SET status = 'open', answers = ? WHERE ticket_id = ? AND status = 'opening'", (stored, ticket_id))
        found = self.ticket(ticket_id)
        assert found is not None
        return found

    def discard(self, ticket_id: int) -> None:
        self.db.execute("DELETE FROM tickets WHERE ticket_id = ? AND status IN ('opening', 'open')", (ticket_id,))

    def open_tickets(self, guild_id: str) -> list[Ticket]:
        rows = self.db.all("SELECT * FROM tickets WHERE guild_id = ? AND status = 'open' ORDER BY ticket_id", (guild_id,))
        return [_ticket(row) for row in rows]

    def forget(self, ticket_id: int) -> bool:
        now = self.store.now()
        cursor = self.db.execute(
            "UPDATE tickets SET status = 'deleted', closed_at = COALESCE(closed_at, ?), delete_at = COALESCE(delete_at, ?) WHERE ticket_id = ? AND status IN ('open', 'closed')",
            (now, now, ticket_id),
        )
        return cursor.rowcount > 0

    def stale_openings(self, now: int) -> list[Ticket]:
        rows = self.db.all("SELECT * FROM tickets WHERE status = 'opening' AND created_at <= ? ORDER BY ticket_id", (now - OPENING_STALE_SECONDS,))
        return [_ticket(row) for row in rows]

    def set_notice(self, ticket_id: int, message_id: str | None) -> None:
        self.db.execute("UPDATE tickets SET notice_message_id = ? WHERE ticket_id = ?", (message_id, ticket_id))

    def claim(self, ticket_id: int, staff_id: str) -> Ticket | None:
        cursor = self.db.execute(
            "UPDATE tickets SET claimed_by = ?, claimed_at = ? WHERE ticket_id = ? AND status = 'open' AND claimed_by IS NULL",
            (staff_id, self.store.now(), ticket_id),
        )
        return self.ticket(ticket_id) if cursor.rowcount else None

    def unclaim(self, ticket_id: int, staff_id: str | None) -> Ticket | None:
        if staff_id is None:
            cursor = self.db.execute("UPDATE tickets SET claimed_by = NULL, claimed_at = NULL WHERE ticket_id = ? AND status = 'open' AND claimed_by IS NOT NULL", (ticket_id,))
        else:
            cursor = self.db.execute("UPDATE tickets SET claimed_by = NULL, claimed_at = NULL WHERE ticket_id = ? AND status = 'open' AND claimed_by = ?", (ticket_id, staff_id))
        return self.ticket(ticket_id) if cursor.rowcount else None

    def first_response(self, channel_id: str, user_id: str) -> Ticket | None:
        cursor = self.db.execute(
            "UPDATE tickets SET first_response_at = ?, first_responder_id = ? WHERE channel_id = ? AND status = 'open' AND first_response_at IS NULL AND opener_id <> ?",
            (self.store.now(), user_id, channel_id, user_id),
        )
        return self.by_channel(channel_id) if cursor.rowcount else None

    def awaiting_response(self, channel_id: str) -> Ticket | None:
        row = self.db.one("SELECT * FROM tickets WHERE channel_id = ? AND status = 'open' AND first_response_at IS NULL", (channel_id,))
        return None if row is None else _ticket(row)

    def close(self, ticket_id: int, closer_id: str, reason: str | None) -> Ticket | None:
        if reason is not None and len(reason) > REASON_MAX:
            raise InvalidArgument("tickets.reason_too_long", maximum=REASON_MAX)
        now = self.store.now()
        cursor = self.db.execute(
            "UPDATE tickets SET status = 'closed', closed_at = ?, closed_by = ?, close_reason = ?, delete_at = ?, transcript_sent = 0, attempts = 0 WHERE ticket_id = ? AND status = 'open'",
            (now, closer_id, reason or None, now + REOPEN_SECONDS, ticket_id),
        )
        return self.ticket(ticket_id) if cursor.rowcount else None

    def mark_transcript(self, ticket_id: int) -> None:
        self.db.execute("UPDATE tickets SET transcript_sent = 1 WHERE ticket_id = ?", (ticket_id,))

    def reopen(self, ticket_id: int) -> Ticket | None:
        now = self.store.now()
        try:
            cursor = self.db.execute(
                "UPDATE tickets SET status = 'open', closed_at = NULL, closed_by = NULL, close_reason = NULL, delete_at = NULL, attempts = 0 WHERE ticket_id = ? AND status = 'closed' AND closed_at + ? > ?",
                (ticket_id, REOPEN_SECONDS, now),
            )
        except sqlite3.IntegrityError as error:
            raise InvalidArgument("tickets.reopen_conflict") from error
        return self.ticket(ticket_id) if cursor.rowcount else None

    def due(self, now: int, limit: int = 20) -> list[Ticket]:
        rows = self.db.all("SELECT * FROM tickets WHERE status = 'closed' AND delete_at <= ? ORDER BY delete_at LIMIT ?", (now, limit))
        return [_ticket(row) for row in rows]

    def claim_deletion(self, ticket_id: int) -> bool:
        cursor = self.db.execute(
            "UPDATE tickets SET status = 'deleted' WHERE ticket_id = ? AND status = 'closed' AND transcript_sent = 1 AND delete_at <= ?",
            (ticket_id, self.store.now()),
        )
        return cursor.rowcount > 0

    def postpone(self, ticket_id: int, delay: int) -> None:
        self.db.execute(
            "UPDATE tickets SET attempts = attempts + 1, delete_at = ? WHERE ticket_id = ? AND status = 'closed'",
            (self.store.now() + delay, ticket_id),
        )

    def restore_deleting(self, ticket_id: int, delay: int) -> None:
        self.db.execute(
            "UPDATE tickets SET status = 'closed', attempts = attempts + 1, delete_at = ? WHERE ticket_id = ? AND status = 'deleted'",
            (self.store.now() + delay, ticket_id),
        )

    def open_count(self, guild_id: str) -> int:
        row = self.db.one("SELECT COUNT(*) AS total FROM tickets WHERE guild_id = ? AND status IN ('opening', 'open')", (guild_id,))
        return 0 if row is None else int(row["total"])

    def pending_transcripts(self, guild_id: str) -> int:
        row = self.db.one("SELECT COUNT(*) AS total FROM tickets WHERE guild_id = ? AND status = 'closed' AND transcript_sent = 0", (guild_id,))
        return 0 if row is None else int(row["total"])

    def stats(self, guild_id: str, since: int) -> TicketStats:
        overall = self.db.one(
            """
            SELECT COUNT(*) AS opened,
                   SUM(CASE WHEN status IN ('opening', 'open') THEN 1 ELSE 0 END) AS still_open,
                   SUM(CASE WHEN closed_at IS NOT NULL OR status = 'deleted' THEN 1 ELSE 0 END) AS closed,
                   SUM(first_response_at - created_at) AS response_total,
                   COUNT(first_response_at) AS responded,
                   SUM(CASE WHEN closed_at IS NOT NULL THEN closed_at - created_at END) AS resolution_total,
                   COUNT(closed_at) AS resolved
            FROM tickets WHERE guild_id = ? AND created_at >= ? AND status <> 'opening'
            """,
            (guild_id, since),
        )
        assert overall is not None
        answered = {
            str(row["user_id"]): (int(row["answered"]), _average(row["total"], row["answered"]))
            for row in self.db.all(
                "SELECT first_responder_id AS user_id, COUNT(*) AS answered, SUM(first_response_at - created_at) AS total FROM tickets WHERE guild_id = ? AND created_at >= ? AND first_responder_id IS NOT NULL GROUP BY first_responder_id",
                (guild_id, since),
            )
        }
        claimed = {
            str(row["user_id"]): int(row["total"])
            for row in self.db.all(
                "SELECT claimed_by AS user_id, COUNT(*) AS total FROM tickets WHERE guild_id = ? AND created_at >= ? AND claimed_by IS NOT NULL GROUP BY claimed_by",
                (guild_id, since),
            )
        }
        closed = {
            str(row["user_id"]): int(row["total"])
            for row in self.db.all(
                "SELECT closed_by AS user_id, COUNT(*) AS total FROM tickets WHERE guild_id = ? AND created_at >= ? AND closed_by IS NOT NULL AND closed_by <> opener_id GROUP BY closed_by",
                (guild_id, since),
            )
        }
        people = sorted(set(answered) | set(claimed) | set(closed), key=lambda user: (-(answered.get(user, (0, None))[0] + claimed.get(user, 0)), user))
        staff = tuple(
            StaffLine(user, answered.get(user, (0, None))[0], answered.get(user, (0, None))[1], claimed.get(user, 0), closed.get(user, 0)) for user in people
        )
        categories = tuple(
            CategoryLine(str(row["category_name"]), int(row["opened"]), int(row["still_open"] or 0), _average(row["response_total"], row["responded"]))
            for row in self.db.all(
                """
                SELECT category_name, COUNT(*) AS opened,
                       SUM(CASE WHEN status IN ('opening', 'open') THEN 1 ELSE 0 END) AS still_open,
                       SUM(first_response_at - created_at) AS response_total,
                       COUNT(first_response_at) AS responded
                FROM tickets WHERE guild_id = ? AND created_at >= ? AND status <> 'opening'
                GROUP BY category_name ORDER BY opened DESC, category_name
                """,
                (guild_id, since),
            )
        )
        return TicketStats(
            int(overall["opened"] or 0),
            int(overall["still_open"] or 0),
            int(overall["closed"] or 0),
            _average(overall["response_total"], overall["responded"]),
            _average(overall["resolution_total"], overall["resolved"]),
            staff,
            categories,
        )
