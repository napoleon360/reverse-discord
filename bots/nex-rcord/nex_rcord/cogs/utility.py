from __future__ import annotations

import platform
from typing import Final

from rcord_bot.builders import EmbedBuilder
from rcord_bot.constants import snowflake_time

from .. import __version__
from ..core.birthday_store import BirthdayStore
from ..core.commands import Args, Command, Context, Param
from ..core.economy import money
from ..core.errors import InvalidArgument
from ..core.guilds import MemberProfile
from ..core.host import Host
from ..core.i18n import format_date
from ..core.levels import group_number, progress, progress_bar
from ..core.parsers import fmt_dur
from ..core.stats import count_members
from ..core.xp_store import XpStore
from ..ui import Field, Panel, card, category_color

NAME = "utility"
ROLES_SHOWN: Final = 15
MONTHS: Final = 12


def latency_text(ctx: Context, latency: float | None) -> str:
    return ctx.t("info.unknown") if latency is None else ctx.t("info.milliseconds", value=round(latency * 1000))


class UtilityCog:
    def __init__(self, host: Host) -> None:
        self.host = host
        self.services = host.services
        self.guilds = host.services.access.guilds
        self.access = host.services.access
        self.xp = XpStore(host.services.store)
        self.birthdays = BirthdayStore(host.services.store)

    def info_card(self, title: str, description: str | None = None, fields: list[Field] | None = None) -> EmbedBuilder:
        return card(title, color=category_color("general"), description=description, fields=fields or [])

    def uptime(self, ctx: Context) -> str:
        return fmt_dur(max(1, int(self.services.clock() - self.host.started_at)), ctx.locale)

    async def slash_ping(self, ctx: Context, args: Args) -> None:
        fields = [Field(ctx.t("info.gateway"), latency_text(ctx, self.host.bot.latency), True), Field(ctx.t("info.uptime"), self.uptime(ctx), True)]
        await ctx.show(Panel([self.info_card(f"🏓 {ctx.t('info.ping_title')}", ctx.t("info.ping_text"), fields)]))

    async def slash_bot(self, ctx: Context, args: Args) -> None:
        user = self.host.bot.user
        name = user["username"] if user is not None else "Nex"
        fields = [
            Field(ctx.t("info.version"), f"Nex {__version__}", True),
            Field(ctx.t("info.servers"), str(len(self.host.bot.cache.guilds)), True),
            Field(ctx.t("info.gateway"), latency_text(ctx, self.host.bot.latency), True),
            Field(ctx.t("info.uptime"), self.uptime(ctx), True),
            Field(ctx.t("info.commands"), ctx.t("info.commands_count", commands=len(self.host.registry.commands), menus=len(self.host.registry.menus)), True),
            Field(ctx.t("info.modules"), str(len(self.host.order)), True),
            Field(ctx.t("info.python"), platform.python_version(), True),
        ]
        await ctx.show(Panel([self.info_card(f"🤖 {name}", ctx.t("info.bot_text"), fields)]))

    async def slash_server(self, ctx: Context, args: Args) -> None:
        guild = await self.guilds.guild_info(ctx.guild_id)
        counts = await count_members(self.guilds, ctx.guild_id)
        channels = await self.guilds.channels(ctx.guild_id)
        roles = [role for role in await self.guilds.roles(ctx.guild_id) if role["id"] != ctx.guild_id]
        kinds = {kind: sum(1 for channel in channels if channel.kind == kind) for kind in ("text", "voice", "category")}
        fields = [
            Field(ctx.t("info.owner"), f"<@{guild.owner_id}>", True),
            Field(ctx.t("info.identifier"), f"`{guild.guild_id}`", True),
            Field(ctx.t("info.created"), format_date(snowflake_time(guild.guild_id) // 1000, ctx.locale), True),
            Field(ctx.t("info.members"), ctx.t("info.members_text", total=counts.members, humans=counts.humans, bots=counts.bots), True),
            Field(ctx.t("info.channels"), ctx.t("info.channels_text", text=kinds["text"], voice=kinds["voice"], categories=kinds["category"]), True),
            Field(ctx.t("info.roles"), str(len(roles)), True),
            Field(ctx.t("info.in_voice"), str(counts.voice), True),
        ]
        if counts.online is not None:
            fields.append(Field(ctx.t("info.online"), str(counts.online), True))
        embed = self.info_card(f"🏠 {guild.name}", None, fields)
        if guild.icon_url:
            embed.set_thumbnail(guild.icon_url)
        if guild.banner_url:
            embed.set_image(guild.banner_url)
        await ctx.show(Panel([embed]))

    async def target(self, ctx: Context, args: Args) -> MemberProfile:
        user_id = args.member("membre") or ctx.author_id
        found = await self.guilds.profile(ctx.guild_id, user_id)
        if found is None:
            raise InvalidArgument("errors.member_not_found", member=f"<@{user_id}>")
        return found

    def shown_name(self, profile: MemberProfile) -> str:
        return profile.nick or profile.display_name

    async def slash_member(self, ctx: Context, args: Args) -> None:
        profile = await self.target(ctx, args)
        joined = await self.guilds.joined_at(ctx.guild_id, profile.user_id)
        roles = sorted((role for role in await self.guilds.roles(ctx.guild_id) if role["id"] in profile.role_ids), key=lambda role: -role["position"])
        shown = " ".join(f"<@&{role['id']}>" for role in roles[:ROLES_SHOWN])
        extra = "" if len(roles) <= ROLES_SHOWN else " " + ctx.t("info.more", count=len(roles) - ROLES_SHOWN)
        fields = [
            Field(ctx.t("info.username"), profile.username, True),
            Field(ctx.t("info.identifier"), f"`{profile.user_id}`", True),
            Field(ctx.t("info.created"), format_date(snowflake_time(profile.user_id) // 1000, ctx.locale), True),
            Field(ctx.t("info.joined"), ctx.t("info.unknown") if joined is None else format_date(joined, ctx.locale), True),
            Field(ctx.t("info.bot"), ctx.t("config.on") if profile.bot else ctx.t("config.off"), True),
            Field(ctx.t("info.roles_count", count=len(roles)), (shown + extra) or ctx.t("config.none")),
        ]
        if profile.timed_out_until is not None and profile.timed_out_until > int(self.services.clock()):
            fields.append(Field(ctx.t("info.timed_out"), format_date(profile.timed_out_until, ctx.locale), True))
        embed = self.info_card(f"👤 {self.shown_name(profile)}", f"<@{profile.user_id}>", fields)
        if profile.avatar_url:
            embed.set_thumbnail(profile.avatar_url)
        if profile.banner_url:
            embed.set_image(profile.banner_url)
        await ctx.show(Panel([embed]))

    async def slash_avatar(self, ctx: Context, args: Args) -> None:
        profile = await self.target(ctx, args)
        title = f"🖼️ {ctx.t('info.avatar_title', name=self.shown_name(profile))}"
        if not profile.avatar_url:
            await ctx.show(Panel([self.info_card(title, ctx.t("info.avatar_none", member=f"<@{profile.user_id}>"))]))
            return
        embed = self.info_card(title, f"<@{profile.user_id}>")
        embed.set_image(profile.avatar_url)
        await ctx.show(Panel([embed]))

    async def slash_banner(self, ctx: Context, args: Args) -> None:
        profile = await self.target(ctx, args)
        title = f"🎏 {ctx.t('info.banner_title', name=self.shown_name(profile))}"
        if not profile.banner_url:
            await ctx.show(Panel([self.info_card(title, ctx.t("info.banner_none", member=f"<@{profile.user_id}>"))]))
            return
        embed = self.info_card(title, f"<@{profile.user_id}>")
        embed.set_image(profile.banner_url)
        await ctx.show(Panel([embed]))

    async def slash_profile(self, ctx: Context, args: Args) -> None:
        profile = await self.target(ctx, args)
        fields: list[Field] = []
        settings = self.xp.settings(ctx.guild_id)
        if settings.enabled and not profile.bot:
            data = self.xp.profile(ctx.guild_id, profile.user_id)
            state = progress(settings.curve, data.total_xp)
            rank = self.xp.rank(ctx.guild_id, profile.user_id)
            place = ctx.t("profile.rank", rank=rank[0], total=rank[1]) if rank is not None else ctx.t("profile.unranked")
            bar = progress_bar(state.ratio)
            fields.append(Field(f"🏆 {ctx.t('profile.levels')}", ctx.t("profile.levels_text", level=state.level, xp=group_number(data.total_xp, ctx.locale), place=place, bar=bar)))
        eco = self.host.economy().settings(ctx.guild_id)
        if eco.enabled and not profile.bot:
            account = self.host.economy().economy.account(ctx.guild_id, profile.user_id)
            job = ctx.t(f"economy.jobs.{account.job}") if account.job else ctx.t("profile.no_job")
            fields.append(
                Field(
                    f"💰 {ctx.t('profile.economy')}",
                    ctx.t("profile.economy_text", wallet=money(account.wallet, ctx.locale, eco.currency), bank=money(account.bank, ctx.locale, eco.currency), job=job),
                )
            )
        birthday = self.birthdays.get(ctx.guild_id, profile.user_id)
        if birthday is not None and 1 <= birthday.month <= MONTHS:
            fields.append(Field(f"🎂 {ctx.t('profile.birthday')}", ctx.t("profile.birthday_text", day=birthday.day, month=ctx.t(f"profile.months.{birthday.month}"))))
        joined = await self.guilds.joined_at(ctx.guild_id, profile.user_id)
        if joined is not None:
            fields.append(Field(f"📅 {ctx.t('profile.member_since')}", format_date(joined, ctx.locale), True))
        description = f"<@{profile.user_id}>" if fields else ctx.t("profile.empty", member=f"<@{profile.user_id}>")
        embed = self.info_card(f"🪪 {ctx.t('profile.title', name=self.shown_name(profile))}", description, fields)
        if profile.avatar_url:
            embed.set_thumbnail(profile.avatar_url)
        await ctx.show(Panel([embed]))


def setup(host: Host) -> None:
    cog = UtilityCog(host)
    registry = host.registry
    target = (Param("membre", "member"),)
    registry.add(Command(("ping",), cog.slash_ping, cooldown=3.0, dm=True))
    registry.add(Command(("profil",), cog.slash_profile, target, cooldown=5.0))
    registry.add(Command(("info", "bot"), cog.slash_bot, cooldown=5.0, dm=True))
    registry.add(Command(("info", "serveur"), cog.slash_server, cooldown=10.0))
    registry.add(Command(("info", "membre"), cog.slash_member, target, cooldown=5.0))
    registry.add(Command(("info", "avatar"), cog.slash_avatar, target, cooldown=3.0))
    registry.add(Command(("info", "banniere"), cog.slash_banner, target, cooldown=3.0))
