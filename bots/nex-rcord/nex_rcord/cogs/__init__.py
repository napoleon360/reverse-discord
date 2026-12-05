from __future__ import annotations

import asyncio
import importlib
from collections.abc import Callable

from ..core.host import Host
from . import birthdays, casino, companion, config, config_utils, economy, events, fun, general, giveaways, help, levels, market, menus, moderation, music, owner, security, shop, suggestions, tempvoice, tickets, tools, utility, welcome_roles

COG_ORDER: tuple[str, ...] = ("general", "config", "moderation", "security", "welcome_roles", "levels", "economy", "shop", "market", "casino", "music", "tickets", "giveaways", "events", "suggestions", "birthdays", "tempvoice", "fun", "companion", "tools", "config_utils", "utility", "owner", "menus", "help")

CLOSE_GRACE = 10.0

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
    giveaways.NAME: giveaways.setup,
    events.NAME: events.setup,
    suggestions.NAME: suggestions.setup,
    birthdays.NAME: birthdays.setup,
    tempvoice.NAME: tempvoice.setup,
    fun.NAME: fun.setup,
    companion.NAME: companion.setup,
    tools.NAME: tools.setup,
    config_utils.NAME: config_utils.setup,
    utility.NAME: utility.setup,
    owner.NAME: owner.setup,
    menus.NAME: menus.setup,
    help.NAME: help.setup,
}


def load_cogs(host: Host) -> list[str]:
    missing = [name for name in COG_ORDER if name not in _SETUPS]
    if missing or len(_SETUPS) != len(COG_ORDER):
        raise RuntimeError(f"the cog order and the cog modules disagree: {missing or sorted(_SETUPS)}")
    host.order = COG_ORDER

    async def reload_module(name: str) -> None:
        await reload_cog(host, name)

    host.reload_module = reload_module
    for name in COG_ORDER:
        with host.scoped(name):
            _SETUPS[name](host)
    return list(COG_ORDER)


async def reload_cog(host: Host, name: str, grace: float = CLOSE_GRACE) -> None:
    if name not in COG_ORDER:
        raise KeyError(name)
    for closer in host.closers.owned_by(name):
        await asyncio.wait_for(closer(), grace)
    restores = [part.forget(name) for part in host.parts()]
    try:
        module = importlib.reload(importlib.import_module(f"{__name__}.{name}"))
        setup: Callable[[Host], None] = getattr(module, "setup")
        with host.scoped(name):
            setup(host)
        _SETUPS[name] = setup
    except Exception:
        for part in host.parts():
            part.forget(name)
        for restore in restores:
            restore()
        raise
    finally:
        host.reorder()
