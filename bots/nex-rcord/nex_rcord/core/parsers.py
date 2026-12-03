from __future__ import annotations

import re
from dataclasses import dataclass
from typing import Literal

from .errors import InvalidArgument

TIMEOUT_MIN = 10
TIMEOUT_MAX = 28 * 86_400
TIMEOUT_DEFAULT = 3_600
BAN_MIN = 60
BAN_MAX = 365 * 86_400
SLOWMODE_MAX = 21_600
THRESHOLDS_MAX = 10

_UNITS: dict[str, int] = {
    "s": 1,
    "sec": 1,
    "secs": 1,
    "seconde": 1,
    "secondes": 1,
    "second": 1,
    "seconds": 1,
    "m": 60,
    "min": 60,
    "mins": 60,
    "minute": 60,
    "minutes": 60,
    "h": 3_600,
    "hr": 3_600,
    "hrs": 3_600,
    "heure": 3_600,
    "heures": 3_600,
    "hour": 3_600,
    "hours": 3_600,
    "d": 86_400,
    "j": 86_400,
    "jour": 86_400,
    "jours": 86_400,
    "day": 86_400,
    "days": 86_400,
    "w": 604_800,
    "sem": 604_800,
    "semaine": 604_800,
    "semaines": 604_800,
    "week": 604_800,
    "weeks": 604_800,
}
_PART = re.compile(r"(\d{1,7})\s*([a-zA-Z]+)")
_HOUR_MINUTES = re.compile(r"(\d{1,4})\s*h\s*(\d{1,2})", re.IGNORECASE)
_USER_TOKEN = re.compile(r"<@!?(\d{1,20})>")
_ROLE_TOKEN = re.compile(r"<@&(\d{1,20})>")
_CHANNEL_TOKEN = re.compile(r"<#(\d{1,20})>")
_RAW_ID = re.compile(r"\d{15,20}")
_WORD = re.compile(r"\S+")
_SEPARATORS = re.compile(r"[,;]")
_TRUE = frozenset({"on", "oui", "yes", "true", "1", "vrai", "actif"})
_FALSE = frozenset({"off", "non", "no", "false", "0", "faux", "inactif"})
ThresholdAction = Literal["timeout", "kick", "ban"]

_ACTIONS: dict[str, ThresholdAction] = {
    "timeout": "timeout",
    "mute": "timeout",
    "exclusion": "timeout",
    "kick": "kick",
    "expulsion": "kick",
    "ban": "ban",
    "bannissement": "ban",
}


def parse_dur(text: str) -> int | None:
    cleaned = text.strip().lower()
    if not cleaned:
        return None
    paired = _HOUR_MINUTES.fullmatch(cleaned)
    if paired is not None:
        minutes = int(paired.group(2))
        return None if minutes >= 60 else int(paired.group(1)) * 3_600 + minutes * 60
    position = 0
    total = 0
    found = False
    for match in _PART.finditer(cleaned):
        if cleaned[position : match.start()].strip():
            return None
        unit = _UNITS.get(match.group(2).lower())
        if unit is None:
            return None
        total += int(match.group(1)) * unit
        position = match.end()
        found = True
    if not found or cleaned[position:].strip():
        return None
    return total


_LABELS: dict[str, tuple[tuple[int, str], ...]] = {
    "fr": ((86_400, "j"), (3_600, "h"), (60, "min"), (1, "s")),
    "en": ((86_400, "d"), (3_600, "h"), (60, "min"), (1, "s")),
}


def fmt_dur(seconds: int, locale: str = "fr") -> str:
    if seconds < 0:
        raise ValueError("a duration cannot be negative")
    labels = _LABELS.get(locale, _LABELS["fr"])
    if seconds == 0:
        return f"0 {labels[-1][1]}"
    parts: list[str] = []
    left = seconds
    for size, unit in labels:
        amount, left = divmod(left, size)
        if amount:
            parts.append(f"{amount} {unit}")
    return " ".join(parts)


@dataclass(frozen=True)
class Token:
    text: str
    start: int
    end: int


def tokenize(text: str) -> list[Token]:
    return [Token(match.group(0), match.start(), match.end()) for match in _WORD.finditer(text)]


def rest_of(text: str, tokens: list[Token], index: int) -> str:
    if index >= len(tokens):
        return ""
    return text[tokens[index].start :].strip()


def member_id(token: str) -> str | None:
    matched = _USER_TOKEN.fullmatch(token)
    if matched is not None:
        return matched.group(1)
    return token if _RAW_ID.fullmatch(token) else None


def role_id(token: str) -> str | None:
    matched = _ROLE_TOKEN.fullmatch(token)
    if matched is not None:
        return matched.group(1)
    return token if _RAW_ID.fullmatch(token) else None


def channel_id(token: str) -> str | None:
    matched = _CHANNEL_TOKEN.fullmatch(token)
    if matched is not None:
        return matched.group(1)
    return token if _RAW_ID.fullmatch(token) else None


def parse_bool(token: str) -> bool | None:
    lowered = token.strip().lower()
    if lowered in _TRUE:
        return True
    if lowered in _FALSE:
        return False
    return None


def split_leading_members(tokens: list[Token], start: int = 0) -> tuple[list[str], int]:
    found: list[str] = []
    index = start
    while index < len(tokens):
        identifier = member_id(tokens[index].text)
        if identifier is None:
            break
        if identifier not in found:
            found.append(identifier)
        index += 1
    return found, index


def split_duration(tokens: list[Token], start: int = 0) -> tuple[int | None, int]:
    total: int | None = None
    index = start
    while index < len(tokens):
        seconds = parse_dur(tokens[index].text)
        if seconds is None:
            break
        total = seconds if total is None else total + seconds
        index += 1
    return total, index


@dataclass(frozen=True)
class Threshold:
    count: int
    action: ThresholdAction
    duration: int | None = None

    def render(self) -> str:
        if self.duration is None:
            return f"{self.count}:{self.action}"
        return f"{self.count}:{self.action}:{compact_dur(self.duration)}"


def compact_dur(seconds: int) -> str:
    if seconds == 0:
        return "0s"
    parts: list[str] = []
    left = seconds
    for size, unit in ((86_400, "d"), (3_600, "h"), (60, "m"), (1, "s")):
        amount, left = divmod(left, size)
        if amount:
            parts.append(f"{amount}{unit}")
    return "".join(parts)


def parse_thresholds(text: str) -> list[Threshold]:
    cleaned = text.strip()
    if cleaned.lower() in ("", "aucun", "none", "off"):
        return []
    parsed: list[Threshold] = []
    for raw in _SEPARATORS.split(cleaned):
        part = raw.strip()
        if not part:
            raise InvalidArgument("thresholds.empty_part")
        pieces = [piece.strip() for piece in part.split(":")]
        if len(pieces) not in (2, 3) or not pieces[0].isdigit():
            raise InvalidArgument("thresholds.bad_part", part=part)
        count = int(pieces[0])
        if count <= 0:
            raise InvalidArgument("thresholds.zero", part=part)
        action = _ACTIONS.get(pieces[1].lower())
        if action is None:
            raise InvalidArgument("thresholds.bad_action", part=part, action=pieces[1])
        duration: int | None = None
        if len(pieces) == 3:
            if action == "kick":
                raise InvalidArgument("thresholds.kick_duration", part=part)
            duration = parse_dur(pieces[2])
            if duration is None:
                raise InvalidArgument("thresholds.bad_duration", part=part)
        if action == "timeout":
            duration = TIMEOUT_DEFAULT if duration is None else duration
            if not TIMEOUT_MIN <= duration <= TIMEOUT_MAX:
                raise InvalidArgument("thresholds.timeout_range", part=part)
        if action == "ban" and duration is not None and not BAN_MIN <= duration <= BAN_MAX:
            raise InvalidArgument("thresholds.ban_range", part=part)
        if any(entry.count == count for entry in parsed):
            raise InvalidArgument("thresholds.duplicate", count=count)
        parsed.append(Threshold(count, action, duration))
    if len(parsed) > THRESHOLDS_MAX:
        raise InvalidArgument("thresholds.too_many", maximum=THRESHOLDS_MAX)
    return sorted(parsed, key=lambda entry: entry.count)


def format_thresholds(thresholds: list[Threshold]) -> str:
    return ", ".join(entry.render() for entry in thresholds)


def truncate(text: str, limit: int) -> str:
    if len(text) <= limit:
        return text
    return text[: max(0, limit - 1)].rstrip() + chr(0x2026)
