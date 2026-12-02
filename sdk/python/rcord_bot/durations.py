from __future__ import annotations

import math
import re
from datetime import datetime
from typing import Literal

from .constants import TIMEOUT_MAX_SECONDS, TIMEOUT_MIN_SECONDS
from .errors import BuilderError

_UNIT_SECONDS = {"s": 1, "m": 60, "h": 3_600, "d": 86_400, "w": 604_800}
_DURATION = re.compile(r"(?:\s*\d+\s*[smhdw])+\s*", re.IGNORECASE)
_PART = re.compile(r"(\d+)\s*([smhdw])", re.IGNORECASE)
_FRENCH_UNITS = ((86_400, "j"), (3_600, "h"), (60, "min"), (1, "s"))

DurationInput = int | str
TimestampStyle = Literal["t", "T", "d", "D", "f", "F", "R"]
_STYLES = frozenset({"t", "T", "d", "D", "f", "F", "R"})


def parse_duration(value: DurationInput) -> int:
    if isinstance(value, bool):
        raise BuilderError("a duration is a number of seconds or a text such as 10s, 5m, 2h or 7d")
    if isinstance(value, int):
        if value < 0:
            raise BuilderError(f"a duration in seconds is a non-negative integer, got {value}")
        return value
    text = value.strip()
    if text.isdigit():
        return int(text)
    if not _DURATION.fullmatch(text):
        raise BuilderError(f"{value!r} is not a duration: write 10s, 5m, 2h, 7d or a mix such as 1h30m")
    return sum(int(amount) * _UNIT_SECONDS[unit.lower()] for amount, unit in _PART.findall(text))


def timeout_seconds(value: DurationInput) -> int:
    seconds = parse_duration(value)
    if seconds < TIMEOUT_MIN_SECONDS or seconds > TIMEOUT_MAX_SECONDS:
        raise BuilderError(f"a timeout lasts from {TIMEOUT_MIN_SECONDS} seconds to 28 days ({TIMEOUT_MAX_SECONDS} s), got {seconds} s")
    return seconds


def format_duration(seconds: int) -> str:
    if isinstance(seconds, bool) or seconds < 0:
        raise BuilderError(f"a duration in seconds is a non-negative integer, got {seconds}")
    if seconds == 0:
        return "0 s"
    parts: list[str] = []
    left = seconds
    for size, unit in _FRENCH_UNITS:
        amount = left // size
        if amount > 0:
            parts.append(f"{amount} {unit}")
            left -= amount * size
    return " ".join(parts)


def format_timestamp(at: datetime | float, style: TimestampStyle | None = None) -> str:
    seconds = at.timestamp() if isinstance(at, datetime) else float(at)
    if not math.isfinite(seconds):
        raise BuilderError("a timestamp needs a valid date")
    if style is not None and style not in _STYLES:
        raise BuilderError(f"timestamp styles are t, T, d, D, f, F and R, got {style!r}")
    whole = math.floor(seconds)
    return f"<t:{whole}>" if style is None else f"<t:{whole}:{style}>"
