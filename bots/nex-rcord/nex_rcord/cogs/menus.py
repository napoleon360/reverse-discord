from __future__ import annotations

import asyncio
from collections.abc import Mapping
from typing import cast

from rcord_bot import EmbedBuilder, NotFoundError, Permissions, snowflake_time
from rcord_bot.models import Message

from ..core.commands import Args, Context
from ..core.errors import InvalidArgument, MissingPermissions
from ..core.host import Host
from ..core.i18n import format_date
from ..core.media import adult_elsewhere
from ..core.parsers import member_id, truncate
from ..core.translate import TranslationUnavailable, translatable_text
from ..ui import Field, Panel, card, category_color, modal, success, text_field, tone_color
from .moderation import ModerationCog

NAME = "menus"
MODERATE = Permissions.MODERATE_MEMBERS
QUICK_CHECK_SECONDS = 1.5
MEMBER_INFO = "Infos membre"
CASE_FILE = "Casier"
QUICK_WARN = "Warn rapide"
REPORT = "Signaler au staff"
MESSAGE_INFO = "Infos / Traduire message"
ROLES_SHOWN = 15
EXCERPT_MAX = 1_000
TRANSLATION_SHOWN = 3_900


class MenusCog:
    def __init__(self, host: Host) -> None:
        self.host = host
        self.services = host.services
        self.store = host.services.store
        self.access = host.services.access
        self.moderation = ModerationCog(host)

    def _target_user(self, ctx: Context) -> str:
        interaction = ctx.interaction
        user = None if interaction is None else interaction.target_user
        if user is None:
            raise InvalidArgument("menus.no_target")
        return user["id"]

    def _target_message(self, ctx: Context) -> Message:
        interaction = ctx.interaction
        message = None if interaction is None else interaction.target_message
        if message is None:
            raise InvalidArgument("menus.no_target")
        return message

    async def member_info(self, ctx: Context) -> None:
        interaction = ctx.interaction
        user = None if interaction is None else interaction.target_user
        if interaction is None or user is None:
            raise InvalidArgument("menus.no_target")
        target = interaction.target_member
        name = (target.get("nick") if target else None) or user.get("display_name") or user["username"]
        embed = card(name, color=category_color("menus"), description=f"<@{user['id']}>")
        embed.add_field(ctx.t("menus.username"), user["username"], True)
        embed.add_field(ctx.t("menus.identifier"), f"`{user['id']}`", True)
        embed.add_field(ctx.t("menus.created"), format_date(snowflake_time(user["id"]) // 1000, ctx.locale), True)
        if user.get("bot"):
            embed.add_field(ctx.t("menus.bot"), ctx.t("config.on"), True)
        if target is None:
            embed.add_field(ctx.t("menus.membership"), ctx.t("menus.not_member"), False)
        else:
            roles = sorted((role for role in await self.access.guilds.roles(ctx.guild_id) if role["id"] in target["role_ids"]), key=lambda role: -role["position"])
            shown = " ".join(f"<@&{role['id']}>" for role in roles[:ROLES_SHOWN])
            extra = "" if len(roles) <= ROLES_SHOWN else " " + ctx.t("menus.more", count=len(roles) - ROLES_SHOWN)
            embed.add_field(ctx.t("menus.roles", count=len(roles)), (shown + extra) or ctx.t("config.none"), False)
            until = target.get("timed_out_until")
            if until is not None and until > int(self.services.clock()):
                embed.add_field(ctx.t("menus.timed_out"), format_date(until, ctx.locale), True)
        if await self.access.has(ctx.guild_id, ctx.author_id, MODERATE, moderator_roles=True):
            settings = self.store.settings(ctx.guild_id)
            active = len(self.store.active_warns(ctx.guild_id, user["id"], settings.warn_expiry_days))
            total = self.store.count_cases_for(ctx.guild_id, user["id"])
            summary = ctx.t("menus.case_summary", active=active, total=total)
            latest = self.store.cases_for(ctx.guild_id, user["id"], limit=1)
            if latest:
                last = latest[0]
                summary += "\n" + ctx.t("menus.last_case", number=last.number, action=ctx.t(f"actions.{last.kind}"), date=format_date(last.created_at, ctx.locale))
            embed.add_field(ctx.t("menus.case_file"), summary, False)
        await ctx.show(Panel([embed]))

    async def case_file(self, ctx: Context) -> None:
        await self.moderation.show_history(ctx, self._target_user(ctx))

    async def quick_warn(self, ctx: Context) -> None:
        target = self._target_user(ctx)
        try:
            allowed = await asyncio.wait_for(self.access.has(ctx.guild_id, ctx.author_id, MODERATE, moderator_roles=True), QUICK_CHECK_SECONDS)
        except asyncio.TimeoutError:
            allowed = True
        if not allowed:
            raise MissingPermissions(MODERATE, for_bot=False)
        field = text_field("raison", ctx.t("moderation.reason_label"), placeholder=ctx.t("moderation.reason_placeholder"), paragraph=True, required=False, max_length=500)
        await ctx.modal(modal(ctx.pid("qwarn", "submit", target), ctx.t("menus.quick_warn_title"), field))

    async def quick_warn_submit(self, ctx: Context, parts: list[str]) -> None:
        target = member_id(parts[0]) if parts else None
        interaction = ctx.interaction
        if target is None or interaction is None:
            raise InvalidArgument("errors.stale_button")
        await ctx.require(MODERATE, moderator_roles=True)
        reason = (interaction.field("raison") or "").strip() or None
        await self.moderation.warn(ctx, Args({"membres": [target], "raison": reason}))

    async def report(self, ctx: Context) -> None:
        message = self._target_message(ctx)
        if self.store.settings(ctx.guild_id).log_channel_id is None:
            raise InvalidArgument("menus.report_no_logs")
        field = text_field("raison", ctx.t("menus.report_reason"), placeholder=ctx.t("menus.report_placeholder"), paragraph=True, required=True, max_length=500)
        await ctx.modal(modal(ctx.pid("report", "submit", message["channel_id"], message["id"]), ctx.t("menus.report_title"), field))

    async def report_submit(self, ctx: Context, parts: list[str]) -> None:
        interaction = ctx.interaction
        if interaction is None or len(parts) != 2 or not all(part.isdigit() for part in parts):
            raise InvalidArgument("errors.stale_button")
        channel_id, message_id = parts
        if await self.access.guilds.channel_guild(channel_id) != ctx.guild_id:
            raise InvalidArgument("errors.stale_button")
        if self.store.settings(ctx.guild_id).log_channel_id is None:
            raise InvalidArgument("menus.report_no_logs")
        reason = (interaction.field("raison") or "").strip()
        locale = self.services.sanctions.guild_locale(ctx.guild_id)
        text = self.services.catalog.text
        try:
            reported: Message | None = await self.host.bot.api.message(channel_id, message_id)
        except NotFoundError:
            reported = None
        fields = [Field(text(locale, "menus.reporter"), f"<@{ctx.author_id}>", True), Field(text(locale, "menus.channel"), f"<#{channel_id}>", True)]
        if reported is None:
            fields.append(Field(text(locale, "menus.message"), text(locale, "menus.message_gone", id=message_id)))
        else:
            fields.append(Field(text(locale, "menus.author"), f"<@{reported['author_id']}>", True))
            if await adult_elsewhere(self.access.guilds, ctx.guild_id, channel_id, self.store.settings(ctx.guild_id).log_channel_id):
                excerpt = text(locale, "menus.excerpt_adult")
            elif reported.get("spoiler") is True:
                excerpt = text(locale, "menus.excerpt_spoiler")
            else:
                excerpt = truncate(reported.get("content", "") or text(locale, "menus.no_text"), EXCERPT_MAX)
            fields.append(Field(text(locale, "menus.excerpt"), excerpt))
            fields.append(Field(text(locale, "menus.message"), f"`{message_id}`", True))
        embed = card(
            text(locale, "menus.report_log_title"),
            color=tone_color("error"),
            description=truncate(reason or text(locale, "cases.no_reason_shown"), EXCERPT_MAX),
            fields=fields,
            timestamp_ms=int(self.services.clock() * 1000),
        )
        if not await self.services.sanctions.log_embed(ctx.guild_id, embed):
            raise InvalidArgument("menus.report_failed")
        await ctx.show(success(ctx.t("menus.report_sent_title"), ctx.t("menus.report_sent")))

    async def message_info(self, ctx: Context) -> None:
        message = self._target_message(ctx)
        await ctx.defer(ephemeral=True)
        info = card(
            ctx.t("menus.message_title"),
            color=category_color("menus"),
            fields=[
                Field(ctx.t("menus.author"), f"<@{message['author_id']}>", True),
                Field(ctx.t("menus.channel"), f"<#{message['channel_id']}>", True),
                Field(ctx.t("menus.sent"), format_date(snowflake_time(message["id"]) // 1000, ctx.locale), True),
                Field(ctx.t("menus.length"), str(len(message.get("content", ""))), True),
                Field(ctx.t("menus.attachments"), str(len(message.get("attachments", []))), True),
                Field(ctx.t("menus.edited"), ctx.t("config.on" if message.get("edited") else "config.off"), True),
                Field(ctx.t("menus.identifier"), f"`{message['id']}`", True),
            ],
        )
        embeds: list[EmbedBuilder] = [info]
        notice = ""
        provider = self.store.settings(ctx.guild_id).translation_provider
        content = translatable_text(cast("Mapping[str, object]", message))
        hub = self.services.translation
        if provider != "none" and provider in hub.available and message.get("spoiler") is True:
            notice = ctx.t("translation.spoiler")
        elif provider != "none" and provider in hub.available and content is not None:
            try:
                translated = await hub.translate(provider, content, ctx.locale)
            except TranslationUnavailable:
                notice = ctx.t("translation.unavailable")
            else:
                name = ctx.t(f"translation.names.{translated.provider}")
                detected = translated.source or ctx.t("translation.unknown_language")
                block = card(ctx.t("translation.title", provider=name), color=tone_color("info"), description=truncate(translated.text, TRANSLATION_SHOWN), footer=ctx.t("translation.detected", language=detected, provider=name))
                embeds.append(block)
        await ctx.show(Panel(embeds, [], notice))


def setup(host: Host) -> None:
    cog = MenusCog(host)
    registry = host.registry
    registry.user_menu(MEMBER_INFO, cog.member_info)
    registry.user_menu(CASE_FILE, cog.case_file, permissions=(MODERATE, Permissions.MANAGE_MESSAGES), moderator_roles=True)
    registry.user_menu(QUICK_WARN, cog.quick_warn, answer="modal", permissions=(MODERATE,), moderator_roles=True)
    registry.message_menu(REPORT, cog.report, answer="modal")
    registry.message_menu(MESSAGE_INFO, cog.message_info)
    registry.route("qwarn:submit", cog.quick_warn_submit, answer="reply")
    registry.route("report:submit", cog.report_submit, answer="reply")

