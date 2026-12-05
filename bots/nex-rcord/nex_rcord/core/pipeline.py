from __future__ import annotations

import enum
import logging
from collections.abc import Awaitable, Callable
from dataclasses import dataclass
from typing import Literal

from rcord_bot.models import Message

from .ownership import CORE, OwnedList, Rank, Restore

STAGES: tuple[str, ...] = ("ignore", "automod", "observers", "custom_commands", "xp")


class Verdict(enum.Enum):
    ALLOW = "allow"
    BLOCK = "block"


FilterStage = Callable[[Message], Awaitable[Verdict]]
ObserverStage = Callable[[Message], Awaitable[None]]
ConsumerStage = Callable[[Message], Awaitable[bool]]
Status = Literal["ok", "error", "blocked", "consumed", "ignored", "skipped"]


@dataclass(frozen=True)
class StageOutcome:
    stage: str
    name: str
    status: Status


def is_ignored(message: Message) -> bool:
    if message.get("author_bot", False):
        return True
    app = message.get("app")
    if app is not None and (app.get("webhook_id") or app.get("application_id") or app.get("automation_id")):
        return True
    return not message.get("guild_id")


class MessagePipeline:
    def __init__(self, logger: logging.Logger | None = None) -> None:
        self._log = logger or logging.getLogger("nex.pipeline")
        self.owner = CORE
        self._filters: OwnedList[tuple[str, FilterStage]] = OwnedList()
        self._observers: OwnedList[tuple[str, ObserverStage]] = OwnedList()
        self._custom: OwnedList[tuple[str, ConsumerStage]] = OwnedList()
        self._xp: OwnedList[tuple[str, ObserverStage]] = OwnedList()

    def add_filter(self, name: str, stage: FilterStage) -> None:
        self._filters.add(self.owner, (name, stage))

    def add_observer(self, name: str, stage: ObserverStage) -> None:
        self._observers.add(self.owner, (name, stage))

    def add_custom_commands(self, name: str, stage: ConsumerStage) -> None:
        self._custom.add(self.owner, (name, stage))

    def add_xp(self, name: str, stage: ObserverStage) -> None:
        self._xp.add(self.owner, (name, stage))

    def forget(self, owner: str) -> Restore:
        restores = [self._filters.forget(owner), self._observers.forget(owner), self._custom.forget(owner), self._xp.forget(owner)]

        def restore() -> None:
            for step in restores:
                step()

        return restore

    def reorder(self, rank: Rank) -> None:
        for stages in (self._filters, self._observers, self._custom, self._xp):
            stages.reorder(rank)

    @property
    def registered(self) -> dict[str, list[str]]:
        return {
            "automod": [name for name, _ in self._filters],
            "observers": [name for name, _ in self._observers],
            "custom_commands": [name for name, _ in self._custom],
            "xp": [name for name, _ in self._xp],
        }

    def _failed(self, stage: str, name: str, message: Message) -> StageOutcome:
        self._log.exception("pipeline stage %s/%s failed on message %s", stage, name, message.get("id"))
        return StageOutcome(stage, name, "error")

    async def process(self, message: Message) -> list[StageOutcome]:
        if is_ignored(message):
            return [StageOutcome("ignore", "bots_and_dms", "ignored")]
        outcomes: list[StageOutcome] = []
        for name, stage in self._filters:
            try:
                verdict = await stage(message)
            except Exception:
                outcomes.append(self._failed("automod", name, message))
                continue
            if verdict is Verdict.BLOCK:
                outcomes.append(StageOutcome("automod", name, "blocked"))
                return outcomes
            outcomes.append(StageOutcome("automod", name, "ok"))
        for name, stage in self._observers:
            try:
                await stage(message)
                outcomes.append(StageOutcome("observers", name, "ok"))
            except Exception:
                outcomes.append(self._failed("observers", name, message))
        consumed = False
        for name, stage in self._custom:
            if consumed:
                outcomes.append(StageOutcome("custom_commands", name, "skipped"))
                continue
            try:
                consumed = await stage(message)
                outcomes.append(StageOutcome("custom_commands", name, "consumed" if consumed else "ok"))
            except Exception:
                outcomes.append(self._failed("custom_commands", name, message))
        for name, stage in self._xp:
            try:
                await stage(message)
                outcomes.append(StageOutcome("xp", name, "ok"))
            except Exception:
                outcomes.append(self._failed("xp", name, message))
        return outcomes
