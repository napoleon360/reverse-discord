from __future__ import annotations

import datetime as dt
from typing import Final

from rcord_bot import NotFoundError, Permissions, RcordApiError
from rcord_bot.builders import EmbedBuilder

from ..core.assign import assignable_role
from ..core.birthday_store import MESSAGE_MAX, MESSAGE_VARIABLES, BirthdaySettings, BirthdayStore
from ..core.commands import Args, Command, Context, Param
from ..core.community import Birthday, ZoneBook, local_now, next_midnight, parse_birthday
from ..core.community_store import CommunityStore
from ..core.errors import InvalidArgument, NexError
from ..core.host import Host
from ..core.i18n import fill
from ..core.mentions import AllowedMentions
from ..core.permissions import GRANT_ROLES
from ..core.sections import ConfigSection
from ..core.welcome import unknown_variables
from ..ui import Field, Panel, button, buttons, card, category_color, channel_menu, close_button, modal, notice, paginate, pager, role_menu, text_field

NAME = "birthdays"
EMOJI: Final = "🎂"
ANNOUNCE_BITS: Final = Permissions.VIEW_CHANNEL | Permissions.SEND_MESSAGES
SWEEP_EVERY: Final = 60.0
LIST_PAGE: Final = 10
PERSONAL_WISHES_MAX: Final = 5


class BirthdaysCog:
    def __init__(self, host: Host) -> None:
        self.host = host
        self.services = host.services
        self.birthdays = BirthdayStore(host.services.store)
        self.community = CommunityStore(host.services.store)
        self.access = host.services.access
        self.guilds = host.services.access.guilds
        self.outbox = host.services.outbox
        self.catalog = host.services.catalog
        self.clock = host.services.clock
        self.zones = ZoneBook()
        self.log = host.services.log.getChild("birthdays")

    def zone(self, guild_id: str) -> dt.tzinfo:
        return self.zones.effective(self.community.settings(guild_id).timezone)[0]

    def today(self, guild_id: str) -> dt.date:
        return local_now(self.clock(), self.zone(guild_id)).date()

    def guild_t(self, guild_id: str, key: str, **values: object) -> str:
        return self.catalog.text(self.services.store.settings(guild_id).locale, key, **values)

    def describe(self, ctx: Context, birthday: Birthday, today: dt.date) -> str:
        upcoming = birthday.next_after(today)
        age = birthday.age_on(upcoming)
        days = (upcoming - today).days
        when = ctx.t("birthdays.today") if days == 0 else ctx.t("birthdays.in_days", days=days)
        if age is None:
            return ctx.t("birthdays.line_no_age", date=birthday.text()[:5], when=when)
        return ctx.t("birthdays.line_age", date=birthday.text()[:5], when=when, age=age)

    def my_panel(self, ctx: Context, note: str | None = None) -> Panel:
        found = self.birthdays.get(ctx.guild_id, ctx.author_id)
        today = self.today(ctx.guild_id)
        embeds: list[EmbedBuilder] = []
        if note:
            embeds.append(notice("success", ctx.t("config.saved"), note))
        if found is None:
            description = ctx.t("birthdays.mine_none")
            fields: list[Field] = []
        else:
            description = ctx.t("birthdays.mine_set", date=found.text())
            fields = [Field(ctx.t("birthdays.field_next"), self.describe(ctx, found, today))]
            if found.month == 2 and found.day == 29:
                fields.append(Field(ctx.t("birthdays.field_leap"), ctx.t("birthdays.leap_rule")))
        embeds.append(card(f"{EMOJI} {ctx.t('birthdays.mine_title')}", color=category_color("community"), description=description, fields=fields, footer=ctx.t("birthdays.mine_footer")))
        return Panel(embeds).with_rows(
            buttons(
                button("primary", ctx.pid("bdm", "set"), ctx.t("birthdays.set_button"), emoji="✏️"),
                button("danger", ctx.pid("bdm", "clear"), ctx.t("birthdays.clear_button"), disabled=found is None),
                close_button(ctx.t, ctx.pid("panel", "close")),
            )
        )

    async def slash_menu(self, ctx: Context, args: Args) -> None:
        await ctx.show(self.my_panel(ctx))

    async def route_set(self, ctx: Context, parts: list[str]) -> None:
        found = self.birthdays.get(ctx.guild_id, ctx.author_id)
        await ctx.modal(
            modal(
                ctx.pid("bdm", "save"),
                ctx.t("birthdays.set_button"),
                text_field("date", ctx.t("birthdays.form_date"), max_length=10, min_length=3, value=found.text() if found else None, placeholder="14/07 ou 14/07/1995"),
            )
        )

    async def route_save(self, ctx: Context, parts: list[str]) -> None:
        raw = "" if ctx.interaction is None else (ctx.interaction.field("date") or "")
        birthday = parse_birthday(raw, self.today(ctx.guild_id))
        self.birthdays.save(ctx.guild_id, ctx.author_id, birthday)
        await ctx.replace(self.my_panel(ctx, ctx.t("birthdays.saved", date=birthday.text())))

    async def route_clear(self, ctx: Context, parts: list[str]) -> None:
        removed = self.birthdays.clear(ctx.guild_id, ctx.author_id)
        await ctx.replace(self.my_panel(ctx, ctx.t("birthdays.cleared" if removed else "birthdays.nothing_to_clear")))

    async def present_members(self, guild_id: str) -> set[str]:
        return {entry.user_id for entry in await self.guilds.roster(guild_id) if not entry.bot}

    async def slash_list(self, ctx: Context, args: Args) -> None:
        await ctx.show(await self.listing(ctx, args.integer("page") or 1))

    async def route_page(self, ctx: Context, parts: list[str]) -> None:
        await ctx.replace(await self.listing(ctx, int(parts[0]) if parts and parts[0].lstrip("-").isdigit() else 1))

    async def listing(self, ctx: Context, wanted: int) -> Panel:
        today = self.today(ctx.guild_id)
        present = await self.present_members(ctx.guild_id)
        entries = sorted(((user_id, birthday) for user_id, birthday in self.birthdays.all_of(ctx.guild_id) if user_id in present), key=lambda pair: (pair[1].next_after(today), pair[0]))
        page = paginate(len(entries), wanted, LIST_PAGE)
        shown = entries[page.offset : page.offset + page.size]
        title = f"{EMOJI} {ctx.t('birthdays.list_title')}"
        if not shown:
            return Panel([card(title, color=category_color("community"), description=ctx.t("birthdays.list_empty"))])
        rows_out = [f"<@{user_id}> · {self.describe(ctx, birthday, today)}" for user_id, birthday in shown]
        embed = card(title, color=category_color("community"), description="\n".join(rows_out), footer=ctx.t("birthdays.list_footer", count=len(entries)))
        return Panel([embed]).with_rows(pager(ctx.t, page, target=lambda number: ctx.pid("bdl", "page", number), indicator=ctx.pid("bdl", "at", page.number)))

    async def sweep(self) -> None:
        now = self.clock()
        for settings in self.birthdays.active_guilds():
            try:
                await self.celebrate(settings, now)
            except RcordApiError as error:
                self.log.info("birthdays of %s postponed: %s", settings.guild_id, error)
        for entry in self.birthdays.due_roles(int(now)):
            try:
                await self.guilds.remove_role(entry.guild_id, entry.user_id, entry.role_id, self.guild_t(entry.guild_id, "birthdays.audit_remove"))
            except NotFoundError:
                self.birthdays.role_done(entry)
            except RcordApiError as error:
                self.log.info("birthday role of %s not removed yet: %s", entry.user_id, error)
                self.birthdays.role_retry(entry)
            else:
                self.birthdays.role_done(entry)

    async def celebrate(self, settings: BirthdaySettings, now: float) -> None:
        zone = self.zone(settings.guild_id)
        local = local_now(now, zone)
        if local.hour < settings.hour:
            return
        today = local.date()
        due = [(user_id, birthday) for user_id, birthday in self.birthdays.all_of(settings.guild_id) if birthday.celebrated(today.year) == today and not self.birthdays.announced(settings.guild_id, user_id, today.year)]
        if not due:
            return
        present = await self.present_members(settings.guild_id)
        due = [(user_id, birthday) for user_id, birthday in due if user_id in present]
        claimed = set(self.birthdays.claim_announcements(settings.guild_id, [user_id for user_id, _ in due], today.year))
        celebrated = [(user_id, birthday) for user_id, birthday in due if user_id in claimed]
        if not celebrated:
            return
        if settings.channel_id is not None:
            await self.announce(settings, celebrated, today)
        if settings.role_id is not None:
            await self.grant(settings, [user_id for user_id, _ in celebrated], next_midnight(now, zone))

    async def announce(self, settings: BirthdaySettings, celebrated: list[tuple[str, Birthday]], today: dt.date) -> None:
        channel_id = settings.channel_id
        if channel_id is None:
            return
        template = settings.message
        grouped: list[tuple[str, Birthday]] = []
        personal = 0
        for user_id, birthday in celebrated:
            age = birthday.age_on(today)
            if template is None or personal >= PERSONAL_WISHES_MAX or (age is None and "{age}" in template):
                grouped.append((user_id, birthday))
                continue
            personal += 1
            text = fill(template, {"user": f"<@{user_id}>", "age": "" if age is None else age})
            try:
                await self.outbox.send(channel_id, text, allowed=AllowedMentions.only_users(user_id))
            except RcordApiError as error:
                self.log.warning("birthday wish of %s not posted: %s", settings.guild_id, error)
        if not grouped:
            return
        names: list[str] = []
        for user_id, birthday in grouped:
            age = birthday.age_on(today)
            names.append(self.guild_t(settings.guild_id, "birthdays.wish_age", user=f"<@{user_id}>", age=age) if age is not None else f"<@{user_id}>")
        text = self.guild_t(settings.guild_id, "birthdays.wish", names=", ".join(names))
        try:
            await self.outbox.send(channel_id, text, allowed=AllowedMentions.only_users(*(user_id for user_id, _ in grouped)))
        except RcordApiError as error:
            self.log.warning("birthday wishes of %s not posted: %s", settings.guild_id, error)

    async def grant(self, settings: BirthdaySettings, users: list[str], remove_at: int) -> None:
        role_id = settings.role_id
        if role_id is None:
            return
        try:
            await assignable_role(self.access, settings.guild_id, role_id)
        except NexError as error:
            self.log.warning("birthday role of %s refused: %s", settings.guild_id, error.key)
            return
        reason = self.guild_t(settings.guild_id, "birthdays.audit_grant")
        for user_id in users:
            try:
                await self.guilds.add_role(settings.guild_id, user_id, role_id, reason)
            except RcordApiError as error:
                self.log.info("birthday role not granted to %s: %s", user_id, error)
                continue
            self.birthdays.record_role(settings.guild_id, user_id, role_id, remove_at)

    async def section_panel(self, ctx: Context, note: str | None = None) -> Panel:
        settings = self.birthdays.settings(ctx.guild_id)
        zone_name = self.community.settings(ctx.guild_id).timezone
        _, known = self.zones.effective(zone_name)
        fields = [
            Field(ctx.t("birthdays.field_channel"), f"<#{settings.channel_id}>" if settings.channel_id else ctx.t("birthdays.channel_none"), True),
            Field(ctx.t("birthdays.field_hour"), ctx.t("birthdays.hour_value", hour=f"{settings.hour:02d}"), True),
            Field(ctx.t("birthdays.field_role"), f"<@&{settings.role_id}>" if settings.role_id else ctx.t("birthdays.role_none"), True),
            Field(ctx.t("birthdays.field_zone"), zone_name if known else ctx.t("birthdays.zone_fallback", zone=zone_name), True),
            Field(ctx.t("birthdays.field_registered"), str(len(self.birthdays.all_of(ctx.guild_id))), True),
            Field(ctx.t("birthdays.field_message"), settings.message or ctx.t("birthdays.message_default", wish=ctx.t("birthdays.wish", names="@membre"))),
        ]
        embeds: list[EmbedBuilder] = []
        if note:
            embeds.append(notice("success", ctx.t("config.saved"), note))
        embeds.append(card(f"{EMOJI} {ctx.t('config.sections.anniversaires')}", color=category_color("community"), description=ctx.t("birthdays.section_text"), fields=fields))
        return Panel(
            embeds,
            [
                channel_menu(ctx.pid("bdc", "channel"), ctx.t("birthdays.pick_channel"), current=[settings.channel_id] if settings.channel_id else [], min_values=0),
                role_menu(ctx.pid("bdc", "role"), ctx.t("birthdays.pick_role"), current=[settings.role_id] if settings.role_id else [], min_values=0),
            ],
        ).with_rows(
            buttons(
                button("primary", ctx.pid("bdc", "hour"), ctx.t("birthdays.edit_hour"), emoji="🕘"),
                button("primary", ctx.pid("bdc", "message"), ctx.t("birthdays.edit_message"), emoji="✏️"),
                button("primary", ctx.pid("evc", "tz", "anniversaires"), ctx.t("events.edit_zone"), emoji="🌍"),
                button("secondary", ctx.pid("cfg", "home"), ctx.t("kit.back")),
            )
        )

    async def route_channel(self, ctx: Context, parts: list[str]) -> None:
        await ctx.require(Permissions.MANAGE_GUILD)
        picked = [] if ctx.interaction is None else list(ctx.interaction.values)
        channel_id = picked[0] if picked else None
        if channel_id is not None:
            channel = next((entry for entry in await self.guilds.channels(ctx.guild_id) if entry.channel_id == channel_id), None)
            if channel is None or channel.kind != "text":
                raise InvalidArgument("birthdays.bad_channel")
            await ctx.require_bot(ANNOUNCE_BITS, channel_id)
        self.birthdays.update(ctx.guild_id, channel_id=channel_id)
        await ctx.replace(await self.section_panel(ctx, ctx.t("birthdays.channel_set", channel=f"<#{channel_id}>") if channel_id else ctx.t("birthdays.channel_cleared")))

    async def route_role(self, ctx: Context, parts: list[str]) -> None:
        await ctx.require(Permissions.MANAGE_GUILD)
        picked = [] if ctx.interaction is None else list(ctx.interaction.values)
        role_id = picked[0] if picked else None
        if role_id is not None:
            await ctx.require_bot(GRANT_ROLES)
            await assignable_role(self.access, ctx.guild_id, role_id)
        self.birthdays.update(ctx.guild_id, role_id=role_id)
        await ctx.replace(await self.section_panel(ctx, ctx.t("birthdays.role_set", role=f"<@&{role_id}>") if role_id else ctx.t("birthdays.role_cleared")))

    async def route_hour(self, ctx: Context, parts: list[str]) -> None:
        await ctx.require(Permissions.MANAGE_GUILD)
        current = self.birthdays.settings(ctx.guild_id).hour
        await ctx.modal(modal(ctx.pid("bdc", "hoursave"), ctx.t("birthdays.edit_hour"), text_field("heure", ctx.t("birthdays.form_hour"), max_length=2, value=str(current), placeholder="9")))

    async def route_hour_save(self, ctx: Context, parts: list[str]) -> None:
        await ctx.require(Permissions.MANAGE_GUILD)
        raw = ("" if ctx.interaction is None else (ctx.interaction.field("heure") or "")).strip()
        if not raw.isdigit() or not 0 <= int(raw) <= 23:
            raise InvalidArgument("errors.out_of_range", name=ctx.t("birthdays.field_hour"), low=0, high=23)
        self.birthdays.update(ctx.guild_id, hour=int(raw))
        await ctx.replace(await self.section_panel(ctx, ctx.t("birthdays.hour_set", hour=f"{int(raw):02d}")))

    async def route_message(self, ctx: Context, parts: list[str]) -> None:
        await ctx.require(Permissions.MANAGE_GUILD)
        current = self.birthdays.settings(ctx.guild_id).message
        field = text_field("message", ctx.t("birthdays.form_message"), max_length=MESSAGE_MAX, paragraph=True, required=False, value=current, placeholder=ctx.t("birthdays.message_hint"))
        await ctx.modal(modal(ctx.pid("bdc", "messagesave"), ctx.t("birthdays.edit_message"), field))

    async def route_message_save(self, ctx: Context, parts: list[str]) -> None:
        await ctx.require(Permissions.MANAGE_GUILD)
        raw = ("" if ctx.interaction is None else (ctx.interaction.field("message") or "")).strip()
        if not raw:
            self.birthdays.update(ctx.guild_id, message=None)
            await ctx.replace(await self.section_panel(ctx, ctx.t("birthdays.message_cleared")))
            return
        if len(raw) > MESSAGE_MAX:
            raise InvalidArgument("errors.too_long", name=ctx.t("birthdays.field_message"), maximum=MESSAGE_MAX)
        unknown = unknown_variables(raw, MESSAGE_VARIABLES)
        if unknown:
            raise InvalidArgument("birthdays.message_unknown", names=", ".join(f"{{{name}}}" for name in unknown))
        if "{user}" not in raw:
            raise InvalidArgument("birthdays.message_needs_user")
        await self.host.screen_text(ctx.guild_id, ctx.author_id, ctx.channel_id, raw)
        self.birthdays.update(ctx.guild_id, message=raw)
        preview = self.outbox.clean(fill(raw, {"user": f"<@{ctx.author_id}>", "age": 30}), AllowedMentions.only_users(ctx.author_id))
        await ctx.replace(await self.section_panel(ctx, ctx.t("birthdays.message_set", preview=preview)))

    def summary(self, ctx: Context) -> str:
        settings = self.birthdays.settings(ctx.guild_id)
        if not settings.active:
            return ctx.t("birthdays.summary_off", count=len(self.birthdays.all_of(ctx.guild_id)))
        return ctx.t("birthdays.summary", count=len(self.birthdays.all_of(ctx.guild_id)), hour=f"{settings.hour:02d}")


def setup(host: Host) -> None:
    cog = BirthdaysCog(host)
    registry = host.registry
    registry.add(Command(("birthday", "menu"), cog.slash_menu, cooldown=3.0))
    registry.add(Command(("birthday", "liste"), cog.slash_list, (Param("page", "integer", min_value=1, max_value=1000),), cooldown=3.0))
    registry.route("bdm:set", cog.route_set, answer="modal")
    registry.route("bdm:save", cog.route_save)
    registry.route("bdm:clear", cog.route_clear)
    registry.route("bdl:page", cog.route_page)
    registry.route("bdc:channel", cog.route_channel)
    registry.route("bdc:role", cog.route_role)
    registry.route("bdc:hour", cog.route_hour, answer="modal")
    registry.route("bdc:hoursave", cog.route_hour_save)
    registry.route("bdc:message", cog.route_message, answer="modal")
    registry.route("bdc:messagesave", cog.route_message_save)
    host.events.every("birthday sweep", SWEEP_EVERY, cog.sweep)
    host.sections.add(ConfigSection("anniversaires", EMOJI, "community", cog.section_panel, cog.summary))
