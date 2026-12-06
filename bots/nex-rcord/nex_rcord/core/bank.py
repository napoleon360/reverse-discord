from __future__ import annotations

from collections.abc import Generator
from contextlib import contextmanager
from dataclasses import dataclass

from rcord_bot import Permissions

from ..ui import Panel
from .casino_store import CasinoStore
from .commands import Context
from .economy import money
from .economy_store import EcoSettings, EconomyStore
from .errors import InvalidArgument, NexError
from .levels import group_number
from .market_store import MarketStore
from .mentions import AllowedMentions
from .shop_store import ShopStore
from .store import Store

PUBLIC_PERMISSIONS = Permissions.VIEW_CHANNEL | Permissions.SEND_MESSAGES


@dataclass
class Bank:
    economy: EconomyStore
    shop: ShopStore
    market: MarketStore
    casino: CasinoStore

    @classmethod
    def open(cls, store: Store) -> Bank:
        economy = EconomyStore(store)
        return cls(economy, ShopStore(economy), MarketStore(economy), CasinoStore(economy))

    def settings(self, guild_id: str) -> EcoSettings:
        return self.economy.settings(guild_id)

    def require(self, guild_id: str) -> EcoSettings:
        settings = self.economy.settings(guild_id)
        if not settings.enabled:
            raise InvalidArgument("economy.disabled")
        return settings


def coins(ctx: Context, amount: int, settings: EcoSettings) -> str:
    return money(amount, ctx.locale, settings.currency)


@contextmanager
def readable(ctx: Context, settings: EcoSettings | None = None) -> Generator[None, None, None]:
    try:
        yield
    except NexError as error:
        for key, value in list(error.values.items()):
            if isinstance(value, int) and not isinstance(value, bool):
                error.values[key] = group_number(value, ctx.locale) if settings is None else coins(ctx, value, settings)
        raise


async def can_post(ctx: Context) -> bool:
    return not await ctx.services.access.bot_missing(ctx.guild_id, PUBLIC_PERMISSIONS, ctx.channel_id)


async def post(ctx: Context, panel: Panel) -> None:
    public = await can_post(ctx)
    await ctx.answer(panel.content, embeds=panel.embeds, components=panel.rows, ephemeral=not public, allowed=AllowedMentions.nobody())
