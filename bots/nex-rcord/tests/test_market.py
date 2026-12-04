from __future__ import annotations

import random
import unittest
from typing import Any, cast

from rcord_bot import Permissions

from nex_rcord.core.commands import CLOSE_ROUTE
from nex_rcord.core.errors import InvalidArgument
from nex_rcord.core.market import (
    ASSET_BY_SYMBOL,
    ASSETS,
    HISTORY_POINTS,
    QUANTITY_SCALE,
    TICK_SECONDS,
    affordable,
    buy_cost,
    ceiling_price,
    floor_price,
    parse_quantity,
    price_text,
    quantity_text,
    sell_value,
    step_price,
)
from nex_rcord.core.png_engine import CHART_HEIGHT, CHART_WIDTH, ChartData, inspect, moving_average, render_chart

from .slash import Panels
from .support import BOT_ROLE, GUILD, MEMBER, OTHER, World, role


def key_of(action: object) -> str:
    try:
        if callable(action):
            action()
    except InvalidArgument as error:
        return error.key
    return ""


class Arithmetic(unittest.TestCase):
    def test_quantities_have_six_decimals_at_most(self) -> None:
        self.assertEqual(parse_quantity("2"), 2 * QUANTITY_SCALE)
        self.assertEqual(parse_quantity("0,5"), QUANTITY_SCALE // 2)
        self.assertEqual(parse_quantity("0.000001"), 1)
        self.assertEqual(parse_quantity("tout", 1_234), 1_234)
        for wrong in ("0.0000001", "abc", "-1", "1e3", ""):
            self.assertEqual(key_of(lambda wrong=wrong: parse_quantity(wrong)), "market.quantity_invalid", wrong)
        self.assertEqual(key_of(lambda: parse_quantity("0")), "market.quantity_positive")
        self.assertEqual(key_of(lambda: parse_quantity("tout", 0)), "market.nothing_held")
        self.assertEqual(quantity_text(1_500_000, "fr"), "1,5")
        self.assertEqual(quantity_text(2_000_000, "en"), "2")
        self.assertEqual(price_text(500_000_000, "en"), "50,000.00")
        self.assertEqual(price_text(1_500, "fr"), "0,1500")

    def test_buying_rounds_up_and_selling_rounds_down(self) -> None:
        rng = random.Random(5)
        for _ in range(5_000):
            price = rng.randint(1, 10_000_000_000)
            quantity = rng.randint(1, 10**12)
            cost = buy_cost(quantity, price)
            value = sell_value(quantity, price)
            self.assertLessEqual(value, cost)
            self.assertLessEqual(cost - value, 1)
            budget = rng.randint(1, 10**9)
            bought = affordable(budget, price)
            self.assertLessEqual(buy_cost(bought, price), budget)
            self.assertGreater(buy_cost(bought + 1, price), budget - 1)

    def test_prices_stay_between_a_floor_and_a_ceiling(self) -> None:
        rng = random.Random(9)
        for asset in ASSETS:
            price = asset.base
            for event in (None, "crash", "crash", "crash", "surge", "calm") * 60:
                price = step_price(asset, price, rng, event)
                self.assertTrue(floor_price(asset) <= price <= ceiling_price(asset), asset.symbol)


class Exchange(unittest.TestCase):
    def setUp(self) -> None:
        self.world = World()
        self.panels = Panels(self.world)
        self.bank = self.panels.host.economy()
        self.market = self.bank.market
        self.economy = self.bank.economy
        self.economy.update(GUILD, enabled=True, start_balance=100_000)
        self.now = int(self.world.clock())
        self.market.ensure(GUILD, self.now, random.Random(2))

    def tearDown(self) -> None:
        self.panels.close()

    def test_opening_seeds_forty_eight_points_per_asset(self) -> None:
        quotes = self.market.quotes(GUILD)
        self.assertEqual([quote.symbol for quote in quotes], ["BTC", "ETH", "DOGE", "SOL", "XRP", "ADA", "NEX", "GOLD", "OIL"])
        for quote in quotes:
            history = self.market.history(GUILD, quote.symbol)
            self.assertEqual(len(history), HISTORY_POINTS)
            self.assertEqual(history[-1], (self.now, quote.price))
            self.assertEqual([at for at, _ in history], sorted(at for at, _ in history))
        self.assertEqual(self.market.due(self.now + TICK_SECONDS - 1), [])
        self.assertEqual(self.market.due(self.now + TICK_SECONDS), [GUILD])

    def test_ticks_keep_a_rolling_history(self) -> None:
        rng = random.Random(8)
        moment = self.now
        events: set[str] = set()
        for _ in range(60):
            moment += TICK_SECONDS
            tick = self.market.tick(GUILD, moment, rng)
            if tick.event is not None:
                events.add(tick.event)
        for asset in ASSETS:
            history = self.market.history(GUILD, asset.symbol)
            self.assertEqual(len(history), HISTORY_POINTS)
            self.assertEqual(history[-1][0], moment)
            self.assertEqual(history[-1][1], self.market.quote(GUILD, asset.symbol).price)
        self.assertTrue(events)
        settings = self.economy.settings(GUILD)
        self.assertEqual(settings.market_tick_at, moment)
        self.assertIn(settings.market_event, events)

    def test_trades_are_atomic_and_never_create_money(self) -> None:
        price = self.market.quote(GUILD, "ETH").price
        trade = self.market.buy(GUILD, MEMBER, "eth", self.now, quantity=parse_quantity("0,5"))
        self.assertEqual(trade.amount, buy_cost(QUANTITY_SCALE // 2, price))
        self.assertEqual(trade.account.wallet, 100_000 - trade.amount)
        sold = self.market.sell(GUILD, MEMBER, "ETH", QUANTITY_SCALE // 2, self.now)
        self.assertLessEqual(sold.amount, trade.amount)
        self.assertIsNone(sold.position)
        self.assertEqual(self.market.positions(GUILD, MEMBER), [])
        self.assertEqual(key_of(lambda: self.market.sell(GUILD, MEMBER, "ETH", 1, self.now)), "market.nothing_held")
        self.assertEqual(key_of(lambda: self.market.buy(GUILD, MEMBER, "BTC", self.now, quantity=100 * QUANTITY_SCALE)), "economy.not_enough")
        self.assertIsNone(self.market.position(GUILD, MEMBER, "BTC"))
        self.assertEqual(key_of(lambda: self.market.buy(GUILD, MEMBER, "PEPE", self.now, quantity=1)), "market.asset_unknown")
        self.market.buy(GUILD, MEMBER, "DOGE", self.now, quantity=10 * QUANTITY_SCALE)
        self.assertEqual(key_of(lambda: self.market.sell(GUILD, MEMBER, "DOGE", 1, self.now)), "market.sale_too_small")
        self.assertEqual(key_of(lambda: self.market.sell(GUILD, MEMBER, "DOGE", 11 * QUANTITY_SCALE, self.now)), "market.not_enough_held")
        kinds = [entry.kind for entry in self.economy.history(GUILD, MEMBER, 0, 10)[0]]
        self.assertEqual(kinds[:3], ["market_buy", "market_sell", "market_buy"])

    def test_a_budget_buys_what_it_can_afford(self) -> None:
        price = self.market.quote(GUILD, "GOLD").price
        trade = self.market.buy(GUILD, MEMBER, "GOLD", self.now, budget=10_000)
        self.assertEqual(trade.quantity, affordable(10_000, price))
        self.assertLessEqual(trade.amount, 10_000)
        self.assertEqual(key_of(lambda: self.market.buy(GUILD, MEMBER, "BTC", self.now, budget=0)), "market.quantity_positive")

    def test_wealth_counts_the_portfolio(self) -> None:
        trade = self.market.buy(GUILD, MEMBER, "NEX", self.now, quantity=3 * QUANTITY_SCALE)
        worth = self.market.worth(GUILD)
        self.assertEqual(worth[MEMBER], sell_value(3 * QUANTITY_SCALE, trade.price))
        self.assertNotIn(OTHER, worth)


class Charts(unittest.TestCase):
    def test_the_chart_is_a_real_png(self) -> None:
        points = tuple(ASSET_BY_SYMBOL["BTC"].base + step * 1_000_000 for step in range(HISTORY_POINTS))
        data = ChartData("BTC", "48 points", points, "50 000", "+4,70 %", True, "min 50 000", "max 52 350", "moyenne", str)
        png = render_chart(data)
        self.assertEqual(png[:8], b"\x89PNG\r\n\x1a\n")
        info = inspect(png)
        self.assertEqual((info.width, info.height), (CHART_WIDTH, CHART_HEIGHT))
        self.assertEqual(info.chunks[-1], "IEND")
        flat = render_chart(ChartData("DOGE", "", (1_500,) * HISTORY_POINTS, "0,15", "0,00 %", True, "min", "max", "moyenne", str))
        self.assertEqual(flat[:8], b"\x89PNG\r\n\x1a\n")
        self.assertEqual(moving_average([2, 4, 6, 8], 2), [2.0, 3.0, 5.0, 7.0])


class MarketCommands(unittest.IsolatedAsyncioTestCase):
    def setUp(self) -> None:
        self.panels = Panels()
        self.world = self.panels.world
        self.bank = self.panels.host.economy()
        self.bank.economy.update(GUILD, enabled=True)
        bits = Permissions.VIEW_CHANNEL | Permissions.SEND_MESSAGES | Permissions.ATTACH_FILES
        self.world.guilds.role_list = [role(BOT_ROLE, "Nex", 5, bits) if entry["id"] == BOT_ROLE else entry for entry in self.world.guilds.role_list]

    def tearDown(self) -> None:
        self.panels.close()

    def text(self, key: str, **values: object) -> str:
        return self.world.catalog.text("fr", key, **values)

    async def test_buy_then_post_a_public_chart(self) -> None:
        market = await self.panels.slash(MEMBER, "bourse marche")
        self.assertIn(self.text("market.title"), market.text)
        self.assertEqual(len(market.option_values("mkt:detail")), 9)
        both = await self.panels.slash(MEMBER, "bourse acheter", actif="NEX", quantite="1", montant="100")
        self.assertIn(self.text("market.quantity_or_budget"), both.text)
        self.world.clock.advance(4)
        bought = await self.panels.slash(MEMBER, "bourse acheter", actif="NEX", montant="100")
        self.assertIn(self.text("market.bought_title"), bought.text)
        position = self.bank.market.position(GUILD, MEMBER, "NEX")
        assert position is not None
        self.assertGreater(position.quantity, 0)
        self.assertLessEqual(self.bank.economy.account(GUILD, MEMBER).wallet, 500)
        self.assertGreaterEqual(self.bank.economy.account(GUILD, MEMBER).wallet, 400)
        portfolio = await self.panels.slash(MEMBER, "bourse portefeuille")
        self.assertIn("NEX", portfolio.text)
        chart = await self.panels.slash(MEMBER, "bourse graphique", actif="NEX")
        self.assertEqual(cast("dict[str, Any]", chart.calls[0][2]), {"type": "deferred_channel_message", "data": {}})
        self.assertFalse(chart.ephemeral)
        self.assertEqual(len(chart.uploads), 1)
        upload = chart.uploads[0]
        self.assertEqual(upload.name, "bourse-nex.png")
        self.assertEqual(upload.data[:8], b"\x89PNG\r\n\x1a\n")
        self.assertEqual((inspect(upload.data).width, inspect(upload.data).height), (CHART_WIDTH, CHART_HEIGHT))
        self.assertIn("NEX", upload.description)
        self.assertEqual([":".join(custom.split(":")[1:3]) for custom in chart.custom_ids], [CLOSE_ROUTE])
        self.world.clock.advance(4)
        sold = await self.panels.slash(MEMBER, "bourse vendre", actif="NEX")
        self.assertIn(self.text("market.none_left", asset="NEX"), sold.text)
        self.assertIsNone(self.bank.market.position(GUILD, MEMBER, "NEX"))

    async def test_the_chart_needs_attach_files_and_the_market_switch(self) -> None:
        bits = Permissions.VIEW_CHANNEL | Permissions.SEND_MESSAGES
        self.world.guilds.role_list = [role(BOT_ROLE, "Nex", 5, bits) if entry["id"] == BOT_ROLE else entry for entry in self.world.guilds.role_list]
        blocked = await self.panels.slash(MEMBER, "bourse graphique", actif="BTC")
        self.assertTrue(blocked.ephemeral)
        self.assertEqual(blocked.uploads, [])
        self.bank.economy.update(GUILD, market_enabled=False)
        self.world.clock.advance(11)
        closed = await self.panels.slash(MEMBER, "bourse marche")
        self.assertIn(self.text("market.disabled"), closed.text)
        self.assertIn(self.text("hints.market.disabled"), closed.text)

    async def test_the_periodic_tick_moves_open_markets_only(self) -> None:
        await self.panels.slash(MEMBER, "bourse marche")
        before = self.bank.market.quote(GUILD, "BTC").seq
        self.world.clock.advance(TICK_SECONDS)
        await self.panels.events.tick()
        self.assertEqual(self.bank.market.quote(GUILD, "BTC").seq, before + 1)
        self.bank.economy.update(GUILD, market_enabled=False)
        self.world.clock.advance(TICK_SECONDS)
        await self.panels.events.tick()
        self.assertEqual(self.bank.market.quote(GUILD, "BTC").seq, before + 1)


if __name__ == "__main__":
    unittest.main()
