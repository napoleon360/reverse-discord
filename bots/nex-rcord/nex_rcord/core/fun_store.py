from __future__ import annotations

import json
import sqlite3
from dataclasses import dataclass
from typing import Final, Literal, cast

from .errors import InvalidArgument
from .store import Store

QUESTION_MAX: Final = 300
ANSWER_MAX: Final = 55
ANSWERS_MIN: Final = 2
ANSWERS_MAX: Final = 10
DURATION_MIN: Final = 3_600
DURATION_MAX: Final = 7 * 86_400
DURATION_DEFAULT: Final = 86_400
OPEN_PER_GUILD: Final = 25
VOTERS_SHOWN: Final = 30

VoteOutcome = Literal["added", "changed", "removed"]


@dataclass(frozen=True)
class Poll:
    poll_id: int
    guild_id: str
    channel_id: str
    message_id: str | None
    author_id: str
    question: str
    answers: tuple[str, ...]
    status: str
    created_at: int
    ends_at: int
    closed_at: int | None
    multiple: bool = False

    @property
    def open(self) -> bool:
        return self.status == "open"


def _poll(row: sqlite3.Row) -> Poll:
    answers = tuple(str(entry) for entry in cast("list[object]", json.loads(str(row["answers"]))))
    return Poll(
        int(row["poll_id"]),
        str(row["guild_id"]),
        str(row["channel_id"]),
        cast("str | None", row["message_id"]),
        str(row["author_id"]),
        str(row["question"]),
        answers,
        str(row["status"]),
        int(row["created_at"]),
        int(row["ends_at"]),
        cast("int | None", row["closed_at"]),
        bool(row["multiple"]),
    )


def split_answers(raw: str) -> list[str]:
    parts = [" ".join(part.split()) for part in raw.replace("\n", "|").replace(";", "|").split("|")]
    answers = [part for part in parts if part]
    if len(answers) < ANSWERS_MIN or len(answers) > ANSWERS_MAX:
        raise InvalidArgument("fun.poll_answers_count", low=ANSWERS_MIN, high=ANSWERS_MAX)
    for answer in answers:
        if len(answer) > ANSWER_MAX:
            raise InvalidArgument("fun.poll_answer_long", limit=ANSWER_MAX)
    if len({answer.casefold() for answer in answers}) != len(answers):
        raise InvalidArgument("fun.poll_answers_twice")
    return answers


class PollStore:
    def __init__(self, store: Store) -> None:
        self.store = store
        self.db = store.db

    def create(self, guild_id: str, channel_id: str, author_id: str, question: str, answers: list[str], duration: int, multiple: bool = False) -> Poll:
        cleaned = " ".join(question.split())
        if not cleaned or len(cleaned) > QUESTION_MAX:
            raise InvalidArgument("fun.poll_question_long", limit=QUESTION_MAX)
        if not DURATION_MIN <= duration <= DURATION_MAX:
            raise InvalidArgument("fun.poll_duration")
        now = self.store.now()
        with self.db.transaction():
            self.store.ensure_guild(guild_id)
            row = self.db.one("SELECT COUNT(*) AS total FROM fun_polls WHERE guild_id = ? AND status = 'open'", (guild_id,))
            if row is not None and int(row["total"]) >= OPEN_PER_GUILD:
                raise InvalidArgument("fun.poll_too_many", limit=OPEN_PER_GUILD)
            cursor = self.db.execute(
                "INSERT INTO fun_polls (guild_id, channel_id, author_id, question, answers, answer_count, status, created_at, ends_at, multiple) VALUES (?, ?, ?, ?, ?, ?, 'open', ?, ?, ?)",
                (guild_id, channel_id, author_id, cleaned, json.dumps(answers, ensure_ascii=False), len(answers), now, now + duration, int(multiple)),
            )
        created = self.poll(int(cursor.lastrowid or 0))
        assert created is not None
        return created

    def poll(self, poll_id: int) -> Poll | None:
        row = self.db.one("SELECT * FROM fun_polls WHERE poll_id = ?", (poll_id,))
        return None if row is None else _poll(row)

    def attach(self, poll_id: int, message_id: str) -> None:
        self.db.execute("UPDATE fun_polls SET message_id = ? WHERE poll_id = ?", (message_id, poll_id))

    def discard(self, poll_id: int) -> None:
        self.db.execute("DELETE FROM fun_polls WHERE poll_id = ? AND message_id IS NULL", (poll_id,))

    def vote(self, poll_id: int, user_id: str, choice: int) -> VoteOutcome:
        with self.db.transaction():
            poll = self.poll(poll_id)
            if poll is None or not poll.open or poll.ends_at <= self.store.now():
                raise InvalidArgument("fun.poll_closed")
            if not 0 <= choice < len(poll.answers):
                raise InvalidArgument("fun.poll_closed")
            held = {int(row["choice"]) for row in self.db.all("SELECT choice FROM fun_poll_votes WHERE poll_id = ? AND user_id = ?", (poll_id, user_id))}
            if choice in held:
                self.db.execute("DELETE FROM fun_poll_votes WHERE poll_id = ? AND user_id = ? AND choice = ?", (poll_id, user_id, choice))
                return "removed"
            if held and not poll.multiple:
                self.db.execute("DELETE FROM fun_poll_votes WHERE poll_id = ? AND user_id = ?", (poll_id, user_id))
            self.db.execute(
                "INSERT INTO fun_poll_votes (guild_id, poll_id, user_id, choice, voted_at) VALUES (?, ?, ?, ?, ?)",
                (poll.guild_id, poll_id, user_id, choice, self.store.now()),
            )
            return "changed" if held and not poll.multiple else "added"

    def counts(self, poll: Poll) -> list[int]:
        totals = [0] * len(poll.answers)
        for row in self.db.all("SELECT choice, COUNT(*) AS total FROM fun_poll_votes WHERE poll_id = ? GROUP BY choice", (poll.poll_id,)):
            index = int(row["choice"])
            if 0 <= index < len(totals):
                totals[index] = int(row["total"])
        return totals

    def voters(self, poll_id: int) -> int:
        row = self.db.one("SELECT COUNT(DISTINCT user_id) AS total FROM fun_poll_votes WHERE poll_id = ?", (poll_id,))
        return 0 if row is None else int(row["total"])

    def choices_of(self, poll_id: int, user_id: str) -> list[int]:
        rows = self.db.all("SELECT choice FROM fun_poll_votes WHERE poll_id = ? AND user_id = ? ORDER BY choice", (poll_id, user_id))
        return [int(row["choice"]) for row in rows]

    def voters_of(self, poll: Poll, limit: int = VOTERS_SHOWN) -> list[list[str]]:
        found: list[list[str]] = [[] for _ in poll.answers]
        for row in self.db.all("SELECT choice, user_id FROM fun_poll_votes WHERE poll_id = ? ORDER BY voted_at, user_id", (poll.poll_id,)):
            index = int(row["choice"])
            if 0 <= index < len(found) and len(found[index]) < limit:
                found[index].append(str(row["user_id"]))
        return found

    def close(self, poll_id: int) -> Poll | None:
        cursor = self.db.execute("UPDATE fun_polls SET status = 'closed', closed_at = ? WHERE poll_id = ? AND status = 'open'", (self.store.now(), poll_id))
        return self.poll(poll_id) if cursor.rowcount > 0 else None

    def due(self, now: int, limit: int) -> list[Poll]:
        rows = self.db.all("SELECT * FROM fun_polls WHERE status = 'open' AND ends_at <= ? ORDER BY ends_at LIMIT ?", (now, limit))
        return [_poll(row) for row in rows]
