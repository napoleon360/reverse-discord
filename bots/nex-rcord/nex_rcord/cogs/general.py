from __future__ import annotations

from ..core.commands import Args, Command, Context, Param
from ..core.host import Host
from ..core.i18n import resolve_locale
from ..ui import success

NAME = "general"


async def language(ctx: Context, args: Args) -> None:
    choice = args.text("choix") or "reset"
    store = ctx.services.store
    if choice == "reset":
        store.set_user_locale(ctx.author_id, None)
    else:
        store.set_user_locale(ctx.author_id, choice)
    ctx.locale = resolve_locale(store.user_locale(ctx.author_id), store.settings(ctx.guild_id).locale)
    key = "language.reset" if choice == "reset" else "language.set"
    await ctx.show(success(ctx.t("language.saved"), ctx.t(key, language=ctx.t(f"language.names.{ctx.locale}"))))


def setup(host: Host) -> None:
    host.registry.add(Command(("langue",), language, (Param("choix", "word", required=True, choices=("fr", "en", "reset")),), cooldown=3.0, dm=True))
