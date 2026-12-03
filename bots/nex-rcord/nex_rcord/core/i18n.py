from __future__ import annotations

import json
import re
import time
from collections.abc import Mapping
from pathlib import Path
from typing import cast

LOCALES: tuple[str, ...] = ("fr", "en")
DEFAULT_LOCALE = "fr"
LOCALE_DIR = Path(__file__).resolve().parent.parent / "locales"
PLACEHOLDER = re.compile(r"\{([a-z_][a-z0-9_]*)\}")


def normalize_locale(value: str | None) -> str | None:
    if value is None:
        return None
    lowered = value.strip().lower().replace("_", "-")
    head = lowered.split("-", 1)[0]
    return head if head in LOCALES else None


def resolve_locale(personal: str | None, guild: str | None) -> str:
    return normalize_locale(personal) or normalize_locale(guild) or DEFAULT_LOCALE


def placeholders(template: str) -> set[str]:
    return set(PLACEHOLDER.findall(template))


def fill(template: str, values: Mapping[str, object]) -> str:
    def replace(match: re.Match[str]) -> str:
        name = match.group(1)
        return str(values[name]) if name in values else match.group(0)

    return PLACEHOLDER.sub(replace, template)


class Catalog:
    def __init__(self, messages: Mapping[str, Mapping[str, str]]) -> None:
        if DEFAULT_LOCALE not in messages:
            raise ValueError(f"the {DEFAULT_LOCALE} catalog is required")
        self._messages: dict[str, dict[str, str]] = {locale: dict(entries) for locale, entries in messages.items()}

    @classmethod
    def load(cls, directory: Path | None = None) -> Catalog:
        folder = directory or LOCALE_DIR
        loaded: dict[str, dict[str, str]] = {}
        for locale in LOCALES:
            raw: object = json.loads((folder / f"{locale}.json").read_text(encoding="utf-8"))
            if not isinstance(raw, dict):
                raise ValueError(f"{locale}.json must hold one JSON object")
            entries: dict[str, str] = {}
            for key, value in cast("dict[object, object]", raw).items():
                if not isinstance(key, str) or not isinstance(value, str):
                    raise ValueError(f"{locale}.json maps text keys to text values")
                entries[key] = value
            loaded[locale] = entries
        return cls(loaded)

    @property
    def locales(self) -> list[str]:
        return list(self._messages)

    def keys(self, locale: str) -> set[str]:
        return set(self._messages.get(locale, {}))

    def raw(self, locale: str, key: str) -> str | None:
        return self._messages.get(locale, {}).get(key)

    def has(self, key: str) -> bool:
        return key in self._messages[DEFAULT_LOCALE]

    def text(self, locale: str, key: str, **values: object) -> str:
        template = self._messages.get(locale, {}).get(key) or self._messages[DEFAULT_LOCALE].get(key) or key
        return fill(template, values)


def format_date(seconds: int, locale: str) -> str:
    moment = time.gmtime(seconds)
    if normalize_locale(locale) == "en":
        return time.strftime("%Y-%m-%d %H:%M UTC", moment)
    return time.strftime("%d/%m/%Y %H:%M UTC", moment)
