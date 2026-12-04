from __future__ import annotations

import re

from .i18n import fill
from .outbox import CONTENT_MAX

TEMPLATE_MAX = 1_500
VARIABLES: tuple[str, ...] = ("member", "username", "server", "count", "number")
ELLIPSIS = chr(0x2026)
_UNKNOWN = re.compile(r"\{([a-z_]+)\}")


def ordinal(number: int, locale: str) -> str:
    if locale == "en":
        suffix = "th" if 11 <= number % 100 <= 13 else {1: "st", 2: "nd", 3: "rd"}.get(number % 10, "th")
        return f"{number}{suffix}"
    return f"{number}er" if number == 1 else f"{number}e"


def unknown_variables(template: str, allowed: tuple[str, ...] = VARIABLES) -> list[str]:
    return sorted({name for name in _UNKNOWN.findall(template) if name not in allowed})


def clip(text: str, limit: int = CONTENT_MAX) -> str:
    if len(text) <= limit:
        return text
    cut = text[: limit - 1]
    opening = cut.rfind("<")
    if opening > cut.rfind(">"):
        cut = cut[:opening]
    space = cut.rfind(" ")
    if space >= limit // 2:
        cut = cut[:space]
    return cut.rstrip() + ELLIPSIS


def render(template: str, *, member: str, username: str, server: str, count: int, locale: str, limit: int = CONTENT_MAX) -> str:
    values: dict[str, object] = {"member": member, "username": username, "server": server, "count": count, "number": ordinal(count, locale)}
    return clip(fill(template, values), limit)
