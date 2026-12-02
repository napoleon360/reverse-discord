from __future__ import annotations

import copy
import logging
import math
import time
from collections import OrderedDict
from collections.abc import Awaitable, Callable, Mapping
from dataclasses import dataclass, field
from typing import TYPE_CHECKING, Any, ClassVar, Literal

from .builders import ContextMenuCommandBuilder, SlashCommandBuilder, validate_commands
from .errors import BuilderError
from .interaction import Interaction
from .models import CommandSpec

if TYPE_CHECKING:
    from .client import RcordBot

Handler = Callable[[Interaction], Awaitable[object]]
CogCallback = Callable[[Any, Interaction], Awaitable[object]]
EventCallback = Callable[[Any, Any], Awaitable[object]]
ErrorHandler = Callable[[BaseException, Interaction], Awaitable[object]]
RouteKind = Literal["button", "select", "modal"]
CommandData = SlashCommandBuilder | ContextMenuCommandBuilder | CommandSpec


@dataclass(frozen=True)
class AutoDefer:
    ephemeral: bool = False
    margin: float = 1.0


AutoDeferInput = bool | AutoDefer | None


def _auto_defer(value: AutoDeferInput) -> AutoDefer | None:
    if value is None or value is False:
        return None
    return AutoDefer() if value is True else value

COOLDOWN_ENTRIES = 10_000


def _french_cooldown(seconds: int) -> str:
    return f"Patientez encore {seconds} s avant de relancer cette commande."


@dataclass
class RouterMessages:
    failure: str = "Une erreur est survenue pendant cette action."
    cooldown: Callable[[int], str] = _french_cooldown


def _spec_of(data: CommandData) -> CommandSpec:
    spec = data.to_dict() if isinstance(data, (SlashCommandBuilder, ContextMenuCommandBuilder)) else copy.deepcopy(data)
    validate_commands([spec])
    return spec


def _key(kind: int, name: str) -> str:
    return f"{kind}:{name}"


_TYPE_PREFIX = {1: "/", 2: "user menu ", 3: "message menu "}


class SlashCommand:
    def __init__(
        self,
        data: CommandData,
        callback: CogCallback | None,
        *,
        guild_id: str | None = None,
        cooldown: float = 0.0,
        auto_defer: AutoDeferInput = None,
    ) -> None:
        self.spec = _spec_of(data)
        self.callback = callback
        self.guild_id = guild_id
        self.cooldown = cooldown
        self.auto_defer = _auto_defer(auto_defer)
        self.subcommands: dict[str, CogCallback] = {}
        self.completers: dict[str, CogCallback] = {}

    @property
    def name(self) -> str:
        return self.spec["name"]

    def subcommand(self, path: str) -> Callable[[CogCallback], CogCallback]:
        def register(callback: CogCallback) -> CogCallback:
            self.subcommands[path] = callback
            return callback

        return register

    def autocomplete(self, option: str = "") -> Callable[[CogCallback], CogCallback]:
        def register(callback: CogCallback) -> CogCallback:
            self.completers[option] = callback
            return callback

        return register


@dataclass
class PrefixRoute:
    kind: RouteKind
    prefix: str
    callback: CogCallback


@dataclass
class EventListener:
    event: str
    callback: EventCallback


Declared = SlashCommand | PrefixRoute | EventListener


def slash(
    data: SlashCommandBuilder | CommandSpec, *, guild_id: str | None = None, cooldown: float = 0.0, auto_defer: AutoDeferInput = None
) -> Callable[[CogCallback], SlashCommand]:
    def register(callback: CogCallback) -> SlashCommand:
        return SlashCommand(data, callback, guild_id=guild_id, cooldown=cooldown, auto_defer=auto_defer)

    return register


def slash_group(data: SlashCommandBuilder | CommandSpec, *, guild_id: str | None = None, cooldown: float = 0.0, auto_defer: AutoDeferInput = None) -> SlashCommand:
    return SlashCommand(data, None, guild_id=guild_id, cooldown=cooldown, auto_defer=auto_defer)


def _menu(kind: Literal["user", "message"], data: str | ContextMenuCommandBuilder, default_member_permissions: int | None) -> ContextMenuCommandBuilder:
    builder = ContextMenuCommandBuilder(data, kind) if isinstance(data, str) else data
    if builder.kind != (2 if kind == "user" else 3):
        raise BuilderError(f"{builder.name} is not a {kind} context menu")
    if default_member_permissions is not None:
        builder.set_default_member_permissions(default_member_permissions)
    return builder


def user_command(
    data: str | ContextMenuCommandBuilder,
    *,
    guild_id: str | None = None,
    cooldown: float = 0.0,
    auto_defer: AutoDeferInput = None,
    default_member_permissions: int | None = None,
) -> Callable[[CogCallback], SlashCommand]:
    builder = _menu("user", data, default_member_permissions)

    def register(callback: CogCallback) -> SlashCommand:
        return SlashCommand(builder, callback, guild_id=guild_id, cooldown=cooldown, auto_defer=auto_defer)

    return register


def message_command(
    data: str | ContextMenuCommandBuilder,
    *,
    guild_id: str | None = None,
    cooldown: float = 0.0,
    auto_defer: AutoDeferInput = None,
    default_member_permissions: int | None = None,
) -> Callable[[CogCallback], SlashCommand]:
    builder = _menu("message", data, default_member_permissions)

    def register(callback: CogCallback) -> SlashCommand:
        return SlashCommand(builder, callback, guild_id=guild_id, cooldown=cooldown, auto_defer=auto_defer)

    return register


def _route(kind: RouteKind, prefix: str) -> Callable[[CogCallback], PrefixRoute]:
    if not prefix:
        raise BuilderError(f"a {kind} route needs a non-empty custom_id prefix")

    def register(callback: CogCallback) -> PrefixRoute:
        return PrefixRoute(kind, prefix, callback)

    return register


def button(prefix: str) -> Callable[[CogCallback], PrefixRoute]:
    return _route("button", prefix)


def select(prefix: str) -> Callable[[CogCallback], PrefixRoute]:
    return _route("select", prefix)


def modal(prefix: str) -> Callable[[CogCallback], PrefixRoute]:
    return _route("modal", prefix)


def listener(event: str) -> Callable[[EventCallback], EventListener]:
    def register(callback: EventCallback) -> EventListener:
        return EventListener(event, callback)

    return register


class Cog:
    name: ClassVar[str] = ""
    declared: ClassVar[tuple[Declared, ...]] = ()

    def __init_subclass__(cls, **kwargs: Any) -> None:
        super().__init_subclass__(**kwargs)
        if not cls.__dict__.get("name"):
            cls.name = cls.__name__.lower()
        collected: list[Declared] = []
        seen: set[int] = set()
        for klass in reversed(cls.__mro__):
            for value in vars(klass).values():
                if isinstance(value, (SlashCommand, PrefixRoute, EventListener)) and id(value) not in seen:
                    seen.add(id(value))
                    collected.append(value)
        cls.declared = tuple(collected)

    def __init__(self) -> None:
        self._bot: RcordBot | None = None

    @property
    def bot(self) -> RcordBot:
        if self._bot is None:
            raise RuntimeError(f"the cog {self.name} is not loaded: pass it to bot.add_cog first")
        return self._bot

    def attach(self, bot: RcordBot | None) -> None:
        self._bot = bot

    async def cog_load(self) -> None:
        self.bot.log.debug("cog %s loaded", self.name)

    async def cog_unload(self) -> None:
        self.bot.log.debug("cog %s unloaded", self.name)


@dataclass
class _Command:
    spec: CommandSpec
    run: Handler | None
    subcommands: dict[str, Handler]
    completers: dict[str, Handler]
    guild_id: str | None
    cooldown: float
    cog: str | None
    auto_defer: AutoDefer | None = None


@dataclass
class _Route:
    prefix: str
    run: Handler
    cog: str | None


@dataclass
class _Resolution:
    handler: Handler | None = None
    wait: float = 0.0
    found: bool = field(default=False)
    auto_defer: AutoDefer | None = None


def _bind(callback: CogCallback, cog: Cog) -> Handler:
    async def bound(interaction: Interaction) -> object:
        return await callback(cog, interaction)

    return bound


def _longest(routes: list[_Route], custom_id: str) -> _Route | None:
    best: _Route | None = None
    for entry in routes:
        if (custom_id == entry.prefix or custom_id.startswith(entry.prefix)) and (best is None or len(entry.prefix) > len(best.prefix)):
            best = entry
    return best


class InteractionRouter:
    def __init__(self, messages: RouterMessages | None = None) -> None:
        self.messages = messages or RouterMessages()
        self._commands: dict[str, _Command] = {}
        self._routes: dict[RouteKind, list[_Route]] = {"button": [], "select": [], "modal": []}
        self._cooldowns: OrderedDict[str, float] = OrderedDict()
        self._error_handlers: list[ErrorHandler] = []

    def __len__(self) -> int:
        return len(self._commands) + sum(len(routes) for routes in self._routes.values())

    @property
    def command_names(self) -> list[str]:
        return [entry.spec["name"] for entry in self._commands.values()]

    def on_error(self, handler: ErrorHandler) -> ErrorHandler:
        self._error_handlers.append(handler)
        return handler

    def command(
        self,
        data: CommandData,
        run: Handler | None = None,
        *,
        subcommands: Mapping[str, Handler] | None = None,
        autocomplete: Handler | Mapping[str, Handler] | None = None,
        guild_id: str | None = None,
        cooldown: float = 0.0,
        cog: str | None = None,
        auto_defer: AutoDeferInput = None,
    ) -> InteractionRouter:
        spec = _spec_of(data)
        kind = spec.get("type", 1)
        key = _key(kind, spec["name"])
        label = f"{_TYPE_PREFIX.get(kind, '')}{spec['name']}"
        if key in self._commands:
            raise BuilderError(f"the {label} is already registered")
        if run is None and not subcommands:
            raise BuilderError(f"the {label} needs a handler or subcommands")
        if kind != 1 and (subcommands or autocomplete is not None):
            raise BuilderError(f"the context menu {spec['name']} takes neither subcommands nor autocomplete")
        completers: dict[str, Handler] = {}
        if callable(autocomplete):
            completers[""] = autocomplete
        elif autocomplete is not None:
            completers.update(autocomplete)
        self._commands[key] = _Command(spec, run, dict(subcommands or {}), completers, guild_id, cooldown, cog, _auto_defer(auto_defer))
        return self

    def user_command(
        self,
        data: str | ContextMenuCommandBuilder,
        run: Handler,
        *,
        guild_id: str | None = None,
        cooldown: float = 0.0,
        auto_defer: AutoDeferInput = None,
        default_member_permissions: int | None = None,
        cog: str | None = None,
    ) -> InteractionRouter:
        builder = _menu("user", data, default_member_permissions)
        return self.command(builder, run, guild_id=guild_id, cooldown=cooldown, auto_defer=auto_defer, cog=cog)

    def message_command(
        self,
        data: str | ContextMenuCommandBuilder,
        run: Handler,
        *,
        guild_id: str | None = None,
        cooldown: float = 0.0,
        auto_defer: AutoDeferInput = None,
        default_member_permissions: int | None = None,
        cog: str | None = None,
    ) -> InteractionRouter:
        builder = _menu("message", data, default_member_permissions)
        return self.command(builder, run, guild_id=guild_id, cooldown=cooldown, auto_defer=auto_defer, cog=cog)

    def route(self, kind: RouteKind, prefix: str, run: Handler, cog: str | None = None) -> InteractionRouter:
        if not prefix:
            raise BuilderError(f"a {kind} route needs a non-empty custom_id prefix")
        if any(entry.prefix == prefix for entry in self._routes[kind]):
            raise BuilderError(f"the {kind} prefix {prefix} is already registered")
        self._routes[kind].append(_Route(prefix, run, cog))
        return self

    def add_cog(self, cog: Cog) -> InteractionRouter:
        try:
            for entry in type(cog).declared:
                if isinstance(entry, SlashCommand):
                    run = None if entry.callback is None else _bind(entry.callback, cog)
                    subcommands = {path: _bind(callback, cog) for path, callback in entry.subcommands.items()}
                    completers = {option: _bind(callback, cog) for option, callback in entry.completers.items()}
                    self.command(
                        entry.spec,
                        run,
                        subcommands=subcommands,
                        autocomplete=completers or None,
                        guild_id=entry.guild_id,
                        cooldown=entry.cooldown,
                        cog=cog.name,
                        auto_defer=entry.auto_defer,
                    )
                elif isinstance(entry, PrefixRoute):
                    self.route(entry.kind, entry.prefix, _bind(entry.callback, cog), cog.name)
        except Exception:
            self.remove_cog(cog.name)
            raise
        return self

    def remove_cog(self, name: str) -> InteractionRouter:
        self._commands = {key: entry for key, entry in self._commands.items() if entry.cog != name}
        for kind in self._routes:
            self._routes[kind] = [entry for entry in self._routes[kind] if entry.cog != name]
        return self

    def specs(self) -> dict[str | None, list[CommandSpec]]:
        scoped: dict[str | None, list[CommandSpec]] = {}
        for entry in self._commands.values():
            scoped.setdefault(entry.guild_id, []).append(copy.deepcopy(entry.spec))
        return scoped

    def _cooldown(self, entry: _Command, interaction: Interaction) -> float:
        if entry.cooldown <= 0:
            return 0.0
        key = f"{entry.spec.get('type', 1)}:{entry.spec['name']}:{interaction.user['id']}"
        now = time.monotonic()
        until = self._cooldowns.get(key, 0.0)
        if until > now:
            return until - now
        self._cooldowns.pop(key, None)
        self._cooldowns[key] = now + entry.cooldown
        while len(self._cooldowns) > COOLDOWN_ENTRIES:
            self._cooldowns.popitem(last=False)
        return 0.0

    def _route_kind(self, interaction: Interaction) -> RouteKind | None:
        if interaction.is_modal_submit:
            return "modal"
        if interaction.is_component:
            return "button" if interaction.is_button else "select"
        return None

    def _resolve(self, interaction: Interaction) -> _Resolution:
        kind = interaction.kind
        if interaction.is_context_menu:
            entry = self._commands.get(_key(interaction.command_type or 0, interaction.command_name or ""))
            if entry is None or entry.run is None:
                return _Resolution()
            wait = self._cooldown(entry, interaction)
            return _Resolution(None if wait > 0 else entry.run, wait, True, entry.auto_defer)
        if kind in ("command", "autocomplete"):
            entry = self._commands.get(_key(1, interaction.command_name or ""))
            if entry is None:
                return _Resolution()
            if kind == "autocomplete":
                focused = interaction.focused
                handler = entry.completers.get(focused[0] if focused else "") or entry.completers.get("")
                return _Resolution(handler, found=handler is not None)
            path = " ".join(interaction.subcommand)
            handler = entry.subcommands.get(path, entry.run) if path else entry.run
            if handler is None:
                return _Resolution()
            wait = self._cooldown(entry, interaction)
            return _Resolution(None if wait > 0 else handler, wait, True, entry.auto_defer)
        route_kind = self._route_kind(interaction)
        if route_kind is None:
            return _Resolution()
        found = _longest(self._routes[route_kind], interaction.custom_id or "")
        return _Resolution(None if found is None else found.run, found=found is not None)

    def handles(self, interaction: Interaction) -> bool:
        if interaction.is_context_menu:
            return _key(interaction.command_type or 0, interaction.command_name or "") in self._commands
        if interaction.kind in ("command", "autocomplete"):
            return _key(1, interaction.command_name or "") in self._commands
        route_kind = self._route_kind(interaction)
        return route_kind is not None and _longest(self._routes[route_kind], interaction.custom_id or "") is not None

    async def dispatch(self, interaction: Interaction, log: logging.Logger) -> bool:
        resolution = self._resolve(interaction)
        if not resolution.found:
            return False
        if resolution.handler is None:
            try:
                await interaction.reply_ephemeral(self.messages.cooldown(math.ceil(resolution.wait)))
            except Exception:
                log.warning("cooldown notice failed", exc_info=True)
            return True
        if resolution.auto_defer is not None:
            interaction.auto_defer(ephemeral=resolution.auto_defer.ephemeral, margin=resolution.auto_defer.margin)
        try:
            await resolution.handler(interaction)
        except Exception as error:
            log.exception("interaction %s failed", interaction.command_name or interaction.custom_id or interaction.id)
            for report in self._error_handlers:
                try:
                    await report(error, interaction)
                except Exception:
                    log.exception("error handler failed")
            if interaction.is_autocomplete or interaction.state == "modal":
                return True
            try:
                if interaction.answered:
                    await interaction.follow_up(self.messages.failure, ephemeral=True)
                else:
                    await interaction.reply_ephemeral(self.messages.failure)
            except Exception:
                log.warning("failure notice failed", exc_info=True)
        return True
