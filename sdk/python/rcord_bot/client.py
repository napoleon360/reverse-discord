from __future__ import annotations

import asyncio
import inspect
import logging
from collections.abc import Awaitable, Callable, Iterable, Sequence
from typing import Any, cast

from .builders import EmbedInput, Limits, RowInput, SlashCommandBuilder, message_body, validate_commands
from .cache import BotCache
from .constants import DEFAULT_INTENTS, Opcode, TimeoutDuration, gateway_url_of, require_secure_transport
from .errors import BuilderError, GatewayFatalError, VoiceError
from .gateway import Connector, GatewayConnection
from .interaction import Interaction
from .models import (
    ApplicationCommand,
    BulkDeleteResult,
    Channel,
    ChannelKind,
    ChannelOverwrite,
    CommandSpec,
    CreateMessage,
    EditMessage,
    GuildBan,
    GuildMemberDetail,
    InteractionPayload,
    MemberUpdate,
    Message,
    OverwriteTarget,
    PresenceUpdate,
    ReactionSummary,
    ReadyPayload,
    Thread,
    User,
    VoiceServerUpdate,
    VoiceState,
    VoiceStateRefused,
)
from .rest import RateLimit, RateLimitEvent, RestClient, Transport
from .router import Cog, EventListener, Handler, InteractionRouter, RouterMessages
from .routes import RcordApi
from .voice import VoiceConnection, VoiceDriver, VoiceSession

Listener = Callable[[Any], object]
VoiceConnector = Callable[[str], Awaitable[Any]]


class RcordBot:
    def __init__(
        self,
        token: str,
        base_url: str,
        *,
        intents: int = DEFAULT_INTENTS,
        gateway_url: str | None = None,
        connect: Connector | None = None,
        voice_connect: VoiceConnector | None = None,
        transport: Transport | None = None,
        logger: logging.Logger | None = None,
        cache: bool = True,
        max_cached_members: int = 10_000,
        rate_limit: RateLimit | bool = True,
        on_rate_limit: Callable[[RateLimitEvent], None] | None = None,
        sync_commands: bool = False,
        router_messages: RouterMessages | None = None,
        allow_insecure: bool = False,
    ) -> None:
        if not token.strip():
            raise ValueError("a bot token is required")
        self.log = logger or logging.getLogger("rcord_bot")
        self._token = token.strip()
        self.rest = RestClient(
            base_url,
            self._token,
            transport=transport,
            rate_limit=rate_limit,
            on_rate_limit=on_rate_limit,
            allow_insecure=allow_insecure,
        )
        self.api = RcordApi(self.rest)
        self.cache = BotCache(self.api, enabled=cache, max_members=max_cached_members)
        self.commands = InteractionRouter(router_messages)
        self.user: User | None = None
        self.application_id: str | None = None
        self.intents = 0
        self._listeners: dict[str, list[Listener]] = {}
        self._fatal: list[Listener] = []
        self._tasks: set[asyncio.Task[Any]] = set()
        self._voice: dict[str, VoiceConnection] = {}
        self._voice_connect = voice_connect
        self._cogs: dict[str, Cog] = {}
        self._cog_listeners: dict[str, list[tuple[str, Listener]]] = {}
        self._presence: PresenceUpdate | None = None
        self._sync_on_ready = sync_commands
        self._synced = False
        self._ready_once = False
        self._ready = asyncio.Event()
        resolved_gateway = gateway_url or gateway_url_of(base_url)
        require_secure_transport(resolved_gateway, allow_insecure)
        self._gateway = GatewayConnection(
            resolved_gateway,
            self._token,
            intents,
            self._dispatch,
            connect=connect,
            logger=self.log,
            on_disconnect=self._gateway_dropped,
        )

    @property
    def session_id(self) -> str | None:
        return self._gateway.session_id

    @property
    def latency(self) -> float | None:
        return self._gateway.latency

    @property
    def connected(self) -> bool:
        return self._gateway.connected

    @property
    def cogs(self) -> list[str]:
        return list(self._cogs)

    def add_listener(self, event: str, listener: Listener) -> Listener:
        self._listeners.setdefault(event, []).append(listener)
        return listener

    def remove_listener(self, event: str, listener: Listener) -> None:
        listed = self._listeners.get(event, [])
        if listener in listed:
            listed.remove(listener)

    def on(self, event: str) -> Callable[[Listener], Listener]:
        def register(listener: Listener) -> Listener:
            return self.add_listener(event, listener)

        return register

    def on_ready(self, listener: Listener) -> Listener:
        return self.add_listener("READY", listener)

    def on_message(self, listener: Listener) -> Listener:
        return self.add_listener("MESSAGE_CREATE", listener)

    def on_interaction(self, listener: Listener) -> Listener:
        return self.add_listener("INTERACTION_CREATE", listener)

    def on_fatal(self, listener: Listener) -> Listener:
        self._fatal.append(listener)
        return listener

    async def wait_for(self, event: str, check: Callable[[Any], bool] | None = None, timeout: float = 30.0) -> Any:
        future: asyncio.Future[Any] = asyncio.get_running_loop().create_future()

        def watcher(value: Any) -> None:
            if not future.done() and (check is None or check(value)):
                future.set_result(value)

        self.add_listener(event, watcher)
        try:
            return await asyncio.wait_for(future, timeout)
        finally:
            self.remove_listener(event, watcher)

    async def wait_until_ready(self, timeout: float = 30.0) -> None:
        await asyncio.wait_for(self._ready.wait(), timeout)

    def slash(self, data: SlashCommandBuilder | CommandSpec, *, guild_id: str | None = None, cooldown: float = 0.0) -> Callable[[Handler], Handler]:
        def register(handler: Handler) -> Handler:
            self.commands.command(data, handler, guild_id=guild_id, cooldown=cooldown)
            return handler

        return register

    def button(self, prefix: str) -> Callable[[Handler], Handler]:
        def register(handler: Handler) -> Handler:
            self.commands.route("button", prefix, handler)
            return handler

        return register

    def select(self, prefix: str) -> Callable[[Handler], Handler]:
        def register(handler: Handler) -> Handler:
            self.commands.route("select", prefix, handler)
            return handler

        return register

    def modal(self, prefix: str) -> Callable[[Handler], Handler]:
        def register(handler: Handler) -> Handler:
            self.commands.route("modal", prefix, handler)
            return handler

        return register

    async def add_cog(self, cog: Cog) -> None:
        if cog.name in self._cogs:
            raise BuilderError(f"the cog {cog.name} is already loaded")
        self.commands.add_cog(cog)
        cog.attach(self)
        bound: list[tuple[str, Listener]] = []
        for entry in type(cog).declared:
            if isinstance(entry, EventListener):
                handler = self._bind_event(entry.callback, cog)
                self.add_listener(entry.event, handler)
                bound.append((entry.event, handler))
        self._cogs[cog.name] = cog
        self._cog_listeners[cog.name] = bound
        try:
            await cog.cog_load()
        except Exception:
            self._detach(cog)
            raise

    def _detach(self, cog: Cog) -> None:
        self.commands.remove_cog(cog.name)
        for event, handler in self._cog_listeners.pop(cog.name, []):
            self.remove_listener(event, handler)
        self._cogs.pop(cog.name, None)
        cog.attach(None)

    def _bind_event(self, callback: Callable[[Any, Any], Awaitable[object]], cog: Cog) -> Listener:
        async def bound(value: Any) -> object:
            return await callback(cog, value)

        return bound

    async def remove_cog(self, name: str) -> bool:
        cog = self._cogs.get(name)
        if cog is None:
            return False
        await cog.cog_unload()
        self._detach(cog)
        return True

    async def set_presence(self, presence: PresenceUpdate) -> bool:
        self._presence = {**(self._presence or {}), **presence}
        return await self._gateway.send(Opcode.PRESENCE_UPDATE, dict(presence))

    async def _restore_presence(self) -> None:
        if self._presence is not None:
            await self._gateway.send(Opcode.PRESENCE_UPDATE, dict(self._presence))

    def _require_application(self) -> str:
        if self.application_id is None:
            raise RuntimeError("the application id is known after READY: call this from on_ready")
        return self.application_id

    async def register_commands(self, commands: Sequence[CommandSpec | SlashCommandBuilder], guild_id: str | None = None) -> list[ApplicationCommand]:
        specs = validate_commands([command.to_dict() if isinstance(command, SlashCommandBuilder) else command for command in commands])
        return await self.api.set_commands(self._require_application(), specs, guild_id)

    async def sync_commands(self) -> list[ApplicationCommand]:
        application_id = self._require_application()
        scoped = self.commands.specs()
        if sum(len(specs) for specs in scoped.values()) > Limits.COMMANDS_PER_APPLICATION:
            raise BuilderError(f"an application registers at most {Limits.COMMANDS_PER_APPLICATION} commands")
        registered = await self.api.set_commands(application_id, validate_commands(scoped.get(None, [])))
        for guild_id, specs in scoped.items():
            if guild_id is not None:
                registered.extend(await self.api.set_commands(application_id, validate_commands(specs), guild_id))
        self._synced = True
        return registered

    async def send_message(
        self,
        channel_id: str,
        content: str = "",
        *,
        embeds: Iterable[EmbedInput] | None = None,
        components: Iterable[RowInput] | None = None,
        reply_to: str | None = None,
        silent: bool = False,
    ) -> Message:
        body = message_body(content, embeds, components)
        payload: CreateMessage = {"content": body["content"]}
        if body["embeds"]:
            payload["embeds"] = body["embeds"]
        if body["components"]:
            payload["components"] = body["components"]
        if reply_to is not None:
            payload["reply_to"] = reply_to
        if silent:
            payload["silent"] = True
        return await self.api.send_message(channel_id, payload)

    async def edit_message(
        self,
        channel_id: str,
        message_id: str,
        content: str | None = None,
        *,
        embeds: Iterable[EmbedInput] | None = None,
        components: Iterable[RowInput] | None = None,
    ) -> Message:
        body = message_body(content or "", embeds, components)
        payload: EditMessage = {}
        if content is not None:
            payload["content"] = content
        if embeds is not None:
            payload["embeds"] = body["embeds"]
        if components is not None:
            payload["components"] = body["components"]
        return await self.api.edit_message(channel_id, message_id, payload)

    async def create_thread(self, channel_id: str, message_id: str, name: str) -> Thread:
        return await self.api.create_thread(channel_id, message_id, name)

    async def bulk_delete(self, channel_id: str, message_ids: Iterable[str]) -> BulkDeleteResult:
        return await self.api.bulk_delete(channel_id, message_ids)

    async def member(self, guild_id: str, user_id: str) -> GuildMemberDetail:
        return await self.cache.member(guild_id, user_id)

    async def add_role(self, guild_id: str, user_id: str, role_id: str) -> None:
        await self.api.add_role(guild_id, user_id, role_id)

    async def remove_role(self, guild_id: str, user_id: str, role_id: str) -> None:
        await self.api.remove_role(guild_id, user_id, role_id)

    async def kick(self, guild_id: str, user_id: str, reason: str | None = None) -> None:
        await self.api.kick(guild_id, user_id, reason)

    async def ban(self, guild_id: str, user_id: str, *, reason: str | None = None, delete_message_seconds: int | None = None) -> GuildBan:
        return await self.api.ban(guild_id, user_id, reason=reason, delete_message_seconds=delete_message_seconds)

    async def unban(self, guild_id: str, user_id: str) -> None:
        await self.api.unban(guild_id, user_id)

    async def timeout(self, guild_id: str, user_id: str, duration_secs: TimeoutDuration | None, reason: str | None = None) -> MemberUpdate:
        return await self.api.timeout(guild_id, user_id, duration_secs, reason)

    async def create_channel(self, guild_id: str, name: str, kind: ChannelKind = "text", parent_id: str | None = None) -> Channel:
        return await self.api.create_channel(guild_id, name, kind, parent_id=parent_id)

    async def delete_channel(self, channel_id: str) -> None:
        await self.api.delete_channel(channel_id)

    async def set_permission(self, channel_id: str, target_id: str, target_kind: OverwriteTarget, allow: int, deny: int = 0) -> ChannelOverwrite:
        return await self.api.set_overwrite(channel_id, target_id, target_kind, allow=allow, deny=deny)

    async def react(self, channel_id: str, message_id: str, emoji: str) -> list[ReactionSummary]:
        return await self.api.react(channel_id, message_id, emoji)

    def voice_connection(self, guild_id: str) -> VoiceConnection | None:
        return self._voice.get(guild_id)

    def _voice_driver(self) -> VoiceDriver:
        async def send_state(guild_id: str, channel_id: str | None, self_mute: bool, self_deaf: bool) -> bool:
            return await self._gateway.send(
                Opcode.VOICE_STATE_UPDATE,
                {"guild_id": guild_id, "channel_id": channel_id, "self_mute": self_mute, "self_deaf": self_deaf},
            )

        async def open_session(update: VoiceServerUpdate) -> VoiceSession:
            return await VoiceSession.open(self.rest.base_url, self._token, update, logger=self.log, connect=self._voice_connect)

        def forget(connection: VoiceConnection) -> None:
            if self._voice.get(connection.guild_id) is connection:
                del self._voice[connection.guild_id]

        return VoiceDriver(self.log, send_state, open_session, lambda: self._gateway.connected, forget)

    async def join_voice(
        self,
        guild_id: str,
        channel_id: str,
        *,
        self_mute: bool = False,
        self_deaf: bool = False,
        timeout: float = 10.0,
        auto_reconnect: bool = True,
        max_reconnects: int = 3,
    ) -> VoiceConnection:
        if not self._gateway.connected:
            raise VoiceError("the gateway is not connected")
        existing = self._voice.get(guild_id)
        if existing is not None and existing.status not in ("destroyed", "disconnected"):
            return await existing.move(channel_id)
        for other in list(self._voice.values()):
            other.destroy()
        connection = VoiceConnection(
            guild_id,
            channel_id,
            self._voice_driver(),
            self_mute=self_mute,
            self_deaf=self_deaf,
            timeout=timeout,
            auto_reconnect=auto_reconnect,
            max_reconnects=max_reconnects,
        )
        self._voice[guild_id] = connection
        if not await connection.request():
            connection.destroy()
            raise VoiceError("the gateway is not connected")
        return await connection.wait_until_ready(timeout)

    async def leave_voice(self, guild_id: str) -> bool:
        connection = self._voice.get(guild_id)
        if connection is not None:
            return await connection.disconnect()
        return await self._gateway.send(Opcode.VOICE_STATE_UPDATE, {"guild_id": guild_id, "channel_id": None, "self_mute": False, "self_deaf": False})

    def _spawn(self, work: Awaitable[object], label: str) -> None:
        async def guarded() -> None:
            try:
                await work
            except Exception:
                self.log.exception("%s failed", label)

        task = asyncio.get_running_loop().create_task(guarded())
        self._tasks.add(task)
        task.add_done_callback(self._tasks.discard)

    def _call(self, listener: Listener, value: Any, event: str) -> None:
        async def run() -> None:
            outcome = listener(value)
            if inspect.isawaitable(outcome):
                await cast("Awaitable[object]", outcome)

        self._spawn(run(), f"listener for {event}")

    def _gateway_dropped(self, code: int, reason: str) -> None:
        for connection in self._voice.values():
            connection.gateway_lost()

    def _voice_event(self, event: str, data: Any) -> None:
        if event == "VOICE_SERVER_UPDATE":
            update = cast("VoiceServerUpdate", data)
            connection = self._voice.get(update["guild_id"])
            if connection is None:
                self.log.warning("ignored a voice ticket for guild %s: no voice connection is open there", update["guild_id"])
                return
            self._spawn(connection.accept(update), "voice connection")
        elif event == "VOICE_STATE_REFUSED":
            refusal = cast("VoiceStateRefused", data)
            guild_id = refusal.get("guild_id")
            target = self._voice.get(guild_id) if guild_id else None
            if target is None:
                target = next((entry for entry in self._voice.values() if entry.status in ("connecting", "reconnecting")), None)
            if target is not None:
                target.refuse(refusal)
        elif event == "VOICE_STATE_UPDATE":
            state = cast("VoiceState", data)
            guild_id = state.get("guild_id")
            if self.user is not None and state["user_id"] == self.user["id"] and guild_id and state.get("channel_id") is None:
                removed = self._voice.get(guild_id)
                if removed is not None:
                    removed.observe_removal()

    def _dispatch(self, event: str, data: Any) -> None:
        value: Any = data
        if event == "READY":
            ready = cast("ReadyPayload", data)
            self.user = ready["user"]
            application = ready.get("application")
            self.application_id = None if application is None else application["id"]
            self.intents = 0 if application is None else application["intents"]
            self.cache.reset(ready)
            self.log.info("connected as %s", self.user["username"])
            self._spawn(self._restore_presence(), "presence restoration")
            if self._ready_once:
                for connection in self._voice.values():
                    self._spawn(connection.gateway_restored(), "voice reconnection")
            self._ready_once = True
        elif event == "RESUMED":
            self._spawn(self._restore_presence(), "presence restoration")
            for connection in self._voice.values():
                self._spawn(connection.gateway_restored(), "voice reconnection")
        else:
            self.cache.apply(event, data)
        if event in ("VOICE_SERVER_UPDATE", "VOICE_STATE_REFUSED", "VOICE_STATE_UPDATE"):
            self._voice_event(event, data)
        if event == "INTERACTION_CREATE":
            interaction = Interaction(cast("InteractionPayload", data), self.rest)
            if self.commands.handles(interaction):
                self._spawn(self.commands.dispatch(interaction, self.log), "interaction routing")
                return
            value = interaction
        for listener in list(self._listeners.get(event, [])):
            self._call(listener, value, event)
        if event == "READY":
            self._spawn(self._after_ready(), "command synchronisation")

    async def _after_ready(self) -> None:
        try:
            if self._sync_on_ready and not self._synced:
                registered = await self.sync_commands()
                self.log.info("%d command(s) synchronised", len(registered))
        finally:
            self._ready.set()

    async def start(self) -> None:
        try:
            await self._gateway.run()
        except GatewayFatalError as error:
            self.log.error("%s", error)
            for connection in list(self._voice.values()):
                connection.destroy()
            for listener in list(self._fatal):
                outcome = listener(error)
                if inspect.isawaitable(outcome):
                    await cast("Awaitable[object]", outcome)
            raise

    def stop(self) -> None:
        for connection in list(self._voice.values()):
            connection.destroy()
        self._gateway.stop()

    def run(self) -> None:
        try:
            asyncio.run(self.start())
        except KeyboardInterrupt:
            self.stop()

