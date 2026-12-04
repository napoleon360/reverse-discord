from __future__ import annotations

import random
import re
from dataclasses import dataclass
from typing import Final

from .errors import InvalidArgument
from .levels import group_number
from .migrations import MARKET_SYMBOLS

PRICE_SCALE: Final = 10_000
QUANTITY_SCALE: Final = 1_000_000
UNIT: Final = PRICE_SCALE * QUANTITY_SCALE
HISTORY_POINTS: Final = 48
TICK_SECONDS: Final = 1_800
HOLDING_MAX: Final = 10**18
PRICE_CEILING: Final = 100_000_000_000
EVENT_PCT: Final = 12
EVENTS: Final[tuple[str, ...]] = ("crash", "surge", "calm")
QUANTITY_TEXT = re.compile(r"^(\d{1,12})(?:[.,](\d{1,6}))?$")
ALL_WORDS: Final = frozenset({"tout", "tous", "all", "max"})


@dataclass(frozen=True)
class Asset:
    symbol: str
    emoji: str
    base: int
    volatility: int


ASSETS: Final[tuple[Asset, ...]] = (
    Asset("BTC", "₿", 500_000_000, 35),
    Asset("ETH", "\U0001F537", 30_000_000, 40),
    Asset("DOGE", "\U0001F415", 1_500, 70),
    Asset("SOL", "\U0001F31E", 1_500_000, 50),
    Asset("XRP", "\U0001F4A7", 6_000, 45),
    Asset("ADA", "\U0001F535", 4_500, 50),
    Asset("NEX", "✨", 1_000_000, 60),
    Asset("GOLD", "\U0001FA99", 20_000_000, 12),
    Asset("OIL", "\U0001F6E2️", 800_000, 25),
)
ASSET_BY_SYMBOL: Final[dict[str, Asset]] = {asset.symbol: asset for asset in ASSETS}


def asset_of(symbol: str) -> Asset:
    found = ASSET_BY_SYMBOL.get(symbol.strip().upper())
    if found is None or found.symbol not in MARKET_SYMBOLS:
        raise InvalidArgument("market.asset_unknown", asset=symbol.strip()[:10])
    return found


def floor_price(asset: Asset) -> int:
    return max(1, asset.base // 20)


def ceiling_price(asset: Asset) -> int:
    return min(PRICE_CEILING, asset.base * 20)


def clamp_price(asset: Asset, price: int) -> int:
    return max(floor_price(asset), min(ceiling_price(asset), price))


def step_price(asset: Asset, price: int, rng: random.Random, event: str | None) -> int:
    pull = (asset.base - price) / asset.base * 0.02
    shock = rng.gauss(0.0, asset.volatility / 1000)
    if event == "crash":
        shock = -rng.uniform(0.15, 0.30)
    elif event == "surge":
        shock = rng.uniform(0.15, 0.35)
    elif event == "calm":
        shock = shock / 4 + (asset.base - price) / asset.base * 0.10
    factor = max(0.5, min(1.6, 1.0 + pull + shock))
    return clamp_price(asset, int(round(price * factor)))


def pick_event(rng: random.Random) -> tuple[str, str] | None:
    if rng.randrange(100) >= EVENT_PCT:
        return None
    return rng.choice(EVENTS), rng.choice(MARKET_SYMBOLS)


def parse_quantity(text: str, held: int | None = None) -> int:
    cleaned = text.strip().lower().replace(" ", "").replace(chr(0x202F), "").replace(chr(0xA0), "")
    if held is not None and cleaned in ALL_WORDS:
        if held <= 0:
            raise InvalidArgument("market.nothing_held")
        return held
    found = QUANTITY_TEXT.match(cleaned)
    if found is None:
        raise InvalidArgument("market.quantity_invalid", value=text.strip()[:20])
    whole, fraction = found.group(1), found.group(2) or ""
    value = int(whole) * QUANTITY_SCALE + int(fraction.ljust(6, "0"))
    if value <= 0:
        raise InvalidArgument("market.quantity_positive")
    if value > HOLDING_MAX:
        raise InvalidArgument("market.quantity_too_big")
    return value


def buy_cost(quantity: int, price: int) -> int:
    return -(-quantity * price // UNIT)


def sell_value(quantity: int, price: int) -> int:
    return quantity * price // UNIT


def affordable(amount: int, price: int) -> int:
    return amount * UNIT // price


def quantity_text(quantity: int, locale: str) -> str:
    whole, fraction = divmod(quantity, QUANTITY_SCALE)
    separator = "," if locale.startswith("fr") else "."
    tail = f"{fraction:06d}".rstrip("0")
    return group_number(whole, locale) + (separator + tail if tail else "")


def price_text(price: int, locale: str) -> str:
    whole, fraction = divmod(price, PRICE_SCALE)
    separator = "," if locale.startswith("fr") else "."
    digits = 2 if whole >= 1 else 4
    shown = f"{fraction:04d}"[:digits]
    return f"{group_number(whole, locale)}{separator}{shown}"


def change_pct(before: int, after: int) -> float:
    return 0.0 if before <= 0 else (after - before) * 100 / before


def pct_text(value: float, locale: str) -> str:
    sign = "+" if value > 0 else ("-" if value < 0 else "")
    body = f"{abs(value):.2f}"
    if locale.startswith("fr"):
        body = body.replace(".", ",")
    return f"{sign}{body} %"
