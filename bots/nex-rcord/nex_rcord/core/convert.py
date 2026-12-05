from __future__ import annotations

import math
import re
import unicodedata
from collections.abc import Mapping
from dataclasses import dataclass
from typing import Final, Literal

from .errors import InvalidArgument

Family = Literal["length", "mass", "temperature", "data", "rate", "speed", "volume", "area", "duration", "energy", "pressure", "angle"]
FAMILIES: Final[tuple[Family, ...]] = ("length", "mass", "temperature", "data", "rate", "speed", "volume", "area", "duration", "energy", "pressure", "angle")
RATE_DEPTH: Final = 6
RATE_MAX: Final = 1e9
RATES_MAX: Final = 50
_AMOUNT = re.compile(r"^[+-]?(\d+([.,]\d*)?|[.,]\d+)(e[+-]?\d+)?$", re.IGNORECASE)
_SPACES = re.compile(r"[\s  ]")


@dataclass(frozen=True)
class Unit:
    family: Family
    label: str
    factor: float


def _units(family: Family, entries: tuple[tuple[str, str, float], ...]) -> list[tuple[str, Unit]]:
    return [(key, Unit(family, label, factor)) for key, label, factor in entries]


_ENTRIES: Final[list[tuple[str, Unit]]] = [
    *_units("length", (("mm", "mm", 0.001), ("cm", "cm", 0.01), ("dm", "dm", 0.1), ("m", "m", 1.0), ("km", "km", 1000.0), ("um", "µm", 1e-6), ("µm", "µm", 1e-6), ("nm", "nm", 1e-9), ("in", "po", 0.0254), ("po", "po", 0.0254), ("pouce", "po", 0.0254), ("pouces", "po", 0.0254), ("ft", "pi", 0.3048), ("pi", "pi", 0.3048), ("pied", "pi", 0.3048), ("pieds", "pi", 0.3048), ("yd", "yd", 0.9144), ("mi", "mi", 1609.344), ("mile", "mi", 1609.344), ("miles", "mi", 1609.344), ("nmi", "mille marin", 1852.0))),
    *_units("mass", (("mg", "mg", 0.000001), ("g", "g", 0.001), ("kg", "kg", 1.0), ("t", "t", 1000.0), ("tonne", "t", 1000.0), ("tonnes", "t", 1000.0), ("oz", "oz", 0.028349523125), ("lb", "lb", 0.45359237), ("lbs", "lb", 0.45359237), ("st", "st", 6.35029318))),
    *_units("temperature", (("c", "°C", 1.0), ("celsius", "°C", 1.0), ("f", "°F", 1.0), ("fahrenheit", "°F", 1.0), ("k", "K", 1.0), ("kelvin", "K", 1.0))),
    *_units("data", (("bit", "bit", 0.125), ("bits", "bit", 0.125), ("kbit", "kbit", 125.0), ("mbit", "Mbit", 125_000.0), ("gbit", "Gbit", 125_000_000.0), ("tbit", "Tbit", 125_000_000_000.0), ("o", "o", 1.0), ("b", "o", 1.0), ("octet", "o", 1.0), ("octets", "o", 1.0), ("ko", "Ko", 1e3), ("kb", "Ko", 1e3), ("mo", "Mo", 1e6), ("mb", "Mo", 1e6), ("go", "Go", 1e9), ("gb", "Go", 1e9), ("to", "To", 1e12), ("tb", "To", 1e12), ("kio", "Kio", 1024.0), ("kib", "Kio", 1024.0), ("mio", "Mio", 1024.0**2), ("mib", "Mio", 1024.0**2), ("gio", "Gio", 1024.0**3), ("gib", "Gio", 1024.0**3), ("tio", "Tio", 1024.0**4), ("tib", "Tio", 1024.0**4))),
    *_units("rate", (("bps", "bit/s", 1.0), ("bit/s", "bit/s", 1.0), ("kbps", "kbit/s", 1e3), ("kbit/s", "kbit/s", 1e3), ("mbps", "Mbit/s", 1e6), ("mbit/s", "Mbit/s", 1e6), ("gbps", "Gbit/s", 1e9), ("gbit/s", "Gbit/s", 1e9), ("ko/s", "Ko/s", 8e3), ("mo/s", "Mo/s", 8e6), ("go/s", "Go/s", 8e9))),
    *_units("speed", (("m/s", "m/s", 1.0), ("km/h", "km/h", 1 / 3.6), ("kmh", "km/h", 1 / 3.6), ("mph", "mph", 0.44704), ("kn", "nœud", 1852 / 3600), ("kt", "nœud", 1852 / 3600), ("noeud", "nœud", 1852 / 3600), ("noeuds", "nœud", 1852 / 3600))),
    *_units("volume", (("ml", "ml", 0.001), ("cl", "cl", 0.01), ("dl", "dl", 0.1), ("l", "l", 1.0), ("litre", "l", 1.0), ("litres", "l", 1.0), ("m3", "m³", 1000.0), ("cm3", "cm³", 0.001), ("gal", "gal US", 3.785411784), ("gallon", "gal US", 3.785411784), ("qt", "qt US", 0.946352946), ("pt", "pt US", 0.473176473), ("floz", "fl oz US", 0.0295735295625), ("cup", "tasse US", 0.2365882365), ("tasse", "tasse US", 0.2365882365), ("cs", "c. à s.", 0.015), ("tbsp", "c. à s.", 0.015), ("cc", "c. à c.", 0.005), ("tsp", "c. à c.", 0.005))),
    *_units("area", (("mm2", "mm²", 1e-6), ("cm2", "cm²", 1e-4), ("m2", "m²", 1.0), ("km2", "km²", 1e6), ("a", "a", 100.0), ("are", "a", 100.0), ("ha", "ha", 1e4), ("hectare", "ha", 1e4), ("hectares", "ha", 1e4), ("acre", "acre", 4046.8564224), ("acres", "acre", 4046.8564224), ("ft2", "pi²", 0.09290304), ("in2", "po²", 0.00064516), ("mi2", "mi²", 2589988.110336))),
    *_units("duration", (("ms", "ms", 0.001), ("s", "s", 1.0), ("sec", "s", 1.0), ("seconde", "s", 1.0), ("secondes", "s", 1.0), ("m", "min", 60.0), ("min", "min", 60.0), ("minute", "min", 60.0), ("minutes", "min", 60.0), ("h", "h", 3600.0), ("heure", "h", 3600.0), ("heures", "h", 3600.0), ("j", "j", 86_400.0), ("d", "j", 86_400.0), ("jour", "j", 86_400.0), ("jours", "j", 86_400.0), ("sem", "sem.", 604_800.0), ("semaine", "sem.", 604_800.0), ("semaines", "sem.", 604_800.0), ("w", "sem.", 604_800.0), ("mois", "mois", 2_629_746.0), ("an", "an", 31_556_952.0), ("ans", "an", 31_556_952.0), ("annee", "an", 31_556_952.0), ("annees", "an", 31_556_952.0), ("a", "an", 31_556_952.0), ("y", "an", 31_556_952.0))),
    *_units("energy", (("j", "J", 1.0), ("joule", "J", 1.0), ("kj", "kJ", 1e3), ("cal", "cal", 4.184), ("kcal", "kcal", 4184.0), ("wh", "Wh", 3600.0), ("kwh", "kWh", 3.6e6))),
    *_units("pressure", (("pa", "Pa", 1.0), ("hpa", "hPa", 100.0), ("kpa", "kPa", 1000.0), ("bar", "bar", 1e5), ("mbar", "mbar", 100.0), ("atm", "atm", 101_325.0), ("psi", "psi", 6894.757293168), ("mmhg", "mmHg", 133.322387415))),
    *_units("angle", (("deg", "°", math.pi / 180), ("degre", "°", math.pi / 180), ("degres", "°", math.pi / 180), ("°", "°", math.pi / 180), ("rad", "rad", 1.0), ("grad", "grad", math.pi / 200), ("tr", "tour", math.pi * 2), ("tour", "tour", math.pi * 2), ("tours", "tour", math.pi * 2))),
]


def _index(entries: list[tuple[str, Unit]]) -> dict[str, list[Unit]]:
    table: dict[str, list[Unit]] = {}
    for key, unit in entries:
        table.setdefault(key, []).append(unit)
    return table


UNITS: Final[dict[str, list[Unit]]] = _index(_ENTRIES)
_BIT_SPELLINGS: Final[dict[str, str]] = {"Kb": "kbit", "Mb": "mbit", "Gb": "gbit", "Tb": "tbit"}
FIXED_PER_EUR: Final[dict[str, float]] = {
    "EUR": 1.0, "ATS": 13.7603, "BEF": 40.3399, "BGN": 1.95583, "CYP": 0.585274, "DEM": 1.95583, "EEK": 15.6466, "ESP": 166.386, "FIM": 5.94573,
    "FRF": 6.55957, "GRD": 340.75, "HRK": 7.5345, "IEP": 0.787564, "ITL": 1936.27, "LTL": 3.4528, "LUF": 40.3399, "LVL": 0.702804, "MTL": 0.4293,
    "NLG": 2.20371, "PTE": 200.482, "SIT": 239.64, "SKK": 30.126, "XOF": 655.957, "XAF": 655.957, "XPF": 119.331742, "KMF": 491.96775, "STN": 24.5,
}
PEGGED_TO_EURO: Final = frozenset({"XOF", "XAF", "XPF", "KMF", "STN"})
CURRENCY_CODES: Final = frozenset(
    {
        *FIXED_PER_EUR,
        "USD", "GBP", "CHF", "JPY", "CAD", "AUD", "NZD", "CNY", "HKD", "SGD", "SEK", "NOK", "DKK", "PLN", "CZK", "HUF", "RON", "TRY",
        "RUB", "UAH", "INR", "KRW", "BRL", "MXN", "ARS", "CLP", "COP", "ZAR", "MAD", "DZD", "TND", "EGP", "NGN", "KES", "AED", "SAR",
        "QAR", "ILS", "THB", "VND", "IDR", "MYR", "PHP", "TWD", "ISK", "RSD", "MDL", "GEL", "AMD", "XCD", "HTG", "MGA", "MUR", "SCR",
        "CDF", "GNF", "BTC", "BAM", "CVE",
    }
)


@dataclass(frozen=True)
class UnitConversion:
    family: Family
    value: float
    result: float
    source: str
    target: str


@dataclass(frozen=True)
class MoneyConversion:
    value: float
    result: float
    source: str
    target: str
    rate: float
    fixed: bool
    pegged: bool
    rated_at: int | None


def read_amount(raw: str) -> float:
    text = _SPACES.sub("", raw.strip())
    if not _AMOUNT.match(text):
        raise InvalidArgument("companion.convert_amount", value=raw.strip()[:30])
    value = float(text.replace(",", "."))
    if not math.isfinite(value):
        raise InvalidArgument("companion.calc_big")
    return value


def unit_key(raw: str) -> str:
    trimmed = raw.strip()
    if trimmed in _BIT_SPELLINGS:
        return _BIT_SPELLINGS[trimmed]
    if trimmed == "°":
        return trimmed
    lowered = trimmed.lower().replace("œ", "oe").replace("²", "2").replace("³", "3")
    decomposed = "".join(char for char in unicodedata.normalize("NFD", lowered) if not unicodedata.combining(char))
    return re.sub(r"^(?:°|deg)(?=[cfk]$)", "", decomposed)


def _to_kelvin(value: float, label: str) -> float:
    if label == "°C":
        return value + 273.15
    if label == "°F":
        return (value - 32) * 5 / 9 + 273.15
    return value


def _from_kelvin(value: float, label: str) -> float:
    if label == "°C":
        return value - 273.15
    if label == "°F":
        return (value - 273.15) * 9 / 5 + 32
    return value


def convert_units(raw_value: str, raw_from: str, raw_to: str) -> UnitConversion:
    value = read_amount(raw_value)
    source_key, target_key = unit_key(raw_from), unit_key(raw_to)
    sources, targets = UNITS.get(source_key), UNITS.get(target_key)
    if sources is None or targets is None:
        raise InvalidArgument("companion.convert_unknown", unit=(raw_from if sources is None else raw_to).strip()[:20])
    pairs = [(source, target) for source in sources for target in targets if target.family == source.family]
    if not pairs:
        raise InvalidArgument("companion.convert_families", source=raw_from.strip()[:20], target=raw_to.strip()[:20])
    if len(pairs) > 1 and source_key != target_key:
        raise InvalidArgument("companion.convert_ambiguous", source=raw_from.strip()[:20], target=raw_to.strip()[:20])
    source, target = pairs[0]
    if source.family == "temperature":
        kelvin = _to_kelvin(value, source.label)
        if kelvin < 0:
            raise InvalidArgument("companion.convert_absolute_zero")
        result = _from_kelvin(kelvin, target.label)
    else:
        result = value * source.factor / target.factor
    if not math.isfinite(result):
        raise InvalidArgument("companion.calc_big")
    return UnitConversion(source.family, value, result, source.label, target.label)


def currency_code(raw: str) -> str | None:
    code = raw.strip().upper().replace("€", "EUR")
    code = {"$": "USD", "£": "GBP", "¥": "JPY"}.get(code, code)
    return code if re.fullmatch(r"[A-Z]{3}", code) and code in CURRENCY_CODES else None


Edge = tuple[str, float, int | None]


def _edges(rates: Mapping[tuple[str, str], tuple[float, int]]) -> dict[str, list[Edge]]:
    edges: dict[str, list[Edge]] = {}

    def link(source: str, target: str, rate: float, at: int | None) -> None:
        if rate > 0 and math.isfinite(rate):
            edges.setdefault(source, []).append((target, rate, at))

    for code, per_euro in FIXED_PER_EUR.items():
        if code != "EUR":
            link("EUR", code, per_euro, None)
            link(code, "EUR", 1 / per_euro, None)
    for (source, target), (rate, at) in rates.items():
        if source != target:
            link(source, target, rate, at)
            link(target, source, 1 / rate, at)
    return edges


def rate_between(source: str, target: str, rates: Mapping[tuple[str, str], tuple[float, int]]) -> tuple[float, bool, int | None] | None:
    if source == target:
        return 1.0, True, None
    edges = _edges(rates)
    seen = {source}
    frontier: list[tuple[str, float, bool, int | None]] = [(source, 1.0, True, None)]
    for _ in range(RATE_DEPTH):
        following: list[tuple[str, float, bool, int | None]] = []
        for code, rate, fixed, at in frontier:
            for reached, step, stamped in edges.get(code, []):
                if reached in seen:
                    continue
                combined = at if stamped is None else stamped if at is None else min(at, stamped)
                node = (reached, rate * step, fixed and stamped is None, combined)
                if reached == target:
                    return node[1], node[2], node[3]
                seen.add(reached)
                following.append(node)
        if not following:
            return None
        frontier = following
    return None


def convert_money(raw_value: str, raw_from: str, raw_to: str, rates: Mapping[tuple[str, str], tuple[float, int]]) -> MoneyConversion:
    value = read_amount(raw_value)
    source, target = currency_code(raw_from), currency_code(raw_to)
    if source is None or target is None:
        raise InvalidArgument("companion.convert_unknown", unit=(raw_from if source is None else raw_to).strip()[:20])
    found = rate_between(source, target, rates)
    if found is None:
        raise InvalidArgument("companion.convert_no_rate", source=source, target=target)
    rate, fixed, at = found
    result = value * rate
    if not math.isfinite(result):
        raise InvalidArgument("companion.calc_big")
    return MoneyConversion(value, result, source, target, rate, fixed, source in PEGGED_TO_EURO or target in PEGGED_TO_EURO, at)


def is_currency(raw: str) -> bool:
    return currency_code(raw) is not None and unit_key(raw) not in UNITS
