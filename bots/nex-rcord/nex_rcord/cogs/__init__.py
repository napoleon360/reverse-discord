from __future__ import annotations

from collections.abc import Callable

from ..core.host import Host
from . import casino, config, economy, general, help, levels, market, menus, moderation, music, security, shop, tickets, welcome_roles

COG_ORDER: tuple[str, ...] = ("general", "config", "moderation", "security", "welcome_roles", "levels", "economy", "shop", "market", "casino", "music", "tickets", "menus", "help")

_SETUPS: dict[str, Callable[[Host], None]] = {
    general.NAME: general.setup,
    config.NAME: config.setup,
    moderation.NAME: moderation.setup,
    security.NAME: security.setup,
    welcome_roles.NAME: welcome_roles.setup,
    levels.NAME: levels.setup,
    economy.NAME: economy.setup,
    shop.NAME: shop.setup,
    market.NAME: market.setup,
    casino.NAME: casino.setup,
    music.NAME: music.setup,
    tickets.NAME: tickets.setup,
    menus.NAME: menus.setup,
    help.NAME: help.setup,
}


def load_cogs(host: Host) -> list[str]:
    missing = [name for name in COG_ORDER if name not in _SETUPS]
    if missing or len(_SETUPS) != len(COG_ORDER):
        raise RuntimeError(f"the cog order and the cog modules disagree: {missing or sorted(_SETUPS)}")
    for name in COG_ORDER:
        _SETUPS[name](host)
    return list(COG_ORDER)
