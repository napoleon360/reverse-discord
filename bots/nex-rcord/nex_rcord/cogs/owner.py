from __future__ import annotations

from pathlib import Path
from typing import Final

from rcord_bot import RcordApiError
from rcord_bot.models import CommandChoice

from .. import __version__
from ..core.backup import BackupError
from ..core.commands import Args, Command, Context, Param
from ..core.errors import InvalidArgument
from ..core.host import Host
from ..core.i18n import format_date
from ..core.parsers import fmt_dur
from ..core.stats import count_members
from ..ui import Field, Panel, card, category_color, notice

NAME = "owner"
COUNTED_GUILDS: Final = 25
CHOICES_MAX: Final = 25
KIB: Final = 1024


def size_text(size: int) -> str:
    if size < KIB * KIB:
        return f"{max(1, size // KIB)} Kio"
    return f"{size / (KIB * KIB):.1f} Mio"


def database_size(path: Path) -> int:
    total = 0
    for candidate in (path, path.with_name(path.name + "-wal"), path.with_name(path.name + "-shm")):
        if candidate.is_file():
            total += candidate.stat().st_size
    return total


class OwnerCog:
    def __init__(self, host: Host) -> None:
        self.host = host
        self.services = host.services
        self.guilds = host.services.access.guilds
        self.log = host.services.log.getChild("owner")

    def owner_card(self, title: str, description: str | None = None, fields: list[Field] | None = None) -> Panel:
        return Panel([card(title, color=category_color("owner"), description=description, fields=fields or [])])

    async def slash_sync(self, ctx: Context, args: Args) -> None:
        sync = self.host.sync_commands
        if sync is None:
            raise InvalidArgument("owner.sync_unready")
        await ctx.defer(ephemeral=True)
        try:
            count = await sync()
        except RcordApiError as error:
            raise InvalidArgument("owner.sync_failed", reason=str(error)) from error
        self.log.info("commands synchronised by %s", ctx.author_id)
        await ctx.show(Panel([notice("success", ctx.t("owner.sync_title"), ctx.t("owner.sync_text", count=count))]))

    async def complete_cog(self, ctx: Context, option: str, typed: str) -> list[CommandChoice]:
        folded = typed.strip().casefold()
        choices: list[CommandChoice] = [{"name": name, "value": name} for name in self.host.order if folded in name]
        return choices[:CHOICES_MAX]

    async def slash_reload(self, ctx: Context, args: Args) -> None:
        name = (args.text("module") or "").strip().casefold()
        reload = self.host.reload_module
        if reload is None or name not in self.host.order:
            raise InvalidArgument("owner.reload_unknown", name=name or "?", modules=", ".join(self.host.order))
        try:
            await reload(name)
        except Exception as error:
            self.log.exception("reloading %s failed", name)
            raise InvalidArgument("owner.reload_failed", name=name, reason=type(error).__name__) from error
        self.log.info("module %s reloaded by %s", name, ctx.author_id)
        registered = sum(1 for command in self.host.registry.commands if self.host.registry.owner_of(command.path) == name)
        await ctx.show(Panel([notice("success", ctx.t("owner.reload_title"), ctx.t("owner.reload_text", name=name, commands=registered))]))

    async def slash_backup(self, ctx: Context, args: Args) -> None:
        backup = self.host.backup_now
        if backup is None:
            raise InvalidArgument("owner.backup_unavailable")
        await ctx.defer(ephemeral=True)
        try:
            written = await backup()
        except (BackupError, OSError) as error:
            self.log.error("on-demand backup failed: %s", error)
            raise InvalidArgument("owner.backup_failed", reason=str(error)) from error
        size = written.stat().st_size if written.is_file() else 0
        self.log.info("on-demand backup %s written for %s", written.name, ctx.author_id)
        fields = [Field(ctx.t("owner.backup_file"), f"`{written.name}`", True), Field(ctx.t("owner.backup_size"), size_text(size), True), Field(ctx.t("owner.backup_check"), ctx.t("owner.backup_integrity"), True)]
        await ctx.show(Panel([notice("success", ctx.t("owner.backup_title"), ctx.t("owner.backup_text"), fields=fields)]))

    async def slash_stats(self, ctx: Context, args: Args) -> None:
        await ctx.defer(ephemeral=True)
        store = self.services.store
        present = store.present_guilds()
        members = 0
        for guild_id in present[:COUNTED_GUILDS]:
            try:
                members += (await count_members(self.guilds, guild_id, online=False)).members
            except RcordApiError as error:
                self.log.info("members of %s not counted: %s", guild_id, error)
        counted = ctx.t("owner.members_partial", members=members, guilds=COUNTED_GUILDS) if len(present) > COUNTED_GUILDS else str(members)
        latency = self.host.bot.latency
        backed = None if self.host.backup_state is None else self.host.backup_state()
        database = store.db.path
        fields = [
            Field(ctx.t("info.gateway"), ctx.t("info.unknown") if latency is None else ctx.t("info.milliseconds", value=round(latency * 1000)), True),
            Field(ctx.t("info.uptime"), fmt_dur(max(1, int(self.services.clock() - self.host.started_at)), ctx.locale), True),
            Field(ctx.t("info.servers"), str(len(present)), True),
            Field(ctx.t("info.members"), counted, True),
            Field(ctx.t("owner.database"), ctx.t("owner.database_text", size=size_text(database_size(database)), version=store.db.version), True),
            Field(ctx.t("owner.last_backup"), ctx.t("owner.never") if backed is None else format_date(int(backed), ctx.locale), True),
            Field(ctx.t("info.version"), f"Nex {__version__}", True),
        ]
        await ctx.show(self.owner_card(f"📈 {ctx.t('owner.stats_title')}", ctx.t("owner.stats_text"), fields))


def setup(host: Host) -> None:
    cog = OwnerCog(host)
    registry = host.registry
    registry.add(Command(("owner", "sync"), cog.slash_sync, bot_owner_only=True, cooldown=30.0))
    registry.add(Command(("owner", "reload"), cog.slash_reload, (Param("module", "word", required=True, autocomplete=True),), bot_owner_only=True, cooldown=10.0, completer=cog.complete_cog))
    registry.add(Command(("owner", "backup"), cog.slash_backup, bot_owner_only=True, cooldown=30.0))
    registry.add(Command(("owner", "botstats"), cog.slash_stats, bot_owner_only=True, cooldown=5.0))
