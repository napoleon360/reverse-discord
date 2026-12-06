from __future__ import annotations

import asyncio
from collections.abc import Awaitable, Callable
from typing import Final

from rcord_bot import Intents, NotFoundError, Permissions, RateLimitError, RcordApiError
from rcord_bot.builders import ActionRowBuilder, EmbedBuilder, ModalBuilder
from rcord_bot.models import CommandChoice, Message, Role

from ..core.assign import assignable_role
from ..core.commands import Args, Command, Context, Param
from ..core.community import ZoneBook
from ..core.events import MemberJoin, MemberLeave, VoiceChange
from ..core.community_store import CommunityStore
from ..core.custom import BODY_MAX, CUSTOM_MAX, KEYWORD_MAX, NAME_MAX, CustomCommand, CustomStore, clean_args, normalize_keyword, normalize_name, parse_color, parse_template, render, split_trigger
from ..core.errors import InvalidArgument, MissingPermissions
from ..core.guilds import ChannelInfo
from ..core.host import Host
from ..core.mentions import AllowedMentions
from ..core.permissions import GRANT_ROLES, top_position
from ..core.sections import ConfigSection
from ..core.stats import GOAL_MAX, ONLINE_POLL, STAT_EMOJIS, STAT_ORDER, Counts, RenameLimiter, StatChannel, StatsStore, count_members, counter_name
from ..core.themes import THEMES, Deployment, Plan, PlannedItem, Theme, ThemeStore, plan_theme
from ..core.xp_store import XpStore
from ..ui import Choice, Field, Panel, back_button, button, buttons, card, category_color, channel_menu, clip, confirm, lines, menu, modal, notice, pager, paginate, role_menu, text_field

NAME = "config_utils"
MANAGE_GUILD: Final = Permissions.MANAGE_GUILD
STATS_BITS: Final = Permissions.MANAGE_CHANNELS | Permissions.MANAGE_ROLES
THEME_BITS: Final = Permissions.MANAGE_GUILD | Permissions.MANAGE_CHANNELS | Permissions.MANAGE_ROLES
READ_ONLY_MARK: Final = "🔒"
LOGS_BITS: Final = Permissions.VIEW_CHANNEL | Permissions.SEND_MESSAGES
SEND_BITS: Final = Permissions.VIEW_CHANNEL | Permissions.SEND_MESSAGES
STATS_SWEEP: Final = 60.0
STATS_FULL: Final = 600.0
CHANNEL_COOLDOWN: Final = 3.0
MEMBER_COOLDOWN: Final = 5.0
COOLDOWN_MEMORY: Final = 5_000
LISTED: Final = 25
PREVIEW_LINES: Final = 30
RATE_RETRIES: Final = 3
SETUP_STEPS: Final = 5
SETUP_ZONES: Final[tuple[str, ...]] = ("Europe/Paris", "Europe/Brussels", "Europe/Zurich", "Europe/Luxembourg", "America/Toronto", "America/Montreal", "Africa/Casablanca", "Africa/Abidjan", "Africa/Dakar", "Indian/Reunion", "Pacific/Noumea", "UTC")
SETUP_FIXED_ZONES: Final[tuple[str, ...]] = ("UTC", "UTC+01:00", "UTC+02:00", "UTC+03:00", "UTC+04:00", "UTC+11:00", "UTC-04:00", "UTC-05:00")
SETUP_MODULES: Final[tuple[str, ...]] = ("levels", "economy")
ITEM_EMOJIS: Final[dict[str, str]] = {"role": "🎭", "category": "📁", "text": "💬", "voice": "🔊"}
STATUS_EMOJIS: Final[dict[str, str]] = {"running": "⏳", "done": "✅", "failed": "⚠️", "interrupted": "⏹️"}


class ConfigUtilsCog:
    def __init__(self, host: Host) -> None:
        self.host = host
        self.services = host.services
        self.store = host.services.store
        self.access = host.services.access
        self.guilds = host.services.access.guilds
        self.outbox = host.services.outbox
        self.catalog = host.services.catalog
        self.clock = host.services.clock
        self.custom = CustomStore(host.services.store)
        self.stats = StatsStore(host.services.store)
        self.themes = ThemeStore(host.services.store)
        self.community = CommunityStore(host.services.store)
        self.xp = XpStore(host.services.store)
        self.zones = ZoneBook()
        self.limiter = RenameLimiter(self.clock)
        self.counts: dict[str, Counts] = {}
        self.online_polled: dict[str, float] = {}
        self.member_dirty: set[str] = set()
        self.voice_dirty: set[str] = set()
        self.last_full = 0.0
        self.cooldowns: dict[tuple[str, str], float] = {}
        self.tasks: set[asyncio.Task[None]] = set()
        self.deploying: dict[str, int] = {}
        self.log = host.services.log.getChild("config_utils")
        self.themes.interrupt_stale()
        for guild_id in self.stats.guilds():
            for channel in self.stats.channels(guild_id):
                if channel.renamed_at is not None:
                    self.limiter.seed(channel.channel_id, float(channel.renamed_at))
            self.member_dirty.add(guild_id)

    def guild_t(self, guild_id: str, key: str, **values: object) -> str:
        return self.catalog.text(self.store.settings(guild_id).locale, key, **values)

    def tools_card(self, title: str, description: str | None = None, fields: list[Field] | None = None) -> EmbedBuilder:
        return card(title, color=category_color("config"), description=description, fields=fields or [])

    def with_note(self, ctx: Context, note: str | None, panel: Panel) -> Panel:
        if not note:
            return panel
        return Panel([notice("success", ctx.t("config.saved"), note), *panel.embeds], panel.rows, panel.content)

    async def require(self, ctx: Context) -> None:
        await ctx.require(MANAGE_GUILD)

    def picked(self, ctx: Context) -> list[str]:
        return [] if ctx.interaction is None else list(ctx.interaction.values)

    def field(self, ctx: Context, name: str) -> str:
        return "" if ctx.interaction is None else (ctx.interaction.field(name) or "")

    async def zone_panel(self, ctx: Context, note: str | None = None) -> Panel:
        zone = self.community.settings(ctx.guild_id).timezone
        _, known = self.zones.effective(zone)
        description = ctx.t("tools.zone_text", zone=zone) if known else ctx.t("tools.zone_unknown", zone=zone)
        embed = self.tools_card(f"🌍 {ctx.t('config.sections.fuseau')}", description)
        row = buttons(button("primary", ctx.pid("evc", "tz", "fuseau"), ctx.t("events.edit_zone"), emoji="🌍"), back_button(ctx.t, ctx.pid("cfg", "home")))
        return self.with_note(ctx, note, Panel([embed]).with_rows(row))

    def zone_summary(self, ctx: Context) -> str:
        return self.community.settings(ctx.guild_id).timezone

    def message_content(self) -> bool:
        return bool(self.host.intents() & Intents.MESSAGE_CONTENT)

    async def custom_panel(self, ctx: Context, note: str | None = None, wanted: int = 1) -> Panel:
        commands = self.custom.commands(ctx.guild_id)
        page = paginate(len(commands), wanted, LISTED)
        shown = commands[page.offset : page.offset + page.size]
        intent = ctx.t("custom.intent_on") if self.message_content() else ctx.t("custom.intent_off")
        description = lines(ctx.t("custom.section_text", limit=CUSTOM_MAX), ctx.t("custom.variables"), intent)
        listed = [self.custom_line(ctx, command) for command in shown]
        fields = [Field(ctx.t("custom.field_commands", count=len(commands), limit=CUSTOM_MAX), "\n".join(listed) or ctx.t("custom.none"))]
        embed = self.tools_card(f"🧩 {ctx.t('config.sections.perso')}", description, fields)
        rows: list[ActionRowBuilder] = []
        if commands:
            rows.append(menu(ctx.pid("ccmd", "pick"), ctx.t("custom.pick"), [Choice(command.name, command.name, description=clip(command.body.replace("\n", " "), 90), emoji="🧩") for command in shown]))
        panel = Panel([embed], rows).with_rows(pager(ctx.t, page, target=lambda number: ctx.pid("ccmd", "page", number), indicator=ctx.pid("ccmd", "at", page.number)), buttons(button("success", ctx.pid("ccmd", "new"), ctx.t("custom.add"), emoji="➕", disabled=len(commands) >= CUSTOM_MAX), back_button(ctx.t, ctx.pid("cfg", "home"))))
        return self.with_note(ctx, note, panel)

    def custom_line(self, ctx: Context, command: CustomCommand) -> str:
        keyword = f" · `{command.keyword}`" if command.keyword else ""
        role = f" · <@&{command.role_id}>" if command.role_id else ""
        return f"`/perso {command.name}`{keyword} · {ctx.t(f'custom.kinds.{command.kind}')}{role}"

    def custom_summary(self, ctx: Context) -> str:
        return ctx.t("custom.summary", count=self.custom.count(ctx.guild_id))

    async def custom_problems(self, ctx: Context) -> list[str]:
        if self.custom.keyword_count(ctx.guild_id) and not self.message_content():
            return [ctx.t("diagnostic.custom_keywords")]
        return []

    def custom_detail(self, ctx: Context, command: CustomCommand, note: str | None = None) -> Panel:
        fields = [
            Field(ctx.t("custom.field_slash"), f"`/perso {command.name}`", True),
            Field(ctx.t("custom.field_keyword"), f"`{command.keyword}`" if command.keyword else ctx.t("custom.no_keyword"), True),
            Field(ctx.t("custom.field_kind"), ctx.t(f"custom.kinds.{command.kind}") + ("" if command.color is None else f" · #{command.color:06X}"), True),
            Field(ctx.t("custom.field_role"), f"<@&{command.role_id}>" if command.role_id else ctx.t("custom.no_role"), True),
            Field(ctx.t("custom.field_uses"), str(command.uses), True),
            Field(ctx.t("custom.field_body"), clip(command.body, 1000)),
        ]
        embed = self.tools_card(f"🧩 {command.name}", None, fields)
        picker = role_menu(ctx.pid("ccmd", "role", command.name), ctx.t("custom.pick_role"), current=[command.role_id] if command.role_id else [], min_values=0, max_values=1)
        row = buttons(
            button("primary", ctx.pid("ccmd", "edit", command.name), ctx.t("custom.edit"), emoji="✏️"),
            button("secondary", ctx.pid("ccmd", "test", command.name), ctx.t("custom.test"), emoji="🧪"),
            button("danger", ctx.pid("ccmd", "del", command.name), ctx.t("custom.delete"), emoji="🗑️"),
            back_button(ctx.t, ctx.pid("cfg", "open", "perso")),
        )
        return self.with_note(ctx, note, Panel([embed], [picker]).with_rows(row))

    def custom_modal(self, ctx: Context, command: CustomCommand | None) -> ModalBuilder:
        return modal(
            ctx.pid("ccmd", "save", command.name if command else "-"),
            ctx.t("custom.form_title_edit" if command else "custom.form_title_new"),
            text_field("nom", ctx.t("custom.form_name"), max_length=NAME_MAX, value=command.name if command else None, placeholder="regles"),
            text_field("declencheur", ctx.t("custom.form_keyword"), max_length=KEYWORD_MAX, required=False, value=command.keyword if command else None, placeholder="!regles"),
            text_field("contenu", ctx.t("custom.form_body"), max_length=BODY_MAX, paragraph=True, value=command.body if command else None, placeholder=ctx.t("custom.form_body_hint")),
            text_field("couleur", ctx.t("custom.form_color"), max_length=7, required=False, value=None if command is None or command.color is None else f"#{command.color:06X}", placeholder="#5865F2"),
        )

    def custom_of(self, ctx: Context, parts: list[str]) -> CustomCommand:
        command = self.custom.command(ctx.guild_id, parts[0]) if parts else None
        if command is None:
            raise InvalidArgument("custom.gone")
        return command

    async def route_custom_pick(self, ctx: Context, parts: list[str]) -> None:
        await self.require(ctx)
        values = self.picked(ctx)
        await ctx.replace(self.custom_detail(ctx, self.custom_of(ctx, values[:1])))

    async def route_custom_new(self, ctx: Context, parts: list[str]) -> None:
        await self.require(ctx)
        if self.custom.count(ctx.guild_id) >= CUSTOM_MAX:
            raise InvalidArgument("custom.too_many", limit=CUSTOM_MAX)
        await ctx.modal(self.custom_modal(ctx, None))

    async def route_custom_edit(self, ctx: Context, parts: list[str]) -> None:
        await self.require(ctx)
        await ctx.modal(self.custom_modal(ctx, self.custom_of(ctx, parts)))

    async def route_custom_save(self, ctx: Context, parts: list[str]) -> None:
        await self.require(ctx)
        original = parts[0] if parts and parts[0] != "-" else None
        name = normalize_name(self.field(ctx, "nom"))
        keyword = normalize_keyword(self.field(ctx, "declencheur"))
        body = self.field(ctx, "contenu").strip()
        color = parse_color(self.field(ctx, "couleur"))
        parse_template(body)
        await self.host.screen_text(ctx.guild_id, ctx.author_id, ctx.channel_id, body)
        saved = self.custom.save(ctx.guild_id, ctx.author_id, name, keyword, body, color, original)
        note = ctx.t("custom.saved", name=saved.name)
        if saved.keyword and not self.message_content():
            note = lines(note, ctx.t("custom.saved_no_intent"))
        await ctx.replace(self.custom_detail(ctx, saved, note))

    async def delegable_role(self, ctx: Context, role_id: str) -> Role:
        role = await assignable_role(self.access, ctx.guild_id, role_id)
        if await self.access.is_owner(ctx.guild_id, ctx.author_id):
            return role
        roles = await self.guilds.roles(ctx.guild_id)
        standing = await self.access.standing(ctx.guild_id, ctx.author_id)
        if role["position"] >= top_position(standing.role_ids, roles, ctx.guild_id):
            raise InvalidArgument("custom.role_above_you", role=role["name"])
        granted = await self.access.permissions(ctx.guild_id, ctx.author_id)
        if not granted & Permissions.ADMINISTRATOR and role["permissions"] & ~granted:
            raise InvalidArgument("custom.role_permissions_you", role=role["name"])
        return role

    async def route_custom_role(self, ctx: Context, parts: list[str]) -> None:
        await self.require(ctx)
        command = self.custom_of(ctx, parts)
        values = self.picked(ctx)
        if not values:
            updated = self.custom.set_role(ctx.guild_id, command.name, None)
            await ctx.replace(self.custom_detail(ctx, updated, ctx.t("custom.role_cleared")))
            return
        await ctx.require_bot(GRANT_ROLES)
        role = await self.delegable_role(ctx, values[0])
        updated = self.custom.set_role(ctx.guild_id, command.name, role["id"])
        await ctx.replace(self.custom_detail(ctx, updated, ctx.t("custom.role_set", role=f"<@&{role['id']}>")))

    async def route_custom_test(self, ctx: Context, parts: list[str]) -> None:
        await self.require(ctx)
        command = self.custom_of(ctx, parts)
        output = render(command.template, ctx.t("custom.test_args"), self.host.randomness)
        await ctx.show(Panel([self.custom_embed(command, output), notice("info", ctx.t("custom.test_title"), ctx.t("custom.test_text"))]))

    async def route_custom_delete(self, ctx: Context, parts: list[str]) -> None:
        await self.require(ctx)
        command = self.custom_of(ctx, parts)
        await ctx.replace(confirm(ctx.t, ctx.t("custom.delete_title", name=command.name), ctx.t("custom.delete_text"), confirm_id=ctx.pid("ccmd", "delok", command.name), cancel_id=ctx.pid("ccmd", "show", command.name), confirm_label=ctx.t("custom.delete")))

    async def route_custom_page(self, ctx: Context, parts: list[str]) -> None:
        await self.require(ctx)
        await ctx.replace(await self.custom_panel(ctx, wanted=self.step_of(parts)))

    async def route_custom_show(self, ctx: Context, parts: list[str]) -> None:
        await self.require(ctx)
        await ctx.replace(self.custom_detail(ctx, self.custom_of(ctx, parts)))

    async def route_custom_delete_ok(self, ctx: Context, parts: list[str]) -> None:
        await self.require(ctx)
        command = self.custom_of(ctx, parts)
        self.custom.delete(ctx.guild_id, command.name)
        await ctx.replace(await self.custom_panel(ctx, ctx.t("custom.deleted", name=command.name)))

    def custom_embed(self, command: CustomCommand, output: str) -> EmbedBuilder:
        return card(None, color=command.color or category_color("config"), description=output)

    async def complete_custom(self, ctx: Context, option: str, typed: str) -> list[CommandChoice]:
        return [{"name": command.name, "value": command.name} for command in self.custom.matching(ctx.guild_id, typed, LISTED)]

    async def toggle_role(self, guild_id: str, user_id: str, command: CustomCommand) -> str | None:
        if command.role_id is None:
            return None
        locale = self.services.locale_for(guild_id, user_id)
        try:
            role = await assignable_role(self.access, guild_id, command.role_id)
        except InvalidArgument:
            return self.catalog.text(locale, "custom.role_unusable")
        member = await self.guilds.member(guild_id, user_id)
        if member is None:
            return None
        reason = self.catalog.text(locale, "custom.audit_role", name=command.name)
        try:
            if role["id"] in member.role_ids:
                await self.guilds.remove_role(guild_id, user_id, role["id"], reason)
                return self.catalog.text(locale, "custom.role_removed", role=f"<@&{role['id']}>")
            await self.guilds.add_role(guild_id, user_id, role["id"], reason)
            return self.catalog.text(locale, "custom.role_added", role=f"<@&{role['id']}>")
        except RcordApiError as error:
            self.log.info("custom command %s could not change role %s: %s", command.name, role["id"], error)
            return self.catalog.text(locale, "custom.role_unusable")

    async def slash_custom(self, ctx: Context, args: Args) -> None:
        raw = (args.text("nom") or "").strip().casefold()
        command = self.custom.command(ctx.guild_id, raw)
        if command is None:
            raise InvalidArgument("custom.unknown", name=clip(raw, 40))
        arguments = clean_args(args.text("arguments"))
        if arguments:
            await self.host.screen_text(ctx.guild_id, ctx.author_id, ctx.channel_id, arguments)
        output = render(command.template, arguments, self.host.randomness)
        self.custom.used(ctx.guild_id, command.name)
        role_note = await self.toggle_role(ctx.guild_id, ctx.author_id, command)
        embeds = [self.custom_embed(command, output)] if command.kind == "embed" else []
        if role_note:
            embeds.append(notice("info", role_note))
        await ctx.answer(output if command.kind == "text" else "", embeds=embeds, allowed=AllowedMentions.nobody())

    def cooled(self, guild_id: str, channel_id: str, user_id: str) -> bool:
        now = self.clock()
        if self.cooldowns.get(("channel", channel_id), 0.0) > now or self.cooldowns.get((guild_id, user_id), 0.0) > now:
            return False
        if len(self.cooldowns) > COOLDOWN_MEMORY:
            self.cooldowns = {key: until for key, until in self.cooldowns.items() if until > now}
        self.cooldowns[("channel", channel_id)] = now + CHANNEL_COOLDOWN
        self.cooldowns[(guild_id, user_id)] = now + MEMBER_COOLDOWN
        return True

    async def on_message(self, message: Message) -> bool:
        guild_id = message.get("guild_id") or ""
        found = split_trigger(message.get("content") or "")
        if not guild_id or found is None:
            return False
        keyword, rest = found
        if "%" in keyword:
            return False
        command = self.custom.by_keyword(guild_id, keyword)
        if command is None:
            return False
        channel_id = message["channel_id"]
        author_id = message["author_id"]
        if not self.cooled(guild_id, channel_id, author_id):
            return True
        if await self.access.bot_missing(guild_id, SEND_BITS, channel_id):
            return True
        arguments = clean_args(rest)
        if arguments and self.host.text_guard is not None and await self.host.text_guard(guild_id, author_id, channel_id, arguments) is not None:
            return True
        output = render(command.template, arguments, self.host.randomness)
        self.custom.used(guild_id, command.name)
        role_note = await self.toggle_role(guild_id, author_id, command)
        embeds = [self.custom_embed(command, output)] if command.kind == "embed" else []
        if role_note:
            embeds.append(notice("info", role_note))
        try:
            await self.outbox.send(channel_id, output if command.kind == "text" else "", embeds=embeds, reply_to=message["id"], allowed=AllowedMentions.nobody())
        except RcordApiError as error:
            self.log.info("custom command %s not answered in %s: %s", command.name, channel_id, error)
        return True

    def stat_label(self, guild_id: str, kind: str) -> str:
        return self.guild_t(guild_id, f"stats.kinds.{kind}")

    def stat_name(self, guild_id: str, kind: str, counts: Counts, goal: int | None) -> str:
        value = counts.value("members" if kind == "goal" else kind)
        return counter_name(self.stat_label(guild_id, kind), kind, value, goal)

    async def stats_panel(self, ctx: Context, note: str | None = None) -> Panel:
        channels = self.stats.channels(ctx.guild_id)
        lacking = await self.access.bot_missing(ctx.guild_id, STATS_BITS)
        listed = [f"<#{channel.channel_id}> · {channel.last_name or self.stat_label(ctx.guild_id, channel.kind)}" for channel in channels]
        description = lines(ctx.t("stats.section_text"), ctx.t("stats.online_note"), ctx.t("stats.missing_permissions") if lacking else None)
        fields = [Field(ctx.t("stats.field_counters", count=len(channels)), "\n".join(listed) or ctx.t("stats.none"))]
        embed = self.tools_card(f"📊 {ctx.t('config.sections.stats')}", description, fields)
        present = {channel.kind for channel in channels}
        missing = [kind for kind in STAT_ORDER if kind not in present]
        rows: list[ActionRowBuilder] = []
        if missing:
            rows.append(menu(ctx.pid("stats", "add"), ctx.t("stats.pick_add"), [Choice(self.stat_label(ctx.guild_id, kind), kind, description=ctx.t(f"stats.blurb.{kind}"), emoji=STAT_EMOJIS[kind]) for kind in missing]))
        if channels:
            rows.append(menu(ctx.pid("stats", "rm"), ctx.t("stats.pick_remove"), [Choice(self.stat_label(ctx.guild_id, channel.kind), channel.channel_id, emoji=STAT_EMOJIS[channel.kind]) for channel in channels]))
        goal = next((channel for channel in channels if channel.kind == "goal"), None)
        tools = buttons(button("secondary", ctx.pid("stats", "goal", goal.channel_id), ctx.t("stats.edit_goal"), emoji="🎯") if goal else None, back_button(ctx.t, ctx.pid("cfg", "home")))
        return self.with_note(ctx, note, Panel([embed], rows).with_rows(tools))

    def stats_summary(self, ctx: Context) -> str:
        return ctx.t("stats.summary", count=len(self.stats.channels(ctx.guild_id)))

    async def stats_problems(self, ctx: Context) -> list[str]:
        channels = self.stats.channels(ctx.guild_id)
        if not channels:
            return []
        known = {channel.channel_id for channel in await self.guilds.channels(ctx.guild_id)}
        return [ctx.t("diagnostic.stats_gone", counter=self.stat_label(ctx.guild_id, channel.kind)) for channel in channels if channel.channel_id not in known]

    async def stats_category(self, guild_id: str, channels: list[ChannelInfo], reason: str) -> str:
        current = self.stats.category(guild_id)
        if current is not None and any(channel.channel_id == current and channel.kind == "category" for channel in channels):
            return current
        created = await self.guilds.create_category(guild_id, self.guild_t(guild_id, "stats.category"), reason)
        self.stats.set_category(guild_id, created.channel_id)
        return created.channel_id

    async def create_counter(self, ctx: Context, kind: str, goal: int | None) -> StatChannel:
        await self.require(ctx)
        await ctx.require_bot(STATS_BITS)
        if self.stats.of_kind(ctx.guild_id, kind) is not None:
            raise InvalidArgument("stats.exists")
        reason = ctx.t("stats.audit_create")
        counts = await count_members(self.guilds, ctx.guild_id)
        if kind == "online" and counts.online is None:
            raise InvalidArgument("stats.online_failed")
        self.counts[ctx.guild_id] = counts
        self.online_polled[ctx.guild_id] = self.clock()
        parent = await self.stats_category(ctx.guild_id, await self.guilds.channels(ctx.guild_id), reason)
        name = self.stat_name(ctx.guild_id, kind, counts, goal)
        created = await self.guilds.create_voice_channel(ctx.guild_id, name, parent, 0, reason)
        try:
            await self.guilds.set_overwrite(created.channel_id, ctx.guild_id, "role", Permissions.VIEW_CHANNEL, Permissions.CONNECT, reason)
        except RcordApiError as error:
            self.log.info("statistics channel %s not locked: %s", created.channel_id, error)
        return self.stats.add(ctx.guild_id, created.channel_id, kind, goal, name, counts.value("members" if kind == "goal" else kind))

    async def route_stats_add(self, ctx: Context, parts: list[str]) -> None:
        await self.require(ctx)
        values = self.picked(ctx)
        kind = values[0] if values else ""
        if kind not in STAT_ORDER:
            raise InvalidArgument("stats.kind_unknown")
        if kind == "goal":
            await ctx.modal(modal(ctx.pid("stats", "goalnew"), ctx.t("stats.goal_title"), text_field("objectif", ctx.t("stats.goal_label", limit=GOAL_MAX), max_length=8, placeholder="200")))
            return
        stat = await self.create_counter(ctx, kind, None)
        await ctx.replace(await self.stats_panel(ctx, ctx.t("stats.created", channel=f"<#{stat.channel_id}>")))

    def goal_value(self, ctx: Context) -> int:
        raw = self.field(ctx, "objectif").strip().replace(" ", "")
        if not raw.isdigit() or not 1 <= int(raw) <= GOAL_MAX:
            raise InvalidArgument("stats.goal_invalid", limit=GOAL_MAX)
        return int(raw)

    async def route_stats_goal_new(self, ctx: Context, parts: list[str]) -> None:
        await self.require(ctx)
        stat = await self.create_counter(ctx, "goal", self.goal_value(ctx))
        await ctx.replace(await self.stats_panel(ctx, ctx.t("stats.created", channel=f"<#{stat.channel_id}>")))

    async def route_stats_goal(self, ctx: Context, parts: list[str]) -> None:
        await self.require(ctx)
        stat = self.stats.channel(parts[0]) if parts else None
        if stat is None or stat.guild_id != ctx.guild_id or stat.kind != "goal":
            raise InvalidArgument("stats.gone")
        await ctx.modal(modal(ctx.pid("stats", "goalsave", stat.channel_id), ctx.t("stats.goal_title"), text_field("objectif", ctx.t("stats.goal_label", limit=GOAL_MAX), max_length=8, value=str(stat.goal or ""))))

    async def route_stats_goal_save(self, ctx: Context, parts: list[str]) -> None:
        await self.require(ctx)
        stat = self.stats.channel(parts[0]) if parts else None
        if stat is None or stat.guild_id != ctx.guild_id or stat.kind != "goal":
            raise InvalidArgument("stats.gone")
        goal = self.goal_value(ctx)
        self.stats.set_goal(stat.channel_id, goal)
        self.voice_dirty.add(ctx.guild_id)
        await ctx.replace(await self.stats_panel(ctx, ctx.t("stats.goal_saved", goal=goal)))

    async def route_stats_remove(self, ctx: Context, parts: list[str]) -> None:
        await self.require(ctx)
        values = self.picked(ctx)
        stat = self.stats.channel(values[0]) if values else None
        if stat is None or stat.guild_id != ctx.guild_id:
            raise InvalidArgument("stats.gone")
        self.stats.remove(stat.channel_id)
        self.limiter.forget(stat.channel_id)
        await ctx.replace(await self.stats_panel(ctx, ctx.t("stats.removed", channel=f"<#{stat.channel_id}>")))

    async def member_joined(self, event: MemberJoin) -> None:
        if event.guild_id in self.counts:
            self.member_dirty.add(event.guild_id)

    async def member_left(self, event: MemberLeave) -> None:
        if event.guild_id in self.counts:
            self.member_dirty.add(event.guild_id)

    async def voice_changed(self, event: VoiceChange) -> None:
        if event.guild_id in self.counts and not event.bot:
            self.voice_dirty.add(event.guild_id)

    async def refresh_guild(self, guild_id: str) -> bool:
        channels = self.stats.channels(guild_id)
        if not channels:
            self.counts.pop(guild_id, None)
            return True
        previous = self.counts.get(guild_id)
        watched = any(channel.kind == "online" for channel in channels)
        stale = watched and self.clock() - self.online_polled.get(guild_id, 0.0) >= ONLINE_POLL
        if previous is None or guild_id in self.member_dirty:
            counts = await count_members(self.guilds, guild_id, online=watched)
            self.member_dirty.discard(guild_id)
            if watched:
                self.online_polled[guild_id] = self.clock()
        else:
            voice = sum(1 for entry in await self.guilds.voice_members(guild_id) if not entry.bot)
            online = previous.online
            if stale:
                online = await self.guilds.online_count(guild_id)
                self.online_polled[guild_id] = self.clock()
            counts = Counts(previous.members, previous.humans, previous.bots, voice, online)
        self.counts[guild_id] = counts
        settled = True
        reason = self.guild_t(guild_id, "stats.audit_refresh")
        for channel in channels:
            if channel.kind == "online" and counts.online is None:
                continue
            name = self.stat_name(guild_id, channel.kind, counts, channel.goal)
            if name == channel.last_name:
                continue
            if not self.limiter.allowed(channel.channel_id):
                settled = False
                continue
            try:
                await self.guilds.edit_channel(channel.channel_id, name=name, reason=reason)
            except NotFoundError:
                self.stats.remove(channel.channel_id)
                self.limiter.forget(channel.channel_id)
                continue
            except RcordApiError as error:
                self.log.info("statistics channel %s not renamed: %s", channel.channel_id, error)
                settled = False
                continue
            self.limiter.record(channel.channel_id)
            self.stats.renamed(channel.channel_id, name, counts.value("members" if channel.kind == "goal" else channel.kind))
        return settled

    async def sweep_stats(self) -> None:
        now = self.clock()
        due = set(self.member_dirty) | set(self.voice_dirty)
        if now - self.last_full >= STATS_FULL:
            self.last_full = now
            due |= set(self.stats.guilds())
            self.member_dirty |= due
        due |= {guild_id for guild_id in self.stats.guilds_of_kind("online") if now - self.online_polled.get(guild_id, 0.0) >= ONLINE_POLL}
        for guild_id in sorted(due):
            try:
                settled = await self.refresh_guild(guild_id)
            except RcordApiError as error:
                self.log.info("statistics of %s not refreshed: %s", guild_id, error)
                settled = False
            if settled:
                self.voice_dirty.discard(guild_id)
            else:
                self.voice_dirty.add(guild_id)

    async def theme_panel(self, ctx: Context, note: str | None = None) -> Panel:
        active = self.themes.active(ctx.guild_id)
        current = ctx.t("themes.active", theme=self.theme_name(ctx, active[0]), date=f"<t:{active[1]}:D>") if active else ctx.t("themes.none_active")
        history = [self.history_line(ctx, entry) for entry in self.themes.history(ctx.guild_id)]
        fields = [Field(ctx.t("themes.field_history"), "\n".join(history) or ctx.t("themes.no_history"))]
        embed = self.tools_card(f"🎨 {ctx.t('config.sections.themes')}", lines(ctx.t("themes.section_text"), current), fields)
        choices = [Choice(self.theme_name(ctx, key), key, description=ctx.t(f"themes.blurb.{key}"), emoji=theme.emoji) for key, theme in THEMES.items()]
        panel = Panel([embed], [menu(ctx.pid("theme", "preview"), ctx.t("themes.pick"), choices)]).with_rows(buttons(back_button(ctx.t, ctx.pid("cfg", "home"))))
        return self.with_note(ctx, note, panel)

    def theme_name(self, ctx: Context, key: str) -> str:
        theme = THEMES.get(key)
        return f"{theme.emoji} {ctx.t(f'themes.names.{key}')}" if theme else key

    def history_line(self, ctx: Context, entry: Deployment) -> str:
        return ctx.t("themes.history_line", status=STATUS_EMOJIS.get(entry.status, "•"), theme=self.theme_name(ctx, entry.theme), created=entry.created, skipped=entry.skipped, failed=entry.failed, date=f"<t:{entry.started_at}:f>")

    def theme_summary(self, ctx: Context) -> str:
        active = self.themes.active(ctx.guild_id)
        return self.theme_name(ctx, active[0]) if active else ctx.t("themes.none_active")

    async def plan_for(self, guild_id: str, key: str) -> Plan:
        theme = THEMES.get(key)
        if theme is None:
            raise InvalidArgument("themes.unknown")

        def namer(group: str, item: str) -> str:
            return self.guild_t(guild_id, f"themes.{group}.{item}")

        return plan_theme(theme, namer, await self.guilds.roles(guild_id), await self.guilds.channels(guild_id))

    def item_line(self, item: PlannedItem) -> str:
        return f"{ITEM_EMOJIS[item.kind]} {item.name}" + (f" {READ_ONLY_MARK}" if item.read_only and not item.exists else "")

    def plan_lines(self, ctx: Context, items: list[PlannedItem]) -> str:
        shown = [self.item_line(item) for item in items[:PREVIEW_LINES]]
        if len(items) > PREVIEW_LINES:
            shown.append(ctx.t("info.more", count=len(items) - PREVIEW_LINES))
        return "\n".join(shown) or ctx.t("themes.nothing")

    async def route_theme_preview(self, ctx: Context, parts: list[str]) -> None:
        await self.require(ctx)
        values = self.picked(ctx)
        key = parts[0] if parts else (values[0] if values else "")
        plan = await self.plan_for(ctx.guild_id, key)
        fields = [Field(ctx.t("themes.to_create", count=len(plan.to_create)), self.plan_lines(ctx, plan.to_create)), Field(ctx.t("themes.existing", count=len(plan.existing)), self.plan_lines(ctx, plan.existing))]
        lacking = await self.access.bot_missing(ctx.guild_id, THEME_BITS)
        staff = next((item.name for item in plan.items if item.kind == "role" and item.key == plan.theme.staff), "")
        locked = any(item.read_only for item in plan.to_create)
        description = lines(ctx.t("themes.preview_text"), ctx.t("themes.preview_read_only", role=staff) if locked else None, ctx.t("themes.missing_permissions") if lacking else None)
        embed = self.tools_card(f"🎨 {self.theme_name(ctx, key)}", description, fields)
        row = buttons(
            button("primary", ctx.pid("theme", "confirm", key), ctx.t("themes.continue"), emoji="✅", disabled=not plan.to_create or bool(lacking)),
            back_button(ctx.t, ctx.pid("cfg", "open", "themes")),
        )
        await ctx.replace(Panel([embed]).with_rows(row))

    async def route_theme_confirm(self, ctx: Context, parts: list[str]) -> None:
        await self.require(ctx)
        key = parts[0] if parts else ""
        plan = await self.plan_for(ctx.guild_id, key)
        await ctx.replace(
            confirm(
                ctx.t,
                ctx.t("themes.confirm_title", theme=self.theme_name(ctx, key)),
                ctx.t("themes.confirm_text", count=len(plan.to_create), skipped=len(plan.existing)),
                confirm_id=ctx.pid("theme", "run", key),
                cancel_id=ctx.pid("theme", "preview", key),
                confirm_label=ctx.t("themes.deploy"),
                tone="info",
            )
        )

    async def route_theme_run(self, ctx: Context, parts: list[str]) -> None:
        await self.require(ctx)
        await ctx.require_bot(THEME_BITS)
        key = parts[0] if parts else ""
        if key not in THEMES:
            raise InvalidArgument("themes.unknown")
        if ctx.guild_id in self.deploying:
            raise InvalidArgument("themes.already_running")
        deployment = self.themes.claim(ctx.guild_id, key, ctx.author_id)
        self.deploying[ctx.guild_id] = deployment.deployment_id
        interaction = ctx.interaction
        await ctx.replace(Panel([notice("info", ctx.t("themes.running_title"), ctx.t("themes.running_text", theme=self.theme_name(ctx, key)))]))
        locale = ctx.locale

        async def report(panel: Panel) -> None:
            if interaction is None:
                return
            try:
                await self.outbox.edit_original(interaction, "", embeds=panel.embeds, components=panel.rows)
            except RcordApiError as error:
                self.log.info("theme report not shown: %s", error)

        task = asyncio.get_running_loop().create_task(self.deploy(deployment, locale, report), name=f"nex-theme-{ctx.guild_id}")
        self.tasks.add(task)
        task.add_done_callback(self.tasks.discard)

    async def create_once(self, guild_id: str, theme: Theme, item: PlannedItem, parents: dict[str, str], reason: str) -> str:
        if item.kind == "role":
            entry = next(role for role in theme.roles if role.key == item.key)
            return (await self.guilds.create_role(guild_id, item.name, entry.color, entry.hoist, reason))["id"]
        if item.kind == "category":
            return (await self.guilds.create_category(guild_id, item.name, reason)).channel_id
        parent = parents.get(item.category or "")
        if item.kind == "voice":
            return (await self.guilds.create_voice_channel(guild_id, item.name, parent, 0, reason)).channel_id
        return (await self.guilds.create_channel(guild_id, item.name, parent, reason)).channel_id

    async def make_read_only(self, guild_id: str, channel_id: str, staff_role: str | None, reason: str) -> bool:
        try:
            await self.guilds.set_overwrite(channel_id, self.guilds.bot_id, "member", SEND_BITS, 0, reason)
            if staff_role is not None:
                await self.guilds.set_overwrite(channel_id, staff_role, "role", Permissions.SEND_MESSAGES, 0, reason)
            await self.guilds.set_overwrite(channel_id, guild_id, "role", 0, Permissions.SEND_MESSAGES, reason)
        except RcordApiError as error:
            self.log.info("theme channel %s of %s left writable: %s", channel_id, guild_id, error)
            return False
        return True

    async def create_item(self, guild_id: str, theme: Theme, item: PlannedItem, parents: dict[str, str], reason: str) -> str:
        attempt = 1
        while True:
            try:
                return await self.create_once(guild_id, theme, item, parents, reason)
            except RateLimitError as error:
                if attempt >= RATE_RETRIES:
                    raise
                attempt += 1
                await self.host.sleep(max(1.0, error.retry_after or 1.0))

    async def deploy(self, deployment: Deployment, locale: str, report: Callable[[Panel], Awaitable[None]]) -> None:
        guild_id = deployment.guild_id

        def t(key: str, **values: object) -> str:
            return self.catalog.text(locale, key, **values)

        created: list[PlannedItem] = []
        skipped: list[PlannedItem] = []
        failed: list[PlannedItem] = []
        unprotected: list[PlannedItem] = []
        status = "done"
        try:
            plan = await self.plan_for(guild_id, deployment.theme)
            theme = THEMES[deployment.theme]
            parents = {item.key: item.existing_id for item in plan.items if item.kind == "category" and item.existing_id is not None}
            role_ids = {item.key: item.existing_id for item in plan.items if item.kind == "role" and item.existing_id is not None}
            reason = t("themes.audit", theme=t(f"themes.names.{deployment.theme}"))
            for item in plan.items:
                if item.exists:
                    skipped.append(item)
                    continue
                if item.kind in ("text", "voice") and item.category is not None and item.category not in parents:
                    failed.append(item)
                    continue
                try:
                    identifier = await self.create_item(guild_id, theme, item, parents, reason)
                except RcordApiError as error:
                    self.log.info("theme item %s of %s not created: %s", item.key, guild_id, error)
                    failed.append(item)
                    if error.status == 403:
                        status = "failed"
                        break
                    continue
                created.append(item)
                if item.kind == "category":
                    parents[item.key] = identifier
                if item.kind == "role":
                    role_ids[item.key] = identifier
                if item.read_only and not await self.make_read_only(guild_id, identifier, role_ids.get(theme.staff), reason):
                    unprotected.append(item)
            if (failed or unprotected) and status == "done":
                status = "failed"
        except asyncio.CancelledError:
            self.themes.finish(deployment.deployment_id, "interrupted", len(created), len(skipped), len(failed))
            self.deploying.pop(guild_id, None)
            raise
        except Exception:
            self.log.exception("theme deployment %s failed", deployment.deployment_id)
            status = "failed"
        self.themes.finish(deployment.deployment_id, status, len(created), len(skipped), len(failed))
        self.deploying.pop(guild_id, None)
        fields = [
            Field(t("themes.report_created", count=len(created)), self.report_lines(t, created)),
            Field(t("themes.report_skipped", count=len(skipped)), self.report_lines(t, skipped)),
        ]
        if failed:
            fields.append(Field(t("themes.report_failed", count=len(failed)), self.report_lines(t, failed)))
        if unprotected:
            fields.append(Field(t("themes.report_unprotected", count=len(unprotected)), self.report_lines(t, unprotected)))
        tone = "success" if status == "done" else "warning"
        await report(Panel([notice(tone, t("themes.report_title" if status == "done" else "themes.report_partial"), t("themes.report_text"), fields=fields)]))

    def report_lines(self, t: Callable[..., str], items: list[PlannedItem]) -> str:
        shown = [self.item_line(item) for item in items[:PREVIEW_LINES]]
        if len(items) > PREVIEW_LINES:
            shown.append(t("info.more", count=len(items) - PREVIEW_LINES))
        return "\n".join(shown) or t("themes.nothing")

    async def shutdown(self) -> None:
        running = list(self.tasks)
        for task in running:
            task.cancel()
        if running:
            await asyncio.gather(*running, return_exceptions=True)

    def setup_step(self, ctx: Context, step: int, note: str | None = None) -> Panel:
        step = min(max(1, step), SETUP_STEPS)
        settings = self.store.settings(ctx.guild_id)
        title = f"🧭 {ctx.t('setup.title')} · {ctx.t('setup.progress', step=step, steps=SETUP_STEPS)}"
        rows: list[ActionRowBuilder | None] = []
        if step == 1:
            embed = self.tools_card(title, lines(ctx.t("setup.intro"), "", ctx.t("setup.language_text", language=ctx.t(f"language.names.{settings.locale}"))))
            choices = [Choice(ctx.t(f"language.names.{code}").capitalize(), code, default=code == settings.locale) for code in ("fr", "en")]
            rows.append(menu(ctx.pid("setup", "lang"), ctx.t("config.pick_language"), choices))
        elif step == 2:
            zone = self.community.settings(ctx.guild_id).timezone
            named = self.zones.database
            text = ctx.t("setup.zone_text", zone=zone) if named else lines(ctx.t("setup.zone_text", zone=zone), "", ctx.t("setup.zone_fixed_only"))
            embed = self.tools_card(title, text)
            offered = SETUP_ZONES if named else SETUP_FIXED_ZONES
            rows.append(menu(ctx.pid("setup", "zone"), ctx.t("setup.pick_zone"), [Choice(name, name, default=name == zone) for name in offered]))
        elif step == 3:
            current = f"<#{settings.log_channel_id}>" if settings.log_channel_id else ctx.t("config.logs_off")
            embed = self.tools_card(title, ctx.t("setup.logs_text", channel=current))
            rows.append(channel_menu(ctx.pid("setup", "logs"), ctx.t("config.pick_logs"), kinds=("text",), current=[settings.log_channel_id] if settings.log_channel_id else []))
        elif step == 4:
            enabled = self.enabled_modules(ctx.guild_id)
            state = "\n".join(f"{'✅' if module in enabled else '⬜'} {ctx.t(f'setup.modules.{module}')}" for module in SETUP_MODULES)
            embed = self.tools_card(title, lines(ctx.t("setup.modules_text"), "", state, "", ctx.t("setup.modules_more")))
            rows.append(menu(ctx.pid("setup", "mods"), ctx.t("setup.pick_modules"), [Choice(ctx.t(f"setup.modules.{module}"), module, description=ctx.t(f"setup.modules_blurb.{module}"), default=module in enabled) for module in SETUP_MODULES], min_values=0, max_values=len(SETUP_MODULES)))
        else:
            enabled = self.enabled_modules(ctx.guild_id)
            fields = [
                Field(ctx.t("config.sections.langue"), ctx.t(f"language.names.{settings.locale}"), True),
                Field(ctx.t("config.sections.fuseau"), self.community.settings(ctx.guild_id).timezone, True),
                Field(ctx.t("config.sections.logs"), f"<#{settings.log_channel_id}>" if settings.log_channel_id else ctx.t("config.logs_off"), True),
                Field(ctx.t("setup.modules_field"), ", ".join(ctx.t(f"setup.modules.{module}") for module in SETUP_MODULES if module in enabled) or ctx.t("config.none"), True),
            ]
            embed = self.tools_card(title, ctx.t("setup.done_text"), fields)
            rows.append(
                buttons(
                    button("primary", ctx.pid("cfg", "home"), ctx.t("setup.open_config"), emoji="⚙️"),
                    button("secondary", ctx.pid("cfg", "open", "themes"), ctx.t("setup.open_themes"), emoji="🎨"),
                    button("secondary", ctx.pid("cfg", "open", "diagnostic"), ctx.t("setup.open_diagnostic"), emoji="🩺"),
                )
            )
        navigation = buttons(
            button("secondary", ctx.pid("setup", "step", step - 1), ctx.t("kit.previous"), disabled=step == 1),
            button("primary", ctx.pid("setup", "step", step + 1), ctx.t("setup.next"), disabled=step == SETUP_STEPS),
        )
        return self.with_note(ctx, note, Panel([embed]).with_rows(*rows, navigation))

    def enabled_modules(self, guild_id: str) -> set[str]:
        found: set[str] = set()
        if self.xp.settings(guild_id).enabled:
            found.add("levels")
        if self.host.economy().settings(guild_id).enabled:
            found.add("economy")
        return found

    def step_of(self, parts: list[str]) -> int:
        return int(parts[0]) if parts and parts[0].lstrip("-").isdigit() else 1

    async def slash_setup(self, ctx: Context, args: Args) -> None:
        await self.require(ctx)
        await ctx.show(self.setup_step(ctx, 1))

    async def route_setup_step(self, ctx: Context, parts: list[str]) -> None:
        await self.require(ctx)
        await ctx.replace(self.setup_step(ctx, self.step_of(parts)))

    async def route_setup_language(self, ctx: Context, parts: list[str]) -> None:
        await self.require(ctx)
        values = self.picked(ctx)
        locale = values[0] if values else ""
        if locale not in ("fr", "en"):
            raise InvalidArgument("errors.bad_choice", value=locale, choices="fr, en")
        self.store.update_settings(ctx.guild_id, locale=locale)
        ctx.locale = self.services.locale_for(ctx.guild_id, ctx.author_id)
        await ctx.replace(self.setup_step(ctx, 1, ctx.t("config.language_set", language=ctx.t(f"language.names.{locale}"))))

    async def route_setup_zone(self, ctx: Context, parts: list[str]) -> None:
        await self.require(ctx)
        values = self.picked(ctx)
        canonical, _ = self.zones.resolve(values[0] if values else "UTC")
        self.community.update(ctx.guild_id, timezone=canonical)
        await ctx.replace(self.setup_step(ctx, 2, ctx.t("events.zone_set", zone=canonical)))

    async def route_setup_logs(self, ctx: Context, parts: list[str]) -> None:
        await self.require(ctx)
        values = self.picked(ctx)
        channel_id = values[0] if values else None
        if channel_id is None:
            self.store.update_settings(ctx.guild_id, log_channel_id=None)
            await ctx.replace(self.setup_step(ctx, 3, ctx.t("config.logs_disabled")))
            return
        channel = next((entry for entry in await self.guilds.channels(ctx.guild_id) if entry.channel_id == channel_id), None)
        if channel is None:
            raise InvalidArgument("config.channel_foreign")
        if channel.kind != "text":
            raise InvalidArgument("config.channel_not_text")
        lacking = await self.access.bot_missing(ctx.guild_id, LOGS_BITS, channel_id)
        if lacking:
            raise MissingPermissions(lacking, for_bot=True, channel=True)
        self.store.update_settings(ctx.guild_id, log_channel_id=channel_id)
        await ctx.replace(self.setup_step(ctx, 3, ctx.t("config.logs_set", channel=f"<#{channel_id}>")))

    async def route_setup_modules(self, ctx: Context, parts: list[str]) -> None:
        await self.require(ctx)
        wanted = set(self.picked(ctx)) & set(SETUP_MODULES)
        self.xp.update(ctx.guild_id, enabled="levels" in wanted)
        self.host.economy().economy.update(ctx.guild_id, enabled="economy" in wanted)
        await ctx.replace(self.setup_step(ctx, 4, ctx.t("setup.modules_saved")))


def setup(host: Host) -> None:
    cog = ConfigUtilsCog(host)
    registry = host.registry
    guard = (MANAGE_GUILD,)
    registry.add(Command(("config", "demarrage"), cog.slash_setup, permissions=guard, cooldown=5.0))
    registry.add(Command(("perso",), cog.slash_custom, (Param("nom", "word", required=True, autocomplete=True, max_length=NAME_MAX), Param("arguments", "text", max_length=200)), cooldown=3.0, completer=cog.complete_custom))
    host.sections.add(ConfigSection("fuseau", "🌍", "config", cog.zone_panel, cog.zone_summary))
    host.sections.add(ConfigSection("perso", "🧩", "config", cog.custom_panel, cog.custom_summary, cog.custom_problems))
    host.sections.add(ConfigSection("stats", "📊", "config", cog.stats_panel, cog.stats_summary, cog.stats_problems))
    host.sections.add(ConfigSection("themes", "🎨", "config", cog.theme_panel, cog.theme_summary))
    registry.route("ccmd:pick", cog.route_custom_pick)
    registry.route("ccmd:new", cog.route_custom_new, answer="modal")
    registry.route("ccmd:edit", cog.route_custom_edit, answer="modal")
    registry.route("ccmd:save", cog.route_custom_save)
    registry.route("ccmd:role", cog.route_custom_role)
    registry.route("ccmd:test", cog.route_custom_test, answer="reply")
    registry.route("ccmd:del", cog.route_custom_delete)
    registry.route("ccmd:delok", cog.route_custom_delete_ok)
    registry.route("ccmd:show", cog.route_custom_show)
    registry.route("ccmd:page", cog.route_custom_page)
    registry.route("stats:add", cog.route_stats_add)
    registry.route("stats:goalnew", cog.route_stats_goal_new)
    registry.route("stats:goal", cog.route_stats_goal, answer="modal")
    registry.route("stats:goalsave", cog.route_stats_goal_save)
    registry.route("stats:rm", cog.route_stats_remove)
    registry.route("theme:preview", cog.route_theme_preview)
    registry.route("theme:confirm", cog.route_theme_confirm)
    registry.route("theme:run", cog.route_theme_run)
    registry.route("setup:step", cog.route_setup_step)
    registry.route("setup:lang", cog.route_setup_language)
    registry.route("setup:zone", cog.route_setup_zone)
    registry.route("setup:logs", cog.route_setup_logs)
    registry.route("setup:mods", cog.route_setup_modules)
    host.pipeline.add_custom_commands("custom commands", cog.on_message)
    host.events.every("statistics channels", STATS_SWEEP, cog.sweep_stats)
    host.events.on_join("statistics channels", cog.member_joined)
    host.events.on_leave("statistics channels", cog.member_left)
    host.events.on_voice("statistics channels", cog.voice_changed)
    host.closers.append(cog.shutdown)
