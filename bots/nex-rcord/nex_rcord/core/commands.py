from __future__ import annotations

import asyncio
import hashlib
import json
import logging
import math
import secrets
import time
from collections.abc import Awaitable, Callable, Iterable, Sequence
from dataclasses import dataclass
from typing import Literal, cast

from rcord_bot import (
    ContextMenuCommandBuilder,
    ForbiddenError,
    Interaction,
    InteractionExpiredError,
    ModalBuilder,
    NotFoundError,
    Permissions,
    RateLimitError,
    RcordApiError,
    SlashCommandBuilder,
    SubcommandBuilder,
    SubcommandGroupBuilder,
)
from rcord_bot.builders import EmbedInput, RowInput
from rcord_bot.files import FileInput
from rcord_bot.models import CommandChoice, CommandSpec, Message

from ..ui import Panel, PanelId, PublicId, failure, is_nex_id, is_public_id, panel_id, read_panel_id, read_public_id, refusal
from .access import Access
from .errors import CooldownActive, InvalidArgument, MissingPermissions, NexError, UsageError
from .i18n import Catalog, resolve_locale
from .mentions import AllowedMentions
from .outbox import Outbox
from .ownership import CORE, OwnedMap, Rank, Restore
from .parsers import parse_dur
from .permissions import names_of
from .sanctions import Sanctions
from .store import Store
from .translate import TranslationHub

ParamKind = Literal["member", "members", "duration", "text", "word", "integer", "channel", "role", "boolean"]
Source = Literal["slash", "user_menu", "message_menu", "component", "modal"]
COOLDOWN_MIN = 3.0
COOLDOWN_MAX = 30.0
MEMBER_SLOTS = 5
CLOSE_ROUTE = "panel:close"
CHOICES_MAX = 25
ROOT_PERMISSIONS: dict[str, int] = {"config": Permissions.MANAGE_GUILD, "owner": Permissions.ADMINISTRATOR}
GUARD_MARGIN = 1.5
AnswerMode = Literal["reply", "update", "modal"]
DM_CONTEXTS: tuple[Literal["guild", "bot_dm"], ...] = ("guild", "bot_dm")


class DeadlineGuard:
    def __init__(self, interaction: Interaction, mode: AnswerMode, logger: logging.Logger) -> None:
        self._interaction = interaction
        self._log = logger
        self._handle: asyncio.TimerHandle | None = None
        self._task: asyncio.Task[object] | None = None
        self.mode: AnswerMode = mode
        if mode == "reply":
            interaction.auto_defer(ephemeral=True, margin=GUARD_MARGIN)
        elif mode == "update":
            wait = max(0.0, interaction.expires_in - GUARD_MARGIN)
            self._handle = asyncio.get_running_loop().call_later(wait, self._fire)

    @property
    def fired(self) -> bool:
        return self._task is not None

    def _fire(self) -> None:
        self._handle = None
        if self._interaction.state != "pending":
            return
        self._task = asyncio.get_running_loop().create_task(self._interaction.defer_update())
        self._task.add_done_callback(self._settled)

    def _settled(self, task: asyncio.Task[object]) -> None:
        if not task.cancelled() and task.exception() is not None:
            self._log.warning("deferring the update of interaction %s failed: %s", self._interaction.id, task.exception())

    def cancel(self) -> None:
        if self._handle is not None:
            self._handle.cancel()
            self._handle = None

    async def settle(self) -> bool:
        self.cancel()
        task = self._task
        if task is None:
            return False
        try:
            await task
        except Exception:
            return False
        return True


@dataclass(frozen=True)
class Param:
    name: str
    kind: ParamKind
    required: bool = False
    choices: tuple[str, ...] = ()
    autocomplete: bool = False
    min_value: int | None = None
    max_value: int | None = None
    max_length: int | None = None

    def slots(self) -> tuple[str, ...]:
        if self.kind != "members":
            return (self.name,)
        stem = self.name.removesuffix("s")
        return tuple(f"{stem}{index}" for index in range(1, MEMBER_SLOTS + 1))


class Args:
    def __init__(self, values: dict[str, object] | None = None) -> None:
        self._values: dict[str, object] = dict(values or {})

    def has(self, name: str) -> bool:
        return self._values.get(name) is not None

    def text(self, name: str) -> str | None:
        value = self._values.get(name)
        return value if isinstance(value, str) else None

    def integer(self, name: str) -> int | None:
        value = self._values.get(name)
        return value if isinstance(value, int) and not isinstance(value, bool) else None

    def boolean(self, name: str) -> bool | None:
        value = self._values.get(name)
        return value if isinstance(value, bool) else None

    def member(self, name: str) -> str | None:
        value = self._values.get(name)
        if isinstance(value, list):
            listed = cast("list[object]", value)
            first = listed[0] if listed else None
            return first if isinstance(first, str) else None
        return value if isinstance(value, str) else None

    def members(self, name: str) -> list[str]:
        value = self._values.get(name)
        if isinstance(value, list):
            return [entry for entry in cast("list[object]", value) if isinstance(entry, str)]
        return [value] if isinstance(value, str) else []

    def duration(self, name: str) -> int | None:
        return self.integer(name)

    def channel(self, name: str) -> str | None:
        return self.text(name)

    def role(self, name: str) -> str | None:
        return self.text(name)


@dataclass
class Services:
    store: Store
    catalog: Catalog
    access: Access
    outbox: Outbox
    sanctions: Sanctions
    translation: TranslationHub
    log: logging.Logger
    clock: Callable[[], float] = time.time

    def locale_for(self, guild_id: str, user_id: str) -> str:
        return resolve_locale(self.store.user_locale(user_id), self.store.settings(guild_id).locale)


class Context:
    def __init__(
        self,
        services: Services,
        *,
        guild_id: str,
        channel_id: str,
        author_id: str,
        source: Source,
        interaction: Interaction | None = None,
        command: Command | None = None,
        dm_id: str | None = None,
    ) -> None:
        self.services = services
        self.guild_id = guild_id
        self.channel_id = channel_id
        self.dm_id = dm_id
        self.author_id = author_id
        self.source: Source = source
        self.interaction = interaction
        self.command = command
        self.locale = services.locale_for(guild_id, author_id)
        self.guard: DeadlineGuard | None = None
        self.panel: PanelId | None = None
        self.public: PublicId | None = None

    @property
    def in_dm(self) -> bool:
        return self.dm_id is not None

    def t(self, key: str, **values: object) -> str:
        return self.services.catalog.text(self.locale, key, **values)

    def pid(self, group: str, action: str, *args: object) -> str:
        return panel_id(group, action, *args, owner=self.author_id, now=self.services.clock())

    async def show(self, panel: Panel, *, ephemeral: bool = True) -> Message:
        return await self.answer(panel.content, embeds=panel.embeds, components=panel.rows, ephemeral=ephemeral)

    async def replace(self, panel: Panel) -> Message:
        return await self.update(panel.content, embeds=panel.embeds, components=panel.rows)

    async def answer(
        self,
        content: str = "",
        *,
        embeds: Iterable[EmbedInput] | None = None,
        components: Iterable[RowInput] | None = None,
        files: Sequence[FileInput] | None = None,
        ephemeral: bool = False,
        allowed: AllowedMentions | None = None,
    ) -> Message:
        if self.interaction is None:
            raise RuntimeError("an answer needs an interaction")
        await self.settle()
        return await self.services.outbox.respond(self.interaction, content, embeds=embeds, components=components, files=files, ephemeral=ephemeral and not files, allowed=allowed)

    async def update(self, content: str = "", *, embeds: Iterable[EmbedInput] | None = None, components: Iterable[RowInput] | None = None) -> Message:
        if self.interaction is None:
            raise RuntimeError("only a component interaction updates its message")
        if await self.settle():
            return await self.services.outbox.edit_original(self.interaction, content, embeds=embeds, components=components)
        return await self.services.outbox.update(self.interaction, content, embeds=embeds, components=components)

    async def settle(self) -> bool:
        return False if self.guard is None else await self.guard.settle()

    async def defer(self, *, ephemeral: bool = False) -> None:
        if self.interaction is not None and self.interaction.state == "pending":
            await self.interaction.defer(ephemeral=ephemeral)

    async def acknowledge(self) -> None:
        if await self.settle():
            return
        if self.interaction is not None and self.interaction.state == "pending":
            await self.interaction.defer_update()

    async def modal(self, modal: ModalBuilder) -> None:
        if self.interaction is None:
            raise RuntimeError("a modal needs an interaction")
        await self.settle()
        await self.interaction.show_modal(modal)

    async def require(self, *options: int, moderator_roles: bool = False) -> None:
        if not options:
            return
        if self.in_dm:
            raise NexError("errors.server_only")
        if await self.services.access.has_any(self.guild_id, self.author_id, options, moderator_roles=moderator_roles):
            return
        raise MissingPermissions(options[0], for_bot=False)

    async def require_bot(self, bits: int, channel: str | None = None) -> None:
        if self.in_dm:
            raise NexError("errors.server_only")
        lacking = await self.services.access.bot_missing(self.guild_id, bits, channel)
        if lacking:
            raise MissingPermissions(lacking, for_bot=True, channel=channel is not None)

    async def is_admin(self) -> bool:
        if self.in_dm:
            return False
        return await self.services.access.is_admin(self.guild_id, self.author_id)


Handler = Callable[[Context, Args], Awaitable[None]]
Completer = Callable[[Context, str, str], Awaitable[list[CommandChoice]]]
MenuHandler = Callable[[Context], Awaitable[None]]
RouteHandler = Callable[[Context, list[str]], Awaitable[None]]


@dataclass(frozen=True)
class MenuInfo:
    kind: int
    name: str
    permissions: tuple[int, ...] = ()
    moderator_roles: bool = False


@dataclass(frozen=True)
class Command:
    path: tuple[str, ...]
    handler: Handler
    params: tuple[Param, ...] = ()
    permissions: tuple[int, ...] = ()
    moderator_roles: bool = False
    owner_only: bool = False
    bot_owner_only: bool = False
    bot_permissions: int = 0
    cooldown: float = COOLDOWN_MIN
    completer: Completer | None = None
    dm: bool = False

    @property
    def key(self) -> str:
        return ".".join(self.path)


def _placeholder(t: Callable[..., str], param: Param) -> str:
    if param.choices:
        return "|".join(param.choices)
    return t(f"syntax.{param.kind}")


def syntax(command: Command, t: Callable[..., str]) -> str:
    parts = ["/" + " ".join(command.path)]
    for param in _ordered(command.params):
        token = f"{param.slots()[0]}:{_placeholder(t, param)}"
        parts.append(token if param.required else f"[{token}]")
    return " ".join(parts)


def _check_bounds(param: Param, value: object) -> None:
    if isinstance(value, int) and not isinstance(value, bool):
        if (param.min_value is not None and value < param.min_value) or (param.max_value is not None and value > param.max_value):
            raise InvalidArgument("errors.out_of_range", name=param.name, low=param.min_value if param.min_value is not None else "", high=param.max_value if param.max_value is not None else "")
    if isinstance(value, str) and param.max_length is not None and len(value) > param.max_length:
        raise InvalidArgument("errors.too_long", name=param.name, maximum=param.max_length)
    if isinstance(value, str) and param.choices and value not in param.choices:
        raise InvalidArgument("errors.bad_choice", value=value, choices=", ".join(param.choices))


def parse_slash(command: Command, interaction: Interaction, t: Callable[..., str]) -> Args:
    values: dict[str, object] = {}
    for param in command.params:
        value: object = None
        if param.kind == "members":
            picked = [found for found in (interaction.get_user_id(slot) for slot in param.slots()) if found is not None]
            value = list(dict.fromkeys(picked)) or None
        elif param.kind == "member":
            value = interaction.get_user_id(param.name)
        elif param.kind == "duration":
            raw = interaction.get_string(param.name)
            if raw is not None:
                value = parse_dur(raw)
                if value is None:
                    raise InvalidArgument("errors.bad_duration", value=raw)
        elif param.kind in ("text", "word"):
            value = interaction.get_string(param.name)
        elif param.kind == "integer":
            value = interaction.get_integer(param.name)
        elif param.kind == "channel":
            value = interaction.get_channel_id(param.name)
        elif param.kind == "role":
            value = interaction.get_role_id(param.name)
        else:
            value = interaction.get_boolean(param.name)
        if value is not None:
            values[param.name] = value
            _check_bounds(param, value)
        elif param.required:
            raise UsageError(syntax(command, t))
    return Args(values)


def _describe(catalog: Catalog, key: str) -> str:
    text = catalog.text("fr", key)
    return text if len(text) <= 100 else text[:99] + chr(0x2026)


def option_description_key(catalog: Catalog, command: Command, param: Param) -> str:
    specific = f"options.{command.key}.{param.name}"
    return specific if catalog.has(specific) else f"options.{param.name}"


def _add_param(holder: SlashCommandBuilder | SubcommandBuilder, catalog: Catalog, command: Command, param: Param) -> None:
    description = _describe(catalog, option_description_key(catalog, command, param))
    if param.kind == "members":
        for index, slot in enumerate(param.slots()):
            text = description if index == 0 else _describe(catalog, "options.other_member")
            holder.add_user_option(slot, text, required=param.required and index == 0)
    elif param.kind == "member":
        holder.add_user_option(param.name, description, required=param.required)
    elif param.kind == "integer":
        holder.add_integer_option(param.name, description, required=param.required, autocomplete=param.autocomplete, min_value=param.min_value, max_value=param.max_value)
    elif param.kind == "channel":
        holder.add_channel_option(param.name, description, required=param.required)
    elif param.kind == "role":
        holder.add_role_option(param.name, description, required=param.required)
    elif param.kind == "boolean":
        holder.add_boolean_option(param.name, description, required=param.required)
    else:
        holder.add_string_option(
            param.name,
            description,
            required=param.required,
            choices=[(choice, choice) for choice in param.choices] or None,
            autocomplete=param.autocomplete,
            max_length=param.max_length,
        )


def _ordered(params: tuple[Param, ...] | list[Param]) -> list[Param]:
    return [param for param in params if param.required] + [param for param in params if not param.required]


class CommandRegistry:
    def __init__(self, services: Services) -> None:
        self.services = services
        self._log = services.log.getChild("commands")
        self.owner = CORE
        self.owner_ids: frozenset[str] = frozenset()
        self._commands: OwnedMap[tuple[str, ...], Command] = OwnedMap()
        self._menus: OwnedMap[tuple[int, str], tuple[MenuHandler, AnswerMode, MenuInfo]] = OwnedMap()
        self._routes: OwnedMap[str, tuple[RouteHandler, AnswerMode, bool]] = OwnedMap()
        self._public: OwnedMap[str, tuple[RouteHandler, AnswerMode, float, bool]] = OwnedMap()
        self._cooldowns: dict[tuple[str, str, str], float] = {}
        self.ready = False
        self.closed = False
        self.official = False

    @property
    def commands(self) -> list[Command]:
        return self._commands.values()

    @property
    def menu_names(self) -> list[tuple[int, str]]:
        return self._menus.keys()

    @property
    def menus(self) -> list[MenuInfo]:
        return [entry[2] for entry in self._menus.values()]

    @property
    def route_names(self) -> list[str]:
        return self._routes.keys()

    def owner_of(self, path: tuple[str, ...]) -> str | None:
        return self._commands.owner_of(path)

    def forget(self, owner: str) -> Restore:
        restores = [self._commands.forget(owner), self._menus.forget(owner), self._routes.forget(owner), self._public.forget(owner)]

        def restore() -> None:
            for step in restores:
                step()

        return restore

    def reorder(self, rank: Rank) -> None:
        self._commands.reorder(rank)
        self._menus.reorder(rank)
        self._routes.reorder(rank)
        self._public.reorder(rank)

    def add(self, command: Command) -> Command:
        if not COOLDOWN_MIN <= command.cooldown <= COOLDOWN_MAX:
            raise ValueError(f"{command.key}: cooldowns go from {COOLDOWN_MIN} to {COOLDOWN_MAX} seconds")
        if command.path in self._commands:
            raise ValueError(f"{command.key} is registered twice")
        self._commands.put(self.owner, command.path, command)
        return command

    def command(self, path: tuple[str, ...]) -> Command | None:
        return self._commands.get(path)

    def user_menu(self, name: str, handler: MenuHandler, *, answer: AnswerMode = "reply", permissions: tuple[int, ...] = (), moderator_roles: bool = False) -> None:
        self._menu(MenuInfo(2, name, permissions, moderator_roles), handler, answer)

    def message_menu(self, name: str, handler: MenuHandler, *, answer: AnswerMode = "reply", permissions: tuple[int, ...] = (), moderator_roles: bool = False) -> None:
        self._menu(MenuInfo(3, name, permissions, moderator_roles), handler, answer)

    def _menu(self, info: MenuInfo, handler: MenuHandler, answer: AnswerMode) -> None:
        key = (info.kind, info.name)
        if key in self._menus:
            raise ValueError(f"context menu {info.name} is registered twice")
        self._menus.put(self.owner, key, (handler, answer, info))

    def route(self, key: str, handler: RouteHandler, *, answer: AnswerMode = "update", dm: bool = False) -> None:
        if key in self._routes:
            raise ValueError(f"route {key} is registered twice")
        self._routes.put(self.owner, key, (handler, answer, dm))

    def public_route(self, key: str, handler: RouteHandler, *, answer: AnswerMode = "reply", cooldown: float = COOLDOWN_MIN, dm: bool = False) -> None:
        if key in self._public:
            raise ValueError(f"public route {key} is registered twice")
        self._public.put(self.owner, key, (handler, answer, cooldown, dm))

    def route_in_dm(self, key: str) -> bool:
        found = self._routes.get(key)
        return found is not None and found[2]

    @property
    def dm_commands(self) -> list[Command]:
        return [command for command in self._commands.values() if command.dm]

    @property
    def public_route_names(self) -> list[str]:
        return self._public.keys()

    def answer_mode(self, key: str) -> AnswerMode | None:
        found = self._routes.get(key)
        return None if found is None else found[1]

    def _guard(self, ctx: Context, mode: AnswerMode) -> Context:
        if ctx.interaction is not None:
            ctx.guard = DeadlineGuard(ctx.interaction, mode, self._log)
        return ctx

    def specs(self) -> list[CommandSpec]:
        catalog = self.services.catalog
        roots: dict[str, list[Command]] = {}
        for command in self._commands.values():
            roots.setdefault(command.path[0], []).append(command)
        specs: list[CommandSpec] = []
        for root, members in roots.items():
            reachable = self.official and root not in ROOT_PERMISSIONS and any(command.dm for command in members)
            builder = SlashCommandBuilder(root, _describe(catalog, f"commands.{root}"), default_member_permissions=ROOT_PERMISSIONS.get(root), contexts=DM_CONTEXTS if reachable else None)
            single = [command for command in members if len(command.path) == 1]
            if single:
                for param in _ordered(single[0].params):
                    _add_param(builder, catalog, single[0], param)
                specs.append(builder.to_dict())
                continue
            groups: dict[str, SubcommandGroupBuilder] = {}
            for command in members:
                sub = SubcommandBuilder(command.path[-1], _describe(catalog, f"commands.{command.key}"))
                for param in _ordered(command.params):
                    _add_param(sub, catalog, command, param)
                if len(command.path) == 2:
                    builder.add_subcommand(sub)
                else:
                    group = groups.get(command.path[1])
                    if group is None:
                        group = SubcommandGroupBuilder(command.path[1], _describe(catalog, f"commands.{root}.{command.path[1]}"))
                        groups[command.path[1]] = group
                        builder.add_subcommand_group(group)
                    group.add_subcommand(sub)
            specs.append(builder.to_dict())
        for kind, name in self._menus.keys():
            specs.append(ContextMenuCommandBuilder(name, "user" if kind == 2 else "message").to_dict())
        return specs

    def digest(self) -> str:
        canonical = json.dumps(self.specs(), sort_keys=True, ensure_ascii=False, separators=(",", ":"))
        return hashlib.sha256(canonical.encode("utf-8")).hexdigest()

    async def authorize(self, ctx: Context, command: Command) -> None:
        access = self.services.access
        if ctx.in_dm and not command.dm:
            raise NexError("errors.server_only")
        if command.bot_owner_only and ctx.author_id not in self.owner_ids:
            raise NexError("errors.bot_owner_only")
        if command.owner_only and not await access.is_owner(ctx.guild_id, ctx.author_id):
            raise NexError("errors.owner_only")
        if command.permissions:
            await ctx.require(*command.permissions, moderator_roles=command.moderator_roles)
        if command.bot_permissions:
            await ctx.require_bot(command.bot_permissions)

    async def _cooldown(self, ctx: Context, command: Command) -> None:
        now = self.services.clock()
        key = (ctx.guild_id, ctx.author_id, command.key)
        until = self._cooldowns.get(key, 0.0)
        if until > now and not await ctx.is_admin():
            raise CooldownActive(max(1, math.ceil(until - now)))
        if len(self._cooldowns) > 10_000:
            self._cooldowns = {entry: deadline for entry, deadline in self._cooldowns.items() if deadline > now}
        self._cooldowns[key] = now + command.cooldown

    async def run(self, ctx: Context, command: Command, parse: Callable[[], Args]) -> None:
        try:
            await self.authorize(ctx, command)
            args = parse()
            await self._cooldown(ctx, command)
            await command.handler(ctx, args)
        except Exception as error:
            await self.report(ctx, error)

    async def handle_interaction(self, interaction: Interaction) -> None:
        if not self.ready or self.closed or not (interaction.guild_id or interaction.in_dm):
            return
        if interaction.in_dm and (interaction.is_context_menu or not self.official):
            return
        try:
            if interaction.is_autocomplete:
                await self._autocomplete(interaction)
            elif interaction.is_context_menu:
                await self._menu_interaction(interaction)
            elif interaction.is_command:
                await self._slash(interaction)
            elif interaction.is_component or interaction.is_modal_submit:
                await self._route(interaction)
        except Exception:
            self._log.exception("interaction %s failed outside its handler", interaction.id)

    def _context(self, interaction: Interaction, source: Source, command: Command | None = None) -> Context:
        return Context(
            self.services,
            guild_id=interaction.guild_id,
            channel_id=interaction.channel_id,
            author_id=interaction.user["id"],
            source=source,
            interaction=interaction,
            command=command,
            dm_id=(interaction.dm_id or interaction.channel_id) if interaction.in_dm else None,
        )

    def _slash_command(self, interaction: Interaction) -> Command | None:
        name = interaction.command_name
        if name is None:
            return None
        return self._commands.get((name, *interaction.subcommand))

    async def _slash(self, interaction: Interaction) -> None:
        command = self._slash_command(interaction)
        if command is None:
            return
        ctx = self._guard(self._context(interaction, "slash", command), "reply")
        await self.run(ctx, command, lambda: parse_slash(command, interaction, ctx.t))

    async def _autocomplete(self, interaction: Interaction) -> None:
        command = self._slash_command(interaction)
        choices: list[CommandChoice] = []
        focused = interaction.focused
        if command is not None and command.completer is not None and focused is not None:
            ctx = self._context(interaction, "slash", command)
            try:
                await self.authorize(ctx, command)
                choices = await command.completer(ctx, focused[0], focused[1])
            except NexError:
                choices = []
            except RcordApiError as error:
                self._log.info("autocomplete of %s failed: %s", command.key, error)
                choices = []
        await interaction.autocomplete(choices[:CHOICES_MAX])

    async def _menu_interaction(self, interaction: Interaction) -> None:
        name = interaction.command_name or ""
        kind = interaction.command_type or 0
        found = self._menus.get((kind, name))
        if found is None:
            return
        handler, mode, _ = found
        ctx = self._guard(self._context(interaction, "user_menu" if kind == 2 else "message_menu"), mode)
        try:
            await handler(ctx)
        except Exception as error:
            await self.report(ctx, error)

    async def _public_route(self, interaction: Interaction, custom_id: str) -> None:
        found = read_public_id(custom_id)
        if found is None:
            return
        entry = self._public.get(found.key)
        if entry is None:
            return
        handler, mode, cooldown, private = entry
        source: Source = "modal" if interaction.is_modal_submit else "component"
        ctx = self._guard(self._context(interaction, source), mode)
        ctx.public = found
        try:
            if ctx.in_dm and not private:
                raise NexError("errors.server_only")
            now = self.services.clock()
            key = (ctx.guild_id, ctx.author_id, "public:" + found.key)
            until = self._cooldowns.get(key, 0.0)
            if until > now:
                raise CooldownActive(max(1, math.ceil(until - now)))
            self._cooldowns[key] = now + cooldown
            await handler(ctx, list(found.args))
        except Exception as error:
            await self.report(ctx, error)

    async def _route(self, interaction: Interaction) -> None:
        custom_id = interaction.custom_id or ""
        if is_public_id(custom_id):
            await self._public_route(interaction, custom_id)
            return
        if not is_nex_id(custom_id):
            return
        panel = read_panel_id(custom_id)
        source: Source = "modal" if interaction.is_modal_submit else "component"
        if panel is None:
            await self.report(self._context(interaction, source), InvalidArgument("errors.stale_button"))
            return
        if panel.key == CLOSE_ROUTE:
            found: tuple[RouteHandler, AnswerMode, bool] | None = (self._close, "update", True)
        else:
            found = self._routes.get(panel.key)
        if found is None:
            return
        handler, mode, private = found
        ctx = self._guard(self._context(interaction, source), mode)
        ctx.panel = panel
        try:
            if ctx.in_dm and not private:
                raise NexError("errors.server_only")
            if not panel.owned_by(ctx.author_id):
                raise NexError("panels.not_yours", owner=f"<@{panel.owner}>")
            if panel.expired(self.services.clock()):
                raise NexError("panels.expired")
            await handler(ctx, list(panel.args))
        except Exception as error:
            await self.report(ctx, error)

    async def _close(self, ctx: Context, parts: list[str]) -> None:
        if ctx.interaction is None:
            return
        await ctx.settle()
        await self.services.outbox.close(ctx.interaction)

    def permission_names(self, ctx: Context, bits: int) -> str:
        return ", ".join(ctx.t(f"permissions.{name}") for name in names_of(bits))

    def describe(self, ctx: Context, error: BaseException) -> tuple[str | None, dict[str, object]]:
        if isinstance(error, MissingPermissions):
            return error.key, {"permissions": self.permission_names(ctx, error.bits)}
        if isinstance(error, NexError):
            return error.key, error.values
        if isinstance(error, InteractionExpiredError):
            self._log.info("an interaction expired before its answer: %s", error)
            return None, {}
        if isinstance(error, RateLimitError):
            return "errors.rate_limited", {"seconds": max(1, math.ceil(error.retry_after or 1))}
        if isinstance(error, ForbiddenError):
            self._log.info("rcord refused an action: %s", error)
            return "errors.api_forbidden", {}
        if isinstance(error, NotFoundError):
            return "errors.api_not_found", {}
        if isinstance(error, RcordApiError):
            self._log.warning("rcord answered an error: %s", error)
            return "errors.api_failed", {"reason": error.server_message[:200]}
        reference = secrets.token_hex(4)
        self._log.error("unexpected error [%s] in %s", reference, ctx.command.key if ctx.command else ctx.source, exc_info=error)
        return "errors.unexpected", {"reference": reference}

    def panel_for(self, ctx: Context, error: BaseException) -> Panel | None:
        key, values = self.describe(ctx, error)
        if key is None:
            return None
        hint_key = f"hints.{key}"
        remedy = ctx.t(hint_key, **values) if self.services.catalog.has(hint_key) else None
        if isinstance(error, MissingPermissions):
            cause = ctx.t("kit.bot_lacks" if error.for_bot else "kit.you_lack")
            return refusal(ctx.t, cause, permissions=str(values["permissions"]), remedy=remedy)
        if key in ("errors.owner_only", "panels.not_yours"):
            return refusal(ctx.t, ctx.t(key, **values), remedy=remedy)
        return failure(ctx.t, ctx.t("kit.error_title"), ctx.t(key, **values), remedy)

    async def report(self, ctx: Context, error: BaseException) -> None:
        panel = self.panel_for(ctx, error)
        if panel is None or ctx.interaction is None:
            return
        try:
            await ctx.settle()
            await self.services.outbox.respond(ctx.interaction, panel.content, embeds=panel.embeds, ephemeral=True, allowed=AllowedMentions.nobody())
        except (RcordApiError, InteractionExpiredError, RuntimeError) as failure_reason:
            self._log.warning("could not report an error to %s: %s", ctx.author_id, failure_reason)
