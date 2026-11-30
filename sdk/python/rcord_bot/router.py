from __future__ import annotations

import copy
import logging
import math
import time
from collections import OrderedDict
from collections.abc import Awaitable, Callable, Mapping
from dataclasses import dataclass, field
from typing import TYPE_CHECKING, Any, ClassVar, Literal

from .builders import SlashCommandBuilder, validate_commands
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

COOLDOWN_ENTRIES = 10_000


def _french_cooldown(seconds: int) -> str:
    return f"Patientez encore {seconds} s avant de relancer cette commande."


@dataclass
class RouterMessages:
    failure: str = "Une erreur est survenue pendant cette action."
    cooldown: Callable[[int], str] = _french_cooldown


def _spec_of(data: SlashCommandBuilder | CommandSpec) -> CommandSpec:
    spec = data.to_dict() if isinstance(data, SlashCommandBuilder) else copy.deepcopy(data)
    validate_commands([spec])
    return spec


class SlashCommand:
    def __init__(self, data: SlashCommandBuilder | CommandSpec, callback: CogCallback | None, *, guild_id: str | None = None, cooldown: float = 0.0) -> None:
        self.spec = _spec_of(data)
        self.callback = callback
        self.guild_id = guild_id
        self.cooldown = cooldown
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


def slash(data: SlashCommandBuilder | CommandSpec, *, guild_id: str | None = None, cooldown: float = 0.0) -> Callable[[CogCallback], SlashCommand]:
    def register(callback: CogCallback) -> SlashCommand:
        return SlashCommand(data, callback, guild_id=guild_id, cooldown=cooldown)

    return register


def slash_group(data: SlashCommandBuilder | CommandSpec, *, guild_id: str | None = None, cooldown: float = 0.0) -> SlashCommand:
    return SlashCommand(data, None, guild_id=guild_id, cooldown=cooldown)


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
        return list(self._commands)

    def on_error(self, handler: ErrorHandler) -> ErrorHandler:
        self._error_handlers.append(handler)
        return handler

    def command(
        self,
        data: SlashCommandBuilder | CommandSpec,
        run: Handler | None = None,
        *,
        subcommands: Mapping[str, Handler] | None = None,
        autocomplete: Handler | Mapping[str, Handler] | None = None,
        guild_id: str | None = None,
        cooldown: float = 0.0,
        cog: str | None = None,
    ) -> InteractionRouter:
        spec = _spec_of(data)
        if spec["name"] in self._commands:
            raise BuilderError(f"the command /{spec['name']} is already registered")
        if run is None and not subcommands:
            raise BuilderError(f"the command /{spec['name']} needs a handler or subcommands")
        completers: dict[str, Handler] = {}
        if callable(autocomplete):
            completers[""] = autocomplete
        elif autocomplete is not None:
            completers.update(autocomplete)
        self._commands[spec["name"]] = _Command(spec, run, dict(subcommands or {}), completers, guild_id, cooldown, cog)
        return self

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
                    self.command(entry.spec, run, subcommands=subcommands, autocomplete=completers or None, guild_id=entry.guild_id, cooldown=entry.cooldown, cog=cog.name)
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
        key = f"{entry.spec['name']}:{interaction.user['id']}"
        now = time.monotonic()
        until = self._cooldowns.get(key, 0.0)
        if until > now:
            return until - now
        self._cooldowns.pop(key, None)
        self._cooldowns[key] = now + entry.cooldown
        while len(self._cooldowns) > COOLDOWN_ENTRIES:
            self._cooldowns.popitem(last=False)
        return 0.0

    def _resolve(self, interaction: Interaction) -> _Resolution:
        kind = interaction.kind
        if kind in ("command", "autocomplete"):
            entry = self._commands.get(interaction.command_name or "")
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
            return _Resolution(None if wait > 0 else handler, wait, True)
        route_kind: RouteKind = "modal" if kind == "modal_submit" else ("button" if interaction.is_button else "select")
        found = _longest(self._routes[route_kind], interaction.custom_id or "")
        return _Resolution(None if found is None else found.run, found=found is not None)

    def handles(self, interaction: Interaction) -> bool:
        kind = interaction.kind
        if kind in ("command", "autocomplete"):
            return (interaction.command_name or "") in self._commands
        route_kind: RouteKind = "modal" if kind == "modal_submit" else ("button" if interaction.is_button else "select")
        return _longest(self._routes[route_kind], interaction.custom_id or "") is not None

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
