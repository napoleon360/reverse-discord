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

from .access import Access
from .errors import CooldownActive, InvalidArgument, MissingPermissions, NexError, UsageError
from .i18n import Catalog, resolve_locale
from .mentions import AllowedMentions
from .outbox import Outbox
from .parsers import Token, channel_id, member_id, parse_bool, parse_dur, rest_of, role_id, split_duration, split_leading_members, tokenize
from .permissions import names_of
from .sanctions import Sanctions
from .store import Store
from .translate import TranslationHub

ParamKind = Literal["member", "members", "duration", "text", "word", "integer", "channel", "role", "boolean"]
Source = Literal["slash", "prefix", "user_menu", "message_menu", "component", "modal"]
COOLDOWN_MIN = 3.0
COOLDOWN_MAX = 30.0
MEMBERS_MAX = 10
CHOICES_MAX = 25
ROOT_PERMISSIONS: dict[str, int] = {"config": Permissions.MANAGE_GUILD}
GUARD_MARGIN = 1.5
AnswerMode = Literal["reply", "update", "modal"]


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
        message: Message | None = None,
        command: Command | None = None,
    ) -> None:
        self.services = services
        self.guild_id = guild_id
        self.channel_id = channel_id
        self.author_id = author_id
        self.source: Source = source
        self.interaction = interaction
        self.message = message
        self.command = command
        self.locale = services.locale_for(guild_id, author_id)
        self.guard: DeadlineGuard | None = None

    @property
    def prefix(self) -> str:
        return self.services.store.settings(self.guild_id).prefix

    def t(self, key: str, **values: object) -> str:
        return self.services.catalog.text(self.locale, key, **values)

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
        outbox = self.services.outbox
        if self.interaction is not None:
            await self.settle()
            return await outbox.respond(self.interaction, content, embeds=embeds, components=components, files=files, ephemeral=ephemeral and not files, allowed=allowed)
        reply_to = None if self.message is None else self.message["id"]
        return await outbox.send(self.channel_id, content, embeds=embeds, components=components, files=files, reply_to=reply_to, allowed=allowed)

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

    async def modal(self, modal: ModalBuilder) -> None:
        if self.interaction is None:
            raise RuntimeError("a modal needs an interaction")
        await self.settle()
        await self.interaction.show_modal(modal)

    async def require(self, *options: int, moderator_roles: bool = False) -> None:
        if not options:
            return
        if await self.services.access.has_any(self.guild_id, self.author_id, options, moderator_roles=moderator_roles):
            return
        raise MissingPermissions(options[0], for_bot=False)

    async def require_bot(self, bits: int, channel: str | None = None) -> None:
        lacking = await self.services.access.bot_missing(self.guild_id, bits, channel)
        if lacking:
            raise MissingPermissions(lacking, for_bot=True, channel=channel is not None)

    async def is_admin(self) -> bool:
        return await self.services.access.is_admin(self.guild_id, self.author_id)


Handler = Callable[[Context, Args], Awaitable[None]]
Completer = Callable[[Context, str, str], Awaitable[list[CommandChoice]]]
MenuHandler = Callable[[Context], Awaitable[None]]
RouteHandler = Callable[[Context, list[str]], Awaitable[None]]


@dataclass(frozen=True)
class Command:
    path: tuple[str, ...]
    handler: Handler
    params: tuple[Param, ...] = ()
    aliases: tuple[str, ...] = ()
    permissions: tuple[int, ...] = ()
    moderator_roles: bool = False
    owner_only: bool = False
    bot_permissions: int = 0
    cooldown: float = COOLDOWN_MIN
    completer: Completer | None = None

    @property
    def key(self) -> str:
        return ".".join(self.path)


def usage_of(command: Command, prefix: str) -> str:
    head = command.aliases[0] if command.aliases else " ".join(command.path)
    parts = [f"{prefix}{head}"]
    for param in command.params:
        label = f"{param.name}…" if param.kind == "members" else param.name
        if param.choices:
            label = "|".join(param.choices)
        parts.append(f"<{label}>" if param.required else f"[{label}]")
    return " ".join(parts)


def _check_bounds(param: Param, value: object) -> None:
    if isinstance(value, int) and not isinstance(value, bool):
        if (param.min_value is not None and value < param.min_value) or (param.max_value is not None and value > param.max_value):
            raise InvalidArgument("errors.out_of_range", name=param.name, low=param.min_value if param.min_value is not None else "", high=param.max_value if param.max_value is not None else "")
    if isinstance(value, str) and param.max_length is not None and len(value) > param.max_length:
        raise InvalidArgument("errors.too_long", name=param.name, maximum=param.max_length)
    if isinstance(value, str) and param.choices and value not in param.choices:
        raise InvalidArgument("errors.bad_choice", value=value, choices=", ".join(param.choices))


def parse_prefix(command: Command, body: str, tokens: list[Token], start: int, prefix: str) -> Args:
    values: dict[str, object] = {}
    index = start
    usage = usage_of(command, prefix)
    for param in command.params:
        current = tokens[index].text if index < len(tokens) else None
        if param.kind == "members":
            found, index = split_leading_members(tokens, index)
            if len(found) > MEMBERS_MAX:
                raise InvalidArgument("errors.too_many_members", maximum=MEMBERS_MAX)
            if found:
                values[param.name] = found
        elif param.kind == "duration":
            seconds, index = split_duration(tokens, index)
            if seconds is not None:
                values[param.name] = seconds
        elif param.kind == "text":
            remaining = rest_of(body, tokens, index)
            if remaining:
                values[param.name] = remaining
            index = len(tokens)
        elif current is not None:
            parsed: object = None
            if param.kind == "member":
                parsed = member_id(current)
            elif param.kind == "channel":
                parsed = channel_id(current)
            elif param.kind == "role":
                parsed = role_id(current)
            elif param.kind == "boolean":
                parsed = parse_bool(current)
            elif param.kind == "integer":
                parsed = int(current) if current.lstrip("-").isdigit() and len(current) <= 12 else None
            elif param.kind == "word":
                parsed = current.lower() if param.choices else current
            if parsed is not None:
                values[param.name] = parsed
                index += 1
        if param.required and param.name not in values:
            raise UsageError(usage)
        if param.name in values:
            _check_bounds(param, values[param.name])
    return Args(values)


def parse_slash(command: Command, interaction: Interaction) -> Args:
    values: dict[str, object] = {}
    for param in command.params:
        value: object = None
        if param.kind in ("member", "members"):
            value = interaction.get_user_id(param.name)
            if value is not None and param.kind == "members":
                value = [value]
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
            raise UsageError(usage_of(command, "/"))
    return Args(values)


def _describe(catalog: Catalog, key: str) -> str:
    text = catalog.text("fr", key)
    return text if len(text) <= 100 else text[:99] + chr(0x2026)


def _add_param(holder: SlashCommandBuilder | SubcommandBuilder, catalog: Catalog, command: Command, param: Param) -> None:
    description = _describe(catalog, f"options.{command.key}.{param.name}" if catalog.has(f"options.{command.key}.{param.name}") else f"options.{param.name}")
    if param.kind in ("member", "members"):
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


def _ordered(params: tuple[Param, ...]) -> list[Param]:
    return [param for param in params if param.required] + [param for param in params if not param.required]


class CommandRegistry:
    def __init__(self, services: Services) -> None:
        self.services = services
        self._log = services.log.getChild("commands")
        self._commands: dict[tuple[str, ...], Command] = {}
        self._aliases: dict[str, Command] = {}
        self._menus: dict[tuple[int, str], tuple[MenuHandler, AnswerMode]] = {}
        self._menu_order: list[tuple[int, str]] = []
        self._routes: dict[str, tuple[RouteHandler, AnswerMode]] = {}
        self._cooldowns: dict[tuple[str, str, str], float] = {}
        self.ready = False
        self.closed = False

    @property
    def commands(self) -> list[Command]:
        return list(self._commands.values())

    @property
    def menu_names(self) -> list[tuple[int, str]]:
        return list(self._menu_order)

    @property
    def route_names(self) -> list[str]:
        return list(self._routes)

    def add(self, command: Command) -> Command:
        if not COOLDOWN_MIN <= command.cooldown <= COOLDOWN_MAX:
            raise ValueError(f"{command.key}: cooldowns go from {COOLDOWN_MIN} to {COOLDOWN_MAX} seconds")
        if command.path in self._commands:
            raise ValueError(f"{command.key} is registered twice")
        self._commands[command.path] = command
        for alias in command.aliases:
            if alias in self._aliases:
                raise ValueError(f"prefix alias {alias} is taken by {self._aliases[alias].key}")
            self._aliases[alias] = command
        return command

    def user_menu(self, name: str, handler: MenuHandler, *, answer: AnswerMode = "reply") -> None:
        self._menu(2, name, handler, answer)

    def message_menu(self, name: str, handler: MenuHandler, *, answer: AnswerMode = "reply") -> None:
        self._menu(3, name, handler, answer)

    def _menu(self, kind: int, name: str, handler: MenuHandler, answer: AnswerMode) -> None:
        key = (kind, name)
        if key in self._menus:
            raise ValueError(f"context menu {name} is registered twice")
        self._menus[key] = (handler, answer)
        self._menu_order.append(key)

    def route(self, key: str, handler: RouteHandler, *, answer: AnswerMode = "update") -> None:
        if key in self._routes:
            raise ValueError(f"route {key} is registered twice")
        self._routes[key] = (handler, answer)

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
            builder = SlashCommandBuilder(root, _describe(catalog, f"commands.{root}"), default_member_permissions=ROOT_PERMISSIONS.get(root))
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
        for kind, name in self._menu_order:
            specs.append(ContextMenuCommandBuilder(name, "user" if kind == 2 else "message").to_dict())
        return specs

    def digest(self) -> str:
        canonical = json.dumps(self.specs(), sort_keys=True, ensure_ascii=False, separators=(",", ":"))
        return hashlib.sha256(canonical.encode("utf-8")).hexdigest()

    def resolve(self, tokens: list[Token]) -> tuple[Command | None, int]:
        if not tokens:
            return None, 0
        for length in (3, 2, 1):
            if len(tokens) >= length:
                path = tuple(token.text.lower() for token in tokens[:length])
                found = self._commands.get(path)
                if found is not None:
                    return found, length
        return self._aliases.get(tokens[0].text.lower()), 1

    async def authorize(self, ctx: Context, command: Command) -> None:
        access = self.services.access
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

    async def handle_message(self, message: Message, guild_id: str) -> bool:
        if not self.ready or self.closed:
            return False
        content = message.get("content", "")
        prefix = self.services.store.settings(guild_id).prefix
        if not content.startswith(prefix):
            return False
        body = content[len(prefix) :]
        tokens = tokenize(body)
        command, consumed = self.resolve(tokens)
        if command is None:
            return False
        ctx = Context(self.services, guild_id=guild_id, channel_id=message["channel_id"], author_id=message["author_id"], source="prefix", message=message, command=command)
        await self.run(ctx, command, lambda: parse_prefix(command, body, tokens, consumed, prefix))
        return True

    async def handle_interaction(self, interaction: Interaction) -> None:
        if not self.ready or self.closed or not interaction.guild_id:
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
        await self.run(ctx, command, lambda: parse_slash(command, interaction))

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
        handler, mode = found
        ctx = self._guard(self._context(interaction, "user_menu" if kind == 2 else "message_menu"), mode)
        try:
            await handler(ctx)
        except Exception as error:
            await self.report(ctx, error)

    async def _route(self, interaction: Interaction) -> None:
        parts = (interaction.custom_id or "").split(":")
        if len(parts) < 3 or parts[0] != "nex":
            return
        found = self._routes.get(f"{parts[1]}:{parts[2]}")
        if found is None:
            return
        handler, mode = found
        ctx = self._guard(self._context(interaction, "modal" if interaction.is_modal_submit else "component"), mode)
        try:
            await handler(ctx, parts[3:])
        except Exception as error:
            await self.report(ctx, error)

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

    async def report(self, ctx: Context, error: BaseException) -> None:
        key, values = self.describe(ctx, error)
        if key is None:
            return
        text = ctx.t(key, **values)
        try:
            if ctx.interaction is not None:
                await ctx.settle()
                await self.services.outbox.respond(ctx.interaction, text, ephemeral=True, allowed=AllowedMentions.nobody())
            else:
                reply_to = None if ctx.message is None else ctx.message["id"]
                await self.services.outbox.send(ctx.channel_id, text, reply_to=reply_to, allowed=AllowedMentions.nobody())
        except (RcordApiError, InteractionExpiredError, RuntimeError) as failure:
            self._log.warning("could not report an error to %s: %s", ctx.author_id, failure)
