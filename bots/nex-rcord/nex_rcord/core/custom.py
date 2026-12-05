from __future__ import annotations

import random
import re
import sqlite3
import unicodedata
from dataclasses import dataclass
from typing import Final, Literal, cast

from .errors import InvalidArgument
from .store import Store

NAME_MAX: Final = 32
KEYWORD_MAX: Final = 32
BODY_MAX: Final = 2000
ARGS_MAX: Final = 200
CUSTOM_MAX: Final = 50
TOKENS_MAX: Final = 25
CHOICES_MAX: Final = 20
CHOICE_MAX: Final = 100
RANDOM_MAX: Final = 1_000_000_000
OUTPUT_MAX: Final = 2000
EMPTY_OUTPUT: Final = "…"

CustomKind = Literal["text", "embed"]

_NAME = re.compile(r"^[a-z0-9][a-z0-9_-]{0,31}$")
_VARIABLE = re.compile(r"\{([a-z]+)(?::([^{}]*))?\}")
_RANGE = re.compile(r"^\s*(\d{1,10})\s*-\s*(\d{1,10})\s*$")
_BROADCAST = re.compile(r"@(everyone|here)\b", re.IGNORECASE)
_ROLE_MENTION = re.compile(r"<@&\d{1,20}>")
_COLOR = re.compile(r"^#?([0-9a-fA-F]{6})$")


def fold(text: str) -> str:
    decomposed = unicodedata.normalize("NFKD", text)
    return "".join(char for char in decomposed if not unicodedata.combining(char)).casefold().strip()


TokenKind = Literal["text", "args", "random", "choose"]


@dataclass(frozen=True)
class Token:
    kind: TokenKind
    text: str = ""
    low: int = 0
    high: int = 0
    options: tuple[str, ...] = ()


@dataclass(frozen=True)
class Template:
    tokens: tuple[Token, ...]

    @property
    def uses_args(self) -> bool:
        return any(token.kind == "args" for token in self.tokens)


def parse_template(body: str) -> Template:
    if not body.strip():
        raise InvalidArgument("custom.body_empty")
    if len(body) > BODY_MAX:
        raise InvalidArgument("custom.body_long", limit=BODY_MAX)
    if _BROADCAST.search(body) or _ROLE_MENTION.search(body):
        raise InvalidArgument("custom.mention_blocked")
    tokens: list[Token] = []
    cursor = 0
    variables = 0
    for match in _VARIABLE.finditer(body):
        if match.start() > cursor:
            tokens.append(Token("text", body[cursor : match.start()]))
        cursor = match.end()
        variables += 1
        if variables > TOKENS_MAX:
            raise InvalidArgument("custom.too_many_variables", limit=TOKENS_MAX)
        name, value = match.group(1), match.group(2)
        if name == "args" and value is None:
            tokens.append(Token("args"))
        elif name == "random" and value is not None:
            found = _RANGE.fullmatch(value)
            if found is None:
                raise InvalidArgument("custom.random_invalid")
            low, high = sorted((int(found.group(1)), int(found.group(2))))
            if high > RANDOM_MAX:
                raise InvalidArgument("custom.random_invalid")
            tokens.append(Token("random", low=low, high=high))
        elif name == "choose" and value is not None:
            options = tuple(option.strip() for option in value.split("|"))
            if not 2 <= len(options) <= CHOICES_MAX or any(not option or len(option) > CHOICE_MAX for option in options):
                raise InvalidArgument("custom.choose_invalid", limit=CHOICES_MAX)
            tokens.append(Token("choose", options=options))
        else:
            raise InvalidArgument("custom.variable_unknown", variable=match.group(0)[:40])
    if cursor < len(body):
        tokens.append(Token("text", body[cursor:]))
    return Template(tuple(tokens))


def clean_args(raw: str | None) -> str:
    if not raw:
        return ""
    collapsed = " ".join(raw.split())
    return collapsed[:ARGS_MAX]


def render(template: Template, args: str, rng: random.Random) -> str:
    pieces: list[str] = []
    for token in template.tokens:
        if token.kind == "text":
            pieces.append(token.text)
        elif token.kind == "args":
            pieces.append(args)
        elif token.kind == "random":
            pieces.append(str(rng.randint(token.low, token.high)))
        else:
            pieces.append(rng.choice(token.options))
    output = "".join(pieces).strip()
    return output[:OUTPUT_MAX] if output else EMPTY_OUTPUT


def normalize_name(raw: str) -> str:
    name = fold(raw).replace(" ", "-")
    if not _NAME.fullmatch(name):
        raise InvalidArgument("custom.name_invalid", limit=NAME_MAX)
    return name


def normalize_keyword(raw: str | None) -> str | None:
    if raw is None or not raw.strip():
        return None
    keyword = raw.strip().casefold()
    if "%" in keyword:
        raise InvalidArgument("custom.keyword_percent")
    if len(keyword) > KEYWORD_MAX or any(char.isspace() for char in keyword):
        raise InvalidArgument("custom.keyword_invalid", limit=KEYWORD_MAX)
    if keyword.startswith("/") or keyword.startswith("@") or keyword.startswith("<") or keyword.startswith("#"):
        raise InvalidArgument("custom.keyword_invalid", limit=KEYWORD_MAX)
    return keyword


def parse_color(raw: str | None) -> int | None:
    if raw is None or not raw.strip():
        return None
    found = _COLOR.fullmatch(raw.strip())
    if found is None:
        raise InvalidArgument("custom.color_invalid")
    return int(found.group(1), 16)


def split_trigger(content: str) -> tuple[str, str] | None:
    parts = content.strip().split(maxsplit=1)
    if not parts:
        return None
    return parts[0].casefold(), parts[1].strip() if len(parts) > 1 else ""


@dataclass(frozen=True)
class CustomCommand:
    guild_id: str
    name: str
    keyword: str | None
    kind: CustomKind
    body: str
    color: int | None
    role_id: str | None
    author_id: str
    uses: int
    created_at: int
    updated_at: int

    @property
    def template(self) -> Template:
        return parse_template(self.body)


def _command(row: sqlite3.Row) -> CustomCommand:
    kind: CustomKind = "embed" if str(row["kind"]) == "embed" else "text"
    return CustomCommand(
        str(row["guild_id"]),
        str(row["name"]),
        cast("str | None", row["keyword"]),
        kind,
        str(row["body"]),
        cast("int | None", row["color"]),
        cast("str | None", row["role_id"]),
        str(row["author_id"]),
        int(row["uses"]),
        int(row["created_at"]),
        int(row["updated_at"]),
    )


class CustomStore:
    def __init__(self, store: Store) -> None:
        self.store = store
        self.db = store.db

    def commands(self, guild_id: str) -> list[CustomCommand]:
        return [_command(row) for row in self.db.all("SELECT * FROM custom_commands WHERE guild_id = ? ORDER BY name", (guild_id,))]

    def count(self, guild_id: str) -> int:
        row = self.db.one("SELECT COUNT(*) AS total FROM custom_commands WHERE guild_id = ?", (guild_id,))
        return 0 if row is None else int(row["total"])

    def keyword_count(self, guild_id: str) -> int:
        row = self.db.one("SELECT COUNT(*) AS total FROM custom_commands WHERE guild_id = ? AND keyword IS NOT NULL", (guild_id,))
        return 0 if row is None else int(row["total"])

    def command(self, guild_id: str, name: str) -> CustomCommand | None:
        row = self.db.one("SELECT * FROM custom_commands WHERE guild_id = ? AND name = ?", (guild_id, name))
        return None if row is None else _command(row)

    def by_keyword(self, guild_id: str, keyword: str) -> CustomCommand | None:
        row = self.db.one("SELECT * FROM custom_commands WHERE guild_id = ? AND keyword = ?", (guild_id, keyword))
        return None if row is None else _command(row)

    def save(self, guild_id: str, author_id: str, name: str, keyword: str | None, body: str, color: int | None, original: str | None = None) -> CustomCommand:
        parse_template(body)
        kind: CustomKind = "text" if color is None else "embed"
        now = self.store.now()
        with self.db.transaction():
            self.store.ensure_guild(guild_id)
            existing = None if original is None else self.command(guild_id, original)
            if original is not None and existing is None:
                raise InvalidArgument("custom.gone")
            if name != original and self.command(guild_id, name) is not None:
                raise InvalidArgument("custom.name_taken", name=name)
            if keyword is not None:
                holder = self.by_keyword(guild_id, keyword)
                if holder is not None and holder.name != original:
                    raise InvalidArgument("custom.keyword_taken", keyword=keyword, name=holder.name)
            if existing is None:
                if self.count(guild_id) >= CUSTOM_MAX:
                    raise InvalidArgument("custom.too_many", limit=CUSTOM_MAX)
                self.db.execute(
                    "INSERT INTO custom_commands (guild_id, name, keyword, kind, body, color, author_id, created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
                    (guild_id, name, keyword, kind, body, color, author_id, now, now),
                )
            else:
                self.db.execute(
                    "UPDATE custom_commands SET name = ?, keyword = ?, kind = ?, body = ?, color = ?, updated_at = ? WHERE guild_id = ? AND name = ?",
                    (name, keyword, kind, body, color, now, guild_id, original),
                )
        saved = self.command(guild_id, name)
        assert saved is not None
        return saved

    def set_role(self, guild_id: str, name: str, role_id: str | None) -> CustomCommand:
        cursor = self.db.execute("UPDATE custom_commands SET role_id = ?, updated_at = ? WHERE guild_id = ? AND name = ?", (role_id, self.store.now(), guild_id, name))
        if cursor.rowcount == 0:
            raise InvalidArgument("custom.gone")
        saved = self.command(guild_id, name)
        assert saved is not None
        return saved

    def delete(self, guild_id: str, name: str) -> bool:
        return self.db.execute("DELETE FROM custom_commands WHERE guild_id = ? AND name = ?", (guild_id, name)).rowcount > 0

    def used(self, guild_id: str, name: str) -> None:
        self.db.execute("UPDATE custom_commands SET uses = uses + 1 WHERE guild_id = ? AND name = ?", (guild_id, name))

    def matching(self, guild_id: str, prefix: str, limit: int) -> list[CustomCommand]:
        folded = fold(prefix)
        return [command for command in self.commands(guild_id) if folded in command.name][:limit]
