from __future__ import annotations

import random
import re
from dataclasses import dataclass
from typing import Final

from .errors import InvalidArgument
from .events import snowflake_ms
from .levels import group_number
from .migrations import ECONOMY_JOBS

AMOUNT_MAX: Final = 10**12
DAY: Final = 86_400
STREAK_WINDOW: Final = 2 * DAY
STREAK_BONUS_DAYS: Final = 7
WORKS_PER_LEVEL: Final = 10
JOB_LEVEL_MAX: Final = 10
LEVEL_BONUS_PCT: Final = 5
ROB_MIN_WALLET: Final = 100
ROB_MIN_PCT: Final = 5
DELAY_MIN: Final = 30
DELAY_MAX: Final = 7 * DAY
ALL_WORDS: Final = frozenset({"tout", "tous", "all", "max"})
HALF_WORDS: Final = frozenset({"moitie", "moitié", "half"})
AMOUNT_TEXT = re.compile(r"^(\d{1,13})(?:[.,](\d{1,3}))?([km]?)$")
SPACES = re.compile(r"[\s_]+")


@dataclass(frozen=True)
class Job:
    key: str
    emoji: str
    low: int
    high: int


JOBS: Final[tuple[Job, ...]] = (
    Job("serveur", "\U0001F37D️", 80, 140),
    Job("livreur", "\U0001F6F5", 90, 150),
    Job("boulanger", "\U0001F956", 100, 160),
    Job("artiste", "\U0001F3A8", 60, 220),
    Job("mecanicien", "\U0001F527", 110, 170),
    Job("infirmier", "\U0001FA7A", 120, 180),
    Job("pompier", "\U0001F692", 130, 190),
    Job("developpeur", "\U0001F4BB", 140, 220),
)
JOB_BY_KEY: Final[dict[str, Job]] = {job.key: job for job in JOBS}
WORK_EVENTS: Final[tuple[tuple[str, int], ...]] = (("normal", 70), ("tip", 10), ("bonus", 5), ("double", 3), ("bad_day", 7), ("fine", 5))


def known_job(key: str) -> Job:
    found = JOB_BY_KEY.get(key)
    if found is None or key not in ECONOMY_JOBS:
        raise InvalidArgument("economy.job_unknown", job=key[:30])
    return found


def job_level(count: int) -> int:
    return min(JOB_LEVEL_MAX, 1 + max(0, count) // WORKS_PER_LEVEL)


def level_pct(level: int) -> int:
    return 100 + LEVEL_BONUS_PCT * (min(JOB_LEVEL_MAX, max(1, level)) - 1)


def works_to_next(count: int) -> int | None:
    if job_level(count) >= JOB_LEVEL_MAX:
        return None
    return WORKS_PER_LEVEL - max(0, count) % WORKS_PER_LEVEL


def salary_range(job: Job, level: int, server_pct: int) -> tuple[int, int]:
    factor = level_pct(level) * server_pct
    return max(1, job.low * factor // 10_000), max(1, job.high * factor // 10_000)


def weighted(rng: random.Random, entries: tuple[tuple[str, int], ...]) -> str:
    total = sum(weight for _, weight in entries)
    pick = rng.randrange(total)
    for name, weight in entries:
        if pick < weight:
            return name
        pick -= weight
    return entries[-1][0]


def chance(rng: random.Random, percent: int) -> bool:
    return rng.randrange(100) < percent


@dataclass(frozen=True)
class WorkOutcome:
    job: str
    base: int
    event: str
    extra: int

    @property
    def total(self) -> int:
        return max(0, self.base + self.extra)


def work_outcome(job: Job, level: int, server_pct: int, rng: random.Random) -> WorkOutcome:
    raw = rng.randint(job.low, job.high)
    base = max(1, raw * level_pct(level) * server_pct // 10_000)
    event = weighted(rng, WORK_EVENTS)
    if event == "tip":
        extra = base * rng.randint(10, 30) // 100
    elif event == "bonus":
        extra = base // 2
    elif event == "double":
        extra = base
    elif event == "bad_day":
        extra = -(base // 2)
    elif event == "fine":
        extra = -(base * rng.randint(20, 40) // 100)
    else:
        extra = 0
    return WorkOutcome(job.key, base, event, extra)


def streak_after(last_at: int, streak: int, now: int) -> int:
    if last_at > 0 and 0 <= now - last_at <= STREAK_WINDOW:
        return streak + 1
    return 1


def daily_bonus(amount: int, streak: int, percent: int) -> int:
    days = min(STREAK_BONUS_DAYS, max(0, streak - 1))
    return amount * percent * days // 100


def fine_of(wallet: int, percent: int) -> int:
    return max(0, wallet) * percent // 100


def rob_take(wallet: int, max_pct: int, rng: random.Random) -> int:
    low = min(ROB_MIN_PCT, max_pct)
    percent = rng.randint(low, max_pct)
    return max(1, wallet * percent // 100)


def parse_amount(text: str, available: int) -> int:
    cleaned = SPACES.sub("", text.strip().lower()).replace(chr(0x202F), "").replace(chr(0xA0), "")
    if cleaned in ALL_WORDS:
        return max(0, available)
    if cleaned in HALF_WORDS:
        return max(0, available) // 2
    found = AMOUNT_TEXT.match(cleaned)
    if found is None:
        raise InvalidArgument("economy.amount_invalid", value=text.strip()[:30])
    whole, fraction, suffix = found.group(1), found.group(2) or "", found.group(3)
    factor = {"": 1, "k": 1_000, "m": 1_000_000}[suffix]
    if fraction and factor == 1:
        raise InvalidArgument("economy.amount_invalid", value=text.strip()[:30])
    value = int(whole) * factor + int(fraction.ljust(3, "0")) * factor // 1_000
    if value <= 0:
        raise InvalidArgument("economy.amount_positive")
    if value > AMOUNT_MAX:
        raise InvalidArgument("economy.amount_too_big", maximum=AMOUNT_MAX)
    return value


def money(amount: int, locale: str, currency: str) -> str:
    return f"{group_number(amount, locale)} {currency}"


def wait_text(seconds: float) -> str:
    left = max(1, int(seconds + 0.999))
    hours, rest = divmod(left, 3_600)
    minutes, secs = divmod(rest, 60)
    if hours:
        return f"{hours} h {minutes:02d} min"
    if minutes:
        return f"{minutes} min {secs:02d} s"
    return f"{secs} s"


def delay_text(seconds: int) -> str:
    hours, rest = divmod(max(0, seconds), 3_600)
    minutes, secs = divmod(rest, 60)
    parts = [f"{hours} h" if hours else "", f"{minutes} min" if minutes else "", f"{secs} s" if secs else ""]
    return " ".join(part for part in parts if part) or "0 s"


def account_age_days(user_id: str, now: float) -> float | None:
    created = snowflake_ms(user_id)
    if created is None:
        return None
    return max(0.0, now - created / 1000) / DAY


def capped(value: int) -> int:
    return max(0, min(AMOUNT_MAX, value))


def percent_of(amount: int, percent: int) -> int:
    return max(0, amount) * percent // 100
