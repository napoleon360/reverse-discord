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
from .safe_fetch import DEFAULT_IMAGE_HOSTS, Resolver, fetch_image, fetch_public, system_resolver
from .xp_service import LevelsService
from .audio_sources import AudioConfig
from .bank import Bank
from .player import VoicePort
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
    fetch_image: Callable[[str], bytes | None] = fetch_image
    resolver: Resolver = system_resolver
    image_hosts: tuple[str, ...] = DEFAULT_IMAGE_HOSTS
    levels: LevelsService | None = None
    bank: Bank | None = None
    audio: AudioConfig = field(default_factory=AudioConfig)
    voice: VoicePort | None = None
    closers: list[Callable[[], Awaitable[None]]] = field(default_factory=lambda: [])

    def economy(self) -> Bank:
        if self.bank is None:
            self.bank = Bank.open(self.services.store)
        return self.bank
