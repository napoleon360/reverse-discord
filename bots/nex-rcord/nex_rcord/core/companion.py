from __future__ import annotations

import datetime as dt
import functools
import random
import re
import zoneinfo
from collections import Counter
from collections.abc import Iterable, Mapping
from dataclasses import dataclass, field
from typing import Final, Literal, cast

from .community import DEFAULT_ZONE, ZoneBook, fixed_offset
from .errors import InvalidArgument
from .parsers import fold_words, parse_dur

SLOT_SECONDS: Final = 900
TIMER_MIN: Final = 5
TIMER_MAX: Final = 86_400
TIMERS_MAX: Final = 5
TIMER_LABEL_MAX: Final = 80
REMIND_MIN: Final = 60
REMIND_MAX: Final = 365 * 86_400
REMINDERS_MAX: Final = 25
REMINDER_TEXT_MAX: Final = 500
AFK_REASON_MAX: Final = 120
AFK_MIN: Final = 60
AFK_MAX: Final = 7 * 86_400
TEAMS_MIN: Final = 2
TEAMS_MAX: Final = 10
TEAM_NAMES_MAX: Final = 50
DICE_MAX_COUNT: Final = 20
DICE_MIN_FACES: Final = 2
DICE_MAX_FACES: Final = 1000
DICE_MAX_MODIFIER: Final = 1000
DICE_MAX_TERMS: Final = 8
DICE_MAX_TOTAL: Final = 60
COINS_MAX: Final = 100
ZONE_NAME_MAX: Final = 64
ZONE_CHOICES: Final = 25
ZONE_FAVOURITES: Final[tuple[str, ...]] = (
    "Europe/Paris",
    "Europe/Brussels",
    "Europe/Zurich",
    "America/Montreal",
    "Europe/London",
    "Europe/Lisbon",
    "Europe/Berlin",
    "Europe/Madrid",
    "Europe/Rome",
    "Africa/Casablanca",
    "Africa/Algiers",
    "Africa/Tunis",
    "Africa/Dakar",
    "Africa/Abidjan",
    "Indian/Reunion",
    "America/Martinique",
    "America/Guadeloupe",
    "America/New_York",
    "America/Chicago",
    "America/Los_Angeles",
    "America/Sao_Paulo",
    "Asia/Dubai",
    "Asia/Kolkata",
    "Asia/Tokyo",
    "Australia/Sydney",
)
_ZONE_NOISE: Final = ("Etc/", "SystemV/", "posix/", "right/")
_CLOCK_DURATION = re.compile(r"^(?:(\d{1,2}):)?(\d{1,3}):(\d{1,3})$")
_RELATIVE = re.compile(r"^(?:dans|in)\s+(.+)$")
_DAY_WORDS: Final[dict[str, int]] = {"aujourd'hui": 0, "aujourdhui": 0, "today": 0, "demain": 1, "tomorrow": 1, "apres-demain": 2, "apres demain": 2}
_CLOCK = re.compile(r"^(\d{1,2})\s*(?:(?:h|:)\s*(\d{2})?)?\s*(am|pm)?$")
_DATE = re.compile(r"^(\d{1,2})/(\d{1,2})(?:/(\d{4}))?\s+(.+)$")
_DICE_TERM = re.compile(r"([+-])?(?:(\d{1,3})?d(\d{1,5}|%)(?:(kh|kl|k)(\d{1,3}))?|(\d{1,5}))")
_ADVANTAGE = re.compile(r"\s*\b(avantage|adv|advantage)$")
_DISADVANTAGE = re.compile(r"\s*\b(desavantage|dis|disadv|disadvantage)$")
_SIGNS = re.compile(r"\s*([+-])\s*")
_KEEP_GAP = re.compile(r"\s+(?=k[hl]?\s*\d)|(?<=k)\s+(?=\d)|(?<=k[hl])\s+(?=\d)|(?<=\d)\s+(?=d)|(?<=d)\s+(?=[\d%])")
_LINK = re.compile(r"https?://\S+", re.IGNORECASE)
RECAP_COUNTS: Final = (20, 50, 100)
RECAP_LINE_MAX: Final = 300
SPOILER_LINE: Final = "[Spoiler]"
RECAP_TRANSCRIPT_MAX: Final = 12_000
Keep = Literal["high", "low"]
Mode = Literal["normal", "advantage", "disadvantage"]


def preferred_zone(zones: ZoneBook, *names: str | None) -> tuple[str, dt.tzinfo]:
    for name in (*names, DEFAULT_ZONE):
        if not name:
            continue
        try:
            return zones.resolve(name)
        except InvalidArgument:
            continue
    return "UTC", dt.timezone.utc


def parse_timer(text: str) -> int:
    cleaned = text.strip().lower()
    clock = _CLOCK_DURATION.match(cleaned)
    if clock is not None:
        hours = int(clock.group(1) or 0)
        minutes = int(clock.group(2))
        seconds = int(clock.group(3))
        if seconds >= 60 or minutes >= 60 or len(clock.group(3)) != 2:
            raise InvalidArgument("companion.bad_clock_duration", value=cleaned[:20])
        total = hours * 3_600 + minutes * 60 + seconds
    else:
        found = parse_dur(cleaned)
        if found is None:
            raise InvalidArgument("errors.bad_duration", value=cleaned[:20])
        total = found
    if not TIMER_MIN <= total <= TIMER_MAX:
        raise InvalidArgument("companion.timer_range")
    return total


def parse_delay(text: str, low: int, high: int, key: str) -> int:
    cleaned = text.strip().lower()
    found = parse_dur(cleaned)
    if found is None:
        raise InvalidArgument("errors.bad_duration", value=cleaned[:20])
    if not low <= found <= high:
        raise InvalidArgument(key)
    return found


def _clock(text: str, raw: str) -> tuple[int, int]:
    found = _CLOCK.match(text)
    if found is None:
        raise InvalidArgument("companion.bad_moment", value=raw[:40])
    hour = int(found.group(1))
    minute = int(found.group(2) or 0)
    meridiem = found.group(3)
    if meridiem is not None:
        if not 1 <= hour <= 12:
            raise InvalidArgument("companion.bad_hour", value=raw[:40])
        hour = hour % 12 + (12 if meridiem == "pm" else 0)
    if hour > 23 or minute > 59:
        raise InvalidArgument("companion.bad_hour", value=raw[:40])
    return hour, minute


def parse_clock(text: str) -> tuple[int, int]:
    return _clock(fold_words(text), text)


def _instant(day: dt.date, hour: int, minute: int, zone: dt.tzinfo, raw: str) -> int:
    local = dt.datetime(day.year, day.month, day.day, hour, minute, tzinfo=zone)
    instant = local.astimezone(dt.timezone.utc)
    back = instant.astimezone(zone)
    if (back.hour, back.minute) != (hour, minute):
        raise InvalidArgument("community.skipped_moment", value=raw[:40])
    return int(instant.timestamp())


def parse_when(text: str, now: float, zone: dt.tzinfo) -> int:
    raw = " ".join(text.split())
    cleaned = fold_words(raw)
    if not cleaned:
        raise InvalidArgument("companion.bad_moment", value=raw[:40])
    relative = _RELATIVE.match(cleaned)
    if relative is not None:
        delay = parse_dur(relative.group(1))
        if delay is None:
            raise InvalidArgument("companion.bad_moment", value=raw[:40])
        return int(now) + delay
    today = dt.datetime.fromtimestamp(now, dt.timezone.utc).astimezone(zone).date()
    dated = _DATE.match(cleaned)
    if dated is not None:
        day_number, month = int(dated.group(1)), int(dated.group(2))
        year = int(dated.group(3)) if dated.group(3) else today.year
        hour, minute = _clock(dated.group(4), raw)
        try:
            day = dt.date(year, month, day_number)
        except ValueError as error:
            raise InvalidArgument("community.impossible_moment", value=raw[:40]) from error
        moment = _instant(day, hour, minute, zone, raw)
        if dated.group(3) is None and moment <= now:
            try:
                day = dt.date(year + 1, month, day_number)
            except ValueError as error:
                raise InvalidArgument("community.impossible_moment", value=raw[:40]) from error
            moment = _instant(day, hour, minute, zone, raw)
        return moment
    shift: int | None = None
    rest = cleaned
    for word, days in sorted(_DAY_WORDS.items(), key=lambda entry: -len(entry[0])):
        if cleaned.startswith(word + " "):
            shift = days
            rest = cleaned[len(word) + 1 :].strip()
            break
        if cleaned == word:
            raise InvalidArgument("companion.moment_needs_time", value=raw[:40])
    rest = rest.removeprefix("a ").removeprefix("at ").strip()
    hour, minute = _clock(rest, raw)
    moment = _instant(today + dt.timedelta(days=shift or 0), hour, minute, zone, raw)
    if shift is None and moment <= now:
        moment = _instant(today + dt.timedelta(days=1), hour, minute, zone, raw)
    return moment


def reminder_due(now: float, zone: dt.tzinfo, delay: str | None, moment: str | None) -> int:
    if (delay is None) == (moment is None):
        raise InvalidArgument("companion.remind_one_of")
    if delay is not None:
        return int(now) + parse_delay(delay, REMIND_MIN, REMIND_MAX, "companion.remind_range")
    assert moment is not None
    due = parse_when(moment, now, zone)
    if not REMIND_MIN <= due - int(now) <= REMIND_MAX:
        raise InvalidArgument("companion.remind_range")
    return due


@functools.lru_cache(maxsize=1)
def available_zones() -> frozenset[str]:
    try:
        return frozenset(name for name in zoneinfo.available_timezones() if "/" in name and not name.startswith(_ZONE_NOISE))
    except (OSError, ValueError):
        return frozenset()


def zone_key(name: str) -> str:
    return " ".join(fold_words(name.replace("_", " ").replace("-", " ").replace("/", " / ")).split())


def zone_choices(book: ZoneBook, names: frozenset[str], typed: str, now: float, limit: int = ZONE_CHOICES) -> list[tuple[str, str]]:
    needle = zone_key(" ".join(typed.split()))
    ranked: list[tuple[int, str]] = []
    for name in names:
        city = zone_key(name.rsplit("/", 1)[-1])
        whole = zone_key(name)
        if not needle:
            if name in ZONE_FAVOURITES:
                ranked.append((ZONE_FAVOURITES.index(name), name))
        elif city == needle or whole == needle:
            ranked.append((0, name))
        elif city.startswith(needle):
            ranked.append((1, name))
        elif needle in whole:
            ranked.append((2, name))
    found: list[tuple[str, str]] = []
    for _, name in sorted(ranked)[:limit]:
        try:
            _, zone = book.resolve(name)
        except InvalidArgument:
            continue
        local = dt.datetime.fromtimestamp(now, zone)
        found.append((f"{name.replace('_', ' ')} · {local:%H:%M}", name))
    return found


def find_zone(book: ZoneBook, names: frozenset[str], raw: str) -> tuple[str, dt.tzinfo]:
    cleaned = " ".join(raw.split())
    if not 1 <= len(cleaned) <= ZONE_NAME_MAX:
        raise InvalidArgument("community.zone_unknown", zone=cleaned[:ZONE_NAME_MAX])
    if fixed_offset(cleaned) is not None:
        return book.resolve(cleaned)
    wanted = zone_key(cleaned)
    matches = sorted(name for name in names if zone_key(name) == wanted)
    if not matches and "/" not in cleaned:
        matches = sorted(name for name in names if zone_key(name.rsplit("/", 1)[-1]) == wanted)
    if not matches:
        if not book.database:
            raise InvalidArgument("community.zone_no_database", zone=cleaned)
        raise InvalidArgument("community.zone_unknown", zone=cleaned)
    return book.resolve(matches[0])


def slot_of(seconds: float) -> int:
    return int(seconds) // SLOT_SECONDS


def split_seconds(start: float, end: float) -> list[tuple[int, int]]:
    first, last = int(start), int(end)
    parts: list[tuple[int, int]] = []
    cursor = first
    while cursor < last:
        slot = cursor // SLOT_SECONDS
        boundary = min(last, (slot + 1) * SLOT_SECONDS)
        parts.append((slot, boundary - cursor))
        cursor = boundary
    return parts


def local_moment(slot: int, zone: dt.tzinfo) -> dt.datetime:
    return dt.datetime.fromtimestamp(slot * SLOT_SECONDS, dt.timezone.utc).astimezone(zone)


def day_start(day: dt.date, zone: dt.tzinfo) -> int:
    return int(dt.datetime(day.year, day.month, day.day, tzinfo=zone).astimezone(dt.timezone.utc).timestamp())


@dataclass
class DiceTerm:
    sign: int
    count: int
    faces: int
    keep: Keep | None
    keep_count: int
    rolls: list[int]
    kept: list[bool] = field(default_factory=lambda: [])
    subtotal: int = 0


@dataclass
class FormulaRoll:
    spec: str
    mode: Mode
    terms: list[DiceTerm]
    modifier: int
    total: int


def _roll(count: int, faces: int, rng: random.Random) -> list[int]:
    if not 1 <= count <= DICE_MAX_COUNT:
        raise InvalidArgument("companion.dice_count", high=DICE_MAX_COUNT)
    if not DICE_MIN_FACES <= faces <= DICE_MAX_FACES:
        raise InvalidArgument("companion.dice_faces", low=DICE_MIN_FACES, high=DICE_MAX_FACES)
    return [rng.randint(1, faces) for _ in range(count)]


def roll_formula(spec: str, rng: random.Random) -> FormulaRoll:
    text = fold_words(spec)
    mode: Mode = "normal"
    disadvantage = _DISADVANTAGE.search(text)
    advantage = _ADVANTAGE.search(text)
    if disadvantage is not None:
        mode = "disadvantage"
        text = text[: disadvantage.start()]
    elif advantage is not None:
        mode = "advantage"
        text = text[: advantage.start()]
    text = _KEEP_GAP.sub("", _SIGNS.sub(r"\1", text.strip()))
    if not text:
        text = "1d6" if mode == "normal" else "1d20"
    if text.startswith("-") or " " in text:
        raise InvalidArgument("companion.dice_usage")
    terms: list[DiceTerm] = []
    modifier = 0
    index = 0
    dice = 0
    while index < len(text):
        found = _DICE_TERM.match(text, index)
        if found is None or not found.group(0) or (index > 0 and found.group(1) is None):
            raise InvalidArgument("companion.dice_usage")
        index = found.end()
        sign = -1 if found.group(1) == "-" else 1
        if found.group(6) is not None:
            modifier += sign * int(found.group(6))
            continue
        count = 1 if found.group(2) is None else int(found.group(2))
        faces = 100 if found.group(3) == "%" else int(found.group(3))
        rolls = _roll(count, faces, rng)
        keep: Keep | None = None if found.group(4) is None else ("low" if found.group(4) == "kl" else "high")
        keep_count = count if found.group(5) is None else int(found.group(5))
        if keep is not None and not 1 <= keep_count <= count:
            raise InvalidArgument("companion.dice_keep", count=count)
        terms.append(DiceTerm(sign, count, faces, keep, keep_count, rolls))
        dice += count
        if len(terms) > DICE_MAX_TERMS:
            raise InvalidArgument("companion.dice_terms", high=DICE_MAX_TERMS)
    if not terms:
        raise InvalidArgument("companion.dice_usage")
    if abs(modifier) > DICE_MAX_MODIFIER:
        raise InvalidArgument("companion.dice_modifier", high=DICE_MAX_MODIFIER)
    if mode != "normal":
        first = terms[0]
        if len(terms) != 1 or first.count != 1 or first.keep is not None:
            raise InvalidArgument("companion.dice_advantage")
        first.rolls.extend(_roll(1, first.faces, rng))
        first.count = 2
        first.keep = "high" if mode == "advantage" else "low"
        first.keep_count = 1
        dice += 1
    if dice > DICE_MAX_TOTAL:
        raise InvalidArgument("companion.dice_total", high=DICE_MAX_TOTAL)
    for term in terms:
        term.kept = [True] * len(term.rolls)
        if term.keep is not None:
            order = sorted(range(len(term.rolls)), key=lambda position: (-term.rolls[position] if term.keep == "high" else term.rolls[position], position))
            chosen = set(order[: term.keep_count])
            term.kept = [position in chosen for position in range(len(term.rolls))]
        term.subtotal = term.sign * sum(value for value, kept in zip(term.rolls, term.kept, strict=True) if kept)
    total = sum(term.subtotal for term in terms) + modifier
    shown: list[str] = []
    for position, term in enumerate(terms):
        keep_text = "" if term.keep is None or mode != "normal" else f"{'kh' if term.keep == 'high' else 'kl'}{term.keep_count}"
        sign_text = ("-" if term.sign < 0 else "") if position == 0 else ("-" if term.sign < 0 else "+")
        shown.append(f"{sign_text}{1 if mode != 'normal' else term.count}d{term.faces}{keep_text}")
    modifier_text = "" if modifier == 0 else f"{modifier:+d}"
    return FormulaRoll("".join(shown) + modifier_text, mode, terms, modifier, total)


def split_teams(names: list[str], count: int, rng: random.Random) -> list[list[str]]:
    if not TEAMS_MIN <= count <= TEAMS_MAX:
        raise InvalidArgument("companion.teams_count", low=TEAMS_MIN, high=TEAMS_MAX)
    unique = list(dict.fromkeys(name for name in names if name))
    if len(unique) < count:
        raise InvalidArgument("companion.teams_too_few", count=count)
    if len(unique) > TEAM_NAMES_MAX:
        raise InvalidArgument("companion.teams_too_many", high=TEAM_NAMES_MAX)
    shuffled = list(unique)
    rng.shuffle(shuffled)
    teams: list[list[str]] = [[] for _ in range(count)]
    for position, name in enumerate(shuffled):
        teams[position % count].append(name)
    return teams


def per_day(slots: Iterable[tuple[int, int]], zone: dt.tzinfo) -> dict[dt.date, int]:
    days: dict[dt.date, int] = {}
    for slot, amount in slots:
        day = local_moment(slot, zone).date()
        days[day] = days.get(day, 0) + amount
    return days


def busiest_hour(slots: Iterable[tuple[int, int]], zone: dt.tzinfo) -> tuple[int, int] | None:
    hours: Counter[int] = Counter()
    for slot, amount in slots:
        hours[local_moment(slot, zone).hour] += amount
    if not hours:
        return None
    hour, amount = min(hours.items(), key=lambda entry: (-entry[1], entry[0]))
    return hour, amount


def hour_range(hour: int) -> str:
    return f"{hour:02d}:00–{(hour + 1) % 24:02d}:00"


@dataclass
class Digest:
    messages: int = 0
    authors: Counter[str] = field(default_factory=lambda: Counter[str]())
    attachments: int = 0
    embeds: int = 0
    links: int = 0
    questions: int = 0
    pinned: int = 0
    reactions: Counter[str] = field(default_factory=lambda: Counter[str]())
    first: str | None = None
    last: str | None = None


def _items(value: object) -> list[object]:
    return cast("list[object]", value) if isinstance(value, list) else []


def _fields(value: object) -> Mapping[str, object]:
    return cast("Mapping[str, object]", value) if isinstance(value, dict) else {}


def summarize(messages: Iterable[Mapping[str, object]]) -> Digest:
    digest = Digest()
    for message in messages:
        digest.messages += 1
        author = message.get("author_id")
        if isinstance(author, str):
            digest.authors[author] += 1
        content = message.get("content")
        text = content if isinstance(content, str) else ""
        digest.attachments += len(_items(message.get("attachments")))
        digest.embeds += len(_items(_fields(message.get("app")).get("embeds")))
        digest.links += len(_LINK.findall(text))
        if text.rstrip().endswith("?"):
            digest.questions += 1
        if message.get("pinned") is True:
            digest.pinned += 1
        for reaction in _items(message.get("reactions")):
            entry = _fields(reaction)
            emoji, count = entry.get("emoji"), entry.get("count")
            if isinstance(emoji, str) and isinstance(count, int):
                digest.reactions[emoji] += count
        identifier = message.get("id")
        if isinstance(identifier, str):
            if digest.first is None or int(identifier) < int(digest.first):
                digest.first = identifier
            if digest.last is None or int(identifier) > int(digest.last):
                digest.last = identifier
    return digest


def transcript(messages: Iterable[Mapping[str, object]], names: Mapping[str, str]) -> str:
    ordered = sorted(messages, key=lambda message: int(str(message.get("id") or 0)))
    written: list[str] = []
    for message in ordered:
        content = message.get("content")
        text = SPOILER_LINE if message.get("spoiler") is True else " ".join(content.split()) if isinstance(content, str) else ""
        extras = len(_items(message.get("attachments"))) + len(_items(_fields(message.get("app")).get("embeds")))
        if not text and not extras:
            continue
        author = str(message.get("author_id") or "")
        if extras:
            text = f"{text} [+{extras}]".strip()
        written.append(f"{names.get(author, author)} : {text[:RECAP_LINE_MAX]}")
    joined = "\n".join(written)
    return joined[-RECAP_TRANSCRIPT_MAX:]
