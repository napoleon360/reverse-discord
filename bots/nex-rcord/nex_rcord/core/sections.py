from __future__ import annotations

from collections.abc import Awaitable, Callable
from dataclasses import dataclass
from typing import Literal

from ..ui import Panel
from .commands import Context

SectionBuilder = Callable[[Context, "str | None"], Awaitable[Panel]]
SectionSummary = Callable[[Context], str]
SectionGroup = Literal["security", "welcome", "levels", "economy", "music", "tickets", "community"]
SECTION_GROUPS: tuple[SectionGroup, ...] = ("security", "welcome", "levels", "economy", "music", "tickets", "community")


@dataclass(frozen=True)
class ConfigSection:
    name: str
    emoji: str
    group: SectionGroup
    build: SectionBuilder
    summary: SectionSummary


class ConfigSections:
    def __init__(self) -> None:
        self._sections: dict[str, ConfigSection] = {}

    def add(self, section: ConfigSection) -> None:
        if section.name in self._sections:
            raise ValueError(f"configuration section {section.name} is registered twice")
        if section.group not in SECTION_GROUPS:
            raise ValueError(f"unknown configuration group {section.group}")
        self._sections[section.name] = section

    def get(self, name: str) -> ConfigSection | None:
        return self._sections.get(name)

    @property
    def names(self) -> list[str]:
        return list(self._sections)

    def of_group(self, group: SectionGroup) -> list[ConfigSection]:
        return [section for section in self._sections.values() if section.group == group]

    def outside(self, group: SectionGroup) -> list[ConfigSection]:
        return [section for section in self._sections.values() if section.group != group]
