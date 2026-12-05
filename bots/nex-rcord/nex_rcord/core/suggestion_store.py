from __future__ import annotations

import sqlite3
from dataclasses import dataclass
from typing import Final, cast

from .errors import InvalidArgument
from .store import Store

CONTENT_MIN: Final = 10
CONTENT_MAX: Final = 1_000
REASON_MAX: Final = 300
NUMBER_MAX: Final = 999_999
SUGGEST_GAP: Final = 60
STATUSES: Final[tuple[str, ...]] = ("pending", "review", "accepted", "refused", "implemented")
OPEN_STATUSES: Final = frozenset({"pending", "review"})
SETTINGS_COLUMNS: Final = frozenset({"channel_id", "staff_role_id", "dm_author"})


@dataclass(frozen=True)
class SuggestionSettings:
    guild_id: str
    channel_id: str | None = None
    staff_role_id: str | None = None
    dm_author: bool = True


@dataclass(frozen=True)
class Suggestion:
    suggestion_id: int
    guild_id: str
    number: int
    author_id: str
    channel_id: str
    message_id: str | None
    content: str
    status: str
    reason: str | None
    staff_id: str | None
    created_at: int
    updated_at: int
    up: int = 0
    down: int = 0

    @property
    def score(self) -> int:
        return self.up - self.down

    @property
    def open(self) -> bool:
        return self.status in OPEN_STATUSES


def clean_content(text: str) -> str:
    cleaned = text.strip()
    if not CONTENT_MIN <= len(cleaned) <= CONTENT_MAX:
        raise InvalidArgument("suggestions.bad_length", minimum=CONTENT_MIN, maximum=CONTENT_MAX)
    return cleaned


def clean_reason(text: str | None) -> str | None:
    if text is None or not text.strip():
        return None
    cleaned = text.strip()
    if len(cleaned) > REASON_MAX:
        raise InvalidArgument("suggestions.bad_reason", maximum=REASON_MAX)
    return cleaned


_TALLY = (
    "SELECT s.*, COALESCE(SUM(CASE WHEN v.value = 1 THEN 1 ELSE 0 END), 0) AS up, COALESCE(SUM(CASE WHEN v.value = -1 THEN 1 ELSE 0 END), 0) AS down"
    " FROM suggestions s LEFT JOIN suggestion_votes v ON v.suggestion_id = s.suggestion_id"
)


def _suggestion(row: sqlite3.Row) -> Suggestion:
    keys = row.keys()
    return Suggestion(
        int(row["suggestion_id"]),
        str(row["guild_id"]),
        int(row["number"]),
        str(row["author_id"]),
        str(row["channel_id"]),
        cast("str | None", row["message_id"]),
        str(row["content"]),
        str(row["status"]),
        cast("str | None", row["reason"]),
        cast("str | None", row["staff_id"]),
        int(row["created_at"]),
        int(row["updated_at"]),
        int(row["up"]) if "up" in keys else 0,
        int(row["down"]) if "down" in keys else 0,
    )


class SuggestionStore:
    def __init__(self, store: Store) -> None:
        self.store = store
        self.db = store.db

    def settings(self, guild_id: str) -> SuggestionSettings:
        row = self.db.one("SELECT * FROM suggestion_settings WHERE guild_id = ?", (guild_id,))
        if row is None:
            return SuggestionSettings(guild_id)
        return SuggestionSettings(guild_id, cast("str | None", row["channel_id"]), cast("str | None", row["staff_role_id"]), bool(row["dm_author"]))

    def update(self, guild_id: str, **values: object) -> SuggestionSettings:
        unknown = set(values) - SETTINGS_COLUMNS
        if unknown:
            raise ValueError(f"unknown suggestion_settings columns: {', '.join(sorted(unknown))}")
        columns = sorted(values)
        assignments = "".join(f"{column} = ?, " for column in columns)
        with self.db.transaction():
            self.store.ensure_guild(guild_id)
            self.db.execute("INSERT INTO suggestion_settings (guild_id, updated_at) VALUES (?, ?) ON CONFLICT (guild_id) DO NOTHING", (guild_id, self.store.now()))
            self.db.execute(f"UPDATE suggestion_settings SET {assignments}updated_at = ? WHERE guild_id = ?", (*[values[column] for column in columns], self.store.now(), guild_id))
        return self.settings(guild_id)

    def suggestion(self, suggestion_id: int) -> Suggestion | None:
        row = self.db.one(_TALLY + " WHERE s.suggestion_id = ? GROUP BY s.suggestion_id", (suggestion_id,))
        return None if row is None else _suggestion(row)

    def by_number(self, guild_id: str, number: int) -> Suggestion | None:
        row = self.db.one(_TALLY + " WHERE s.guild_id = ? AND s.number = ? GROUP BY s.suggestion_id", (guild_id, number))
        return None if row is None else _suggestion(row)

    def create(self, guild_id: str, author_id: str, channel_id: str, content: str) -> Suggestion:
        cleaned = clean_content(content)
        now = self.store.now()
        with self.db.transaction():
            self.store.ensure_guild(guild_id)
            last = self.db.one("SELECT MAX(created_at) AS last FROM suggestions WHERE guild_id = ? AND author_id = ?", (guild_id, author_id))
            if last is not None and last["last"] is not None and now - int(last["last"]) < SUGGEST_GAP:
                raise InvalidArgument("suggestions.too_fast", seconds=SUGGEST_GAP - (now - int(last["last"])))
            self.db.execute(
                "INSERT INTO suggestion_counters (guild_id, last_number) VALUES (?, 1) ON CONFLICT (guild_id) DO UPDATE SET last_number = last_number + 1",
                (guild_id,),
            )
            counter = self.db.one("SELECT last_number FROM suggestion_counters WHERE guild_id = ?", (guild_id,))
            number = 1 if counter is None else int(counter["last_number"])
            if number > NUMBER_MAX:
                raise InvalidArgument("suggestions.full")
            cursor = self.db.execute(
                "INSERT INTO suggestions (guild_id, number, author_id, channel_id, content, created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?, ?)",
                (guild_id, number, author_id, channel_id, cleaned, now, now),
            )
        found = self.suggestion(int(cursor.lastrowid or 0))
        assert found is not None
        return found

    def attach(self, suggestion_id: int, message_id: str) -> None:
        self.db.execute("UPDATE suggestions SET message_id = ? WHERE suggestion_id = ?", (message_id, suggestion_id))

    def discard(self, suggestion: Suggestion) -> None:
        with self.db.transaction():
            self.db.execute("DELETE FROM suggestions WHERE suggestion_id = ? AND message_id IS NULL", (suggestion.suggestion_id,))
            self.db.execute("UPDATE suggestion_counters SET last_number = last_number - 1 WHERE guild_id = ? AND last_number = ?", (suggestion.guild_id, suggestion.number))

    def vote(self, suggestion_id: int, user_id: str, value: int) -> int | None:
        if value not in (-1, 1):
            raise InvalidArgument("errors.bad_choice", value=str(value), choices="1, -1")
        with self.db.transaction():
            found = self.db.one("SELECT guild_id, status, message_id FROM suggestions WHERE suggestion_id = ?", (suggestion_id,))
            if found is None or found["message_id"] is None:
                raise InvalidArgument("suggestions.unknown")
            if str(found["status"]) not in OPEN_STATUSES:
                raise InvalidArgument("suggestions.vote_closed")
            current = self.db.one("SELECT value FROM suggestion_votes WHERE suggestion_id = ? AND user_id = ?", (suggestion_id, user_id))
            if current is not None and int(current["value"]) == value:
                self.db.execute("DELETE FROM suggestion_votes WHERE suggestion_id = ? AND user_id = ?", (suggestion_id, user_id))
                return None
            self.db.execute(
                "INSERT INTO suggestion_votes (guild_id, suggestion_id, user_id, value, voted_at) VALUES (?, ?, ?, ?, ?)"
                " ON CONFLICT (suggestion_id, user_id) DO UPDATE SET value = excluded.value, voted_at = excluded.voted_at",
                (str(found["guild_id"]), suggestion_id, user_id, value, self.store.now()),
            )
        return value

    def my_vote(self, suggestion_id: int, user_id: str) -> int | None:
        row = self.db.one("SELECT value FROM suggestion_votes WHERE suggestion_id = ? AND user_id = ?", (suggestion_id, user_id))
        return None if row is None else int(row["value"])

    def set_status(self, suggestion_id: int, status: str, reason: str | None, staff_id: str) -> Suggestion:
        if status not in STATUSES:
            raise InvalidArgument("errors.bad_choice", value=status, choices=", ".join(STATUSES))
        cleaned = clean_reason(reason)
        cursor = self.db.execute(
            "UPDATE suggestions SET status = ?, reason = ?, staff_id = ?, updated_at = ? WHERE suggestion_id = ? AND message_id IS NOT NULL",
            (status, cleaned, staff_id, self.store.now(), suggestion_id),
        )
        if cursor.rowcount == 0:
            raise InvalidArgument("suggestions.unknown")
        found = self.suggestion(suggestion_id)
        assert found is not None
        return found

    def _filters(self, guild_id: str, status: str | None, author_id: str | None) -> tuple[str, list[object]]:
        clauses = ["s.guild_id = ?", "s.message_id IS NOT NULL"]
        params: list[object] = [guild_id]
        if status is not None:
            clauses.append("s.status = ?")
            params.append(status)
        if author_id is not None:
            clauses.append("s.author_id = ?")
            params.append(author_id)
        return " WHERE " + " AND ".join(clauses), params

    def top(self, guild_id: str, status: str | None, author_id: str | None, offset: int, limit: int) -> list[Suggestion]:
        where, params = self._filters(guild_id, status, author_id)
        rows = self.db.all(_TALLY + where + " GROUP BY s.suggestion_id ORDER BY (up - down) DESC, up DESC, s.number ASC LIMIT ? OFFSET ?", (*params, limit, offset))
        return [_suggestion(row) for row in rows]

    def count(self, guild_id: str, status: str | None, author_id: str | None) -> int:
        where, params = self._filters(guild_id, status, author_id)
        row = self.db.one("SELECT COUNT(*) AS total FROM suggestions s" + where, tuple(params))
        return 0 if row is None else int(row["total"])
