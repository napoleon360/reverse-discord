from __future__ import annotations

import calendar
import datetime as dt
import random
import re
import unicodedata
import zoneinfo
from collections.abc import Callable, Sequence
from dataclasses import dataclass
from typing import Final

from .errors import InvalidArgument

DEFAULT_ZONE: Final = "Europe/Paris"
PROBE_ZONE: Final = "Europe/Paris"
ZONE_MAX: Final = 64
WEIGHT_MIN: Final = 2
WEIGHT_MAX: Final = 10
CHANNEL_NAME_MAX: Final = 64
TEMPLATE_MAX: Final = 100
GAME_FALLBACK: Final = "Discussion"
NON_GAMES: Final = frozenset({"spotify", "youtube music", "deezer", "apple music", "soundcloud", "tidal"})
YEAR_MIN: Final = 1900
_FIXED = re.compile(r"^(?:UTC|GMT)(?:\s*(?P<sign>[+-])\s*(?P<hours>\d{1,2})(?::?(?P<minutes>\d{2}))?)?$", re.IGNORECASE)
_MOMENT = re.compile(r"^\s*(?P<day>\d{1,2})/(?P<month>\d{1,2})/(?P<year>\d{4})\s+(?P<hour>\d{1,2})\s*[:hH]\s*(?P<minute>\d{2})\s*$")
_BIRTHDAY = re.compile(r"^\s*(?P<day>\d{1,2})\s*[/.-]\s*(?P<month>\d{1,2})(?:\s*[/.-]\s*(?P<year>\d{4}))?\s*$")
_SPACES = re.compile(r"\s+")
ZoneLoader = Callable[[str], dt.tzinfo]


def _load(name: str) -> dt.tzinfo:
    return zoneinfo.ZoneInfo(name)


def fixed_offset(name: str) -> dt.timezone | None:
    found = _FIXED.match(name.strip())
    if found is None:
        return None
    if found.group("sign") is None:
        return dt.timezone.utc
    hours = int(found.group("hours"))
    minutes = int(found.group("minutes") or 0)
    if hours > 14 or minutes >= 60 or (hours == 14 and minutes):
        return None
    delta = dt.timedelta(hours=hours, minutes=minutes)
    return dt.timezone(delta if found.group("sign") == "+" else -delta)


def fixed_name(zone: dt.timezone) -> str:
    offset = zone.utcoffset(None)
    total = int(offset.total_seconds()) // 60
    if total == 0:
        return "UTC"
    sign = "+" if total > 0 else "-"
    hours, minutes = divmod(abs(total), 60)
    return f"UTC{sign}{hours:02d}:{minutes:02d}"


class ZoneBook:
    def __init__(self, loader: ZoneLoader = _load) -> None:
        self._loader = loader
        self._database: bool | None = None

    @property
    def database(self) -> bool:
        if self._database is None:
            try:
                self._loader(PROBE_ZONE)
            except (zoneinfo.ZoneInfoNotFoundError, ValueError, OSError):
                self._database = False
            else:
                self._database = True
        return self._database

    def resolve(self, name: str) -> tuple[str, dt.tzinfo]:
        cleaned = name.strip()
        if not 1 <= len(cleaned) <= ZONE_MAX:
            raise InvalidArgument("community.zone_unknown", zone=cleaned[:ZONE_MAX])
        fixed = fixed_offset(cleaned)
        if fixed is not None:
            return fixed_name(fixed), fixed
        if "/" not in cleaned or ".." in cleaned or cleaned.startswith("/"):
            raise InvalidArgument("community.zone_unknown", zone=cleaned)
        if not self.database:
            raise InvalidArgument("community.zone_no_database", zone=cleaned)
        try:
            found = self._loader(cleaned)
        except (zoneinfo.ZoneInfoNotFoundError, ValueError, OSError) as error:
            raise InvalidArgument("community.zone_unknown", zone=cleaned) from error
        return cleaned, found

    def effective(self, name: str) -> tuple[dt.tzinfo, bool]:
        try:
            return self.resolve(name)[1], True
        except InvalidArgument:
            return dt.timezone.utc, False


def parse_moment(text: str, zone: dt.tzinfo) -> int:
    found = _MOMENT.match(text)
    if found is None:
        raise InvalidArgument("community.bad_moment", value=text.strip()[:40])
    day, month, year = int(found.group("day")), int(found.group("month")), int(found.group("year"))
    hour, minute = int(found.group("hour")), int(found.group("minute"))
    try:
        local = dt.datetime(year, month, day, hour, minute, tzinfo=zone, fold=0)
    except ValueError as error:
        raise InvalidArgument("community.impossible_moment", value=text.strip()[:40]) from error
    instant = local.astimezone(dt.timezone.utc)
    back = instant.astimezone(zone)
    if (back.year, back.month, back.day, back.hour, back.minute) != (year, month, day, hour, minute):
        raise InvalidArgument("community.skipped_moment", value=text.strip()[:40])
    return int(instant.timestamp())


def local_text(seconds: int, zone: dt.tzinfo) -> str:
    moment = dt.datetime.fromtimestamp(seconds, dt.timezone.utc).astimezone(zone)
    return moment.strftime("%d/%m/%Y %H:%M")


def local_now(seconds: float, zone: dt.tzinfo) -> dt.datetime:
    return dt.datetime.fromtimestamp(seconds, dt.timezone.utc).astimezone(zone)


def next_midnight(seconds: float, zone: dt.tzinfo) -> int:
    today = local_now(seconds, zone).date()
    following = today + dt.timedelta(days=1)
    midnight = dt.datetime(following.year, following.month, following.day, tzinfo=zone)
    return int(midnight.astimezone(dt.timezone.utc).timestamp())


def weighted_draw(entries: Sequence[tuple[str, int]], count: int, rng: random.Random, excluded: frozenset[str] = frozenset()) -> list[str]:
    pool = sorted(((user, max(1, weight)) for user, weight in entries if user not in excluded), key=lambda pair: int(pair[0]) if pair[0].isdigit() else 0)
    winners: list[str] = []
    while pool and len(winners) < count:
        total = sum(weight for _, weight in pool)
        target = rng.random() * total
        cursor = 0.0
        index = len(pool) - 1
        for position, (_, weight) in enumerate(pool):
            cursor += weight
            if target < cursor:
                index = position
                break
        winners.append(pool.pop(index)[0])
    return winners


def ticket_shares(entries: Sequence[tuple[str, int]]) -> list[tuple[str, int, float]]:
    total = sum(max(1, weight) for _, weight in entries)
    if total == 0:
        return []
    ranked = sorted(entries, key=lambda pair: (-pair[1], pair[0]))
    return [(user, weight, max(1, weight) / total) for user, weight in ranked]


def entry_weight(role_ids: Sequence[str], bonuses: Sequence[tuple[str, int]]) -> int:
    held = set(role_ids)
    return max([weight for role_id, weight in bonuses if role_id in held] or [1])


def is_leap(year: int) -> bool:
    return calendar.isleap(year)


@dataclass(frozen=True)
class Birthday:
    day: int
    month: int
    year: int | None = None

    def celebrated(self, year: int) -> dt.date:
        if self.month == 2 and self.day == 29 and not is_leap(year):
            return dt.date(year, 2, 28)
        return dt.date(year, self.month, self.day)

    def age_on(self, day: dt.date) -> int | None:
        if self.year is None:
            return None
        reached = self.celebrated(day.year) <= day
        return day.year - self.year - (0 if reached else 1)

    def next_after(self, day: dt.date) -> dt.date:
        this_year = self.celebrated(day.year)
        return this_year if this_year >= day else self.celebrated(day.year + 1)

    def text(self) -> str:
        base = f"{self.day:02d}/{self.month:02d}"
        return base if self.year is None else f"{base}/{self.year}"


def parse_birthday(text: str, today: dt.date) -> Birthday:
    found = _BIRTHDAY.match(text)
    if found is None:
        raise InvalidArgument("birthdays.bad_date", value=text.strip()[:20])
    day, month = int(found.group("day")), int(found.group("month"))
    raw_year = found.group("year")
    year = None if raw_year is None else int(raw_year)
    if not 1 <= month <= 12:
        raise InvalidArgument("birthdays.impossible_date", value=text.strip()[:20])
    longest = 29 if month == 2 else calendar.monthrange(2001, month)[1]
    if not 1 <= day <= longest:
        raise InvalidArgument("birthdays.impossible_date", value=text.strip()[:20])
    if year is not None:
        if year < YEAR_MIN or year > today.year:
            raise InvalidArgument("birthdays.bad_year", minimum=YEAR_MIN, maximum=today.year)
        if month == 2 and day == 29 and not is_leap(year):
            raise InvalidArgument("birthdays.impossible_date", value=text.strip()[:20])
        if dt.date(year, month, day) > today:
            raise InvalidArgument("birthdays.bad_year", minimum=YEAR_MIN, maximum=today.year)
    return Birthday(day, month, year)


def game_name(activities: Sequence[tuple[str, str]]) -> str | None:
    for kind, name in activities:
        cleaned = " ".join(name.split())
        if kind != "playing" or not cleaned:
            continue
        if cleaned.casefold() in NON_GAMES:
            continue
        return cleaned
    return None


def _printable(text: str) -> str:
    kept = "".join(char for char in text if unicodedata.category(char)[0] != "C")
    return _SPACES.sub(" ", kept).strip()


def channel_name(template: str, user: str, activities: Sequence[tuple[str, str]] = (), limit: int = CHANNEL_NAME_MAX) -> str:
    game = game_name(activities) or GAME_FALLBACK
    filled = template.replace("{user}", _printable(user) or "membre").replace("{game}", _printable(game))
    cleaned = _printable(filled) or GAME_FALLBACK
    if len(cleaned) <= limit:
        return cleaned
    return cleaned[: limit - 1].rstrip() + chr(0x2026)


def check_template(template: str) -> str:
    cleaned = _printable(template)
    if not 1 <= len(cleaned) <= TEMPLATE_MAX:
        raise InvalidArgument("tempvoice.bad_template", maximum=TEMPLATE_MAX)
    leftovers = re.findall(r"\{[^{}]*\}", cleaned.replace("{user}", "").replace("{game}", ""))
    if leftovers:
        raise InvalidArgument("tempvoice.unknown_variable", variable=leftovers[0][:20])
    return cleaned


def merge_overwrite(allow: int, deny: int, *, grant: int = 0, refuse: int = 0, lift: int = 0, drop: int = 0) -> tuple[int, int]:
    allow = (allow | grant) & ~refuse & ~drop
    deny = (deny | refuse) & ~grant & ~lift
    return allow, deny


class Refresher:
    def __init__(self, clock: Callable[[], float], gap: float, batch: int) -> None:
        self._clock = clock
        self._gap = gap
        self._batch = batch
        self._dirty: set[int] = set()
        self._last: dict[int, float] = {}

    def mark(self, key: int) -> None:
        self._dirty.add(key)

    def pending(self, key: int) -> bool:
        return key in self._dirty

    def ready(self) -> list[int]:
        now = self._clock()
        due = sorted(key for key in self._dirty if self._last.get(key, float("-inf")) + self._gap <= now)
        return due[: self._batch]

    def done(self, key: int) -> None:
        self._dirty.discard(key)
        self._last[key] = self._clock()

    def forget(self, key: int) -> None:
        self._dirty.discard(key)
        self._last.pop(key, None)
