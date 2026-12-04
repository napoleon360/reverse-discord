from __future__ import annotations

import random
from dataclasses import dataclass

from .economy import AMOUNT_MAX
from .economy_store import Account, EconomyStore
from .errors import InvalidArgument
from .market import ASSET_BY_SYMBOL, ASSETS, HISTORY_POINTS, HOLDING_MAX, TICK_SECONDS, affordable, asset_of, buy_cost, pick_event, sell_value, step_price


@dataclass(frozen=True)
class Quote:
    symbol: str
    price: int
    previous: int
    seq: int


@dataclass(frozen=True)
class Position:
    symbol: str
    quantity: int
    invested: int


@dataclass(frozen=True)
class Trade:
    symbol: str
    quantity: int
    price: int
    amount: int
    account: Account
    position: Position | None


@dataclass(frozen=True)
class Tick:
    guild_id: str
    event: str | None
    symbol: str | None


class MarketStore:
    def __init__(self, economy: EconomyStore) -> None:
        self.economy = economy
        self.db = economy.db

    def ready(self, guild_id: str) -> bool:
        return self.db.one("SELECT 1 FROM market_assets WHERE guild_id = ? LIMIT 1", (guild_id,)) is not None

    def ensure(self, guild_id: str, now: int, rng: random.Random) -> None:
        if self.ready(guild_id):
            return
        with self.db.transaction():
            if self.ready(guild_id):
                return
            self.economy.ensure_settings(guild_id)
            start = now - (HISTORY_POINTS - 1) * TICK_SECONDS
            for asset in ASSETS:
                price = asset.base
                points: list[int] = []
                for _ in range(HISTORY_POINTS):
                    points.append(price)
                    price = step_price(asset, price, rng, None)
                last = points[-1]
                self.db.execute(
                    "INSERT INTO market_assets (guild_id, symbol, price, previous, seq, updated_at) VALUES (?, ?, ?, ?, ?, ?)",
                    (guild_id, asset.symbol, last, points[-2], HISTORY_POINTS - 1, now),
                )
                for seq, value in enumerate(points):
                    self.db.execute(
                        "INSERT INTO market_history (guild_id, symbol, seq, price, at) VALUES (?, ?, ?, ?, ?)",
                        (guild_id, asset.symbol, seq, value, start + seq * TICK_SECONDS),
                    )
            self.economy.update(guild_id, market_tick_at=now)

    def quotes(self, guild_id: str) -> list[Quote]:
        rows = self.db.all("SELECT symbol, price, previous, seq FROM market_assets WHERE guild_id = ?", (guild_id,))
        found = {str(row["symbol"]): Quote(str(row["symbol"]), int(row["price"]), int(row["previous"]), int(row["seq"])) for row in rows}
        return [found[asset.symbol] for asset in ASSETS if asset.symbol in found]

    def quote(self, guild_id: str, symbol: str) -> Quote:
        row = self.db.one("SELECT symbol, price, previous, seq FROM market_assets WHERE guild_id = ? AND symbol = ?", (guild_id, symbol))
        if row is None:
            raise InvalidArgument("market.closed")
        return Quote(str(row["symbol"]), int(row["price"]), int(row["previous"]), int(row["seq"]))

    def history(self, guild_id: str, symbol: str) -> list[tuple[int, int]]:
        rows = self.db.all("SELECT at, price FROM market_history WHERE guild_id = ? AND symbol = ? ORDER BY seq", (guild_id, symbol))
        return [(int(row["at"]), int(row["price"])) for row in rows]

    def due(self, now: int) -> list[str]:
        rows = self.db.all(
            "SELECT e.guild_id FROM eco_settings e JOIN guild_settings g ON g.guild_id = e.guild_id"
            " WHERE e.enabled = 1 AND e.market_enabled = 1 AND g.left_at IS NULL AND e.market_tick_at <= ?"
            " AND EXISTS (SELECT 1 FROM market_assets a WHERE a.guild_id = e.guild_id) ORDER BY e.guild_id",
            (now - TICK_SECONDS,),
        )
        return [str(row["guild_id"]) for row in rows]

    def tick(self, guild_id: str, now: int, rng: random.Random) -> Tick:
        picked = pick_event(rng)
        with self.db.transaction():
            for quote in self.quotes(guild_id):
                asset = ASSET_BY_SYMBOL[quote.symbol]
                event = None
                if picked is not None and (picked[0] == "calm" or picked[1] == quote.symbol):
                    event = picked[0]
                price = step_price(asset, quote.price, rng, event)
                seq = quote.seq + 1
                self.db.execute(
                    "UPDATE market_assets SET price = ?, previous = ?, seq = ?, updated_at = ? WHERE guild_id = ? AND symbol = ?",
                    (price, quote.price, seq, now, guild_id, quote.symbol),
                )
                self.db.execute("INSERT INTO market_history (guild_id, symbol, seq, price, at) VALUES (?, ?, ?, ?, ?)", (guild_id, quote.symbol, seq, price, now))
                self.db.execute("DELETE FROM market_history WHERE guild_id = ? AND symbol = ? AND seq <= ?", (guild_id, quote.symbol, seq - HISTORY_POINTS))
            values: dict[str, object] = {"market_tick_at": now}
            if picked is not None:
                values.update(market_event=picked[0], market_event_symbol=None if picked[0] == "calm" else picked[1], market_event_at=now)
            self.economy.update(guild_id, **values)
        if picked is None:
            return Tick(guild_id, None, None)
        return Tick(guild_id, picked[0], None if picked[0] == "calm" else picked[1])

    def position(self, guild_id: str, user_id: str, symbol: str) -> Position | None:
        row = self.db.one("SELECT quantity, invested FROM market_holdings WHERE guild_id = ? AND user_id = ? AND symbol = ?", (guild_id, user_id, symbol))
        return None if row is None else Position(symbol, int(row["quantity"]), int(row["invested"]))

    def positions(self, guild_id: str, user_id: str) -> list[Position]:
        rows = self.db.all("SELECT symbol, quantity, invested FROM market_holdings WHERE guild_id = ? AND user_id = ?", (guild_id, user_id))
        found = {str(row["symbol"]): Position(str(row["symbol"]), int(row["quantity"]), int(row["invested"])) for row in rows}
        return [found[asset.symbol] for asset in ASSETS if asset.symbol in found]

    def worth(self, guild_id: str) -> dict[str, int]:
        prices = {quote.symbol: quote.price for quote in self.quotes(guild_id)}
        totals: dict[str, int] = {}
        for row in self.db.all("SELECT user_id, symbol, quantity FROM market_holdings WHERE guild_id = ?", (guild_id,)):
            user = str(row["user_id"])
            totals[user] = totals.get(user, 0) + sell_value(int(row["quantity"]), prices.get(str(row["symbol"]), 0))
        return totals

    def buy(self, guild_id: str, user_id: str, symbol: str, now: int, *, quantity: int | None = None, budget: int | None = None) -> Trade:
        asset = asset_of(symbol)
        with self.db.transaction():
            quote = self.quote(guild_id, asset.symbol)
            if quantity is None:
                if budget is None or budget <= 0:
                    raise InvalidArgument("market.quantity_positive")
                quantity = affordable(budget, quote.price)
            if quantity <= 0:
                raise InvalidArgument("market.budget_too_small")
            cost = buy_cost(quantity, quote.price)
            if cost > AMOUNT_MAX:
                raise InvalidArgument("market.quantity_too_big")
            held = self.position(guild_id, user_id, asset.symbol)
            total = quantity + (0 if held is None else held.quantity)
            if total > HOLDING_MAX:
                raise InvalidArgument("market.quantity_too_big")
            account = self.economy.open_account(guild_id, user_id, now)
            account = self.economy.write(self.economy.debit(account, cost), now)
            invested = min(AMOUNT_MAX, cost + (0 if held is None else held.invested))
            self.db.execute(
                "INSERT INTO market_holdings (guild_id, user_id, symbol, quantity, invested, updated_at) VALUES (?, ?, ?, ?, ?, ?)"
                " ON CONFLICT (guild_id, user_id, symbol) DO UPDATE SET quantity = excluded.quantity, invested = excluded.invested, updated_at = excluded.updated_at",
                (guild_id, user_id, asset.symbol, total, invested, now),
            )
            self.economy.log(account, "market_buy", -cost, now, detail=f"{asset.symbol}:{quantity}")
            return Trade(asset.symbol, quantity, quote.price, cost, account, Position(asset.symbol, total, invested))

    def sell(self, guild_id: str, user_id: str, symbol: str, quantity: int, now: int) -> Trade:
        asset = asset_of(symbol)
        with self.db.transaction():
            quote = self.quote(guild_id, asset.symbol)
            held = self.position(guild_id, user_id, asset.symbol)
            if held is None:
                raise InvalidArgument("market.nothing_held")
            if quantity <= 0:
                raise InvalidArgument("market.quantity_positive")
            if quantity > held.quantity:
                raise InvalidArgument("market.not_enough_held")
            proceeds = sell_value(quantity, quote.price)
            if proceeds <= 0:
                raise InvalidArgument("market.sale_too_small")
            account = self.economy.open_account(guild_id, user_id, now)
            account, applied = self.economy.credit(account, proceeds, clamp=False)
            self.economy.write(account, now)
            left = held.quantity - quantity
            position: Position | None = None
            if left <= 0:
                self.db.execute("DELETE FROM market_holdings WHERE guild_id = ? AND user_id = ? AND symbol = ?", (guild_id, user_id, asset.symbol))
            else:
                invested = held.invested - held.invested * quantity // held.quantity
                self.db.execute(
                    "UPDATE market_holdings SET quantity = ?, invested = ?, updated_at = ? WHERE guild_id = ? AND user_id = ? AND symbol = ?",
                    (left, invested, now, guild_id, user_id, asset.symbol),
                )
                position = Position(asset.symbol, left, invested)
            self.economy.log(account, "market_sell", applied, now, detail=f"{asset.symbol}:{quantity}")
            return Trade(asset.symbol, quantity, quote.price, applied, account, position)
