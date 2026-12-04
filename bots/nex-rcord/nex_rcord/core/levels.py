from __future__ import annotations

import hashlib
import math
import re
import time
import unicodedata
from bisect import bisect_right
from collections import OrderedDict
from collections.abc import Callable, Iterable, Mapping, Sequence
from dataclasses import dataclass
from datetime import datetime, timezone
from functools import lru_cache
from typing import Literal

from .errors import InvalidArgument
from .i18n import fill
from .png_engine.codec import RgbaImage
from .welcome import clip, unknown_variables

LEVEL_MAX = 1_000
XP_MAX = 1_000_000_000_000
BASE_MIN = 10
BASE_MAX = 100_000
FACTOR_MIN = 100
FACTOR_MAX = 200
PERCENT_MIN = 10
PERCENT_MAX = 500
MULTIPLIERS_MAX = 25
FORMULAS: tuple[str, ...] = ("linear", "exponential")
ANNOUNCE_MODES: tuple[str, ...] = ("off", "current", "channel", "dm")
ANNOUNCE_STYLES: tuple[str, ...] = ("text", "embed")
REWARD_MODES: tuple[str, ...] = ("stack", "replace")
BOARD_KINDS: tuple[str, ...] = ("xp", "vocal", "messages")
BOARD_PERIODS: tuple[str, ...] = ("semaine", "mois", "total")
ANNOUNCE_VARIABLES: tuple[str, ...] = ("user", "username", "level", "old_level", "server", "xp", "next")
ANNOUNCE_MAX = 1_000
FARM_LETTERS_MIN = 3
BAR_CELLS = 12
BAR_FULL = chr(0x25B0)
BAR_EMPTY = chr(0x25B1)
MultiplierKind = Literal["role", "channel", "booster", "any"]
_ENTRY = re.compile(
    r"(?:<@&(?P<role>\d{1,20})>|<#(?P<channel>\d{1,20})>|(?P<booster>booster)|(?P<raw>\d{1,20}))\s*[:=]\s*[x×]?\s*(?P<value>\d{1,4}(?:[.,]\d{1,3})?)\s*[x×]?",
    re.IGNORECASE,
)
_SEPARATORS = re.compile(r"^[\s,;]*$")
_SPACES = re.compile(r"\s+")


@dataclass(frozen=True)
class Curve:
    formula: str = "linear"
    base: int = 300
    factor_pct: int = 110

    def step(self, level: int) -> int:
        if self.formula == "exponential":
            exponent = level * math.log(self.factor_pct / 100) + math.log(self.base)
            if exponent >= math.log(XP_MAX):
                return XP_MAX
            return max(1, int(math.exp(exponent) + 0.5))
        return (level + 1) * self.base


@dataclass(frozen=True)
class Progress:
    level: int
    total: int
    into: int
    needed: int
    top: bool

    @property
    def ratio(self) -> float:
        if self.top or self.needed <= 0:
            return 1.0
        return min(1.0, max(0.0, self.into / self.needed))


def check_curve(formula: str, base: int, factor_pct: int) -> Curve:
    if formula not in FORMULAS:
        raise InvalidArgument("levels.formula_unknown", value=formula)
    if not BASE_MIN <= base <= BASE_MAX:
        raise InvalidArgument("levels.base_range", minimum=BASE_MIN, maximum=BASE_MAX)
    if not FACTOR_MIN <= factor_pct <= FACTOR_MAX:
        raise InvalidArgument("levels.factor_range", minimum=decimal(FACTOR_MIN), maximum=decimal(FACTOR_MAX))
    return Curve(formula, base, factor_pct)


@lru_cache(maxsize=64)
def starts(curve: Curve) -> tuple[int, ...]:
    found = [0]
    while len(found) <= LEVEL_MAX:
        following = found[-1] + curve.step(len(found) - 1)
        if following > XP_MAX:
            break
        found.append(following)
    return tuple(found)


def top_level(curve: Curve) -> int:
    return len(starts(curve)) - 1


def level_for(curve: Curve, total: int) -> int:
    return max(0, bisect_right(starts(curve), max(0, total)) - 1)


def total_for(curve: Curve, level: int) -> int:
    table = starts(curve)
    if not 0 <= level < len(table):
        raise InvalidArgument("levels.level_range", maximum=len(table) - 1)
    return table[level]


def progress(curve: Curve, total: int) -> Progress:
    table = starts(curve)
    level = level_for(curve, total)
    if level >= len(table) - 1:
        return Progress(level, total, 0, 0, True)
    return Progress(level, total, total - table[level], table[level + 1] - table[level], False)


def curve_table(curve: Curve, levels: Sequence[int]) -> list[tuple[int, int, int]]:
    table = starts(curve)
    return [(level, table[level], curve.step(level)) for level in levels if 0 <= level < len(table)]


def clamp_xp(value: int) -> int:
    return min(XP_MAX, max(0, value))


def decimal(percent: int) -> str:
    whole, part = divmod(percent, 100)
    return f"{whole}.{part:02d}".rstrip("0").rstrip(".") if part else str(whole)


def week_key(timestamp: float) -> int:
    calendar = datetime.fromtimestamp(timestamp, timezone.utc).isocalendar()
    return calendar.year * 100 + calendar.week


def month_key(timestamp: float) -> int:
    moment = datetime.fromtimestamp(timestamp, timezone.utc)
    return moment.year * 100 + moment.month


@dataclass(frozen=True)
class MultiplierEntry:
    kind: MultiplierKind
    target_id: str
    percent: int


def parse_percent(raw: str) -> int:
    text = raw.strip().replace(",", ".")
    try:
        value = float(text)
    except ValueError as error:
        raise InvalidArgument("levels.multiplier_syntax", entry=raw) from error
    percent = int(value * 100 + 0.5)
    if not PERCENT_MIN <= percent <= PERCENT_MAX:
        raise InvalidArgument("levels.multiplier_range", value=raw.strip(), minimum=decimal(PERCENT_MIN), maximum=decimal(PERCENT_MAX))
    return percent


def parse_multipliers(text: str) -> list[MultiplierEntry]:
    cleaned = text.strip()
    if not cleaned:
        raise InvalidArgument("levels.multiplier_empty")
    entries: dict[tuple[str, str], MultiplierEntry] = {}
    cursor = 0
    for match in _ENTRY.finditer(cleaned):
        gap = cleaned[cursor : match.start()]
        if not _SEPARATORS.match(gap):
            raise InvalidArgument("levels.multiplier_syntax", entry=gap.strip(" ,;")[:60])
        cursor = match.end()
        percent = parse_percent(match.group("value"))
        if match.group("role"):
            entry = MultiplierEntry("role", match.group("role"), percent)
        elif match.group("channel"):
            entry = MultiplierEntry("channel", match.group("channel"), percent)
        elif match.group("booster"):
            entry = MultiplierEntry("booster", "booster", percent)
        else:
            entry = MultiplierEntry("any", match.group("raw"), percent)
        entries[(entry.kind, entry.target_id)] = entry
    rest = cleaned[cursor:]
    if not _SEPARATORS.match(rest):
        raise InvalidArgument("levels.multiplier_syntax", entry=rest.strip(" ,;")[:60])
    if not entries:
        raise InvalidArgument("levels.multiplier_syntax", entry=cleaned[:60])
    if len(entries) > MULTIPLIERS_MAX:
        raise InvalidArgument("levels.multiplier_count", maximum=MULTIPLIERS_MAX)
    return list(entries.values())


def combined_percent(
    role_ids: Iterable[str],
    channel_ids: Sequence[str],
    roles: Mapping[str, int],
    channels: Mapping[str, int],
    booster_role_id: str | None = None,
    booster_percent: int | None = None,
) -> int:
    held = set(role_ids)
    bonuses = [percent for role_id, percent in roles.items() if role_id in held]
    if booster_role_id is not None and booster_percent is not None and booster_role_id in held:
        bonuses.append(booster_percent)
    role_part = max(bonuses) if bonuses else 100
    channel_part = next((channels[channel_id] for channel_id in channel_ids if channel_id in channels), 100)
    return role_part * channel_part // 100


def scaled(amount: int, percent: int) -> int:
    return clamp_xp(amount * percent // 100)


def excluded(role_ids: Iterable[str], channel_ids: Sequence[str], roles: frozenset[str], channels: frozenset[str]) -> bool:
    return any(channel_id in channels for channel_id in channel_ids) or any(role_id in roles for role_id in role_ids)


@dataclass(frozen=True)
class Reward:
    level: int
    role_id: str


def wanted_roles(level: int, rewards: Sequence[Reward], mode: str) -> set[str]:
    reached = [reward for reward in rewards if reward.level <= level]
    if not reached:
        return set()
    if mode == "replace":
        return {max(reached, key=lambda reward: reward.level).role_id}
    return {reward.role_id for reward in reached}


@dataclass(frozen=True)
class RoleDiff:
    add: tuple[str, ...]
    remove: tuple[str, ...]

    @property
    def empty(self) -> bool:
        return not self.add and not self.remove


def reward_diff(level: int, held: Iterable[str], rewards: Sequence[Reward], mode: str, skipped: frozenset[str] = frozenset()) -> RoleDiff:
    owned = set(held)
    wanted = wanted_roles(level, rewards, mode)
    managed = {reward.role_id for reward in rewards}
    add = sorted(role for role in wanted - owned if role not in skipped)
    remove = sorted(role for role in (managed & owned) - wanted if role not in skipped)
    return RoleDiff(tuple(add), tuple(remove))


def normalized_text(content: str) -> str:
    decomposed = unicodedata.normalize("NFKC", content).casefold()
    return _SPACES.sub(" ", decomposed).strip()


def farm_digest(content: str) -> str:
    return hashlib.blake2b(normalized_text(content).encode("utf-8"), digest_size=12).hexdigest()


def too_short(content: str) -> bool:
    return sum(1 for char in content if char.isalnum()) < FARM_LETTERS_MIN


def progress_bar(ratio: float, cells: int = BAR_CELLS) -> str:
    filled = min(cells, max(0, int(ratio * cells + 1e-9)))
    return BAR_FULL * filled + BAR_EMPTY * (cells - filled)


def check_announcement(template: str) -> str:
    cleaned = template.strip()
    if not cleaned:
        raise InvalidArgument("levels.announce_empty")
    if len(cleaned) > ANNOUNCE_MAX:
        raise InvalidArgument("levels.announce_long", maximum=ANNOUNCE_MAX)
    unknown = unknown_variables(cleaned, ANNOUNCE_VARIABLES)
    if unknown:
        raise InvalidArgument("levels.announce_variables", names=", ".join("{" + name + "}" for name in unknown), allowed=", ".join("{" + name + "}" for name in ANNOUNCE_VARIABLES))
    return cleaned


def announcement(template: str, *, user: str, username: str, level: int, old_level: int, server: str, xp: str, next_xp: str, limit: int) -> str:
    values: dict[str, object] = {"user": user, "username": username, "level": level, "old_level": old_level, "server": server, "xp": xp, "next": next_xp}
    return clip(fill(template, values), limit)


def group_number(value: int, locale: str) -> str:
    text = f"{value:,}"
    return text.replace(",", chr(0x202F)) if locale == "fr" else text


def duration_text(seconds: int, hour: str, minute: str) -> str:
    minutes = max(0, seconds) // 60
    hours, rest = divmod(minutes, 60)
    if hours:
        return f"{hours} {hour} {rest:02d} {minute}"
    return f"{rest} {minute}"


class ImageCache:
    def __init__(self, capacity: int = 64, ttl: float = 600.0, clock: Callable[[], float] = time.monotonic) -> None:
        if capacity <= 0 or ttl <= 0:
            raise ValueError("an image cache needs a positive capacity and lifetime")
        self.capacity = capacity
        self.ttl = ttl
        self._clock = clock
        self._entries: OrderedDict[str, tuple[float, RgbaImage | None]] = OrderedDict()

    def __len__(self) -> int:
        return len(self._entries)

    def __contains__(self, key: object) -> bool:
        return isinstance(key, str) and self._fresh(key)

    def _fresh(self, key: str) -> bool:
        found = self._entries.get(key)
        if found is None:
            return False
        if self._clock() >= found[0]:
            del self._entries[key]
            return False
        return True

    def get(self, key: str) -> RgbaImage | None:
        if not self._fresh(key):
            return None
        self._entries.move_to_end(key)
        return self._entries[key][1]

    def put(self, key: str, image: RgbaImage | None) -> None:
        self._entries[key] = (self._clock() + self.ttl, image)
        self._entries.move_to_end(key)
        while len(self._entries) > self.capacity:
            self._entries.popitem(last=False)

    def drop(self, prefix: str) -> int:
        doomed = [key for key in self._entries if key.startswith(prefix)]
        for key in doomed:
            del self._entries[key]
        return len(doomed)
