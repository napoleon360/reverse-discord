from __future__ import annotations

import asyncio
import random
import secrets
from collections.abc import Awaitable, Callable
from dataclasses import dataclass, field

from rcord_bot import RcordBot

from .commands import CommandRegistry, Services
from .events import EventHub
from .pipeline import MessagePipeline
from .safe_fetch import fetch_public
from .sections import ConfigSections


@dataclass
class Host:
    services: Services
    registry: CommandRegistry
    pipeline: MessagePipeline
    bot: RcordBot
    intents: Callable[[], int]
    events: EventHub = field(default_factory=EventHub)
    sections: ConfigSections = field(default_factory=ConfigSections)
    randomness: random.Random = field(default_factory=secrets.SystemRandom)
    sleep: Callable[[float], Awaitable[None]] = asyncio.sleep
    fetch: Callable[[str], bytes | None] = fetch_public
