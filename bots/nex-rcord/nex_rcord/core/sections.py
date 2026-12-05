from __future__ import annotations

from collections.abc import Awaitable, Callable
from dataclasses import dataclass
from typing import Literal

from ..ui import Panel
from .commands import Context
from .ownership import CORE, OwnedMap, Rank, Restore

SectionBuilder = Callable[[Context, "str | None"], Awaitable[Panel]]
SectionSummary = Callable[[Context], str]
SectionProblems = Callable[[Context], Awaitable[list[str]]]
SectionGroup = Literal["security", "welcome", "levels", "economy", "music", "tickets", "community", "config"]
SECTION_GROUPS: tuple[SectionGroup, ...] = ("security", "welcome", "levels", "economy", "music", "tickets", "community", "config")
MENU_GROUPS: tuple[SectionGroup, ...] = ("community", "config")


@dataclass(frozen=True)
class ConfigSection:
    name: str
    emoji: str
    group: SectionGroup
    build: SectionBuilder
    summary: SectionSummary
    problems: SectionProblems | None = None


class ConfigSections:
    def __init__(self) -> None:
        self.owner = CORE
        self._sections: OwnedMap[str, ConfigSection] = OwnedMap()

    def add(self, section: ConfigSection) -> None:
        if section.name in self._sections:
            raise ValueError(f"configuration section {section.name} is registered twice")
        if section.group not in SECTION_GROUPS:
            raise ValueError(f"unknown configuration group {section.group}")
        self._sections.put(self.owner, section.name, section)

    def get(self, name: str) -> ConfigSection | None:
        return self._sections.get(name)

    @property
    def names(self) -> list[str]:
        return self._sections.keys()

    def of_group(self, group: SectionGroup) -> list[ConfigSection]:
        return [section for section in self._sections.values() if section.group == group]

    def outside(self, *groups: SectionGroup) -> list[ConfigSection]:
        return [section for section in self._sections.values() if section.group not in groups]

    def checked(self) -> list[ConfigSection]:
        return [section for section in self._sections.values() if section.problems is not None]

    def forget(self, owner: str) -> Restore:
        return self._sections.forget(owner)

    def reorder(self, rank: Rank) -> None:
        self._sections.reorder(rank)
