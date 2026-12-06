from __future__ import annotations

import datetime as dt
from typing import Final

from rcord_bot import Permissions, RcordApiError
from rcord_bot.builders import ActionRowBuilder, EmbedBuilder
from rcord_bot.models import CommandChoice

from ..core.calc import evaluate, format_number
from ..core.commands import Args, Command, Context, Param
from ..core.community import DEFAULT_ZONE, ZoneBook, fixed_offset
from ..core.community_store import CommunityStore
from ..core.companion import REMINDER_TEXT_MAX, TIMER_LABEL_MAX, TIMERS_MAX, available_zones, find_zone, parse_clock, parse_timer, parse_when, preferred_zone, reminder_due, zone_choices
from ..core.companion_store import CompanionStore, Reminder, Timer
from ..core.convert import RATE_MAX, UNITS, MoneyConversion, convert_money, convert_units, currency_code, is_currency, read_amount, unit_key
from ..core.errors import InvalidArgument, MissingPermissions
from ..core.host import Host
from ..core.mentions import AllowedMentions
from ..ui import Field, Panel, Translate, button, card, category_color, clip, lines, public_id

NAME = "tools"
CLOCK_EMOJI: Final = "🕰️"
TIMER_EMOJI: Final = "⏱️"
REMIND_EMOJI: Final = "⏰"
CALC_EMOJI: Final = "🧮"
CONVERT_EMOJI: Final = "🔁"
RATE_EMOJI: Final = "💱"
POMODORO_EMOJI: Final = "🍅"
RING_EVERY: Final = 5.0
EXTEND_DEFAULT: Final = 300
LATE_AFTER: Final = 60
PLACES_MAX: Final = 10
PLACES_TEXT_MAX: Final = 300
WORK_DEFAULT: Final = 25
REST_DEFAULT: Final = 5
CYCLES_DEFAULT: Final = 4
SEND_BITS: Final = Permissions.VIEW_CHANNEL | Permissions.SEND_MESSAGES
CLEAR_WORDS: Final = frozenset({"aucun", "aucune", "none", "off", "reset"})
STAMP_STYLES: Final = ("F", "f", "D", "t", "R")


def clock_text(seconds: int) -> str:
    hours, rest = divmod(max(0, seconds), 3600)
    minutes, secs = divmod(rest, 60)
    return f"{hours}:{minutes:02d}:{secs:02d}" if hours else f"{minutes}:{secs:02d}"


def offset_text(moment: dt.datetime) -> str:
    offset = moment.utcoffset() or dt.timedelta(0)
    total = int(offset.total_seconds()) // 60
    sign = "+" if total >= 0 else "-"
    hours, minutes = divmod(abs(total), 60)
    return f"UTC{sign}{hours:02d}:{minutes:02d}"


class ToolsCog:
    def __init__(self, host: Host) -> None:
        self.host = host
        self.services = host.services
        self.store = CompanionStore(host.services.store)
        self.community = CommunityStore(host.services.store)
        self.outbox = host.services.outbox
        self.catalog = host.services.catalog
        self.clock = host.services.clock
        self.zones = ZoneBook()
        self._names: frozenset[str] | None = None
        self.log = host.services.log.getChild("tools")

    def now(self) -> int:
        return int(self.clock())

    def zone_names(self) -> frozenset[str]:
        if self._names is None:
            self._names = available_zones()
        return self._names

    async def complete_zone(self, ctx: Context, option: str, typed: str) -> list[CommandChoice]:
        return [{"name": label[:100], "value": value} for label, value in zone_choices(self.zones, self.zone_names(), typed, self.clock())]

    def user_t(self, guild_id: str | None, user_id: str, key: str, **values: object) -> str:
        return self.catalog.text(self.services.locale_for(guild_id or "", user_id), key, **values)

    def user_zone(self, user_id: str, guild_id: str | None) -> tuple[str, dt.tzinfo]:
        return preferred_zone(self.zones, self.store.zone(user_id), self.community.settings(guild_id).timezone if guild_id else None)

    def find_zone(self, raw: str) -> tuple[str, dt.tzinfo]:
        return find_zone(self.zones, self.zone_names(), raw)

    def tool_card(self, title: str, description: str | None = None, fields: list[Field] | None = None, footer: str | None = None) -> EmbedBuilder:
        return card(title, color=category_color("general"), description=description, fields=fields or [], footer=footer)

    async def channel_target(self, ctx: Context, here: bool | None) -> tuple[str | None, str | None]:
        if ctx.in_dm or not ctx.guild_id or not here:
            return None, None
        if not self.store.settings(ctx.guild_id).channel_alerts:
            raise InvalidArgument("companion.channel_alerts_off")
        granted = await self.services.access.guilds.channel_permissions(ctx.channel_id, ctx.author_id)
        if granted & SEND_BITS != SEND_BITS:
            raise MissingPermissions(Permissions.SEND_MESSAGES, for_bot=False, channel=True)
        await ctx.require_bot(SEND_BITS, ctx.channel_id)
        return ctx.guild_id, ctx.channel_id

    async def deliver(self, user_id: str, guild_id: str | None, channel_id: str | None, embed: EmbedBuilder, rows: list[ActionRowBuilder] | None = None) -> bool:
        if guild_id and channel_id and self.store.settings(guild_id).channel_alerts:
            try:
                await self.outbox.send(channel_id, f"<@{user_id}>", embeds=[embed], components=rows, allowed=AllowedMentions.only_users(user_id))
                return True
            except RcordApiError as error:
                self.log.info("channel delivery to %s refused (%s), trying a direct message", channel_id, error)
        delivered = await self.outbox.dm(user_id, embeds=[embed], components=rows)
        if not delivered:
            self.log.info("could not deliver a companion message to %s", user_id)
        return delivered

    def timer_line(self, t: Translate, timer: Timer, now: int) -> str:
        where = f"<#{timer.channel_id}>" if timer.channel_id else t("companion.by_dm")
        return f"**{timer.label}** · {self.state_text(timer, now)} · {where}"

    def state_text(self, timer: Timer, now: int) -> str:
        if timer.paused:
            return f"⏸ {clock_text(timer.left(now))}"
        return f"▶ <t:{timer.ends_at}:R>"

    def timer_rows(self, t: Translate, timer: Timer) -> list[ActionRowBuilder]:
        return [
            ActionRowBuilder(
                button("secondary", public_id("tmr", "resume" if timer.paused else "pause", timer.timer_id), t("companion.timer_resume_button" if timer.paused else "companion.timer_pause_button"), emoji="▶️" if timer.paused else "⏸️"),
                button("secondary", public_id("tmr", "add", timer.timer_id), t("companion.timer_add_button"), emoji="➕"),
                button("danger", public_id("tmr", "stop", timer.timer_id), t("companion.timer_stop_button"), emoji="⏹️"),
            )
        ]

    def timer_card(self, t: Translate, timer: Timer, title: str, note: str | None = None) -> EmbedBuilder:
        now = self.now()
        fields = [Field(t("companion.field_state"), self.state_text(timer, now), True), Field(t("companion.field_delivery"), f"<#{timer.channel_id}>" if timer.channel_id else t("companion.by_dm"), True)]
        if timer.kind == "pomodoro" and timer.phase is not None:
            fields.append(Field(t("companion.field_cycle"), t(f"companion.phases.{timer.phase}", cycle=timer.cycle, cycles=timer.cycles), True))
        emoji = POMODORO_EMOJI if timer.kind == "pomodoro" else TIMER_EMOJI
        return self.tool_card(f"{emoji} {title}", lines(f"**{timer.label}**", note), fields)

    def default_label(self, ctx: Context) -> str:
        taken = {timer.label.casefold() for timer in self.store.timers(ctx.author_id)}
        number = 1
        while ctx.t("companion.timer_default", number=number).casefold() in taken:
            number += 1
        return ctx.t("companion.timer_default", number=number)

    async def slash_timer_start(self, ctx: Context, args: Args) -> None:
        duration = parse_timer(args.text("duree") or "")
        label = clip(" ".join((args.text("nom") or "").split()), TIMER_LABEL_MAX) or self.default_label(ctx)
        await self.host.screen_text(ctx.guild_id, ctx.author_id, ctx.channel_id, label)
        guild_id, channel_id = await self.channel_target(ctx, args.boolean("ici"))
        timer = self.store.start_timer(ctx.author_id, guild_id, channel_id, "timer", label, duration)
        await ctx.show(Panel([self.timer_card(ctx.t, timer, ctx.t("companion.timer_started_title"), ctx.t("companion.timer_started", count=TIMERS_MAX - len(self.store.timers(ctx.author_id))))], self.timer_rows(ctx.t, timer)))

    async def slash_pomodoro(self, ctx: Context, args: Args) -> None:
        work = (args.integer("travail") or WORK_DEFAULT) * 60
        rest_value = args.integer("pause")
        rest = (REST_DEFAULT if rest_value is None else rest_value) * 60
        cycles = args.integer("cycles") or CYCLES_DEFAULT
        guild_id, channel_id = await self.channel_target(ctx, args.boolean("ici"))
        timer = self.store.start_timer(ctx.author_id, guild_id, channel_id, "pomodoro", ctx.t("companion.pomodoro_label"), work, rest=rest, cycles=cycles)
        note = ctx.t("companion.pomodoro_started", work=work // 60, rest=rest // 60, cycles=cycles)
        await ctx.show(Panel([self.timer_card(ctx.t, timer, ctx.t("companion.pomodoro_title"), note)], self.timer_rows(ctx.t, timer)))

    async def slash_timer_list(self, ctx: Context, args: Args) -> None:
        timers = self.store.timers(ctx.author_id)
        now = self.now()
        if not timers:
            await ctx.show(Panel([self.tool_card(f"{TIMER_EMOJI} {ctx.t('companion.timers_title')}", ctx.t("companion.timers_empty"))]))
            return
        listed = "\n".join(self.timer_line(ctx.t, timer, now) for timer in timers)
        await ctx.show(Panel([self.tool_card(f"{TIMER_EMOJI} {ctx.t('companion.timers_title')}", listed, footer=ctx.t("companion.timers_footer", count=len(timers), limit=TIMERS_MAX))]))

    def pick_timer(self, ctx: Context, name: str | None) -> Timer:
        timers = self.store.timers(ctx.author_id)
        if not timers:
            raise InvalidArgument("companion.timer_none")
        if name:
            wanted = " ".join(name.split()).casefold()
            found = next((timer for timer in timers if timer.label.casefold() == wanted), None)
            if found is None:
                raise InvalidArgument("companion.timer_unknown", label=clip(name, 40))
            return found
        if len(timers) == 1:
            return timers[0]
        raise InvalidArgument("companion.timer_which", labels=", ".join(timer.label for timer in timers))

    async def slash_timer_pause(self, ctx: Context, args: Args) -> None:
        timer = self.store.pause(self.pick_timer(ctx, args.text("nom")))
        await ctx.show(Panel([self.timer_card(ctx.t, timer, ctx.t("companion.timer_paused_title"))], self.timer_rows(ctx.t, timer)))

    async def slash_timer_resume(self, ctx: Context, args: Args) -> None:
        timer = self.store.resume(self.pick_timer(ctx, args.text("nom")))
        await ctx.show(Panel([self.timer_card(ctx.t, timer, ctx.t("companion.timer_resumed_title"))], self.timer_rows(ctx.t, timer)))

    async def slash_timer_extend(self, ctx: Context, args: Args) -> None:
        raw = args.text("duree")
        seconds = EXTEND_DEFAULT if raw is None else parse_timer(raw)
        timer = self.store.extend(self.pick_timer(ctx, args.text("nom")), seconds)
        await ctx.show(Panel([self.timer_card(ctx.t, timer, ctx.t("companion.timer_extended_title"), ctx.t("companion.timer_extended", added=clock_text(seconds)))], self.timer_rows(ctx.t, timer)))

    async def slash_timer_stop(self, ctx: Context, args: Args) -> None:
        timer = self.pick_timer(ctx, args.text("nom"))
        self.store.stop_timer(timer.timer_id)
        await ctx.show(Panel([self.tool_card(f"⏹️ {ctx.t('companion.timer_stopped_title')}", ctx.t("companion.timer_stopped", label=timer.label))]))

    async def owned_timer(self, ctx: Context, parts: list[str]) -> Timer | None:
        timer = self.store.timer(int(parts[0])) if parts and parts[0].isdigit() else None
        if timer is not None and timer.user_id != ctx.author_id:
            raise InvalidArgument("companion.not_yours")
        if timer is None:
            await ctx.replace(Panel([self.tool_card(f"{TIMER_EMOJI} {ctx.t('companion.timers_title')}", ctx.t("companion.timer_gone"))]))
        return timer

    async def click_pause(self, ctx: Context, parts: list[str]) -> None:
        timer = await self.owned_timer(ctx, parts)
        if timer is not None:
            paused = self.store.pause(timer)
            await ctx.replace(Panel([self.timer_card(ctx.t, paused, ctx.t("companion.timer_paused_title"))], self.timer_rows(ctx.t, paused)))

    async def click_resume(self, ctx: Context, parts: list[str]) -> None:
        timer = await self.owned_timer(ctx, parts)
        if timer is not None:
            resumed = self.store.resume(timer)
            await ctx.replace(Panel([self.timer_card(ctx.t, resumed, ctx.t("companion.timer_resumed_title"))], self.timer_rows(ctx.t, resumed)))

    async def click_add(self, ctx: Context, parts: list[str]) -> None:
        timer = await self.owned_timer(ctx, parts)
        if timer is not None:
            extended = self.store.extend(timer, EXTEND_DEFAULT)
            await ctx.replace(Panel([self.timer_card(ctx.t, extended, ctx.t("companion.timer_extended_title"), ctx.t("companion.timer_extended", added=clock_text(EXTEND_DEFAULT)))], self.timer_rows(ctx.t, extended)))

    async def click_stop(self, ctx: Context, parts: list[str]) -> None:
        timer = await self.owned_timer(ctx, parts)
        if timer is not None:
            self.store.stop_timer(timer.timer_id)
            await ctx.replace(Panel([self.tool_card(f"⏹️ {ctx.t('companion.timer_stopped_title')}", ctx.t("companion.timer_stopped", label=timer.label))]))

    async def ring_timer(self, timer: Timer, now: int) -> None:
        def t(key: str, **values: object) -> str:
            return self.user_t(timer.guild_id, timer.user_id, key, **values)

        late = now - (timer.ends_at or now)
        late_note = t("companion.late", delay=clock_text(late)) if late > LATE_AFTER else None
        if timer.kind == "timer":
            self.store.stop_timer(timer.timer_id)
            embed = self.tool_card(f"{TIMER_EMOJI} {t('companion.ring_title')}", lines(t("companion.ring_text", label=timer.label, duration=clock_text(timer.duration)), late_note))
            await self.deliver(timer.user_id, timer.guild_id, timer.channel_id, embed)
            return
        following = self.store.next_phase(timer)
        if following is None:
            self.store.stop_timer(timer.timer_id)
            embed = self.tool_card(f"{POMODORO_EMOJI} {t('companion.pomodoro_done_title')}", lines(t("companion.pomodoro_done", cycles=timer.cycles), late_note))
            await self.deliver(timer.user_id, timer.guild_id, timer.channel_id, embed)
            return
        key = "companion.pomodoro_rest" if following.phase == "rest" else "companion.pomodoro_work"
        embed = self.timer_card(t, following, t(f"{key}_title"), lines(t(key, cycle=following.cycle, cycles=following.cycles, end=f"<t:{following.ends_at}:t>"), late_note))
        await self.deliver(timer.user_id, timer.guild_id, timer.channel_id, embed, self.timer_rows(t, following))

    async def ring_reminder(self, reminder: Reminder, now: int) -> None:
        def t(key: str, **values: object) -> str:
            return self.user_t(reminder.guild_id, reminder.user_id, key, **values)

        self.store.remove_reminder(reminder.reminder_id)
        late = now - reminder.due_at
        origin = t("companion.remind_origin_channel", channel=f"<#{reminder.channel_id}>") if reminder.channel_id else None
        embed = self.tool_card(f"{REMIND_EMOJI} {t('companion.remind_ring_title')}", reminder.body, [Field(t("companion.field_created"), f"<t:{reminder.created_at}:R>", True)], footer=lines(origin, t("companion.late", delay=clock_text(late)) if late > LATE_AFTER else None) or None)
        await self.deliver(reminder.user_id, reminder.guild_id, reminder.channel_id, embed)

    async def ring(self) -> None:
        now = self.now()
        for timer in self.store.due_timers(now):
            try:
                await self.ring_timer(timer, now)
            except RcordApiError as error:
                self.log.info("timer %s could not ring: %s", timer.timer_id, error)
        for reminder in self.store.due_reminders(now):
            try:
                await self.ring_reminder(reminder, now)
            except RcordApiError as error:
                self.log.info("reminder %s could not ring: %s", reminder.reminder_id, error)

    async def slash_remind_create(self, ctx: Context, args: Args) -> None:
        body = (args.text("texte") or "").strip()
        if not body:
            raise InvalidArgument("companion.remind_empty")
        await self.host.screen_text(ctx.guild_id, ctx.author_id, ctx.channel_id, body)
        name, zone = self.user_zone(ctx.author_id, ctx.guild_id or None)
        due = reminder_due(self.clock(), zone, args.text("dans"), args.text("quand"))
        guild_id, channel_id = await self.channel_target(ctx, args.boolean("ici"))
        reminder = self.store.add_reminder(ctx.author_id, guild_id, channel_id, clip(body, REMINDER_TEXT_MAX), due)
        fields = [Field(ctx.t("companion.field_due"), f"<t:{reminder.due_at}:F> (<t:{reminder.due_at}:R>)"), Field(ctx.t("companion.field_delivery"), f"<#{channel_id}>" if channel_id else ctx.t("companion.by_dm"), True), Field(ctx.t("companion.field_zone"), name, True)]
        await ctx.show(Panel([self.tool_card(f"{REMIND_EMOJI} {ctx.t('companion.remind_created_title')}", clip(reminder.body, 300), fields, footer=ctx.t("companion.remind_footer", number=reminder.reminder_id))]))

    async def slash_remind_list(self, ctx: Context, args: Args) -> None:
        reminders = self.store.reminders(ctx.author_id)
        if not reminders:
            await ctx.show(Panel([self.tool_card(f"{REMIND_EMOJI} {ctx.t('companion.reminders_title')}", ctx.t("companion.reminders_empty"))]))
            return
        listed = "\n".join(f"`#{entry.reminder_id}` <t:{entry.due_at}:f> · {clip(' '.join(entry.body.split()), 80)}" for entry in reminders)
        await ctx.show(Panel([self.tool_card(f"{REMIND_EMOJI} {ctx.t('companion.reminders_title')}", listed, footer=ctx.t("companion.reminders_footer"))]))

    async def slash_remind_delete(self, ctx: Context, args: Args) -> None:
        number = args.integer("numero") or 0
        if not self.store.delete_reminder(ctx.author_id, number):
            raise InvalidArgument("companion.reminder_unknown", number=number)
        await ctx.show(Panel([self.tool_card(f"{REMIND_EMOJI} {ctx.t('companion.reminders_title')}", ctx.t("companion.reminder_deleted", number=number))]))

    def zone_line(self, label: str, zone: dt.tzinfo, now: int) -> str:
        moment = dt.datetime.fromtimestamp(now, dt.timezone.utc).astimezone(zone)
        return f"**{label}** — {moment:%H:%M} · {moment:%d/%m} · {offset_text(moment)}"

    async def slash_time_clock(self, ctx: Context, args: Args) -> None:
        now = self.now()
        raw = args.text("lieux")
        found: list[tuple[str, dt.tzinfo]] = []
        if raw:
            places = [" ".join(part.split()) for part in raw.split(",")]
            places = [place for place in places if place]
            if len(places) > PLACES_MAX:
                raise InvalidArgument("companion.places_max", limit=PLACES_MAX)
            found = [self.find_zone(place) for place in places]
        else:
            personal = self.store.zone(ctx.author_id)
            if personal:
                found.append(self.user_zone(ctx.author_id, None))
            if ctx.guild_id:
                server = self.community.settings(ctx.guild_id).timezone
                found.append(self.zones.resolve(server) if server else self.zones.resolve(DEFAULT_ZONE))
            found.append(("UTC", dt.timezone.utc))
        unique = list(dict.fromkeys(found))
        listed = "\n".join(self.zone_line(name, zone, now) for name, zone in unique)
        await ctx.show(Panel([self.tool_card(f"{CLOCK_EMOJI} {ctx.t('companion.clock_title')}", listed, footer=ctx.t("companion.clock_footer"))]))

    async def slash_time_stamp(self, ctx: Context, args: Args) -> None:
        name, zone = self.user_zone(ctx.author_id, ctx.guild_id or None)
        moment = parse_when(args.text("quand") or "", self.clock(), zone)
        listed = "\n".join(f"<t:{moment}:{style}> — `<t:{moment}:{style}>`" for style in STAMP_STYLES)
        await ctx.show(Panel([self.tool_card(f"{CLOCK_EMOJI} {ctx.t('companion.stamp_title')}", listed, footer=ctx.t("companion.stamp_footer", zone=name))]))

    async def slash_time_zone(self, ctx: Context, args: Args) -> None:
        raw = (args.text("zone") or "").strip()
        if not raw:
            personal = self.store.zone(ctx.author_id)
            name, _ = self.user_zone(ctx.author_id, ctx.guild_id or None)
            text = ctx.t("companion.zone_current", zone=personal) if personal else ctx.t("companion.zone_inherited", zone=name)
            await ctx.show(Panel([self.tool_card(f"{CLOCK_EMOJI} {ctx.t('companion.zone_title')}", text)]))
            return
        if raw.casefold() in CLEAR_WORDS:
            self.store.set_zone(ctx.author_id, None)
            name, _ = self.user_zone(ctx.author_id, ctx.guild_id or None)
            await ctx.show(Panel([self.tool_card(f"{CLOCK_EMOJI} {ctx.t('companion.zone_title')}", ctx.t("companion.zone_cleared", zone=name))]))
            return
        name, zone = self.find_zone(raw)
        self.store.set_zone(ctx.author_id, name)
        await ctx.show(Panel([self.tool_card(f"{CLOCK_EMOJI} {ctx.t('companion.zone_title')}", ctx.t("companion.zone_set", zone=name), [Field(ctx.t("companion.field_now"), self.zone_line(name, zone, self.now()))])]))

    async def slash_calc(self, ctx: Context, args: Args) -> None:
        expression = " ".join((args.text("expression") or "").split())
        result = evaluate(expression)
        await ctx.answer("", embeds=[self.tool_card(f"{CALC_EMOJI} {ctx.t('companion.calc_title')}", f"`{clip(expression, 200)}`\n= **{format_number(result, ctx.locale)}**")], allowed=AllowedMentions.nobody())

    def money_text(self, ctx: Context, found: MoneyConversion) -> str:
        shown = round(found.result, 8 if "BTC" in (found.source, found.target) else 2)
        rate = format_number(float(f"{found.rate:.6g}"), ctx.locale)
        source = lines(
            f"{format_number(found.value, ctx.locale)} {found.source} = **{format_number(shown, ctx.locale)} {found.target}**",
            ctx.t("companion.rate_used", rate=rate, source=found.source, target=found.target),
            ctx.t("companion.rate_fixed") if found.fixed else ctx.t("companion.rate_personal", when=f"<t:{found.rated_at}:R>" if found.rated_at else "—"),
            ctx.t("companion.rate_pegged") if found.pegged else None,
        )
        return source

    async def slash_convert(self, ctx: Context, args: Args) -> None:
        value, source, target = (args.text("valeur") or "").strip(), (args.text("de") or "").strip(), (args.text("vers") or "").strip()
        if is_currency(source) and is_currency(target):
            found = convert_money(value, source, target, self.store.rates(ctx.author_id))
            text = self.money_text(ctx, found)
        elif unit_key(source) in UNITS and unit_key(target) in UNITS:
            converted = convert_units(value, source, target)
            text = lines(f"{format_number(converted.value, ctx.locale)} {converted.source} = **{format_number(float(f'{converted.result:.10g}'), ctx.locale)} {converted.target}**", ctx.t(f"companion.families.{converted.family}"))
        else:
            text = self.zone_conversion(ctx, value, source, target)
        await ctx.answer("", embeds=[self.tool_card(f"{CONVERT_EMOJI} {ctx.t('companion.convert_title')}", text)], allowed=AllowedMentions.nobody())

    def zone_conversion(self, ctx: Context, value: str, source: str, target: str) -> str:
        if currency_code(source) is None and fixed_offset(source) is None and "/" not in source and unit_key(source) in UNITS:
            raise InvalidArgument("companion.convert_families", source=clip(source, 20), target=clip(target, 20))
        try:
            hour, minute = parse_clock(value)
        except InvalidArgument as error:
            raise InvalidArgument("companion.convert_unknown", unit=clip(source, 20)) from error
        source_name, source_zone = self.find_zone(source)
        target_name, target_zone = self.find_zone(target)
        today = dt.datetime.fromtimestamp(self.now(), dt.timezone.utc).astimezone(source_zone).date()
        local = dt.datetime(today.year, today.month, today.day, hour, minute, tzinfo=source_zone)
        moved = local.astimezone(target_zone)
        shift = (moved.date() - local.date()).days
        day = "" if shift == 0 else " " + ctx.t("companion.day_after" if shift > 0 else "companion.day_before")
        return lines(f"{local:%H:%M} {source_name} = **{moved:%H:%M} {target_name}**{day}", f"<t:{int(local.timestamp())}:F>")

    def parse_pair(self, source: str | None, target: str | None) -> tuple[str, str]:
        base, quote = currency_code(source or ""), currency_code(target or "")
        if base is None or quote is None:
            raise InvalidArgument("companion.rate_codes")
        if base == quote:
            raise InvalidArgument("companion.rate_same")
        return base, quote

    async def slash_rate_set(self, ctx: Context, args: Args) -> None:
        base, quote = self.parse_pair(args.text("de"), args.text("vers"))
        rate = read_amount(args.text("taux") or "")
        if not 0 < rate <= RATE_MAX:
            raise InvalidArgument("companion.rate_range", limit=format_number(RATE_MAX, ctx.locale))
        self.store.set_rate(ctx.author_id, base, quote, rate)
        await ctx.show(Panel([self.tool_card(f"{RATE_EMOJI} {ctx.t('companion.rates_title')}", ctx.t("companion.rate_saved", base=base, quote=quote, rate=format_number(rate, ctx.locale)), footer=ctx.t("companion.rates_footer"))]))

    async def slash_rate_list(self, ctx: Context, args: Args) -> None:
        rates = self.store.rates(ctx.author_id)
        listed = "\n".join(f"1 {base} = **{format_number(rate, ctx.locale)} {quote}** · <t:{at}:R>" for (base, quote), (rate, at) in rates.items())
        await ctx.show(Panel([self.tool_card(f"{RATE_EMOJI} {ctx.t('companion.rates_title')}", listed or ctx.t("companion.rates_empty"), footer=ctx.t("companion.rates_footer"))]))

    async def slash_rate_clear(self, ctx: Context, args: Args) -> None:
        source, target = args.text("de"), args.text("vers")
        if (source is None) != (target is None):
            raise InvalidArgument("companion.rate_both")
        pair = None if source is None else self.parse_pair(source, target)
        removed = self.store.clear_rates(ctx.author_id, pair)
        await ctx.show(Panel([self.tool_card(f"{RATE_EMOJI} {ctx.t('companion.rates_title')}", ctx.t("companion.rates_cleared", count=removed))]))


def setup(host: Host) -> None:
    cog = ToolsCog(host)
    registry = host.registry
    name = Param("nom", "text", max_length=TIMER_LABEL_MAX)
    registry.add(Command(("timer", "lancer"), cog.slash_timer_start, (Param("duree", "text", required=True, max_length=20), name, Param("ici", "boolean")), cooldown=3.0, dm=True))
    registry.add(Command(("timer", "liste"), cog.slash_timer_list, cooldown=3.0, dm=True))
    registry.add(Command(("timer", "pause"), cog.slash_timer_pause, (name,), cooldown=3.0, dm=True))
    registry.add(Command(("timer", "reprendre"), cog.slash_timer_resume, (name,), cooldown=3.0, dm=True))
    registry.add(Command(("timer", "prolonger"), cog.slash_timer_extend, (name, Param("duree", "text", max_length=20)), cooldown=3.0, dm=True))
    registry.add(Command(("timer", "arreter"), cog.slash_timer_stop, (name,), cooldown=3.0, dm=True))
    registry.add(Command(("timer", "pomodoro"), cog.slash_pomodoro, (Param("travail", "integer", min_value=1, max_value=120), Param("pause", "integer", min_value=0, max_value=30), Param("cycles", "integer", min_value=1, max_value=12), Param("ici", "boolean")), cooldown=3.0, dm=True))
    registry.add(Command(("remind", "creer"), cog.slash_remind_create, (Param("texte", "text", required=True, max_length=REMINDER_TEXT_MAX), Param("dans", "text", max_length=20), Param("quand", "text", max_length=40), Param("ici", "boolean")), cooldown=3.0, dm=True))
    registry.add(Command(("remind", "liste"), cog.slash_remind_list, cooldown=3.0, dm=True))
    registry.add(Command(("remind", "supprimer"), cog.slash_remind_delete, (Param("numero", "integer", required=True, min_value=1),), cooldown=3.0, dm=True))
    registry.add(Command(("time", "horloge"), cog.slash_time_clock, (Param("lieux", "text", max_length=PLACES_TEXT_MAX),), cooldown=3.0, dm=True))
    registry.add(Command(("time", "horodatage"), cog.slash_time_stamp, (Param("quand", "text", required=True, max_length=40),), cooldown=3.0, dm=True))
    registry.add(Command(("time", "fuseau"), cog.slash_time_zone, (Param("zone", "text", autocomplete=True, max_length=64),), cooldown=3.0, dm=True, completer=cog.complete_zone))
    registry.add(Command(("calc",), cog.slash_calc, (Param("expression", "text", required=True, max_length=200),), cooldown=3.0, dm=True))
    registry.add(Command(("convert",), cog.slash_convert, (Param("valeur", "text", required=True, max_length=30), Param("de", "text", required=True, max_length=64), Param("vers", "text", required=True, max_length=64)), cooldown=3.0, dm=True))
    registry.add(Command(("rate", "definir"), cog.slash_rate_set, (Param("de", "word", required=True, max_length=3), Param("vers", "word", required=True, max_length=3), Param("taux", "text", required=True, max_length=30)), cooldown=3.0, dm=True))
    registry.add(Command(("rate", "liste"), cog.slash_rate_list, cooldown=3.0, dm=True))
    registry.add(Command(("rate", "effacer"), cog.slash_rate_clear, (Param("de", "word", max_length=3), Param("vers", "word", max_length=3)), cooldown=3.0, dm=True))
    registry.public_route("tmr:pause", cog.click_pause, answer="update", cooldown=3.0, dm=True)
    registry.public_route("tmr:resume", cog.click_resume, answer="update", cooldown=3.0, dm=True)
    registry.public_route("tmr:add", cog.click_add, answer="update", cooldown=3.0, dm=True)
    registry.public_route("tmr:stop", cog.click_stop, answer="update", cooldown=3.0, dm=True)
    host.events.every("companion rings", RING_EVERY, cog.ring)
