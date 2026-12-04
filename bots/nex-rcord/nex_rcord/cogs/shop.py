from __future__ import annotations

import re
from typing import Final

from rcord_bot import ActionRowBuilder, NotFoundError, Permissions, RcordApiError
from rcord_bot.models import CommandChoice

from ..core.assign import assignable_role
from ..core.bank import Bank, coins, readable
from ..core.commands import Args, Command, Context, Param
from ..core.economy import AMOUNT_MAX
from ..core.economy_store import EcoSettings
from ..core.errors import InvalidArgument, NexError
from ..core.host import Host
from ..core.levels import group_number
from ..core.parsers import fmt_dur
from ..core.permissions import GRANT_ROLES
from ..core.shop_store import CONSUMABLE_KINDS, DESCRIPTION_MAX, NAME_MAX, ROLE_KINDS, STOCK_MAX, Draft, Item, TempRole, name_key
from ..ui import Choice, Field, Panel, card, category_color, clip, lines, menu, notice, pager, paginate
from .economy import KIND_EMOJIS

NAME = "shop"
MANAGE_GUILD = Permissions.MANAGE_GUILD
PAGE_SIZE: Final = 10
CHOICES_MAX: Final = 25
EXPIRY_EVERY: Final = 15.0
EXPIRY_BUDGET: Final = 10
RETRY_MAX: Final = 3_600
ATTEMPTS_MAX: Final = 24
DURATION_MIN: Final = 60
DURATION_MAX: Final = 365 * 86_400
VALUE_MAX: Final = 1_000_000_000
TYPE_SLUGS: Final[dict[str, str]] = {"objet": "item", "role": "role", "role-temporaire": "temp_role", "conso-xp": "xp", "conso-argent": "money", "conso-prison": "jail"}
VALUE_TEXT = re.compile(r"^\s*(\d{1,10})\s*(?:-\s*(\d{1,10}))?\s*$")
SHOP_EMOJI: Final = "\U0001F6CD️"
BAG_EMOJI: Final = "\U0001F392"


def parse_values(raw: str) -> tuple[int, int]:
    found = VALUE_TEXT.match(raw.replace(" ", ""))
    if found is None:
        raise InvalidArgument("shop.value_invalid")
    low = int(found.group(1))
    high = int(found.group(2) or found.group(1))
    if not 1 <= low <= high <= VALUE_MAX:
        raise InvalidArgument("shop.value_invalid")
    return low, high


class ShopCog:
    def __init__(self, host: Host) -> None:
        self.host = host
        self.services = host.services
        self.bank: Bank = host.economy()
        self.shop = self.bank.shop
        self.access = host.services.access
        self.guilds = self.access.guilds
        self.clock = host.services.clock
        self.log = host.services.log.getChild("shop")

    def now(self) -> int:
        return int(self.clock())

    def _picked(self, ctx: Context) -> list[str]:
        return [] if ctx.interaction is None else list(ctx.interaction.values)

    def reason(self, ctx: Context, error: BaseException) -> str:
        key, values = self.host.registry.describe(ctx, error)
        return ctx.t(key, **values) if key is not None else ctx.t("shop.unknown_failure")

    def stock_text(self, ctx: Context, item: Item) -> str:
        if item.stock is None:
            return ctx.t("shop.stock_unlimited")
        if item.stock <= 0:
            return ctx.t("shop.sold_out_short")
        return ctx.t("shop.stock_left", count=group_number(item.stock, ctx.locale))

    def item_line(self, ctx: Context, item: Item, settings: EcoSettings) -> str:
        extra = ""
        if item.kind == "temp_role" and item.duration_secs:
            extra = " · " + fmt_dur(item.duration_secs, ctx.locale)
        if item.role_id:
            extra += f" · <@&{item.role_id}>"
        head = f"{KIND_EMOJIS[item.kind]} `#{item.number}` **{item.name}** · {coins(ctx, item.price, settings)} · {self.stock_text(ctx, item)}{extra}"
        return lines(head, f"> {item.description}" if item.description else None)

    def shop_panel(self, ctx: Context, category_index: int, wanted: int, note: str | None = None) -> Panel:
        settings = self.bank.require(ctx.guild_id)
        categories = self.shop.categories(ctx.guild_id)[: CHOICES_MAX - 1]
        category = categories[category_index - 1] if 1 <= category_index <= len(categories) else None
        items = self.shop.items(ctx.guild_id, category=category)
        page = paginate(len(items), wanted, PAGE_SIZE)
        shown = items[page.offset : page.offset + page.size]
        wallet = self.bank.economy.account(ctx.guild_id, ctx.author_id).wallet
        body = "\n".join(self.item_line(ctx, item, settings) for item in shown) or ctx.t("shop.empty")
        title = f"{SHOP_EMOJI} {ctx.t('shop.title')}" + (f" · {category}" if category else "")
        embed = card(title, color=category_color("economy"), description=body, footer=ctx.t("shop.footer", wallet=coins(ctx, wallet, settings)))
        embeds = [embed] if not note else [notice("success", ctx.t("shop.bought_title"), note), embed]
        rows: list[ActionRowBuilder | None] = []
        if categories:
            choices = [Choice(ctx.t("shop.all_categories"), "0", default=category is None)]
            choices.extend(Choice(clip(name, 100), str(index), default=index == category_index) for index, name in enumerate(categories, start=1))
            rows.append(menu(ctx.pid("shopv", "cat"), ctx.t("shop.pick_category"), choices))
        buyable = [item for item in shown if not item.sold_out]
        if buyable:
            choices = [
                Choice(clip(item.name, 100), str(item.number), description=clip(f"{coins(ctx, item.price, settings)} · {self.stock_text(ctx, item)}", 100), emoji=KIND_EMOJIS[item.kind])
                for item in buyable
            ]
            rows.append(menu(ctx.pid("shopv", "buy", category_index, page.number), ctx.t("shop.pick_buy"), choices))
        rows.append(pager(ctx.t, page, target=lambda number: ctx.pid("shopv", "page", category_index, number), indicator=ctx.pid("shopv", "at", page.number)))
        return Panel(embeds).with_rows(*rows)

    def category_index(self, ctx: Context, name: str | None) -> int:
        if not name:
            return 0
        categories = self.shop.categories(ctx.guild_id)[: CHOICES_MAX - 1]
        wanted = name.strip().lower()
        for index, category in enumerate(categories, start=1):
            if category == wanted:
                return index
        raise InvalidArgument("shop.category_unknown", category=name.strip()[:30])

    async def slash_view(self, ctx: Context, args: Args) -> None:
        self.bank.require(ctx.guild_id)
        await ctx.show(self.shop_panel(ctx, self.category_index(ctx, args.text("categorie")), args.integer("page") or 1))

    async def route_category(self, ctx: Context, parts: list[str]) -> None:
        picked = self._picked(ctx)
        index = int(picked[0]) if picked and picked[0].isdigit() else 0
        await ctx.replace(self.shop_panel(ctx, index, 1))

    async def route_page(self, ctx: Context, parts: list[str]) -> None:
        index = int(parts[0]) if parts and parts[0].isdigit() else 0
        number = int(parts[1]) if len(parts) > 1 and parts[1].isdigit() else 1
        await ctx.replace(self.shop_panel(ctx, index, number))

    async def route_buy(self, ctx: Context, parts: list[str]) -> None:
        picked = self._picked(ctx)
        index = int(parts[0]) if parts and parts[0].isdigit() else 0
        number = int(parts[1]) if len(parts) > 1 and parts[1].isdigit() else 1
        item = self.shop.find(ctx.guild_id, f"#{picked[0]}" if picked else "")
        note = await self.buy(ctx, item)
        await ctx.replace(self.shop_panel(ctx, index, number, note))

    async def check_role(self, ctx: Context, role_id: str | None) -> None:
        if await self.access.bot_missing(ctx.guild_id, GRANT_ROLES):
            raise InvalidArgument("shop.bot_cannot_grant")
        await assignable_role(self.access, ctx.guild_id, role_id)

    async def buy(self, ctx: Context, item: Item) -> str:
        settings = self.bank.require(ctx.guild_id)
        if not item.enabled:
            raise InvalidArgument("shop.item_unknown", item=item.name)
        member = await self.guilds.member(ctx.guild_id, ctx.author_id)
        if member is None or member.bot:
            raise InvalidArgument("economy.no_bots")
        if item.kind in ROLE_KINDS:
            await self.check_role(ctx, item.role_id)
            if item.kind == "role" and item.role_id in member.role_ids:
                raise InvalidArgument("shop.role_owned", role=f"<@&{item.role_id}>")
        now = self.now()
        with readable(ctx, settings):
            purchase = self.shop.buy(ctx.guild_id, ctx.author_id, item.number, now)
        bought = ctx.t("shop.bought", item=item.name, price=coins(ctx, item.price, settings))
        if item.kind not in ROLE_KINDS or item.role_id is None:
            return lines(bought, ctx.t("shop.added_inventory"))
        try:
            await self.check_role(ctx, item.role_id)
            await self.guilds.add_role(ctx.guild_id, ctx.author_id, item.role_id, ctx.t("shop.role_reason", item=item.name))
        except (NexError, RcordApiError) as error:
            self.shop.refund(purchase, self.now())
            self.log.info("role %s of item %s on guild %s refused, purchase refunded: %s", item.role_id, item.number, ctx.guild_id, error)
            raise InvalidArgument("shop.role_refunded", reason=self.reason(ctx, error), price=coins(ctx, item.price, settings)) from error
        if item.kind == "temp_role" and purchase.expires_at is not None:
            extended = purchase.previous_expiry is not None and purchase.previous_expiry > now
            key = "shop.temp_role_extended" if extended else "shop.temp_role_given"
            return lines(bought, ctx.t(key, role=f"<@&{item.role_id}>", time=f"<t:{purchase.expires_at}:f>"))
        return lines(bought, ctx.t("shop.role_given", role=f"<@&{item.role_id}>"))

    async def slash_buy(self, ctx: Context, args: Args) -> None:
        self.bank.require(ctx.guild_id)
        item = self.shop.find(ctx.guild_id, args.text("article") or "")
        note = await self.buy(ctx, item)
        await ctx.show(Panel([notice("success", ctx.t("shop.bought_title"), note)]))

    async def complete_items(self, ctx: Context, option: str, typed: str) -> list[CommandChoice]:
        settings = self.bank.settings(ctx.guild_id)
        needle = name_key(typed.lstrip("#"))
        choices: list[CommandChoice] = []
        for item in self.shop.items(ctx.guild_id):
            if needle and needle not in name_key(item.name) and needle != str(item.number):
                continue
            label = f"#{item.number} · {item.name} · {coins(ctx, item.price, settings)} · {self.stock_text(ctx, item)}"
            choices.append({"name": clip(label, 100), "value": f"#{item.number}"})
            if len(choices) >= CHOICES_MAX:
                break
        return choices

    async def complete_categories(self, ctx: Context, option: str, typed: str) -> list[CommandChoice]:
        needle = typed.strip().lower()
        found = [name for name in self.shop.categories(ctx.guild_id) if needle in name][:CHOICES_MAX]
        return [{"name": clip(name, 100), "value": name} for name in found]

    async def complete_owned(self, ctx: Context, option: str, typed: str) -> list[CommandChoice]:
        needle = name_key(typed.lstrip("#"))
        choices: list[CommandChoice] = []
        for holding in self.shop.inventory(ctx.guild_id, ctx.author_id):
            item = holding.item
            if item.kind not in CONSUMABLE_KINDS or (needle and needle not in name_key(item.name)):
                continue
            choices.append({"name": clip(f"#{item.number} · {item.name} ×{holding.quantity}", 100), "value": f"#{item.number}"})
            if len(choices) >= CHOICES_MAX:
                break
        return choices

    async def slash_add(self, ctx: Context, args: Args) -> None:
        settings = self.bank.require(ctx.guild_id)
        kind = TYPE_SLUGS.get(args.text("type") or "objet", "item")
        role_id = args.role("role")
        duration = args.duration("duree")
        low: int | None = None
        high: int | None = None
        if kind in ROLE_KINDS:
            if role_id is None:
                raise InvalidArgument("shop.role_needed")
            await self.check_role(ctx, role_id)
        if kind == "temp_role" and (duration is None or not DURATION_MIN <= duration <= DURATION_MAX):
            raise InvalidArgument("shop.duration_needed")
        if kind in {"xp", "money"}:
            low, high = parse_values(args.text("valeur") or "")
        price = args.integer("prix") or 0
        draft = Draft(
            name=args.text("nom") or "",
            category=args.text("categorie") or "",
            kind=kind,
            price=price,
            description=args.text("description"),
            stock=args.integer("stock"),
            role_id=role_id,
            duration_secs=duration,
            value_min=low,
            value_max=high,
        )
        with readable(ctx):
            item = self.shop.add(ctx.guild_id, draft, self.now())
        embed = card(f"{KIND_EMOJIS[item.kind]} {ctx.t('shop.added_title')}", color=category_color("economy"), description=self.item_line(ctx, item, settings))
        await ctx.show(Panel([embed]))

    def inventory_panel(self, ctx: Context, note: str | None = None) -> Panel:
        self.bank.require(ctx.guild_id)
        holdings = self.shop.inventory(ctx.guild_id, ctx.author_id)
        temps = self.shop.temp_roles_of(ctx.guild_id, ctx.author_id)
        body = [f"{KIND_EMOJIS[holding.item.kind]} **{holding.item.name}** ×{group_number(holding.quantity, ctx.locale)}" for holding in holdings]
        fields: list[Field] = []
        if temps:
            fields.append(Field(ctx.t("shop.temp_roles"), "\n".join(self.temp_line(ctx, entry) for entry in temps)))
        embed = card(f"{BAG_EMOJI} {ctx.t('shop.inventory_title')}", color=category_color("economy"), description="\n".join(body) or ctx.t("shop.inventory_empty"), fields=fields)
        embeds = [embed] if not note else [notice("success", ctx.t("shop.used_title"), note), embed]
        usable = [holding for holding in holdings if holding.item.kind in CONSUMABLE_KINDS][:CHOICES_MAX]
        if not usable:
            return Panel(embeds)
        choices = [Choice(clip(f"{holding.item.name} ×{holding.quantity}", 100), str(holding.item.number), emoji=KIND_EMOJIS[holding.item.kind]) for holding in usable]
        return Panel(embeds, [menu(ctx.pid("shopi", "use"), ctx.t("shop.pick_use"), choices)])

    def temp_line(self, ctx: Context, entry: TempRole) -> str:
        return ctx.t("shop.temp_role_line", role=f"<@&{entry.role_id}>", time=f"<t:{entry.expires_at}:R>")

    async def slash_inventory(self, ctx: Context, args: Args) -> None:
        await ctx.show(self.inventory_panel(ctx))

    async def use(self, ctx: Context, item: Item) -> str:
        settings = self.bank.require(ctx.guild_id)
        now = self.now()
        if item.kind == "money":
            used, amount, account = self.shop.use_money(ctx.guild_id, ctx.author_id, item.number, now, self.host.randomness)
            return ctx.t("shop.used_money", item=used.name, amount=coins(ctx, amount, settings), wallet=coins(ctx, account.wallet, settings))
        if item.kind == "jail":
            used, _ = self.shop.use_jail(ctx.guild_id, ctx.author_id, item.number, now)
            return ctx.t("shop.used_jail", item=used.name)
        if item.kind == "xp":
            levels = self.host.levels
            if levels is None or not levels.xp.settings(ctx.guild_id).enabled:
                raise InvalidArgument("shop.xp_disabled")
            if item.value_min is None or item.value_max is None:
                raise InvalidArgument("shop.not_usable", item=item.name)
            amount = self.host.randomness.randint(item.value_min, item.value_max)
            with self.bank.economy.db.transaction():
                self.shop.take(ctx.guild_id, ctx.author_id, item.number, now)
                change = levels.xp.grant(ctx.guild_id, ctx.author_id, amount, now=float(now))
            await levels.settle(change, ctx.channel_id)
            return ctx.t("shop.used_xp", item=item.name, xp=group_number(change.new_total - change.old_total, ctx.locale), level=change.new_level)
        raise InvalidArgument("shop.not_usable", item=item.name)

    async def slash_use(self, ctx: Context, args: Args) -> None:
        self.bank.require(ctx.guild_id)
        item = self.shop.find(ctx.guild_id, args.text("article") or "")
        await ctx.show(self.inventory_panel(ctx, await self.use(ctx, item)))

    async def route_use(self, ctx: Context, parts: list[str]) -> None:
        picked = self._picked(ctx)
        item = self.shop.find(ctx.guild_id, f"#{picked[0]}" if picked else "")
        await ctx.replace(self.inventory_panel(ctx, await self.use(ctx, item)))

    async def expire_roles(self) -> None:
        now = self.now()
        for entry in self.shop.due_temp_roles(now, EXPIRY_BUDGET):
            locale = self.services.store.settings(entry.guild_id).locale
            reason = self.services.catalog.text(locale, "shop.expired_reason")
            try:
                await self.guilds.remove_role(entry.guild_id, entry.user_id, entry.role_id, reason)
            except NotFoundError:
                self.shop.drop_temp_role(entry)
                continue
            except RcordApiError as error:
                if entry.attempts + 1 >= ATTEMPTS_MAX:
                    self.shop.drop_temp_role(entry)
                    self.log.warning("temporary role %s of %s on guild %s given up after %d attempts: %s", entry.role_id, entry.user_id, entry.guild_id, entry.attempts + 1, error)
                    continue
                wait = min(RETRY_MAX, 60 * 2 ** min(entry.attempts, 6))
                self.shop.defer_temp_role(entry, wait, now)
                self.log.warning("removing temporary role %s of %s on guild %s failed, retrying in %d s: %s", entry.role_id, entry.user_id, entry.guild_id, wait, error)
                continue
            self.shop.drop_temp_role(entry)


def setup(host: Host) -> None:
    cog = ShopCog(host)
    registry = host.registry
    article = Param("article", "text", required=True, autocomplete=True, max_length=60)
    registry.add(Command(("boutique", "voir"), cog.slash_view, (Param("categorie", "text", autocomplete=True, max_length=30), Param("page", "integer", min_value=1, max_value=100)), cooldown=3.0, completer=cog.complete_categories))
    registry.add(Command(("boutique", "acheter"), cog.slash_buy, (article,), cooldown=3.0, completer=cog.complete_items))
    registry.add(
        Command(
            ("boutique", "ajouter-article"),
            cog.slash_add,
            (
                Param("nom", "text", required=True, max_length=NAME_MAX),
                Param("prix", "integer", required=True, min_value=1, max_value=AMOUNT_MAX),
                Param("type", "word", choices=tuple(TYPE_SLUGS)),
                Param("categorie", "text", max_length=30),
                Param("description", "text", max_length=DESCRIPTION_MAX),
                Param("stock", "integer", min_value=0, max_value=STOCK_MAX),
                Param("role", "role"),
                Param("duree", "duration"),
                Param("valeur", "text", max_length=25),
            ),
            permissions=(MANAGE_GUILD,),
            cooldown=3.0,
        )
    )
    registry.add(Command(("boutique", "inventaire"), cog.slash_inventory, cooldown=3.0))
    registry.add(Command(("boutique", "utiliser"), cog.slash_use, (Param("article", "text", required=True, autocomplete=True, max_length=60),), cooldown=3.0, completer=cog.complete_owned))
    registry.route("shopv:cat", cog.route_category)
    registry.route("shopv:page", cog.route_page)
    registry.route("shopv:buy", cog.route_buy)
    registry.route("shopi:use", cog.route_use)
    host.events.every("temporary roles", EXPIRY_EVERY, cog.expire_roles)
