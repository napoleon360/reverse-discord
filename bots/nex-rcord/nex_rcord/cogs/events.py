from __future__ import annotations

from typing import Final

from rcord_bot import NotFoundError, Permissions, RcordApiError
from rcord_bot.builders import EmbedBuilder
from rcord_bot.models import CommandChoice

from ..core.commands import Args, Command, Context, Param
from ..core.community import ZONE_MAX, Refresher, ZoneBook, local_text, parse_moment
from ..core.companion import available_zones, find_zone
from ..core.community_store import CommunityStore
from ..core.errors import InvalidArgument, MissingPermissions
from ..core.event_store import CAPACITY_MAX, DESCRIPTION_MAX, LOCATION_MAX, REASON_MAX, TITLE_MAX, Event, EventStore, Rsvp
from ..core.events import MemberLeave
from ..core.host import Host
from ..core.mentions import AllowedMentions
from ..core.parsers import fmt_dur
from ..core.sections import ConfigSection
from ..ui import Choice, Field, Panel, button, buttons, card, category_color, clip, menu, modal, notice, paginate, pager, public_id, role_menu, text_field

NAME = "events"
EMOJI: Final = "📅"
PANEL_BITS: Final = Permissions.VIEW_CHANNEL | Permissions.SEND_MESSAGES
ORGANIZER_BITS: Final[tuple[int, ...]] = (Permissions.MANAGE_GUILD, Permissions.MANAGE_CHANNELS)
POSTABLE: Final = frozenset({"text"})
SWEEP_EVERY: Final = 15.0
PANEL_GAP: Final = 5.0
EDITS_PER_SWEEP: Final = 5
REMINDERS_PER_SWEEP: Final = 8
LIST_PAGE: Final = 10
NAMES_SHOWN: Final = 20
CHOICES_MAX: Final = 25
RSVP_EMOJIS: Final[dict[str, str]] = {"going": "✅", "maybe": "🤔", "declined": "❌", "waiting": "⏳"}


class EventsCog:
    def __init__(self, host: Host) -> None:
        self.host = host
        self.services = host.services
        self.events = EventStore(host.services.store)
        self.community = CommunityStore(host.services.store)
        self.access = host.services.access
        self.guilds = host.services.access.guilds
        self.outbox = host.services.outbox
        self.catalog = host.services.catalog
        self.clock = host.services.clock
        self.zones = ZoneBook()
        self.refresher = Refresher(self.clock, PANEL_GAP, EDITS_PER_SWEEP)
        self.log = host.services.log.getChild("events")

    def now(self) -> int:
        return int(self.clock())

    def locale(self, guild_id: str) -> str:
        return self.services.store.settings(guild_id).locale

    def user_locale(self, guild_id: str, user_id: str) -> str:
        return self.services.locale_for(guild_id, user_id)

    def when(self, event: Event) -> str:
        zone, known = self.zones.effective(event.timezone)
        return f"{local_text(event.starts_at, zone)} ({event.timezone if known else 'UTC'})"

    def moment(self, event: Event) -> str:
        return f"<t:{event.starts_at}:F>" + "\n" + f"<t:{event.starts_at}:R>"

    async def is_organizer(self, guild_id: str, user_id: str) -> bool:
        if await self.access.has_any(guild_id, user_id, ORGANIZER_BITS):
            return True
        role_id = self.community.settings(guild_id).organizer_role_id
        if role_id is None:
            return False
        member = await self.guilds.member(guild_id, user_id)
        return member is not None and role_id in member.role_ids

    def _event(self, ctx: Context, raw: object) -> Event:
        identifier = raw if isinstance(raw, int) else (int(raw) if isinstance(raw, str) and raw.isdigit() else None)
        found = None if identifier is None else self.events.of_guild(ctx.guild_id, identifier)
        if found is None:
            raise InvalidArgument("events.unknown")
        return found

    def public_panel(self, event: Event) -> Panel:
        locale = self.locale(event.guild_id)

        def t(key: str, **values: object) -> str:
            return self.catalog.text(locale, key, **values)

        attendees = self.events.attendees(event.event_id)
        grouped: dict[str, list[Rsvp]] = {"going": [], "maybe": [], "declined": [], "waiting": []}
        for entry in attendees:
            grouped[entry.status].append(entry)
        seats = t("events.seats", taken=len(grouped["going"]), capacity=event.capacity) if event.capacity is not None else t("events.seats_open", taken=len(grouped["going"]))
        fields = [
            Field(t("events.field_date"), self.moment(event), True),
            Field(t("events.field_organizer"), f"<@{event.organizer_id}>", True),
            Field(t("events.field_seats"), seats, True),
        ]
        if event.location:
            fields.append(Field(t("events.field_location"), event.location, True))
        for status in ("going", "maybe", "waiting"):
            people = grouped[status]
            if people:
                names = " ".join(f"<@{entry.user_id}>" for entry in people[:NAMES_SHOWN])
                extra = t("events.and_more", count=len(people) - NAMES_SHOWN) if len(people) > NAMES_SHOWN else ""
                fields.append(Field(f"{RSVP_EMOJIS[status]} {t(f'events.rsvp.{status}')} ({len(people)})", f"{names} {extra}".strip()))
        footer = t("events.panel_footer", number=event.event_id)
        if event.status == "cancelled":
            description = t("events.panel_cancelled", reason=event.cancel_reason or t("events.no_reason"))
            return Panel([card(f"{EMOJI} {event.title}", color=category_color("community"), description=description, fields=fields, footer=footer)])
        if event.status == "started":
            return Panel([card(f"{EMOJI} {event.title}", color=category_color("community"), description=t("events.panel_started"), fields=fields, footer=footer)])
        description = event.description or t("events.panel_intro")
        embed = card(f"{EMOJI} {event.title}", color=category_color("community"), description=description, fields=fields, footer=footer)
        going_label = t("events.button_going_capped", count=len(grouped["going"]), capacity=event.capacity) if event.capacity is not None else t("events.button_count", label=t("events.rsvp.going"), count=len(grouped["going"]))
        row = buttons(
            button("success", public_id("ev", "rsvp", event.event_id, "going"), going_label, emoji=RSVP_EMOJIS["going"]),
            button("secondary", public_id("ev", "rsvp", event.event_id, "maybe"), t("events.button_count", label=t("events.rsvp.maybe"), count=len(grouped["maybe"])), emoji=RSVP_EMOJIS["maybe"]),
            button("danger", public_id("ev", "rsvp", event.event_id, "declined"), t("events.button_count", label=t("events.rsvp.declined"), count=len(grouped["declined"])), emoji=RSVP_EMOJIS["declined"]),
        )
        return Panel([embed]).with_rows(row)

    async def _postable(self, ctx: Context, channel_id: str) -> None:
        channel = next((entry for entry in await self.guilds.channels(ctx.guild_id) if entry.channel_id == channel_id), None)
        if channel is None or channel.kind not in POSTABLE:
            raise InvalidArgument("events.bad_channel")
        await ctx.require_bot(PANEL_BITS, channel_id)

    async def slash_create(self, ctx: Context, args: Args) -> None:
        if not await self.is_organizer(ctx.guild_id, ctx.author_id):
            raise MissingPermissions(Permissions.MANAGE_CHANNELS, for_bot=False)
        channel_id = args.channel("salon") or ctx.channel_id
        await self._postable(ctx, channel_id)
        zone_name = self.community.settings(ctx.guild_id).timezone
        try:
            canonical, zone = self.zones.resolve(zone_name)
        except InvalidArgument as error:
            raise InvalidArgument("events.zone_unavailable", zone=zone_name) from error
        starts_at = parse_moment(args.text("date") or "", zone)
        event = self.events.create(
            ctx.guild_id,
            channel_id,
            ctx.author_id,
            args.text("titre") or "",
            starts_at,
            canonical,
            description=args.text("description"),
            location=args.text("lieu"),
            capacity=args.integer("places"),
        )
        panel = self.public_panel(event)
        try:
            message = await self.outbox.send(channel_id, "", embeds=panel.embeds, components=panel.rows, allowed=AllowedMentions.nobody())
        except RcordApiError:
            self.events.discard(event.event_id)
            raise
        self.events.attach(event.event_id, str(message["id"]))
        text = ctx.t("events.published", title=event.title, channel=f"<#{channel_id}>", date=self.when(event))
        await ctx.show(Panel([notice("success", ctx.t("events.published_title"), text)]))

    async def click_rsvp(self, ctx: Context, parts: list[str]) -> None:
        event = self._event(ctx, parts[0] if parts else None)
        choice = parts[1] if len(parts) > 1 else ""
        member = await self.guilds.member(ctx.guild_id, ctx.author_id)
        if member is None or member.bot:
            raise InvalidArgument("events.members_only")
        outcome = self.events.respond(event.event_id, ctx.author_id, choice)
        self.refresher.mark(event.event_id)
        await self.notify_promoted(event, list(outcome.promoted))
        if outcome.status is None:
            title = ctx.t("events.answer_removed")
        elif outcome.status == "waiting":
            title = ctx.t("events.answer_waiting", position=outcome.position or 1)
        else:
            title = ctx.t("events.answer_saved", answer=ctx.t(f"events.rsvp.{outcome.status}"))
        await ctx.answer("", embeds=[notice("success" if outcome.status in ("going", "maybe") else "info", title, ctx.t("events.answer_text", title=event.title, date=self.when(event)))], ephemeral=True, allowed=AllowedMentions.nobody())

    async def notify_promoted(self, event: Event, users: list[str]) -> None:
        if not users:
            return
        guild = await self.guilds.guild_name(event.guild_id)
        for user_id in users:
            text = self.catalog.text(self.user_locale(event.guild_id, user_id), "events.dm_promoted", title=event.title, guild=guild, date=self.when(event))
            await self.outbox.dm(user_id, text)

    async def member_left(self, event: MemberLeave) -> None:
        for changed, promoted in self.events.forget_member(event.guild_id, event.user_id):
            self.refresher.mark(changed.event_id)
            await self.notify_promoted(changed, promoted)

    async def slash_cancel(self, ctx: Context, args: Args) -> None:
        event = self._event(ctx, args.integer("evenement"))
        if event.organizer_id != ctx.author_id and not await self.access.has_any(ctx.guild_id, ctx.author_id, (Permissions.MANAGE_GUILD,)):
            raise MissingPermissions(Permissions.MANAGE_GUILD, for_bot=False)
        attendees = self.events.cancel(event.event_id, args.text("raison"))
        cancelled = self.events.event(event.event_id) or event
        self.refresher.forget(event.event_id)
        await self.edit_panel(cancelled)
        guild = await self.guilds.guild_name(ctx.guild_id)
        sent = 0
        for entry in attendees:
            locale = self.user_locale(ctx.guild_id, entry.user_id)
            reason = cancelled.cancel_reason or self.catalog.text(locale, "events.no_reason")
            if await self.outbox.dm(entry.user_id, self.catalog.text(locale, "events.dm_cancelled", title=event.title, guild=guild, date=self.when(event), reason=reason)):
                sent += 1
        await ctx.show(Panel([notice("success", ctx.t("events.cancelled_title"), ctx.t("events.cancelled_text", title=event.title, count=sent, total=len(attendees)))]))

    async def edit_panel(self, event: Event) -> None:
        if event.message_id is None:
            return
        panel = self.public_panel(event)
        try:
            await self.outbox.edit(event.channel_id, event.message_id, "", embeds=panel.embeds, components=panel.rows, allowed=AllowedMentions.nobody())
        except NotFoundError:
            self.events.attach(event.event_id, None)
        except RcordApiError as error:
            self.log.info("event %s panel not refreshed: %s", event.event_id, error)
            if event.status == "scheduled":
                self.refresher.mark(event.event_id)

    async def sweep(self) -> None:
        now = self.now()
        guild_names: dict[str, str] = {}
        sent = 0
        for reminder in self.events.due_reminders(now):
            if sent >= REMINDERS_PER_SWEEP:
                break
            if not self.events.claim_reminder(reminder):
                continue
            sent += 1
            event = reminder.event
            if event.guild_id not in guild_names:
                guild_names[event.guild_id] = await self.guilds.guild_name(event.guild_id)
            text = self.catalog.text(
                self.user_locale(event.guild_id, reminder.user_id),
                "events.dm_reminder",
                title=event.title,
                guild=guild_names[event.guild_id],
                delay=fmt_dur(max(60, event.starts_at - now), self.user_locale(event.guild_id, reminder.user_id)),
                date=self.when(event),
            )
            await self.outbox.dm(reminder.user_id, text)
        for started in self.events.start_due(now):
            self.refresher.forget(started.event_id)
            await self.edit_panel(started)
        for event_id in self.refresher.ready():
            self.refresher.done(event_id)
            event = self.events.event(event_id)
            if event is not None and event.status == "scheduled":
                await self.edit_panel(event)

    async def slash_list(self, ctx: Context, args: Args) -> None:
        await ctx.show(self.listing(ctx, args.integer("page") or 1))

    async def route_page(self, ctx: Context, parts: list[str]) -> None:
        await ctx.replace(self.listing(ctx, int(parts[0]) if parts and parts[0].lstrip("-").isdigit() else 1))

    def listing(self, ctx: Context, wanted: int) -> Panel:
        page = paginate(self.events.upcoming_count(ctx.guild_id), wanted, LIST_PAGE)
        entries = self.events.upcoming(ctx.guild_id, page.offset, page.size)
        if not entries:
            return Panel([card(f"{EMOJI} {ctx.t('events.list_title')}", color=category_color("community"), description=ctx.t("events.list_empty"))])
        rows_out: list[str] = []
        for entry in entries:
            tally = self.events.tally(entry.event_id)
            seats = f"{tally.going}/{entry.capacity}" if entry.capacity is not None else str(tally.going)
            rows_out.append(ctx.t("events.list_line", number=entry.event_id, title=entry.title, date=self.when(entry), seats=seats, channel=f"<#{entry.channel_id}>"))
        embed = card(f"{EMOJI} {ctx.t('events.list_title')}", color=category_color("community"), description="\n".join(rows_out))
        choices = [Choice(clip(f"#{entry.event_id} · {entry.title}", 100), str(entry.event_id), emoji=EMOJI) for entry in entries]
        return Panel([embed]).with_rows(
            menu(ctx.pid("eva", "detail"), ctx.t("events.pick_detail"), choices),
            pager(ctx.t, page, target=lambda number: ctx.pid("eva", "page", number), indicator=ctx.pid("eva", "at", page.number)),
        )

    async def route_detail(self, ctx: Context, parts: list[str]) -> None:
        picked = [] if ctx.interaction is None else list(ctx.interaction.values)
        event = self._event(ctx, parts[0] if parts else (picked[0] if picked else None))
        await ctx.replace(await self.detail(ctx, event))

    async def detail(self, ctx: Context, event: Event) -> Panel:
        tally = self.events.tally(event.event_id)
        mine = self.events.rsvp(event.event_id, ctx.author_id)
        fields = [
            Field(ctx.t("events.field_date"), self.moment(event), True),
            Field(ctx.t("events.field_seats"), ctx.t("events.seats", taken=tally.going, capacity=event.capacity) if event.capacity is not None else ctx.t("events.seats_open", taken=tally.going), True),
            Field(ctx.t("events.field_counts"), ctx.t("events.counts", going=tally.going, maybe=tally.maybe, declined=tally.declined, waiting=tally.waiting)),
            Field(ctx.t("events.field_mine"), ctx.t(f"events.rsvp.{mine.status}") if mine is not None else ctx.t("events.no_answer"), True),
        ]
        staff = event.organizer_id == ctx.author_id or await self.is_organizer(ctx.guild_id, ctx.author_id)
        if staff:
            fields.append(Field(ctx.t("events.field_summary"), self.summary_text(ctx, event)))
        embed = card(f"{EMOJI} #{event.event_id} · {event.title}", color=category_color("community"), description=event.description, fields=fields)
        return Panel([embed]).with_rows(buttons(button("secondary", ctx.pid("eva", "page", 1), ctx.t("kit.back"))))

    def summary_text(self, ctx: Context, event: Event) -> str:
        grouped: dict[str, list[str]] = {"going": [], "maybe": [], "waiting": [], "declined": []}
        for entry in self.events.attendees(event.event_id):
            grouped[entry.status].append(f"<@{entry.user_id}>")
        parts: list[str] = []
        for status in ("going", "maybe", "waiting", "declined"):
            people = grouped[status]
            if people:
                listed = ", ".join(people[:40]) + (f" {ctx.t('events.and_more', count=len(people) - 40)}" if len(people) > 40 else "")
                parts.append(f"{RSVP_EMOJIS[status]} **{ctx.t(f'events.rsvp.{status}')}** ({len(people)}) : {listed}")
        return "\n".join(parts) or ctx.t("events.summary_empty")

    async def complete(self, ctx: Context, option: str, typed: str) -> list[CommandChoice]:
        found = self.events.search(ctx.guild_id, typed.strip().lstrip("#"), CHOICES_MAX)
        return [{"name": clip(f"#{entry.event_id} · {entry.title} · {self.when(entry)}", 100), "value": entry.event_id} for entry in found]

    def zone_text(self, ctx: Context) -> str:
        name = self.community.settings(ctx.guild_id).timezone
        _, known = self.zones.effective(name)
        if known:
            return ctx.t("events.zone_current", zone=name)
        return ctx.t("events.zone_unusable", zone=name)

    async def section_panel(self, ctx: Context, note: str | None = None) -> Panel:
        settings = self.community.settings(ctx.guild_id)
        fields = [
            Field(ctx.t("events.field_zone"), self.zone_text(ctx)),
            Field(ctx.t("events.field_organizers"), f"<@&{settings.organizer_role_id}>" if settings.organizer_role_id else ctx.t("events.organizers_default")),
            Field(ctx.t("events.field_upcoming"), str(self.events.upcoming_count(ctx.guild_id)), True),
        ]
        if not self.zones.database:
            fields.append(Field(ctx.t("events.field_zone_warning"), ctx.t("events.zone_database_missing")))
        embeds: list[EmbedBuilder] = []
        if note:
            embeds.append(notice("success", ctx.t("config.saved"), note))
        embeds.append(card(f"{EMOJI} {ctx.t('config.sections.evenements')}", color=category_color("community"), description=ctx.t("events.section_text"), fields=fields))
        return Panel(
            embeds,
            [role_menu(ctx.pid("evc", "role"), ctx.t("events.pick_organizers"), current=[settings.organizer_role_id] if settings.organizer_role_id else [], min_values=0)],
        ).with_rows(
            buttons(
                button("primary", ctx.pid("evc", "tz", "evenements"), ctx.t("events.edit_zone"), emoji="🌍"),
                button("secondary", ctx.pid("cfg", "home"), ctx.t("kit.back")),
            )
        )

    async def route_role(self, ctx: Context, parts: list[str]) -> None:
        await ctx.require(Permissions.MANAGE_GUILD)
        picked = [] if ctx.interaction is None else list(ctx.interaction.values)
        role_id = picked[0] if picked else None
        if role_id == ctx.guild_id:
            raise InvalidArgument("events.everyone_role")
        self.community.update(ctx.guild_id, organizer_role_id=role_id)
        await ctx.replace(await self.section_panel(ctx, ctx.t("events.organizers_set", role=f"<@&{role_id}>") if role_id else ctx.t("events.organizers_cleared")))

    async def route_zone(self, ctx: Context, parts: list[str]) -> None:
        await ctx.require(Permissions.MANAGE_GUILD)
        origin = parts[0] if parts else "evenements"
        current = self.community.settings(ctx.guild_id).timezone
        await ctx.modal(
            modal(
                ctx.pid("evc", "tzsave", origin),
                ctx.t("events.edit_zone"),
                text_field("fuseau", ctx.t("events.form_zone"), max_length=ZONE_MAX, value=current, placeholder="Europe/Paris"),
            )
        )

    async def route_zone_save(self, ctx: Context, parts: list[str]) -> None:
        await ctx.require(Permissions.MANAGE_GUILD)
        raw = "" if ctx.interaction is None else (ctx.interaction.field("fuseau") or "")
        canonical, _ = find_zone(self.zones, available_zones(), raw)
        self.community.update(ctx.guild_id, timezone=canonical)
        note = ctx.t("events.zone_set", zone=canonical)
        origin = self.host.sections.get(parts[0]) if parts else None
        if origin is not None and origin.name != "evenements":
            await ctx.replace(await origin.build(ctx, note))
            return
        await ctx.replace(await self.section_panel(ctx, note))

    def summary(self, ctx: Context) -> str:
        return ctx.t("events.summary", count=self.events.upcoming_count(ctx.guild_id), zone=self.community.settings(ctx.guild_id).timezone)


def setup(host: Host) -> None:
    cog = EventsCog(host)
    registry = host.registry
    registry.add(
        Command(
            ("evenement", "creer"),
            cog.slash_create,
            (
                Param("titre", "text", required=True, max_length=TITLE_MAX),
                Param("date", "text", required=True, max_length=20),
                Param("description", "text", max_length=DESCRIPTION_MAX),
                Param("places", "integer", min_value=1, max_value=CAPACITY_MAX),
                Param("salon", "channel"),
                Param("lieu", "text", max_length=LOCATION_MAX),
            ),
            cooldown=5.0,
        )
    )
    registry.add(Command(("evenement", "liste"), cog.slash_list, (Param("page", "integer", min_value=1, max_value=1000),), cooldown=3.0))
    registry.add(
        Command(
            ("evenement", "annuler"),
            cog.slash_cancel,
            (Param("evenement", "integer", required=True, autocomplete=True, min_value=1), Param("raison", "text", max_length=REASON_MAX)),
            cooldown=5.0,
            completer=cog.complete,
        )
    )
    registry.route("eva:page", cog.route_page)
    registry.route("eva:detail", cog.route_detail)
    registry.route("evc:role", cog.route_role)
    registry.route("evc:tz", cog.route_zone, answer="modal")
    registry.route("evc:tzsave", cog.route_zone_save)
    registry.public_route("ev:rsvp", cog.click_rsvp, answer="reply", cooldown=3.0)
    host.events.every("event sweep", SWEEP_EVERY, cog.sweep)
    host.events.on_leave("event seats", cog.member_left)
    host.sections.add(ConfigSection("evenements", EMOJI, "community", cog.section_panel, cog.summary))
