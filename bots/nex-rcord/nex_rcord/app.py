from __future__ import annotations

import asyncio
import logging
import os
import random
import secrets
import signal
import sys
import threading
from collections.abc import Callable, Mapping
from typing import Any, cast

from rcord_bot import CloseCode, GatewayFatalError, Intents, Interaction, RcordApiError, RcordBot
from rcord_bot.models import Message

from . import __version__

from .cogs import load_cogs
from .core.access import Access
from .core.audio_sources import AudioConfig
from .core.ytdlp import WebMusic
from .core.commands import CommandRegistry, Services
from .core.config import Settings, configure_logging
from .core.db import Database
from .core.errors import NexError
from .core.guilds import BotGuilds
from .core.health import Health, HealthServer
from .core.host import Host
from .core.i18n import Catalog
from .core.instance import DUPLICATE_MESSAGE, EXIT_DUPLICATE, DataDirLock, InstanceLocked, ready_sessions
from .core.outbox import Outbox
from .core.pipeline import MessagePipeline
from .core.sanctions import Sanctions
from .core.events import EventHub, edit_event, join_event, leave_event, voice_event
from .core.scheduler import Scheduler
from .core.store import Store
from .core.translate import TranslationHub

REQUESTED_INTENTS = Intents.GUILDS | Intents.GUILD_MEMBERS | Intents.GUILD_VOICE_STATES | Intents.GUILD_MESSAGES | Intents.DIRECT_MESSAGES | Intents.MESSAGE_CONTENT
STDIN_CHUNK = 4096
EXIT_OK = 0
EXIT_FATAL = 1
STOP_GRACE_SECONDS = 10.0

BotFactory = Callable[[Settings], RcordBot]


def default_bot(settings: Settings) -> RcordBot:
    return RcordBot(
        settings.token,
        settings.instance_url,
        intents=REQUESTED_INTENTS,
        logger=logging.getLogger("rcord_bot"),
        allow_insecure=settings.allow_insecure,
    )


def startup_logger() -> logging.Logger:
    logger = logging.getLogger("nex.startup")
    if not logger.handlers:
        handler = logging.StreamHandler(sys.stderr)
        handler.setFormatter(logging.Formatter("%(levelname)s %(message)s"))
        logger.addHandler(handler)
        logger.propagate = False
    return logger


def ready_official(payload: object) -> bool:
    if not isinstance(payload, Mapping):
        return False
    user: object = cast("Mapping[str, Any]", payload).get("user")
    return isinstance(user, Mapping) and cast("Mapping[str, Any]", user).get("official") is True


def _guild_ids(payload: object) -> list[str]:
    if not isinstance(payload, Mapping):
        return []
    guilds: object = cast("Mapping[str, Any]", payload).get("guilds")
    if not isinstance(guilds, list):
        return []
    found: list[str] = []
    for entry in cast("list[object]", guilds):
        if isinstance(entry, Mapping):
            identifier: object = cast("Mapping[str, Any]", entry).get("id")
            if isinstance(identifier, str):
                found.append(identifier)
    return found


class Nex:
    def __init__(self, settings: Settings, *, bot_factory: BotFactory = default_bot, console_logs: bool = True, randomness: random.Random | None = None) -> None:
        self.settings = settings
        self._factory = bot_factory
        self._randomness = randomness or secrets.SystemRandom()
        self._console = console_logs
        self.exit_code = EXIT_OK
        self.lock = DataDirLock(settings.lock_file)
        self.stop_event: asyncio.Event | None = None
        self.log = logging.getLogger("nex")
        self.registry: CommandRegistry | None = None
        self._first_ready = False
        self._tasks: set[asyncio.Task[Any]] = set()

    def request_stop(self) -> None:
        if self.stop_event is not None:
            self.stop_event.set()

    async def run(self) -> int:
        try:
            self.lock.acquire()
        except InstanceLocked as error:
            startup_logger().error("%s", error)
            return EXIT_DUPLICATE
        try:
            return await self._run_locked()
        finally:
            self.lock.release()

    async def _run_locked(self) -> int:
        self.log = configure_logging(self.settings, console=self._console)
        database = Database(self.settings.database, self.settings.backups, logger=self.log.getChild("db"))
        database.open()
        try:
            return await self._serve(database)
        finally:
            database.close()
            self.log.info("Nex stopped")

    def _spawn(self, work: Any, label: str) -> None:
        async def guarded() -> None:
            try:
                await work
            except Exception:
                self.log.exception("%s failed", label)

        task = asyncio.get_running_loop().create_task(guarded())
        self._tasks.add(task)
        task.add_done_callback(self._tasks.discard)

    def _install_signals(self, loop: asyncio.AbstractEventLoop) -> None:
        for signum in (signal.SIGINT, signal.SIGTERM):
            try:
                loop.add_signal_handler(signum, self.request_stop)
            except (NotImplementedError, RuntimeError, ValueError):
                signal.signal(signum, lambda _signum, _frame: loop.call_soon_threadsafe(self.request_stop))

    def _watch_supervisor(self, loop: asyncio.AbstractEventLoop) -> None:
        stream = sys.stdin
        if not self.settings.supervised or stream is None:
            return
        try:
            descriptor = stream.fileno()
        except (OSError, ValueError) as error:
            self.log.warning("the supervision pipe is unusable, Nex will not stop with rcord-server: %s", error)
            return
        log = self.log

        def wait_for_parent() -> None:
            try:
                while os.read(descriptor, STDIN_CHUNK):
                    continue
            except OSError as error:
                log.info("the supervisor pipe failed: %s", error)
            log.info("rcord-server closed the supervision pipe, Nex stops")
            try:
                loop.call_soon_threadsafe(self.request_stop)
            except RuntimeError:
                return

        threading.Thread(target=wait_for_parent, name="nex-supervision", daemon=True).start()

    async def _serve(self, database: Database) -> int:
        loop = asyncio.get_running_loop()
        stop = asyncio.Event()
        self.stop_event = stop
        log = self.log
        store = Store(database)
        catalog = Catalog.load()
        bot = self._factory(self.settings)
        guilds = BotGuilds(bot)
        access = Access(guilds, store)
        outbox = Outbox(bot, bot.cache, log.getChild("outbox"))
        sanctions = Sanctions(store, access, outbox, catalog, logger=log.getChild("sanctions"))
        services = Services(store, catalog, access, outbox, sanctions, TranslationHub.from_settings(self.settings), log)
        registry = CommandRegistry(services)
        registry.owner_ids = self.settings.owner_ids
        self.registry = registry
        pipeline = MessagePipeline(log.getChild("pipeline"))
        events = EventHub(services.clock, log.getChild("events"))
        web = WebMusic(enabled=self.settings.web_music, js_runtime=self.settings.js_runtime, js_disabled=self.settings.js_disabled, logger=log.getChild("music").getChild("web"), max_seconds=self.settings.music_max_seconds)
        audio = AudioConfig(self.settings.ffmpeg, self.settings.music_dir, web=web)
        host = Host(services, registry, pipeline, bot, lambda: bot.intents, events=events, randomness=self._randomness, image_hosts=self.settings.image_hosts, audio=audio, external_ai=self.settings.ai_external)
        if self.settings.ai_external is not None:
            log.warning("external AI enabled for /ask by NEX_AI_EXTERNAL_URL: questions leave this instance for %s (model %s)", self.settings.ai_external.host, self.settings.ai_external.model)
        load_cogs(host)
        scheduler = Scheduler(store, sanctions, self.settings.database, self.settings.backups, backup_hours=self.settings.backup_hours, logger=log.getChild("scheduler"))
        scheduler_task: asyncio.Task[None] | None = None
        events_task: asyncio.Task[None] | None = None
        host.backup_now = scheduler.backup
        host.backup_state = lambda: scheduler.last_backup

        async def sync_commands() -> int:
            application_id = bot.application_id
            if application_id is None:
                raise NexError("owner.sync_unready")
            registered = await bot.register_commands(registry.specs())
            store.save_command_digest(application_id, registry.digest())
            log.info("%d command(s) synchronised on request", len(registered))
            return len(registered)

        host.sync_commands = sync_commands

        def probe() -> Health:
            latency = bot.latency
            ready = registry.ready and not registry.closed and bot.connected
            return Health(ready, None if latency is None else round(latency * 1000), len(bot.cache.guilds), __version__)

        health: HealthServer | None = None
        if self.settings.health_port is not None:
            health = HealthServer(probe, self.settings.health_host, self.settings.health_port, log.getChild("health"))
            try:
                await health.start()
            except OSError as error:
                log.error("the health check cannot listen on %s:%d: %s", self.settings.health_host, self.settings.health_port, error)
                health = None

        async def after_ready(payload: object) -> None:
            nonlocal scheduler_task, events_task
            present = _guild_ids(payload)
            for guild_id in present:
                store.ensure_guild(guild_id)
            departed = store.reconcile_presence(present)
            if departed:
                log.info("%d server(s) no longer list Nex, their data is kept %d days", len(departed), 30)
            granted = bot.intents
            if not granted & Intents.MESSAGE_CONTENT:
                log.warning("the MESSAGE_CONTENT intent is not granted: reports to the staff carry no excerpt of the reported message")
            if not granted & Intents.GUILD_MEMBERS:
                log.warning("the GUILD_MEMBERS intent is not granted: member lookups go through the API")
            if scheduler_task is None:
                scheduler_task = loop.create_task(scheduler.run(stop))
            if events_task is None:
                events_task = loop.create_task(events.run(stop))
            application_id = bot.application_id
            if application_id is None:
                return
            digest = registry.digest()
            if store.command_digest(application_id) == digest:
                log.info("slash commands and context menus unchanged, nothing to synchronise")
                return
            try:
                registered = await bot.register_commands(registry.specs())
            except RcordApiError as error:
                log.error("synchronising commands failed: %s", error)
                return
            store.save_command_digest(application_id, digest)
            log.info("%d command(s) synchronised", len(registered))

        def on_ready(payload: object) -> None:
            official = ready_official(payload)
            if official != registry.official:
                log.info("Nex %s the official bot of this instance", "is" if official else "is no longer")
            registry.official = official
            outbox.rich_dms = official
            if self._first_ready:
                self._spawn(after_ready(payload), "reconnection bookkeeping")
                return
            self._first_ready = True
            sessions = ready_sessions(payload)
            if sessions is not None and sessions > 1:
                registry.closed = True
                self.exit_code = EXIT_DUPLICATE
                log.error("%s", DUPLICATE_MESSAGE)
                stop.set()
                return
            registry.ready = True
            log.info("Nex is ready on %d server(s)", len(_guild_ids(payload)))
            self._spawn(after_ready(payload), "startup bookkeeping")

        def on_guild_create(payload: object) -> None:
            if not isinstance(payload, Mapping):
                return
            guild: object = cast("Mapping[str, Any]", payload).get("guild")
            identifier: object = cast("Mapping[str, Any]", guild).get("id") if isinstance(guild, Mapping) else None
            if isinstance(identifier, str) and not registry.closed:
                store.ensure_guild(identifier)
                store.mark_present(identifier)

        def on_guild_delete(payload: object) -> None:
            if not isinstance(payload, Mapping):
                return
            identifier: object = cast("Mapping[str, Any]", payload).get("id")
            if isinstance(identifier, str) and not registry.closed:
                store.mark_left(identifier)

        async def on_message(payload: object) -> None:
            if not registry.ready or registry.closed or not isinstance(payload, Mapping):
                return
            message = cast("Message", payload)
            if not message.get("guild_id"):
                guild_id = await guilds.channel_guild(message["channel_id"])
                if guild_id is None:
                    return
                message = cast("Message", {**message, "guild_id": guild_id})
            await pipeline.process(message)

        async def on_interaction(payload: object) -> None:
            if isinstance(payload, Interaction):
                await registry.handle_interaction(payload)

        async def on_member_add(payload: object) -> None:
            joined = join_event(payload)
            if joined is not None and registry.ready and not registry.closed:
                await events.member_joined(joined)

        async def on_member_remove(payload: object) -> None:
            left = leave_event(payload)
            if left is not None and registry.ready and not registry.closed:
                await events.member_left(left)

        async def on_message_update(payload: object) -> None:
            edited = edit_event(payload)
            if edited is not None and registry.ready and not registry.closed:
                await events.message_edited(edited)

        async def on_voice_state(payload: object) -> None:
            changed = voice_event(payload)
            if changed is not None and registry.ready and not registry.closed:
                await events.voice_changed(changed)

        bot.add_listener("READY", on_ready)
        bot.add_listener("GUILD_CREATE", on_guild_create)
        bot.add_listener("GUILD_DELETE", on_guild_delete)
        bot.add_listener("MESSAGE_CREATE", on_message)
        bot.add_listener("INTERACTION_CREATE", on_interaction)
        bot.add_listener("GUILD_MEMBER_ADD", on_member_add)
        bot.add_listener("GUILD_MEMBER_REMOVE", on_member_remove)
        bot.add_listener("MESSAGE_UPDATE", on_message_update)
        bot.add_listener("VOICE_STATE_UPDATE", on_voice_state)
        self._install_signals(loop)
        self._watch_supervisor(loop)
        log.info("Nex starts against %s with data in %s", self.settings.instance_url, self.settings.data_dir)
        gateway = loop.create_task(bot.start())
        waiter = loop.create_task(stop.wait())
        await asyncio.wait({gateway, waiter}, return_when=asyncio.FIRST_COMPLETED)
        registry.closed = True
        for closer in host.closers:
            try:
                await asyncio.wait_for(closer(), STOP_GRACE_SECONDS)
            except Exception:
                log.exception("closing a module failed")
        if health is not None:
            await health.close()
        if gateway.done():
            failure = None if gateway.cancelled() else gateway.exception()
            if isinstance(failure, GatewayFatalError) and failure.close_code == CloseCode.TOO_MANY_SESSIONS:
                log.error("%s", DUPLICATE_MESSAGE)
                self.exit_code = EXIT_DUPLICATE
            elif failure is not None:
                log.error("the gateway stopped: %s", failure)
                self.exit_code = EXIT_FATAL
        else:
            log.info("stopping Nex")
            bot.stop()
            try:
                await asyncio.wait_for(gateway, STOP_GRACE_SECONDS)
            except (asyncio.TimeoutError, GatewayFatalError, asyncio.CancelledError):
                gateway.cancel()
        stop.set()
        waiter.cancel()
        if scheduler_task is not None:
            try:
                await asyncio.wait_for(scheduler_task, STOP_GRACE_SECONDS)
            except asyncio.TimeoutError:
                scheduler_task.cancel()
        if events_task is not None:
            try:
                await asyncio.wait_for(events_task, STOP_GRACE_SECONDS)
            except asyncio.TimeoutError:
                events_task.cancel()
        await scheduler.drain()
        for task in list(self._tasks):
            task.cancel()
        return self.exit_code
