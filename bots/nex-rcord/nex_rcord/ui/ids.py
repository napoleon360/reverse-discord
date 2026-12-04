from __future__ import annotations

from dataclasses import dataclass
from typing import Final

PANEL_TTL: Final = 900
CUSTOM_ID_MAX: Final = 100
DIGITS: Final = "0123456789abcdefghijklmnopqrstuvwxyz"


def _base36(value: int) -> str:
    if value <= 0:
        return "0"
    out: list[str] = []
    while value:
        value, rest = divmod(value, 36)
        out.append(DIGITS[rest])
    return "".join(reversed(out))


def _from_base36(text: str) -> int | None:
    if not text or len(text) > 8 or any(char not in DIGITS for char in text):
        return None
    return int(text, 36)


@dataclass(frozen=True)
class PanelId:
    group: str
    action: str
    owner: str
    issued: int
    args: tuple[str, ...]

    @property
    def key(self) -> str:
        return f"{self.group}:{self.action}"

    def expired(self, now: float, ttl: int = PANEL_TTL) -> bool:
        return now - self.issued > ttl or self.issued - now > ttl

    def owned_by(self, user_id: str) -> bool:
        return self.owner == user_id


def panel_id(group: str, action: str, *args: object, owner: str, now: float) -> str:
    parts = [str(part) for part in args]
    if any(":" in part or not part for part in [group, action, *parts]):
        raise ValueError("panel id parts are non-empty and hold no colon")
    custom = ":".join(["nex", group, action, f"{owner}.{_base36(int(now))}", *parts])
    if len(custom) > CUSTOM_ID_MAX:
        raise ValueError(f"panel id longer than {CUSTOM_ID_MAX} characters: {custom}")
    return custom


def is_nex_id(custom_id: str) -> bool:
    return custom_id.startswith("nex:")


def read_panel_id(custom_id: str) -> PanelId | None:
    parts = custom_id.split(":")
    if len(parts) < 4 or parts[0] != "nex" or not parts[1] or not parts[2]:
        return None
    owner, dot, stamp = parts[3].partition(".")
    issued = _from_base36(stamp)
    if not dot or not owner.isdigit() or issued is None:
        return None
    return PanelId(parts[1], parts[2], owner, issued, tuple(parts[4:]))


PUBLIC_PREFIX: Final = "nexp"


@dataclass(frozen=True)
class PublicId:
    group: str
    action: str
    args: tuple[str, ...]

    @property
    def key(self) -> str:
        return f"{self.group}:{self.action}"


def public_id(group: str, action: str, *args: object) -> str:
    parts = [str(part) for part in args]
    if any(":" in part or not part for part in [group, action, *parts]):
        raise ValueError("public id parts are non-empty and hold no colon")
    custom = ":".join([PUBLIC_PREFIX, group, action, *parts])
    if len(custom) > CUSTOM_ID_MAX:
        raise ValueError(f"public id longer than {CUSTOM_ID_MAX} characters: {custom}")
    return custom


def is_public_id(custom_id: str) -> bool:
    return custom_id.startswith(PUBLIC_PREFIX + ":")


def read_public_id(custom_id: str) -> PublicId | None:
    parts = custom_id.split(":")
    if len(parts) < 3 or parts[0] != PUBLIC_PREFIX or not parts[1] or not parts[2] or any(not part for part in parts[3:]):
        return None
    return PublicId(parts[1], parts[2], tuple(parts[3:]))
