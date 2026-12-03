from __future__ import annotations

from collections.abc import Callable
from dataclasses import dataclass

from rcord_bot import RcordBot

from .commands import CommandRegistry, Services
from .pipeline import MessagePipeline


@dataclass
class Host:
    services: Services
    registry: CommandRegistry
    pipeline: MessagePipeline
    bot: RcordBot
    intents: Callable[[], int]
