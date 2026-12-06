from __future__ import annotations

import asyncio
import random
import secrets
import time
from collections.abc import Awaitable, Callable, Generator
from contextlib import contextmanager
from pathlib import Path
from dataclasses import dataclass, field

from rcord_bot import RcordBot

from .commands import CommandRegistry, Services
from .errors import InvalidArgument
from .events import EventHub
from .ownership import CORE, Closers, Scoped, rank_in
from .pipeline import MessagePipeline
from .safe_fetch import DEFAULT_IMAGE_HOSTS, Resolver, fetch_image, fetch_public, system_resolver
from .toolchain import Toolchain, probe
from .xp_service import LevelsService
from .ai import ExternalAi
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
    closers: Closers = field(default_factory=Closers)
    started_at: float = field(default_factory=time.time)
    backup_now: Callable[[], Awaitable[Path]] | None = None
    backup_state: Callable[[], float | None] | None = None
    sync_commands: Callable[[], Awaitable[int]] | None = None
    order: tuple[str, ...] = ()
    reload_module: Callable[[str], Awaitable[None]] | None = None
    text_guard: Callable[[str, str, str, str], Awaitable[str | None]] | None = None
    tools: Toolchain | None = None
    external_ai: ExternalAi | None = None

    async def toolchain(self) -> Toolchain:
        if self.tools is None:
            web = self.audio.web
            self.tools = await asyncio.to_thread(
                probe,
                ffmpeg=self.audio.ffmpeg,
                web_music=web is not None and web.enabled,
                js_runtime=None if web is None else web.js_runtime,
                js_disabled=web is not None and web.js_disabled,
            )
        return self.tools

    async def screen_text(self, guild_id: str, author_id: str, channel_id: str, *texts: str) -> None:
        if self.text_guard is None or not guild_id:
            return
        for text in texts:
            rule = await self.text_guard(guild_id, author_id, channel_id, text)
            if rule is not None:
                raise InvalidArgument("errors.automod_blocked", rule=self.services.catalog.text(self.services.locale_for(guild_id, author_id), f"automod.rules.{rule}"))

    def parts(self) -> tuple[Scoped, ...]:
        return (self.registry, self.pipeline, self.events, self.sections, self.closers)

    @contextmanager
    def scoped(self, owner: str) -> Generator[None, None, None]:
        for part in self.parts():
            part.owner = owner
        try:
            yield
        finally:
            for part in self.parts():
                part.owner = CORE

    def reorder(self) -> None:
        rank = rank_in(self.order)
        for part in self.parts():
            part.reorder(rank)

    def economy(self) -> Bank:
        if self.bank is None:
            self.bank = Bank.open(self.services.store)
        return self.bank
