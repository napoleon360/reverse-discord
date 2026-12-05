from __future__ import annotations

from typing import Final, Literal

Tone = Literal["success", "warning", "error", "info", "neutral"]
Category = Literal["general", "config", "moderation", "security", "welcome", "levels", "economy", "casino", "music", "tickets", "community", "fun", "menus", "owner"]

SUCCESS: Final = 0x2F9E5E
WARNING: Final = 0xC97A1A
ERROR: Final = 0xE5484D
INFO: Final = 0x3B8EEA
NEUTRAL: Final = 0x8A8F98

TONES: Final[dict[Tone, int]] = {
    "success": SUCCESS,
    "warning": WARNING,
    "error": ERROR,
    "info": INFO,
    "neutral": NEUTRAL,
}

CATEGORIES: Final[dict[Category, int]] = {
    "general": 0x6E79F2,
    "config": 0x12A594,
    "moderation": 0xE0623A,
    "security": 0xE64980,
    "welcome": 0x5C940D,
    "levels": 0xA87900,
    "economy": 0x1C9E6B,
    "casino": 0xBE4BDB,
    "music": 0x2F86C4,
    "tickets": 0xB0681C,
    "community": 0x1098AD,
    "fun": 0xE8590C,
    "menus": 0xA365F2,
    "owner": 0x7D8597,
}

CATEGORY_EMOJIS: Final[dict[Category, str]] = {
    "general": "\U0001F9ED",
    "config": "⚙️",
    "moderation": "\U0001F6E1️",
    "security": "🔐",
    "welcome": "👋",
    "levels": "🏆",
    "economy": "💰",
    "casino": "🎰",
    "music": "🎵",
    "tickets": "🎫",
    "community": "🎊",
    "fun": "🎲",
    "menus": "\U0001F5B1️",
    "owner": "👑",
}

KIND_TONES: Final[dict[str, Tone]] = {
    "warn": "warning",
    "unwarn": "success",
    "clearwarns": "success",
    "note": "neutral",
    "timeout": "warning",
    "untimeout": "success",
    "kick": "error",
    "ban": "error",
    "unban": "success",
    "softban": "error",
}

LOCKED: Final = "\U0001F512"


def tone_color(tone: Tone) -> int:
    return TONES[tone]


def category_color(category: Category) -> int:
    return CATEGORIES[category]


def kind_color(kind: str) -> int:
    return TONES[KIND_TONES.get(kind, "info")]


def _channel(value: int) -> float:
    ratio = value / 255
    return ratio / 12.92 if ratio <= 0.04045 else ((ratio + 0.055) / 1.055) ** 2.4


def luminance(color: int) -> float:
    red, green, blue = (color >> 16) & 0xFF, (color >> 8) & 0xFF, color & 0xFF
    return 0.2126 * _channel(red) + 0.7152 * _channel(green) + 0.0722 * _channel(blue)


def contrast(first: int, second: int) -> float:
    light, dark = sorted((luminance(first), luminance(second)), reverse=True)
    return (light + 0.05) / (dark + 0.05)


def every_color() -> dict[str, int]:
    named: dict[str, int] = {f"tone.{name}": value for name, value in TONES.items()}
    named.update({f"category.{name}": value for name, value in CATEGORIES.items()})
    return named
