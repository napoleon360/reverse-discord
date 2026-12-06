from __future__ import annotations

import asyncio
from typing import Final

from rcord_bot import Permissions
from rcord_bot.files import AttachmentBuilder

from ..core.bank import Bank, coins, readable
from ..core.commands import Args, Command, Context, Param
from ..core.economy import parse_amount
from ..core.economy_store import EcoSettings
from ..core.errors import InvalidArgument
from ..core.host import Host
from ..core.market import ASSET_BY_SYMBOL, ASSETS, HISTORY_POINTS, Asset, asset_of, change_pct, parse_quantity, pct_text, price_text, quantity_text, sell_value
from ..core.market_store import MarketStore, Quote
from ..core.migrations import MARKET_SYMBOLS
from ..core.png_engine import AVERAGE_WINDOW, ChartData, render_chart
from ..core.publish import defer_public, publish
from ..ui import Choice, Field, Panel, buttons, card, category_color, close_button, lines, menu, notice

NAME = "market"
CHART_PERMISSIONS = Permissions.VIEW_CHANNEL | Permissions.SEND_MESSAGES | Permissions.ATTACH_FILES
TICK_EVERY: Final = 60.0
CHART_TIME_MARKS: Final = 4
UP: Final = "\U0001F7E2"
DOWN: Final = "\U0001F534"
FLAT: Final = "⚪"
CHART_EMOJI: Final = "\U0001F4C8"
EVENT_EMOJIS: Final[dict[str, str]] = {"crash": "\U0001F4C9", "surge": "\U0001F680", "calm": "\U0001F54A️"}


def trend(before: int, after: int) -> str:
    if after > before:
        return UP
    if after < before:
        return DOWN
    return FLAT


class MarketCog:
    def __init__(self, host: Host) -> None:
        self.host = host
        self.services = host.services
        self.bank: Bank = host.economy()
        self.market: MarketStore = self.bank.market
        self.clock = host.services.clock
        self.log = host.services.log.getChild("market")

    def now(self) -> int:
        return int(self.clock())

    def _picked(self, ctx: Context) -> list[str]:
        return [] if ctx.interaction is None else list(ctx.interaction.values)

    def require(self, ctx: Context) -> EcoSettings:
        settings = self.bank.require(ctx.guild_id)
        if not settings.market_enabled:
            raise InvalidArgument("market.disabled")
        self.market.ensure(ctx.guild_id, self.now(), self.host.randomness)
        return settings

    def quote_line(self, ctx: Context, asset: Asset, quote: Quote) -> str:
        change = change_pct(quote.previous, quote.price)
        return f"{trend(quote.previous, quote.price)} {asset.emoji} **{asset.symbol}** · {price_text(quote.price, ctx.locale)} · {pct_text(change, ctx.locale)}"

    def event_line(self, ctx: Context, settings: EcoSettings) -> str | None:
        if settings.market_event is None or self.now() - settings.market_event_at > 3 * 1_800:
            return None
        emoji = EVENT_EMOJIS.get(settings.market_event, "")
        symbol = settings.market_event_symbol or ctx.t("market.whole_market")
        return f"{emoji} " + ctx.t(f"market.event_lines.{settings.market_event}", asset=symbol)

    def market_panel(self, ctx: Context) -> Panel:
        settings = self.require(ctx)
        quotes = {quote.symbol: quote for quote in self.market.quotes(ctx.guild_id)}
        body = "\n".join(self.quote_line(ctx, asset, quotes[asset.symbol]) for asset in ASSETS if asset.symbol in quotes)
        description = lines(self.event_line(ctx, settings), body)
        embed = card(f"{CHART_EMOJI} {ctx.t('market.title')}", color=category_color("economy"), description=description, footer=ctx.t("market.footer", currency=settings.currency, points=HISTORY_POINTS))
        choices = [Choice(asset.symbol, asset.symbol, emoji=asset.emoji) for asset in ASSETS]
        return Panel([embed], [menu(ctx.pid("mkt", "detail"), ctx.t("market.pick_asset"), choices)])

    async def slash_market(self, ctx: Context, args: Args) -> None:
        await ctx.show(self.market_panel(ctx))

    def detail_panel(self, ctx: Context, symbol: str) -> Panel:
        settings = self.require(ctx)
        asset = asset_of(symbol)
        quote = self.market.quote(ctx.guild_id, asset.symbol)
        history = [price for _, price in self.market.history(ctx.guild_id, asset.symbol)]
        held = self.market.position(ctx.guild_id, ctx.author_id, asset.symbol)
        first = history[0] if history else quote.price
        fields = [
            Field(ctx.t("market.field_price"), price_text(quote.price, ctx.locale), True),
            Field(ctx.t("market.field_change"), pct_text(change_pct(quote.previous, quote.price), ctx.locale), True),
            Field(ctx.t("market.field_change_all", points=len(history)), pct_text(change_pct(first, quote.price), ctx.locale), True),
            Field(ctx.t("market.field_low"), price_text(min(history or [quote.price]), ctx.locale), True),
            Field(ctx.t("market.field_high"), price_text(max(history or [quote.price]), ctx.locale), True),
        ]
        if held is not None:
            value = sell_value(held.quantity, quote.price)
            fields.append(Field(ctx.t("market.field_held"), ctx.t("market.held_value", quantity=quantity_text(held.quantity, ctx.locale), value=coins(ctx, value, settings)), True))
        embed = card(f"{asset.emoji} {asset.symbol}", color=category_color("economy"), description=ctx.t("market.detail_hint", asset=asset.symbol), fields=fields)
        choices = [Choice(entry.symbol, entry.symbol, emoji=entry.emoji, default=entry.symbol == asset.symbol) for entry in ASSETS]
        return Panel([embed], [menu(ctx.pid("mkt", "detail"), ctx.t("market.pick_asset"), choices)])

    async def route_detail(self, ctx: Context, parts: list[str]) -> None:
        picked = self._picked(ctx)
        await ctx.replace(self.detail_panel(ctx, picked[0] if picked else "BTC"))

    async def slash_buy(self, ctx: Context, args: Args) -> None:
        settings = self.require(ctx)
        asset = asset_of(args.text("actif") or "")
        raw_quantity = args.text("quantite")
        raw_budget = args.text("montant")
        if (raw_quantity is None) == (raw_budget is None):
            raise InvalidArgument("market.quantity_or_budget")
        now = self.now()
        with readable(ctx, settings):
            if raw_quantity is not None:
                trade = self.market.buy(ctx.guild_id, ctx.author_id, asset.symbol, now, quantity=parse_quantity(raw_quantity))
            else:
                wallet = self.bank.economy.open_account(ctx.guild_id, ctx.author_id, now).wallet
                trade = self.market.buy(ctx.guild_id, ctx.author_id, asset.symbol, now, budget=parse_amount(raw_budget or "", wallet))
        held = "" if trade.position is None else quantity_text(trade.position.quantity, ctx.locale)
        body = lines(
            ctx.t("market.bought", quantity=quantity_text(trade.quantity, ctx.locale), asset=asset.symbol, price=price_text(trade.price, ctx.locale), cost=coins(ctx, trade.amount, settings)),
            ctx.t("market.now_held", quantity=held, asset=asset.symbol),
        )
        await ctx.show(Panel([notice("success", ctx.t("market.bought_title"), body, fields=[Field(ctx.t("economy.field_wallet"), coins(ctx, trade.account.wallet, settings), True)])]))

    async def slash_sell(self, ctx: Context, args: Args) -> None:
        settings = self.require(ctx)
        asset = asset_of(args.text("actif") or "")
        held = self.market.position(ctx.guild_id, ctx.author_id, asset.symbol)
        with readable(ctx, settings):
            quantity = parse_quantity(args.text("quantite") or "tout", 0 if held is None else held.quantity)
            trade = self.market.sell(ctx.guild_id, ctx.author_id, asset.symbol, quantity, self.now())
        left = ctx.t("market.none_left", asset=asset.symbol) if trade.position is None else ctx.t("market.now_held", quantity=quantity_text(trade.position.quantity, ctx.locale), asset=asset.symbol)
        body = lines(ctx.t("market.sold", quantity=quantity_text(trade.quantity, ctx.locale), asset=asset.symbol, price=price_text(trade.price, ctx.locale), amount=coins(ctx, trade.amount, settings)), left)
        await ctx.show(Panel([notice("success", ctx.t("market.sold_title"), body, fields=[Field(ctx.t("economy.field_wallet"), coins(ctx, trade.account.wallet, settings), True)])]))

    async def slash_portfolio(self, ctx: Context, args: Args) -> None:
        settings = self.require(ctx)
        quotes = {quote.symbol: quote for quote in self.market.quotes(ctx.guild_id)}
        rows: list[str] = []
        total = 0
        invested = 0
        for position in self.market.positions(ctx.guild_id, ctx.author_id):
            quote = quotes.get(position.symbol)
            if quote is None:
                continue
            value = sell_value(position.quantity, quote.price)
            total += value
            invested += position.invested
            gain = change_pct(position.invested, value) if position.invested else 0.0
            asset = ASSET_BY_SYMBOL[position.symbol]
            rows.append(f"{trend(position.invested, value)} {asset.emoji} **{asset.symbol}** · {quantity_text(position.quantity, ctx.locale)} · {coins(ctx, value, settings)} · {pct_text(gain, ctx.locale)}")
        fields = [
            Field(ctx.t("market.field_value"), coins(ctx, total, settings), True),
            Field(ctx.t("market.field_invested"), coins(ctx, invested, settings), True),
            Field(ctx.t("market.field_result"), pct_text(change_pct(invested, total) if invested else 0.0, ctx.locale), True),
        ]
        embed = card(f"\U0001F4BC {ctx.t('market.portfolio_title')}", color=category_color("economy"), description="\n".join(rows) or ctx.t("market.portfolio_empty"), fields=fields)
        await ctx.show(Panel([embed]))

    def chart_times(self, ctx: Context, moments: list[int]) -> tuple[str, ...]:
        if len(moments) < 2:
            return ()
        last = moments[-1]
        marks = min(CHART_TIME_MARKS, len(moments))
        labels: list[str] = []
        for position in range(marks):
            moment = moments[round(position * (len(moments) - 1) / (marks - 1))]
            minutes = max(0, last - moment) // 60
            if minutes == 0:
                labels.append(ctx.t("market.chart_now"))
            elif minutes < 120:
                labels.append(ctx.t("market.chart_ago_minutes", minutes=minutes))
            else:
                labels.append(ctx.t("market.chart_ago_hours", hours=round(minutes / 60)))
        return tuple(labels)

    def chart_data(self, ctx: Context, asset: Asset) -> tuple[ChartData, str]:
        history = self.market.history(ctx.guild_id, asset.symbol)
        points = tuple(price for _, price in history)
        first, last = points[0], points[-1]
        variation = pct_text(change_pct(first, last), ctx.locale)
        low, high = min(points), max(points)
        data = ChartData(
            title=asset.symbol,
            subtitle=ctx.t("market.chart_subtitle", points=len(points)),
            points=points,
            price_label=price_text(last, ctx.locale),
            change_label=variation,
            rising=last >= first,
            min_label=ctx.t("market.chart_min", price=price_text(low, ctx.locale)),
            max_label=ctx.t("market.chart_max", price=price_text(high, ctx.locale)),
            average_label=ctx.t("market.chart_average", points=AVERAGE_WINDOW),
            axis=lambda value: price_text(value, ctx.locale),
            times=self.chart_times(ctx, [moment for moment, _ in history]),
        )
        description = ctx.t("market.chart_alt", asset=asset.symbol, points=len(points), low=price_text(low, ctx.locale), high=price_text(high, ctx.locale), change=variation)
        return data, description

    async def slash_chart(self, ctx: Context, args: Args) -> None:
        self.require(ctx)
        asset = asset_of(args.text("actif") or "")
        await ctx.require_bot(CHART_PERMISSIONS, ctx.channel_id)
        data, description = self.chart_data(ctx, asset)
        await defer_public(ctx)
        rendered = await asyncio.to_thread(render_chart, data)
        image = AttachmentBuilder(rendered, name=f"bourse-{asset.symbol.lower()}.png", description=description)
        closing = buttons(close_button(ctx.t, ctx.pid("panel", "close")))
        await publish(ctx, [], [] if closing is None else [closing], image)

    async def tick(self) -> None:
        now = self.now()
        for guild_id in self.market.due(now):
            event = self.market.tick(guild_id, now, self.host.randomness)
            if event.event is not None:
                self.log.info("market event %s on %s for guild %s", event.event, event.symbol or "all", guild_id)


def setup(host: Host) -> None:
    cog = MarketCog(host)
    registry = host.registry
    asset = Param("actif", "word", required=True, choices=MARKET_SYMBOLS)
    registry.add(Command(("bourse", "marche"), cog.slash_market, cooldown=3.0))
    registry.add(Command(("bourse", "acheter"), cog.slash_buy, (asset, Param("quantite", "text", max_length=20), Param("montant", "text", max_length=20)), cooldown=3.0))
    registry.add(Command(("bourse", "vendre"), cog.slash_sell, (asset, Param("quantite", "text", max_length=20)), cooldown=3.0))
    registry.add(Command(("bourse", "portefeuille"), cog.slash_portfolio, cooldown=3.0))
    registry.add(Command(("bourse", "graphique"), cog.slash_chart, (asset,), cooldown=10.0))
    registry.route("mkt:detail", cog.route_detail)
    host.events.every("stock market", TICK_EVERY, cog.tick)
