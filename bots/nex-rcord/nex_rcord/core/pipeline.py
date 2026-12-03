from __future__ import annotations

import enum
import logging
from collections.abc import Awaitable, Callable
from dataclasses import dataclass
from typing import Literal

from rcord_bot.models import Message

STAGES: tuple[str, ...] = ("ignore", "automod", "observers", "custom_commands", "xp", "prefix")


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
        self._filters: list[tuple[str, FilterStage]] = []
        self._observers: list[tuple[str, ObserverStage]] = []
        self._custom: list[tuple[str, ConsumerStage]] = []
        self._xp: list[tuple[str, ObserverStage]] = []
        self._prefix: list[tuple[str, ConsumerStage]] = []

    def add_filter(self, name: str, stage: FilterStage) -> None:
        self._filters.append((name, stage))

    def add_observer(self, name: str, stage: ObserverStage) -> None:
        self._observers.append((name, stage))

    def add_custom_commands(self, name: str, stage: ConsumerStage) -> None:
        self._custom.append((name, stage))

    def add_xp(self, name: str, stage: ObserverStage) -> None:
        self._xp.append((name, stage))

    def add_prefix(self, name: str, stage: ConsumerStage) -> None:
        self._prefix.append((name, stage))

    @property
    def registered(self) -> dict[str, list[str]]:
        return {
            "automod": [name for name, _ in self._filters],
            "observers": [name for name, _ in self._observers],
            "custom_commands": [name for name, _ in self._custom],
            "xp": [name for name, _ in self._xp],
            "prefix": [name for name, _ in self._prefix],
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
        for name, stage in self._prefix:
            if consumed:
                outcomes.append(StageOutcome("prefix", name, "skipped"))
                continue
            try:
                consumed = await stage(message)
                outcomes.append(StageOutcome("prefix", name, "consumed" if consumed else "ok"))
            except Exception:
                outcomes.append(self._failed("prefix", name, message))
        return outcomes
