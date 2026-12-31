from __future__ import annotations

import asyncio
import inspect
import logging
from collections.abc import AsyncIterator, Awaitable, Callable, Iterable, Mapping, Sequence
from typing import Any, TypedDict, cast

from .builders import ContextMenuCommandBuilder, EmbedInput, LayoutInput, Limits, SlashCommandBuilder, message_body, validate_commands
from .cache import BotCache, LruMap
from .constants import DEFAULT_INTENTS, Opcode, gateway_url_of, require_secure_transport
from .durations import DurationInput, timeout_seconds
from .errors import BuilderError, GatewayFatalError, NotFoundError, VoiceError
from .files import FileInput
from .gateway import Connector, GatewayConnection, GatewayHooks, GatewayLink, GuildFilter, LinkSettings
from .interaction import Interaction, KeptAttachment, message_parts
from .models import (
    ApplicationCommand,
    AuditLogItem,
    BulkDeleteResult,
    Channel,
    ChannelKind,
    ChannelPermissionOverwrite,
    CommandSpec,
    CreateMessage,
    DmChannel,
    DmMessage,
    EditMessage,
    GuildBan,
    GuildMemberDetail,
    InteractionPayload,
    MemberUpdate,
    Message,
    OverwriteTarget,
    PermissionOverwrite,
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
from .router import AutoDeferInput, Cog, EventListener, Handler, InteractionRouter, RouterMessages
from .routes import RcordApi
from .voice import VoiceConnection, VoiceDriver, VoiceSession

Listener = Callable[[Any], object]
VoiceConnector = Callable[[str], Awaitable[Any]]
UserLike = str | Mapping[str, Any]
OverwriteTargetInput = str | Mapping[str, Any]
AUDIT_PAGE = 100


def id_of(target: UserLike) -> str:
    if isinstance(target, str):
        return target
    user: object = target.get("user")
    if isinstance(user, Mapping):
        return str(cast("Mapping[str, Any]", user)["id"])
    return str(target["id"])


def _typed_overwrite(overwrite: PermissionOverwrite) -> ChannelPermissionOverwrite:
    return {"id": overwrite["id"], "type": "role" if overwrite["type"] == 0 else "member", "allow": overwrite["allow"], "deny": overwrite["deny"]}


class BotOptions(TypedDict, total=False):
    intents: int
    gateway_url: str | None
    connect: Connector | None
    voice_connect: VoiceConnector | None
    transport: Transport | None
    logger: logging.Logger | None
    cache: bool
    max_cached_members: int
    rate_limit: RateLimit | bool
    on_rate_limit: Callable[[RateLimitEvent], None] | None
    sync_commands: bool
    router_messages: RouterMessages | None
    allow_insecure: bool
    clock: Callable[[], float] | None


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
        clock: Callable[[], float] | None = None,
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
        self.cache = self._create_cache(cache, max_cached_members)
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
        self._clock = clock
        self._dms: LruMap[str, str] = LruMap(1_000)
        self._synced = False
        self._ready_once = False
        self._ready = asyncio.Event()
        resolved_gateway = gateway_url or gateway_url_of(base_url)
        require_secure_transport(resolved_gateway, allow_insecure)
        self._gateway: GatewayLink = self._create_link(
            LinkSettings(resolved_gateway, self._token, intents, connect, self.log),
            GatewayHooks(
                advice=self.api.gateway_bot,
                dispatch=self._dispatch,
                shard_ready=self._identity,
                restored=self._voice_restored,
                restore_presence=lambda: self._spawn(self._restore_presence(), "presence restoration"),
                lost=self._voice_lost,
                emit=self._emit,
                ready=self._announce,
            ),
        )

    def _create_cache(self, enabled: bool, max_members: int) -> BotCache:
        return BotCache(self.api, enabled=enabled, max_members=max_members)

    def _create_link(self, link: LinkSettings, hooks: GatewayHooks) -> GatewayLink:
        return GatewayConnection(
            link.url,
            link.token,
            link.intents,
            hooks.dispatch,
            connect=link.connect,
            logger=link.logger,
            backoff_base=link.backoff_base,
            backoff_ceiling=link.backoff_ceiling,
            on_disconnect=lambda code, reason: hooks.lost(lambda guild_id: True),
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

    def slash(
        self, data: SlashCommandBuilder | CommandSpec, *, guild_id: str | None = None, cooldown: float = 0.0, auto_defer: AutoDeferInput = None
    ) -> Callable[[Handler], Handler]:
        def register(handler: Handler) -> Handler:
            self.commands.command(data, handler, guild_id=guild_id, cooldown=cooldown, auto_defer=auto_defer)
            return handler

        return register

    def user_command(
        self,
        data: str | ContextMenuCommandBuilder,
        *,
        guild_id: str | None = None,
        cooldown: float = 0.0,
        auto_defer: AutoDeferInput = None,
        default_member_permissions: int | None = None,
    ) -> Callable[[Handler], Handler]:
        def register(handler: Handler) -> Handler:
            self.commands.user_command(data, handler, guild_id=guild_id, cooldown=cooldown, auto_defer=auto_defer, default_member_permissions=default_member_permissions)
            return handler

        return register

    def message_command(
        self,
        data: str | ContextMenuCommandBuilder,
        *,
        guild_id: str | None = None,
        cooldown: float = 0.0,
        auto_defer: AutoDeferInput = None,
        default_member_permissions: int | None = None,
    ) -> Callable[[Handler], Handler]:
        def register(handler: Handler) -> Handler:
            self.commands.message_command(data, handler, guild_id=guild_id, cooldown=cooldown, auto_defer=auto_defer, default_member_permissions=default_member_permissions)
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

    async def register_commands(self, commands: Sequence[CommandSpec | SlashCommandBuilder | ContextMenuCommandBuilder], guild_id: str | None = None) -> list[ApplicationCommand]:
        specs = validate_commands([command.to_dict() if isinstance(command, (SlashCommandBuilder, ContextMenuCommandBuilder)) else command for command in commands])
        return await self.api.set_commands(self._require_application(), specs, guild_id)

    async def sync_commands(self) -> list[ApplicationCommand]:
        application_id = self._require_application()
        scoped = self.commands.specs()
        if sum(1 for specs in scoped.values() for spec in specs if spec.get("type", 1) == 1) > Limits.COMMANDS_PER_APPLICATION:
            raise BuilderError(f"an application registers at most {Limits.COMMANDS_PER_APPLICATION} slash commands")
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
        components: Iterable[LayoutInput] | None = None,
        reply_to: str | None = None,
        silent: bool = False,
        files: Sequence[FileInput] | None = None,
    ) -> Message:
        body = message_body(content, embeds, components)
        prepared, refs = await message_parts(files, None)
        payload: CreateMessage = {"content": body["content"]}
        if body["embeds"]:
            payload["embeds"] = body["embeds"]
        if body["components"]:
            payload["components"] = body["components"]
        if "flags" in body:
            payload["flags"] = body["flags"]
        if reply_to is not None:
            payload["reply_to"] = reply_to
        if silent:
            payload["silent"] = True
        if refs is not None:
            payload["attachments"] = refs
        return await self.api.send_message(channel_id, payload, prepared)

    async def edit_message(
        self,
        channel_id: str,
        message_id: str,
        content: str | None = None,
        *,
        embeds: Iterable[EmbedInput] | None = None,
        components: Iterable[LayoutInput] | None = None,
        files: Sequence[FileInput] | None = None,
        attachments: Sequence[KeptAttachment] | None = None,
    ) -> Message:
        body = message_body(content or "", embeds, components)
        prepared, refs = await message_parts(files, attachments, edit=True)
        payload: EditMessage = {}
        if content is not None:
            payload["content"] = content
        if embeds is not None:
            payload["embeds"] = body["embeds"]
        if components is not None:
            payload["components"] = body["components"]
        if "flags" in body:
            payload["flags"] = body["flags"]
        if refs is not None:
            payload["attachments"] = refs
        return await self.api.edit_message(channel_id, message_id, payload, prepared)

    async def open_dm(self, user: UserLike) -> DmChannel:
        user_id = id_of(user)
        channel = await self.api.open_dm(user_id)
        self._dms.set(user_id, channel["id"])
        return channel

    async def send_dm(
        self,
        user: UserLike,
        content: str = "",
        *,
        embeds: Iterable[EmbedInput] | None = None,
        components: Iterable[LayoutInput] | None = None,
        files: Sequence[FileInput] | None = None,
    ) -> DmMessage:
        body = message_body(content, embeds, components)
        if not content.strip() and not body["embeds"] and not body["components"] and not files:
            raise BuilderError("a direct message needs some text, an embed, a component or a file")
        prepared, refs = await message_parts(files, None)
        payload: CreateMessage = {"content": body["content"]}
        if body["embeds"]:
            payload["embeds"] = body["embeds"]
        if body["components"]:
            payload["components"] = body["components"]
        if "flags" in body:
            payload["flags"] = body["flags"]
        if refs is not None:
            payload["attachments"] = refs
        user_id = id_of(user)
        dm_id = self._dms.get(user_id)
        if dm_id is None:
            dm_id = (await self.open_dm(user_id))["id"]
        try:
            return await self.api.send_dm_message(dm_id, payload, prepared)
        except NotFoundError:
            self._dms.delete(user_id)
            raise

    async def _overwrite_target(self, channel_id: str, target: OverwriteTargetInput, wanted: OverwriteTarget | None) -> tuple[str, OverwriteTarget]:
        if not isinstance(target, str):
            kind: object = target.get("type")
            if kind in (0, 1, "role", "member") and "username" not in target:
                return str(target["id"]), "role" if kind in (0, "role") else "member"
            if isinstance(target.get("user"), Mapping):
                return id_of(target), "member"
            if "permissions" in target and "position" in target:
                return str(target["id"]), "role"
            return str(target["id"]), wanted or "member"
        if wanted is not None:
            return target, wanted
        channel = await self.cache.channel(channel_id)
        if target == channel["guild_id"]:
            return target, "role"
        roles = await self.cache.guild_roles(channel["guild_id"])
        return target, "role" if any(role["id"] == target for role in roles) else "member"

    async def set_permissions(
        self,
        channel_id: str,
        target: OverwriteTargetInput,
        *,
        allow: int = 0,
        deny: int = 0,
        type: OverwriteTarget | None = None,
        reason: str | None = None,
    ) -> ChannelPermissionOverwrite:
        target_id, kind = await self._overwrite_target(channel_id, target, type)
        written = await self.api.set_permissions(channel_id, target_id, 0 if kind == "role" else 1, allow=allow, deny=deny, reason=reason)
        return _typed_overwrite(written)

    async def remove_permissions(self, channel_id: str, target: OverwriteTargetInput, *, type: OverwriteTarget | None = None, reason: str | None = None) -> None:
        target_id, _ = await self._overwrite_target(channel_id, target, type)
        await self.api.delete_permissions(channel_id, target_id, reason=reason)

    async def permission_overwrites(self, channel_id: str) -> list[ChannelPermissionOverwrite]:
        channel = await self.api.channel(channel_id)
        return [_typed_overwrite(entry) for entry in channel.get("permission_overwrites", [])]

    async def audit_logs(
        self,
        guild_id: str,
        *,
        user: UserLike | None = None,
        action: str | None = None,
        target: UserLike | None = None,
        limit: int | None = 100,
        before: str | None = None,
        after: str | None = None,
        page_size: int = AUDIT_PAGE,
    ) -> AsyncIterator[AuditLogItem]:
        if not 1 <= page_size <= AUDIT_PAGE:
            raise BuilderError(f"an audit log page holds 1 to {AUDIT_PAGE} entries")
        remaining = -1 if limit is None else limit
        if remaining == 0:
            return
        ascending = after is not None
        while remaining != 0:
            asked = page_size if remaining < 0 else min(page_size, remaining)
            page = await self.api.audit_logs(
                guild_id,
                user_id=None if user is None else id_of(user),
                action_type=action,
                target_id=None if target is None else id_of(target),
                before=before,
                after=after,
                limit=asked,
            )
            users = {entry["id"]: entry for entry in page["users"]}
            for entry in page["entries"]:
                actor = entry["actor_id"]
                item: AuditLogItem = {**entry, "actor": None if actor is None else users.get(actor)}
                yield item
                remaining -= 1
                if remaining == 0:
                    return
            if len(page["entries"]) < asked or not page["entries"]:
                return
            last = page["entries"][-1]["id"]
            if ascending:
                after = last
            else:
                before = last

    async def create_thread(self, channel_id: str, message_id: str, name: str) -> Thread:
        return await self.api.create_thread(channel_id, message_id, name)

    async def bulk_delete(self, channel_id: str, messages: Iterable[str | Message], *, reason: str | None = None) -> BulkDeleteResult:
        ids = list(dict.fromkeys(entry if isinstance(entry, str) else entry["id"] for entry in messages))
        if not 2 <= len(ids) <= 100:
            raise BuilderError(f"a bulk delete takes 2 to 100 distinct messages, got {len(ids)}")
        return await self.api.bulk_delete(channel_id, ids, reason=reason)

    async def member(self, guild_id: str, user_id: str) -> GuildMemberDetail:
        return await self.cache.member(guild_id, user_id)

    async def add_role(self, guild_id: str, member: UserLike, role_id: str, *, reason: str | None = None) -> None:
        await self.api.add_role(guild_id, id_of(member), role_id, reason=reason)

    async def remove_role(self, guild_id: str, member: UserLike, role_id: str, *, reason: str | None = None) -> None:
        await self.api.remove_role(guild_id, id_of(member), role_id, reason=reason)

    async def kick(self, guild_id: str, member: UserLike, reason: str | None = None) -> None:
        await self.api.kick(guild_id, id_of(member), reason)

    async def ban(self, guild_id: str, member: UserLike, *, reason: str | None = None, delete_message_seconds: int | None = None) -> GuildBan:
        return await self.api.ban(guild_id, id_of(member), reason=reason, delete_message_seconds=delete_message_seconds)

    async def unban(self, guild_id: str, member: UserLike, *, reason: str | None = None) -> None:
        await self.api.unban(guild_id, id_of(member), reason=reason)

    async def timeout(self, guild_id: str, member: UserLike, duration: DurationInput | None, reason: str | None = None) -> MemberUpdate:
        if duration is None:
            return await self.untimeout(guild_id, member, reason)
        return await self.api.timeout(guild_id, id_of(member), timeout_seconds(duration), reason)

    async def untimeout(self, guild_id: str, member: UserLike, reason: str | None = None) -> MemberUpdate:
        return await self.api.timeout(guild_id, id_of(member), None, reason)

    async def create_channel(self, guild_id: str, name: str, kind: ChannelKind = "text", parent_id: str | None = None, *, reason: str | None = None) -> Channel:
        return await self.api.create_channel(guild_id, name, kind, parent_id=parent_id, reason=reason)

    async def create_voice_channel(
        self, guild_id: str, name: str, *, parent_id: str | None = None, user_limit: int | None = None, position: int | None = None, reason: str | None = None
    ) -> Channel:
        created = await self.api.create_channel(guild_id, name, "voice", parent_id=parent_id, reason=reason)
        if user_limit is None and position is None:
            return created
        return await self.api.edit_channel(created["id"], user_limit=user_limit, position=position, reason=reason)

    async def create_category(self, guild_id: str, name: str, *, position: int | None = None, reason: str | None = None) -> Channel:
        created = await self.api.create_channel(guild_id, name, "category", reason=reason)
        return created if position is None else await self.api.edit_channel(created["id"], position=position, reason=reason)

    async def edit_channel(
        self,
        channel_id: str,
        *,
        name: str | None = None,
        position: int | None = None,
        topic: str | None = None,
        slowmode_secs: int | None = None,
        user_limit: int | None = None,
        parent_id: str | None = None,
        detach: bool = False,
        reason: str | None = None,
    ) -> Channel:
        return await self.api.edit_channel(
            channel_id,
            name=name,
            position=position,
            topic=topic,
            slowmode_secs=slowmode_secs,
            user_limit=user_limit,
            parent_id=parent_id,
            detach=detach,
            reason=reason,
        )

    async def delete_channel(self, channel_id: str, *, reason: str | None = None) -> None:
        await self.api.delete_channel(channel_id, reason=reason)

    async def react(self, channel_id: str, message_id: str, emoji: str) -> list[ReactionSummary]:
        return await self.api.react(channel_id, message_id, emoji)

    def voice_connection(self, guild_id: str) -> VoiceConnection | None:
        return self._voice.get(guild_id)

    @property
    def voice_connections(self) -> list[VoiceConnection]:
        return list(self._voice.values())

    def _voice_driver(self, guild_id: str) -> VoiceDriver:
        async def send_state(target: str, channel_id: str | None, self_mute: bool, self_deaf: bool) -> bool:
            return await self._gateway.send(
                Opcode.VOICE_STATE_UPDATE,
                {"guild_id": target, "channel_id": channel_id, "self_mute": self_mute, "self_deaf": self_deaf},
                target,
            )

        async def open_session(update: VoiceServerUpdate) -> VoiceSession:
            return await VoiceSession.open(self.rest.base_url, self._token, update, logger=self.log, connect=self._voice_connect)

        def forget(connection: VoiceConnection) -> None:
            if self._voice.get(connection.guild_id) is connection:
                del self._voice[connection.guild_id]

        return VoiceDriver(self.log, send_state, open_session, lambda: self._gateway.connected_for(guild_id), forget)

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
        if not self._gateway.connected_for(guild_id):
            raise VoiceError("the gateway is not connected")
        existing = self._voice.get(guild_id)
        if existing is not None and existing.status not in ("destroyed", "disconnected"):
            return await existing.move(channel_id)
        connection = VoiceConnection(
            guild_id,
            channel_id,
            self._voice_driver(guild_id),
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
        return await self._gateway.send(Opcode.VOICE_STATE_UPDATE, {"guild_id": guild_id, "channel_id": None, "self_mute": False, "self_deaf": False}, guild_id)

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

    def _voice_lost(self, covers: GuildFilter) -> None:
        for connection in list(self._voice.values()):
            if covers(connection.guild_id):
                connection.gateway_lost()

    def _voice_restored(self, covers: GuildFilter) -> None:
        for connection in list(self._voice.values()):
            if covers(connection.guild_id):
                self._spawn(connection.gateway_restored(), "voice reconnection")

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
            channel_id = refusal.get("channel_id")
            target = self._voice.get(guild_id) if guild_id else None
            if target is None and channel_id:
                target = next((entry for entry in self._voice.values() if entry.channel_id == channel_id), None)
            if target is None:
                waiting = [entry for entry in self._voice.values() if entry.status in ("connecting", "reconnecting")]
                target = waiting[0] if len(waiting) == 1 else None
            if target is None:
                self.log.warning("voice refusal %s could not be matched to one voice connection: %s", refusal["code"], refusal["message"])
            else:
                target.refuse(refusal)
        elif event == "VOICE_STATE_UPDATE":
            state = cast("VoiceState", data)
            guild_id = state.get("guild_id")
            if self.user is not None and state["user_id"] == self.user["id"] and guild_id and state.get("channel_id") is None:
                removed = self._voice.get(guild_id)
                if removed is not None:
                    removed.observe_removal()

    def _identity(self, ready: ReadyPayload) -> None:
        self.user = ready["user"]
        application = ready.get("application")
        self.application_id = None if application is None else application["id"]
        self.intents = 0 if application is None else application["intents"]
        self.cache.reset(ready)

    def _emit(self, event: str, value: Any) -> None:
        for listener in list(self._listeners.get(event, [])):
            self._call(listener, value, event)

    def _announce(self, ready: ReadyPayload) -> None:
        self.log.info("connected as %s", ready["user"]["username"])
        self._emit("READY", ready)
        self._spawn(self._after_ready(), "command synchronisation")

    def _dispatch(self, event: str, data: Any) -> None:
        value: Any = data
        if event == "READY":
            ready = cast("ReadyPayload", data)
            self._identity(ready)
            self.log.info("connected as %s", ready["user"]["username"])
            self._spawn(self._restore_presence(), "presence restoration")
            if self._ready_once:
                self._voice_restored(lambda guild_id: True)
            self._ready_once = True
        elif event == "RESUMED":
            self._spawn(self._restore_presence(), "presence restoration")
            self._voice_restored(lambda guild_id: True)
        else:
            self.cache.apply(event, data)
        if event == "GUILD_DELETE" and isinstance(data, Mapping):
            left = self._voice.get(str(cast("Mapping[str, Any]", data).get("id", "")))
            if left is not None:
                left.guild_left()
        elif event == "GUILD_MEMBER_REMOVE" and isinstance(data, Mapping) and self.user is not None:
            removal = cast("Mapping[str, Any]", data)
            if removal.get("user_id") == self.user["id"]:
                removed_from = self._voice.get(str(removal.get("guild_id", "")))
                if removed_from is not None:
                    removed_from.guild_left()
        if event in ("VOICE_SERVER_UPDATE", "VOICE_STATE_REFUSED", "VOICE_STATE_UPDATE"):
            self._voice_event(event, data)
        if event == "INTERACTION_CREATE":
            interaction = Interaction(
                cast("InteractionPayload", data),
                self.rest,
                clock=self._clock,
                on_auto_defer_error=lambda error: self.log.warning("automatic defer failed: %s", error),
            )
            if self.commands.handles(interaction):
                self._spawn(self.commands.dispatch(interaction, self.log), "interaction routing")
                return
            value = interaction
        self._emit(event, value)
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

