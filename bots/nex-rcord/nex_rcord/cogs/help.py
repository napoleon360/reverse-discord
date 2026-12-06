from __future__ import annotations

import re
from dataclasses import dataclass
from typing import Final

from rcord_bot.models import CommandChoice

from ..core.commands import Args, Command, Context, MenuInfo, Param, option_description_key, syntax
from ..core.host import Host
from ..core.parsers import fold_words
from ..core.permissions import names_of
from ..ui import (
    CATEGORY_EMOJIS,
    LOCKED,
    Category,
    Choice,
    Field,
    Panel,
    back_button,
    button,
    buttons,
    card,
    category_color,
    clip,
    lines,
    menu,
    modal,
    pager,
    paginate,
    text_field,
)

NAME = "help"
CATEGORY_ORDER: Final[tuple[Category, ...]] = ("general", "fun", "moderation", "security", "welcome", "levels", "economy", "casino", "music", "tickets", "community", "config", "menus", "owner")
ROOT_CATEGORIES: Final[dict[str, Category]] = {
    "mod": "moderation",
    "config": "config",
    "xp": "levels",
    "eco": "economy",
    "boutique": "economy",
    "bourse": "economy",
    "casino": "casino",
    "music": "music",
    "ticket": "tickets",
    "giveaway": "community",
    "evenement": "community",
    "suggestion": "community",
    "birthday": "community",
    "fun": "fun",
    "team": "fun",
    "perso": "community",
    "afk": "community",
    "stats": "community",
    "recap": "community",
    "owner": "owner",
}
CONFIG_CATEGORIES: Final[dict[str, Category]] = {
    "automod": "security",
    "antiraid": "security",
    "antinuke": "security",
    "captcha": "security",
    "accueil": "welcome",
    "autoroles": "welcome",
    "reglement": "welcome",
    "panneaux-roles": "welcome",
    "role-masse": "welcome",
}
MAIN_COMMANDS: Final[dict[Category, tuple[str, ...]]] = {
    "general": ("help",),
    "moderation": ("mod", "warn"),
    "security": ("config", "automod", "voir"),
    "welcome": ("config", "accueil", "arrivee"),
    "levels": ("xp", "rang"),
    "economy": ("eco", "profil"),
    "casino": ("casino", "menu"),
    "music": ("music", "radio"),
    "tickets": ("ticket", "setup"),
    "community": ("giveaway", "creer"),
    "config": ("config", "voir"),
    "menus": ("Warn rapide",),
    "fun": ("fun", "sondage"),
    "owner": ("owner", "botstats"),
}
ALIASES: Final[dict[str, tuple[str, ...]]] = {
    "bj": ("casino", "blackjack"),
    "slots": ("casino", "machine"),
    "casier": ("mod", "history"),
    "purge": ("mod", "clear"),
    "mute": ("mod", "timeout"),
    "rank": ("xp", "rang"),
    "level": ("xp", "rang"),
    "lb": ("xp", "classement"),
    "top": ("xp", "classement"),
    "bal": ("eco", "profil"),
    "solde": ("eco", "profil"),
    "np": ("music", "nowplaying"),
    "q": ("music", "queue"),
    "poll": ("fun", "sondage"),
    "rps": ("fun", "pfc"),
    "coinflip": ("fun", "piece"),
    "dice": ("fun", "de"),
    "hug": ("fun", "calin"),
    "botinfo": ("info", "bot"),
    "serverinfo": ("info", "serveur"),
    "userinfo": ("info", "membre"),
    "whois": ("info", "membre"),
    "av": ("info", "avatar"),
    "banner": ("info", "banniere"),
    "uptime": ("ping",),
    "setup": ("config", "demarrage"),
    "tag": ("perso",),
    "aide": ("help",),
    "roll": ("fun", "de"),
    "des": ("fun", "de"),
    "coin": ("fun", "piece"),
    "pile": ("fun", "piece"),
    "pick": ("fun", "choix"),
    "choose": ("fun", "choix"),
    "team": ("fun", "equipes"),
    "teams": ("fun", "equipes"),
    "oracle": ("fun", "8ball"),
    "boule": ("fun", "8ball"),
    "sondage": ("fun", "sondage"),
    "rappel": ("remind", "creer"),
    "resume": ("recap",),
    "absent": ("afk", "activer"),
    "minuteur": ("timer", "lancer"),
    "pomodoro": ("timer", "pomodoro"),
    "pomo": ("timer", "pomodoro"),
    "heure": ("time", "horloge"),
    "math": ("calc",),
    "conv": ("convert",),
    "taux": ("rate", "definir"),
}
PAGE_SIZE: Final = 10
RESULTS_MAX: Final = 25
QUERY_MIN: Final = 2
QUERY_MAX: Final = 50
SLASH: Final = "slash"
MENU: Final = "menu"
def slug(name: str) -> str:
    return re.sub(r"[^a-z0-9]+", "-", fold_words(name)).strip("-")


@dataclass(frozen=True)
class Entry:
    category: Category
    value: str
    label: str
    summary: str
    locked: str | None
    command: Command | None = None
    menu: MenuInfo | None = None

    @property
    def usable(self) -> bool:
        return self.locked is None


def category_of(command: Command) -> Category:
    root, *rest = command.path
    nested = CONFIG_CATEGORIES.get(rest[0]) if root == "config" and rest else None
    return nested or ROOT_CATEGORIES.get(root, "general")


class HelpCog:
    def __init__(self, host: Host) -> None:
        self.host = host
        self.services = host.services
        self.registry = host.registry

    async def _locked(self, ctx: Context, permissions: tuple[int, ...], moderator_roles: bool, owner_only: bool, cache: dict[tuple[tuple[int, ...], bool, bool, bool], str | None], bot_owner_only: bool = False) -> str | None:
        key = (permissions, moderator_roles, owner_only, bot_owner_only)
        if key in cache:
            return cache[key]
        access = self.services.access
        reason: str | None = None
        if bot_owner_only and ctx.author_id not in self.registry.owner_ids:
            reason = ctx.t("help.bot_owner_only")
        elif owner_only and not await access.is_owner(ctx.guild_id, ctx.author_id):
            reason = ctx.t("help.owner_only")
        elif permissions and not await access.has_any(ctx.guild_id, ctx.author_id, permissions, moderator_roles=moderator_roles):
            reason = self._permission_text(ctx, permissions, moderator_roles)
        cache[key] = reason
        return reason

    def _permission_text(self, ctx: Context, permissions: tuple[int, ...], moderator_roles: bool) -> str:
        names = [", ".join(ctx.t(f"permissions.{name}") for name in names_of(bits)) for bits in permissions]
        joined = ctx.t("help.or").join(names)
        return ctx.t("help.permission_or_role", permissions=joined) if moderator_roles else joined

    def _summary(self, ctx: Context, command: Command) -> str:
        return ctx.t(f"commands.{command.key}")

    async def entries(self, ctx: Context) -> list[Entry]:
        cache: dict[tuple[tuple[int, ...], bool, bool, bool], str | None] = {}
        found: list[Entry] = []
        for command in self.registry.commands:
            if ctx.in_dm and not command.dm:
                continue
            locked = None if ctx.in_dm else await self._locked(ctx, command.permissions, command.moderator_roles, command.owner_only, cache, command.bot_owner_only)
            found.append(Entry(category_of(command), f"{SLASH}:{command.key}", "/" + " ".join(command.path), self._summary(ctx, command), locked, command=command))
        if ctx.in_dm:
            order = {name: index for index, name in enumerate(CATEGORY_ORDER)}
            return sorted(found, key=lambda entry: (order[entry.category], entry.label))
        for info in self.registry.menus:
            locked = await self._locked(ctx, info.permissions, info.moderator_roles, False, cache)
            found.append(Entry("menus", f"{MENU}:{info.kind}:{info.name}", info.name, ctx.t(f"help.menu.{slug(info.name)}"), locked, menu=info))
        order = {name: index for index, name in enumerate(CATEGORY_ORDER)}
        return sorted(found, key=lambda entry: (order[entry.category], entry.label))

    def _category_name(self, ctx: Context, category: Category) -> str:
        return f"{CATEGORY_EMOJIS[category]} {ctx.t(f'help.categories.{category}')}"

    def _line(self, entry: Entry) -> str:
        marker = f"{LOCKED} " if entry.locked else ""
        label = f"`{entry.label}`" if entry.command is not None else f"**{entry.label}**"
        return f"{marker}{label} — {entry.summary}"

    def _main(self, ctx: Context, category: Category, listed: list[Entry]) -> str | None:
        wanted = MAIN_COMMANDS[category]
        for entry in listed:
            if (entry.command is not None and entry.command.path == wanted) or (entry.menu is not None and (entry.menu.name,) == wanted):
                return f"`{entry.label}`" if entry.command is not None else entry.label
        return None

    async def home(self, ctx: Context) -> Panel:
        listed = await self.entries(ctx)
        fields: list[Field] = []
        choices: list[Choice] = []
        locked_any = False
        for category in CATEGORY_ORDER:
            members = [entry for entry in listed if entry.category == category]
            if not members:
                continue
            locked = sum(1 for entry in members if entry.locked)
            locked_any = locked_any or locked > 0
            count = ctx.t("help.count", count=len(members))
            main = self._main(ctx, category, members)
            fields.append(
                Field(
                    self._category_name(ctx, category),
                    lines(count, ctx.t("help.main", command=main) if main else None, f"{LOCKED} " + ctx.t("help.locked_count", count=locked) if locked else None),
                    True,
                )
            )
            choices.append(Choice(ctx.t(f"help.categories.{category}"), category, description=clip(ctx.t(f"help.blurb.{category}"), 100), emoji=CATEGORY_EMOJIS[category]))
        embed = card(ctx.t("help.title"), color=category_color("general"), description=ctx.t("help.intro"), fields=fields, footer=ctx.t("help.locked_footer") if locked_any else None)
        search = buttons(button("primary", ctx.pid("help", "search"), ctx.t("help.search")))
        return Panel([embed], [menu(ctx.pid("help", "cat"), ctx.t("help.pick_category"), choices)]).with_rows(search)

    async def category(self, ctx: Context, category: Category, page_number: int) -> Panel:
        members = [entry for entry in await self.entries(ctx) if entry.category == category]
        page = paginate(len(members), page_number, PAGE_SIZE)
        shown = members[page.offset : page.offset + page.size]
        description = "\n".join(self._line(entry) for entry in shown) or ctx.t("help.empty_category")
        embed = card(self._category_name(ctx, category), color=category_color(category), description=description, footer=ctx.t("help.category_footer"))
        choices = [Choice(entry.label, entry.value, description=clip(entry.summary, 100), emoji=LOCKED if entry.locked else None) for entry in shown]
        picker = menu(ctx.pid("help", "cmd"), ctx.t("help.pick_command"), choices) if choices else None
        navigation = pager(ctx.t, page, target=lambda number: ctx.pid("help", "catp", category, number), indicator=ctx.pid("help", "pages", category), back=ctx.pid("help", "home"))
        return Panel([embed]).with_rows(picker, navigation)

    def _sample(self, ctx: Context, command: Command, param: Param) -> str:
        specific = f"help.examples.{command.key}.{param.name}"
        if self.services.catalog.has(specific):
            return ctx.t(specific)
        if param.choices:
            return param.choices[0]
        if param.kind == "integer":
            return str(param.min_value if param.min_value is not None and param.min_value > 1 else 5)
        return ctx.t(f"help.examples.{param.kind}")

    def example(self, ctx: Context, command: Command) -> str:
        parts = ["/" + " ".join(command.path)]
        optional = [param for param in command.params if not param.required][:1]
        for param in [param for param in command.params if param.required] + optional:
            parts.append(f"{param.slots()[0]}:{self._sample(ctx, command, param)}")
        return " ".join(parts)

    def _options(self, ctx: Context, command: Command) -> str:
        rendered: list[str] = []
        for param in command.params:
            description = ctx.t(option_description_key(self.services.catalog, command, param))
            names = f"`{param.slots()[0]}`" if len(param.slots()) == 1 else ctx.t("help.slots", first=param.slots()[0], last=param.slots()[-1])
            status = ctx.t("help.required" if param.required else "help.optional")
            rendered.append(f"{names} — {description} · {status}")
        return "\n".join(rendered) or ctx.t("help.no_options")

    def _requirement(self, ctx: Context, permissions: tuple[int, ...], moderator_roles: bool, owner_only: bool, bot_owner_only: bool = False) -> str:
        if bot_owner_only:
            return ctx.t("help.bot_owner_only")
        if owner_only:
            return ctx.t("help.owner_only")
        if not permissions:
            return ctx.t("help.anyone")
        return self._permission_text(ctx, permissions, moderator_roles)

    def card_for(self, ctx: Context, entry: Entry) -> Panel:
        access = ctx.t("help.access_ok") if entry.usable else f"{LOCKED} " + ctx.t("help.access_locked", reason=entry.locked or "")
        command = entry.command
        info = entry.menu
        if command is not None:
            fields = [
                Field(ctx.t("help.syntax"), f"`{syntax(command, ctx.t)}`"),
                Field(ctx.t("help.example"), f"`{self.example(ctx, command)}`"),
                Field(ctx.t("help.options"), self._options(ctx, command)),
                Field(ctx.t("help.permission"), self._requirement(ctx, command.permissions, command.moderator_roles, command.owner_only, command.bot_owner_only), True),
                Field(ctx.t("help.cooldown"), ctx.t("help.cooldown_value", seconds=int(command.cooldown)), True),
                Field(ctx.t("help.access"), access),
            ]
            title = entry.label
            aliases = self.aliases_of(command)
            if aliases:
                fields.insert(2, Field(ctx.t("help.aliases"), " ".join(f"`{alias}`" for alias in aliases)))
        elif info is not None:
            where = ctx.t("help.where_user" if info.kind == 2 else "help.where_message", name=info.name)
            fields = [
                Field(ctx.t("help.where"), where),
                Field(ctx.t("help.permission"), self._requirement(ctx, info.permissions, info.moderator_roles, False), True),
                Field(ctx.t("help.access"), access),
            ]
            title = info.name
        else:
            fields = []
            title = entry.label
        embed = card(title, color=category_color(entry.category), description=entry.summary, fields=fields)
        row = buttons(
            back_button(ctx.t, ctx.pid("help", "catp", entry.category, 1), ctx.t("help.back_to", category=ctx.t(f"help.categories.{entry.category}"))),
            button("secondary", ctx.pid("help", "home"), ctx.t("help.home")),
        )
        return Panel([embed], [] if row is None else [row])

    async def find(self, ctx: Context, value: str) -> Entry | None:
        for entry in await self.entries(ctx):
            if entry.value == value:
                return entry
        return None

    def aliases_of(self, command: Command) -> list[str]:
        return [alias for alias, path in ALIASES.items() if path == command.path]

    async def search(self, ctx: Context, query: str) -> list[Entry]:
        needle = fold_words(query).lstrip("/").strip()
        if not needle:
            return []
        aliased = ALIASES.get(needle)
        scored: list[tuple[int, Entry]] = []
        for entry in await self.entries(ctx):
            label = fold_words(entry.label.lstrip("/"))
            if entry.command is not None and entry.command.path == aliased:
                scored.append((0, entry))
                continue
            if len(needle) < QUERY_MIN and label != needle:
                continue
            haystack = [label, fold_words(entry.summary), fold_words(ctx.t(f"help.categories.{entry.category}"))]
            if entry.command is not None:
                haystack.extend(fold_words(alias) for alias in self.aliases_of(entry.command))
                haystack.extend(fold_words(slot) for param in entry.command.params for slot in param.slots()[:1])
                haystack.append(fold_words(self.services.catalog.text("fr", f"commands.{entry.command.key}")))
                haystack.append(fold_words(self.services.catalog.text("en", f"commands.{entry.command.key}")))
            if label == needle or label.split(" ")[-1] == needle:
                scored.append((0, entry))
            elif label.startswith(needle) or any(part.startswith(needle) for part in label.split(" ")):
                scored.append((1, entry))
            elif any(needle in text for text in haystack):
                scored.append((2, entry))
        if any(score == 0 for score, _ in scored):
            scored = [pair for pair in scored if pair[0] == 0]
        scored.sort(key=lambda pair: (pair[0], pair[1].label))
        return [entry for _, entry in scored[:RESULTS_MAX]]

    def results(self, ctx: Context, query: str, found: list[Entry]) -> Panel:
        title = ctx.t("help.results_title", query=clip(query, 40))
        if not found:
            embed = card(title, color=category_color("general"), description=ctx.t("help.no_result"))
            row = buttons(button("primary", ctx.pid("help", "search"), ctx.t("help.search_again")), back_button(ctx.t, ctx.pid("help", "home"), ctx.t("help.home")))
            return Panel([embed], [] if row is None else [row])
        description = "\n".join(self._line(entry) for entry in found[:PAGE_SIZE])
        footer = ctx.t("help.more_results", count=len(found) - PAGE_SIZE) if len(found) > PAGE_SIZE else None
        embed = card(title, color=category_color("general"), description=description, footer=footer)
        choices = [Choice(entry.label, entry.value, description=clip(entry.summary, 100), emoji=LOCKED if entry.locked else None) for entry in found]
        row = buttons(button("primary", ctx.pid("help", "search"), ctx.t("help.search_again")), back_button(ctx.t, ctx.pid("help", "home"), ctx.t("help.home")))
        return Panel([embed]).with_rows(menu(ctx.pid("help", "cmd"), ctx.t("help.pick_command"), choices), row)

    async def help(self, ctx: Context, args: Args) -> None:
        query = (args.text("recherche") or "").strip()
        if not query:
            await ctx.show(await self.home(ctx))
            return
        exact = await self.find(ctx, query)
        found = [exact] if exact is not None else await self.search(ctx, query)
        if len(found) == 1:
            await ctx.show(self.card_for(ctx, found[0]))
            return
        await ctx.show(self.results(ctx, query, found))

    async def complete(self, ctx: Context, option: str, typed: str) -> list[CommandChoice]:
        found = await self.search(ctx, typed) if typed.strip() else [entry for entry in await self.entries(ctx) if entry.command is not None][:RESULTS_MAX]
        return [{"name": clip(f"{entry.label} — {entry.summary}", 100), "value": entry.value} for entry in found[:RESULTS_MAX]]

    async def go_home(self, ctx: Context, parts: list[str]) -> None:
        await ctx.replace(await self.home(ctx))

    def _category(self, raw: str) -> Category:
        for category in CATEGORY_ORDER:
            if category == raw:
                return category
        return "general"

    async def pick_category(self, ctx: Context, parts: list[str]) -> None:
        values = [] if ctx.interaction is None else ctx.interaction.values
        await ctx.replace(await self.category(ctx, self._category(values[0] if values else ""), 1))

    async def category_page(self, ctx: Context, parts: list[str]) -> None:
        if len(parts) != 2 or not parts[1].lstrip("-").isdigit():
            await ctx.replace(await self.home(ctx))
            return
        await ctx.replace(await self.category(ctx, self._category(parts[0]), int(parts[1])))

    async def pick_command(self, ctx: Context, parts: list[str]) -> None:
        values = [] if ctx.interaction is None else ctx.interaction.values
        entry = None if not values else await self.find(ctx, values[0])
        if entry is None:
            await ctx.replace(await self.home(ctx))
            return
        await ctx.replace(self.card_for(ctx, entry))

    async def open_search(self, ctx: Context, parts: list[str]) -> None:
        field = text_field("requete", ctx.t("help.search_label"), placeholder=ctx.t("help.search_placeholder"), min_length=1, max_length=QUERY_MAX)
        await ctx.modal(modal(ctx.pid("help", "find"), ctx.t("help.search_title"), field))

    async def submit_search(self, ctx: Context, parts: list[str]) -> None:
        query = "" if ctx.interaction is None else (ctx.interaction.field("requete") or "").strip()
        found = await self.search(ctx, query)
        if len(found) == 1:
            await ctx.replace(self.card_for(ctx, found[0]))
            return
        await ctx.replace(self.results(ctx, query, found))


def setup(host: Host) -> None:
    cog = HelpCog(host)
    registry = host.registry
    registry.add(Command(("help",), cog.help, (Param("recherche", "text", autocomplete=True, max_length=QUERY_MAX),), cooldown=3.0, completer=cog.complete, dm=True))
    registry.route("help:home", cog.go_home, dm=True)
    registry.route("help:cat", cog.pick_category, dm=True)
    registry.route("help:catp", cog.category_page, dm=True)
    registry.route("help:cmd", cog.pick_command, dm=True)
    registry.route("help:search", cog.open_search, answer="modal", dm=True)
    registry.route("help:find", cog.submit_search, dm=True)
