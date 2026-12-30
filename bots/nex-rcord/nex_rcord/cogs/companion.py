from __future__ import annotations

import asyncio
import datetime as dt
import zoneinfo
from collections import Counter
from collections.abc import Callable, Iterable
from typing import Final

from rcord_bot import ForbiddenError, Permissions, RcordApiError
from rcord_bot.builders import ActionRowBuilder, EmbedBuilder
from rcord_bot.models import Message

from ..core.ai import AI_PAUSES, ASK_MAX_CHARS, ASK_PROMPT, RECAP_PROMPT, AiUnavailable, Answer, Engine, consult, engine_external, engine_from, post_pinned
from ..core.commands import Args, Command, Context, Param
from ..core.community import ZoneBook
from ..core.community_store import CommunityStore
from ..core.companion import AFK_MAX, AFK_MIN, AFK_REASON_MAX, RECAP_COUNTS, busiest_hour, day_start, hour_range, local_moment, parse_delay, per_day, preferred_zone, slot_of, split_seconds, summarize, transcript
from ..core.companion_store import Absence, CompanionSettings, CompanionStore
from ..core.errors import InvalidArgument
from ..core.events import VoiceChange
from ..core.host import Host
from ..core.media import adult_channels, instance_origin
from ..core.mentions import AllowedMentions
from ..core.sections import ConfigSection
from ..ui import Field, Panel, Translate, button, buttons, card, category_color, clip, lines, modal, notice, public_id, text_field

NAME = "companion"
EMOJI: Final = "🤝"
AFK_EMOJI: Final = "🌙"
STATS_EMOJI: Final = "📈"
RECAP_EMOJI: Final = "📝"
ASK_EMOJI: Final = "🤖"
NOTICE_GAP: Final = 300
RETURN_MIN_SECONDS: Final = 60
RETURN_GRACE: Final = 3
NOTICE_LINES: Final = 5
WEEK_DAYS: Final = 7
MONTH_DAYS: Final = 30
TOP_SHOWN: Final = 5
FLUSH_EVERY: Final = 60.0
PURGE_EVERY: Final = 3600.0
ASK_PER_MINUTE: Final = 5
ASK_WINDOW: Final = 60
NEVER_ASKED: Final = frozenset(("missing", "disabled", "recap_adult", *AI_PAUSES))
MANAGE_GUILD: Final = Permissions.MANAGE_GUILD
RECAP_CHOICES: Final = tuple(str(count) for count in RECAP_COUNTS)
NOTICE_SECONDS_MIN: Final = 5
NOTICE_SECONDS_MAX: Final = 300


def voice_text(seconds: int) -> str:
    hours, rest = divmod(max(0, seconds), 3600)
    minutes = rest // 60
    return f"{hours} h {minutes:02d}" if hours else f"{minutes} min"


class CompanionCog:
    def __init__(self, host: Host) -> None:
        self.host = host
        self.services = host.services
        self.store = CompanionStore(host.services.store)
        self.community = CommunityStore(host.services.store)
        self.access = host.services.access
        self.guilds = host.services.access.guilds
        self.outbox = host.services.outbox
        self.catalog = host.services.catalog
        self.clock = host.services.clock
        self.zones = ZoneBook()
        self.origin = instance_origin(host.bot.rest.base_url)
        self.sessions: dict[tuple[str, str], int] = {}
        self.notified: dict[tuple[str, str, str], int] = {}
        self.asked: dict[str, list[int]] = {}
        self.poster: Callable[[Engine, str, bytes], bytes] = post_pinned
        self.log = host.services.log.getChild("companion")

    def now(self) -> int:
        return int(self.clock())

    def guild_t(self, guild_id: str, key: str, **values: object) -> str:
        return self.catalog.text(self.services.store.settings(guild_id).locale, key, **values)

    def zone_of(self, user_id: str | None, guild_id: str | None) -> tuple[str, dt.tzinfo]:
        return preferred_zone(self.zones, None if user_id is None else self.store.zone(user_id), self.community.settings(guild_id).timezone if guild_id else None)

    def companion_card(self, title: str, description: str | None = None, fields: list[Field] | None = None, footer: str | None = None) -> EmbedBuilder:
        return card(title, color=category_color("community"), description=description, fields=fields or [], footer=footer)

    def link(self, guild_id: str, channel_id: str, message_id: str) -> str:
        return f"{self.origin}/channels/{guild_id}/{channel_id}/{message_id}"

    def active(self, absence: Absence | None, now: int) -> bool:
        return absence is not None and (absence.until is None or absence.until > now)

    async def slash_afk_start(self, ctx: Context, args: Args) -> None:
        reason = clip(" ".join((args.text("raison") or "").split()), AFK_REASON_MAX)
        await self.host.screen_text(ctx.guild_id, ctx.author_id, ctx.channel_id, reason)
        raw = args.text("duree")
        until = None if raw is None else self.now() + parse_delay(raw, AFK_MIN, AFK_MAX, "companion.afk_range")
        absence = self.store.start_absence(ctx.author_id, reason, until)
        fields = [Field(ctx.t("companion.field_reason"), absence.reason or ctx.t("companion.no_reason")), Field(ctx.t("companion.field_until"), f"<t:{until}:F>" if until else ctx.t("companion.until_message"))]
        await ctx.show(Panel([self.companion_card(f"{AFK_EMOJI} {ctx.t('companion.afk_set_title')}", ctx.t("companion.afk_set"), fields)]))

    async def mentions_panel(self, t: Translate, user_id: str, absence_id: int | None, intro: str | None = None) -> Panel:
        received = [] if absence_id is None else self.store.mentions(user_id, absence_id)
        visible = await self.visible_channels(user_id, (entry.channel_id for entry in received))
        mentions = [entry for entry in received if entry.channel_id in visible]
        total = 0 if absence_id is None else self.store.mention_count(user_id, absence_id) - len(received) + len(mentions)
        listed = "\n".join(f"<t:{entry.created_at}:R> · <@{entry.author_id}> · <#{entry.channel_id}> · [{t('companion.jump')}]({self.link(entry.guild_id, entry.channel_id, entry.message_id)})" for entry in mentions)
        body = lines(intro, listed or t("companion.mentions_empty"))
        footer = t("companion.mentions_more", shown=len(mentions), total=total) if total > len(mentions) else None
        return Panel([self.companion_card(f"{AFK_EMOJI} {t('companion.mentions_title')}", body, footer=footer)])

    async def slash_afk_end(self, ctx: Context, args: Args) -> None:
        ended = self.store.end_absence(ctx.author_id)
        if ended is None:
            raise InvalidArgument("companion.afk_none")
        count = self.store.mention_count(ctx.author_id, ended.absence_id)
        await ctx.show(await self.mentions_panel(ctx.t, ctx.author_id, ended.absence_id, ctx.t("companion.afk_ended", count=count)))

    async def slash_afk_mentions(self, ctx: Context, args: Args) -> None:
        await ctx.show(await self.mentions_panel(ctx.t, ctx.author_id, self.store.latest_absence_id(ctx.author_id)))

    async def click_mentions(self, ctx: Context, parts: list[str]) -> None:
        absence_id = int(parts[0]) if parts and parts[0].isdigit() else self.store.latest_absence_id(ctx.author_id)
        await ctx.show(await self.mentions_panel(ctx.t, ctx.author_id, absence_id))

    async def remove_later(self, channel_id: str, message_id: str, seconds: int) -> None:
        async def remove() -> None:
            try:
                await self.guilds.delete_message(channel_id, message_id, None)
            except RcordApiError as error:
                self.log.info("could not remove companion notice %s: %s", message_id, error)

        self.host.events.later(f"companion notice {message_id}", seconds, remove)

    async def post_notice(self, channel_id: str, embed: EmbedBuilder, seconds: int) -> None:
        try:
            sent = await self.outbox.send(channel_id, embeds=[embed], allowed=AllowedMentions.nobody(), silent=True)
        except RcordApiError as error:
            self.log.info("companion notice refused in %s: %s", channel_id, error)
            return
        await self.remove_later(channel_id, sent["id"], seconds)

    async def welcome_back(self, message: Message, absence: Absence, settings: CompanionSettings) -> None:
        guild_id, user_id = message.get("guild_id") or "", message["author_id"]
        count = self.store.mention_count(user_id, absence.absence_id)
        if not settings.afk_notices:
            return
        embed = self.companion_card(f"{AFK_EMOJI} {self.guild_t(guild_id, 'companion.back_title')}", self.guild_t(guild_id, "companion.back_text", member=f"<@{user_id}>", since=f"<t:{absence.since}:R>", count=count))
        row = ActionRowBuilder(button("secondary", public_id("afk", "mentions", absence.absence_id), self.guild_t(guild_id, "companion.see_mentions"), emoji="📬"))
        try:
            sent = await self.outbox.send(message["channel_id"], embeds=[embed], components=[row], allowed=AllowedMentions.nobody(), silent=True)
        except RcordApiError as error:
            self.log.info("return notice refused in %s: %s", message["channel_id"], error)
            return
        await self.remove_later(message["channel_id"], sent["id"], max(RETURN_MIN_SECONDS, settings.notice_seconds))

    async def targets(self, message: Message, guild_id: str) -> set[str]:
        found = {user["id"] for user in message.get("mentions", []) if not user.get("bot", False)}
        roles = set(message.get("mention_roles", []))
        if roles:
            try:
                found |= {user_id for user_id, held in (await self.guilds.member_role_map(guild_id)).items() if roles.intersection(held)}
            except RcordApiError as error:
                self.log.info("role mentions could not be expanded in %s: %s", guild_id, error)
        replied = message.get("reply_to")
        if replied:
            try:
                original = await self.host.bot.api.message(message["channel_id"], replied)
                if not original.get("author_bot", False):
                    found.add(original["author_id"])
            except RcordApiError as error:
                self.log.info("replied message %s could not be read: %s", replied, error)
        found.discard(message["author_id"])
        return found

    async def observe(self, message: Message) -> None:
        guild_id = message.get("guild_id") or ""
        if not guild_id:
            return
        now = self.now()
        settings = self.store.settings(guild_id)
        author = message["author_id"]
        if settings.activity:
            self.store.count_message(guild_id, message["channel_id"], author, now)
        if not self.store.has_absences():
            return
        own = self.store.absence(author)
        if own is not None and now - own.since >= RETURN_GRACE:
            self.store.end_absence(author)
            if self.active(own, now):
                await self.welcome_back(message, own, settings)
        targets = await self.targets(message, guild_id)
        if not targets:
            return
        absent = {user_id: absence for user_id, absence in self.store.absences(sorted(targets)).items() if self.active(absence, now)}
        if not absent:
            return
        for user_id, absence in absent.items():
            if message["channel_id"] not in await self.visible_channels(user_id, [message["channel_id"]]):
                continue
            self.store.add_mention(user_id, absence.absence_id, guild_id, message["channel_id"], message["id"], author, now)
        if not settings.afk_notices:
            return
        self.notified = {key: when for key, when in self.notified.items() if now - when < NOTICE_GAP}
        fresh = [(user_id, absence) for user_id, absence in sorted(absent.items()) if (guild_id, author, user_id) not in self.notified]
        if not fresh:
            return
        for user_id, _ in fresh:
            self.notified[(guild_id, author, user_id)] = now
        shown = [self.guild_t(guild_id, "companion.notice_line", member=f"<@{user_id}>", since=f"<t:{absence.since}:R>", reason=await self.public_reason(guild_id, user_id, message["channel_id"], absence.reason)) for user_id, absence in fresh[:NOTICE_LINES]]
        extra = self.guild_t(guild_id, "companion.notice_more", count=len(fresh) - NOTICE_LINES) if len(fresh) > NOTICE_LINES else None
        embed = self.companion_card(f"{AFK_EMOJI} {self.guild_t(guild_id, 'companion.notice_title')}", lines("\n".join(shown), extra), footer=self.guild_t(guild_id, "companion.notice_footer", seconds=settings.notice_seconds))
        await self.post_notice(message["channel_id"], embed, settings.notice_seconds)

    async def public_reason(self, guild_id: str, user_id: str, channel_id: str, reason: str) -> str:
        guard = self.host.text_guard
        if reason and guard is not None and await guard(guild_id, user_id, channel_id, reason) is not None:
            return self.guild_t(guild_id, "companion.reason_hidden")
        return reason or self.guild_t(guild_id, "companion.no_reason")

    def flush(self, guild_id: str, user_id: str, start: int, end: int) -> None:
        if end > start and self.store.settings(guild_id).activity:
            self.store.add_voice(guild_id, user_id, split_seconds(start, end))

    async def voice_changed(self, change: VoiceChange) -> None:
        if change.bot:
            return
        key = (change.guild_id, change.user_id)
        now = self.now()
        if change.channel_id is None:
            start = self.sessions.pop(key, None)
            if start is not None:
                self.flush(change.guild_id, change.user_id, start, now)
            return
        self.sessions.setdefault(key, now)

    async def reconcile_voice(self, now: int) -> None:
        for guild_id in self.services.store.present_guilds():
            if not self.store.settings(guild_id).activity:
                continue
            present = {member.user_id for member in await self.guilds.voice_members(guild_id) if not member.bot}
            for key in [key for key in self.sessions if key[0] == guild_id and key[1] not in present]:
                del self.sessions[key]
            for user_id in present:
                self.sessions.setdefault((guild_id, user_id), now)

    async def flush_sessions(self) -> None:
        now = self.now()
        await self.reconcile_voice(now)
        for (guild_id, user_id), start in list(self.sessions.items()):
            self.flush(guild_id, user_id, start, now)
            self.sessions[(guild_id, user_id)] = now

    async def shutdown(self) -> None:
        await self.flush_sessions()

    async def purge(self) -> None:
        removed = self.store.purge()
        if removed:
            self.log.info("companion retention removed %s rows", removed)

    def day_label(self, t: Translate, day: dt.date) -> str:
        return f"{t(f'companion.weekdays.{day.weekday()}')} {day:%d/%m}"

    async def slash_stats_me(self, ctx: Context, args: Args) -> None:
        name, zone = self.zone_of(ctx.author_id, ctx.guild_id or None)
        today = local_moment(slot_of(self.now()), zone).date()
        first = today - dt.timedelta(days=WEEK_DAYS - 1)
        since = slot_of(day_start(first, zone))
        messages = self.store.user_messages(ctx.author_id, since)
        voice = self.store.user_voice(ctx.author_id, since)
        message_days = per_day(messages, zone)
        voice_days = per_day(voice, zone)
        epoch = dt.date(1970, 1, 1)
        for day_number, seconds in self.store.echo_voice(ctx.author_id, (first - epoch).days):
            day = epoch + dt.timedelta(days=day_number)
            voice_days[day] = voice_days.get(day, 0) + seconds
        rows = [f"`{self.day_label(ctx.t, first + dt.timedelta(days=offset))}` · {ctx.t('companion.messages_count', count=message_days.get(first + dt.timedelta(days=offset), 0))} · {voice_text(voice_days.get(first + dt.timedelta(days=offset), 0))}" for offset in range(WEEK_DAYS)]
        peak = busiest_hour(messages, zone)
        fields = [
            Field(ctx.t("companion.field_messages"), str(sum(message_days.values())), True),
            Field(ctx.t("companion.field_voice"), voice_text(sum(voice_days.values())), True),
            Field(ctx.t("companion.field_peak"), hour_range(peak[0]) if peak else "—", True),
        ]
        await ctx.show(Panel([self.companion_card(f"{STATS_EMOJI} {ctx.t('companion.stats_me_title')}", "\n".join(rows), fields, footer=ctx.t("companion.stats_me_footer", zone=name))]))

    def require_activity(self, guild_id: str) -> None:
        if not self.store.settings(guild_id).activity:
            raise InvalidArgument("companion.activity_off")

    def month_start(self, zone: dt.tzinfo) -> int:
        today = local_moment(slot_of(self.now()), zone).date()
        return slot_of(day_start(today - dt.timedelta(days=MONTH_DAYS - 1), zone))

    def ranking(self, counts: Counter[str], mention: Callable[[str], str]) -> str:
        return "\n".join(f"**{index}.** {mention(key)} · {amount}" for index, (key, amount) in enumerate(counts.most_common(TOP_SHOWN), start=1))

    async def visible_channels(self, user_id: str, channels: Iterable[str]) -> set[str]:
        seen: set[str] = set()
        for channel in set(channels):
            try:
                allowed = await self.guilds.channel_permissions(channel, user_id)
            except RcordApiError:
                continue
            if allowed & Permissions.VIEW_CHANNEL:
                seen.add(channel)
        return seen

    async def slash_stats_channel(self, ctx: Context, args: Args) -> None:
        self.require_activity(ctx.guild_id)
        channel = args.channel("salon") or ctx.channel_id
        if channel not in await self.visible_channels(ctx.author_id, [channel]):
            raise InvalidArgument("companion.channel_hidden")
        name, zone = self.zone_of(None, ctx.guild_id)
        entries = self.store.channel_activity(ctx.guild_id, channel, self.month_start(zone))
        authors: Counter[str] = Counter()
        for _, user_id, amount in entries:
            authors[user_id] += amount
        peak = busiest_hour([(slot, amount) for slot, _, amount in entries], zone)
        total = sum(authors.values())
        fields = [
            Field(ctx.t("companion.field_messages"), str(total), True),
            Field(ctx.t("companion.field_members"), str(len(authors)), True),
            Field(ctx.t("companion.field_peak"), hour_range(peak[0]) if peak else "—", True),
            Field(ctx.t("companion.field_top_members"), self.ranking(authors, lambda key: f"<@{key}>") or "—"),
        ]
        await ctx.show(Panel([self.companion_card(f"{STATS_EMOJI} {ctx.t('companion.stats_channel_title')}", ctx.t("companion.stats_channel_text", channel=f"<#{channel}>", days=MONTH_DAYS), fields, footer=ctx.t("companion.stats_zone_footer", zone=name))]))

    async def slash_stats_server(self, ctx: Context, args: Args) -> None:
        self.require_activity(ctx.guild_id)
        name, zone = self.zone_of(None, ctx.guild_id)
        since = self.month_start(zone)
        everything = self.store.guild_activity(ctx.guild_id, since)
        adult = await adult_channels(self.guilds, ctx.guild_id)
        visible = await self.visible_channels(ctx.author_id, (channel_id for _, channel_id, _, _ in everything if channel_id not in adult))
        entries = [entry for entry in everything if entry[1] in visible]
        authors: Counter[str] = Counter()
        channels: Counter[str] = Counter()
        for _, channel_id, user_id, amount in entries:
            authors[user_id] += amount
            channels[channel_id] += amount
        days = per_day([(slot, amount) for slot, _, _, amount in entries], zone)
        busiest = max(days.items(), key=lambda entry: (entry[1], entry[0])) if days else None
        peak = busiest_hour([(slot, amount) for slot, _, _, amount in entries], zone)
        voice = Counter({user_id: seconds for user_id, seconds in self.store.guild_voice(ctx.guild_id, since)})
        fields = [
            Field(ctx.t("companion.field_messages"), str(sum(authors.values())), True),
            Field(ctx.t("companion.field_members"), str(len(authors)), True),
            Field(ctx.t("companion.field_voice"), voice_text(sum(voice.values())), True),
            Field(ctx.t("companion.field_busiest_day"), f"{self.day_label(ctx.t, busiest[0])} · {busiest[1]}" if busiest else "—", True),
            Field(ctx.t("companion.field_peak"), hour_range(peak[0]) if peak else "—", True),
            Field(ctx.t("companion.field_top_channels"), self.ranking(channels, lambda key: f"<#{key}>") or "—"),
            Field(ctx.t("companion.field_top_members"), self.ranking(authors, lambda key: f"<@{key}>") or "—"),
            Field(ctx.t("companion.field_top_voice"), "\n".join(f"<@{user_id}> · {voice_text(seconds)}" for user_id, seconds in voice.most_common(3)) or "—"),
        ]
        await ctx.show(Panel([self.companion_card(f"{STATS_EMOJI} {ctx.t('companion.stats_server_title')}", ctx.t("companion.stats_server_text", days=MONTH_DAYS), fields, footer=ctx.t("companion.stats_zone_footer", zone=name))]))

    async def slash_stats_erase(self, ctx: Context, args: Args) -> None:
        count = self.store.user_row_count(ctx.author_id)
        if not count:
            await ctx.show(Panel([self.companion_card(f"{STATS_EMOJI} {ctx.t('companion.erase_title')}", ctx.t("companion.erase_nothing"))]))
            return
        await ctx.show(Panel([self.companion_card(f"{STATS_EMOJI} {ctx.t('companion.erase_title')}", ctx.t("companion.erase_confirm", count=count))]).with_rows(buttons(button("danger", ctx.pid("cst", "erase"), ctx.t("companion.erase_button"), emoji="🗑️"))))

    async def route_erase(self, ctx: Context, parts: list[str]) -> None:
        removed = self.store.erase_user(ctx.author_id)
        self.sessions = {key: start for key, start in self.sessions.items() if key[1] != ctx.author_id}
        await ctx.replace(Panel([notice("success", ctx.t("companion.erase_title"), ctx.t("companion.erased", count=removed))]))

    async def engine(self) -> Engine:
        try:
            settings: object = await self.host.bot.api.official_ai()
        except ForbiddenError as error:
            raise AiUnavailable("not_official") from error
        except RcordApiError as error:
            raise AiUnavailable("unreachable") from error
        return engine_from(settings)

    def external_engine(self) -> Engine | None:
        config = self.host.external_ai
        if config is None:
            return None
        if not self.host.registry.official:
            raise AiUnavailable("not_official")
        return engine_external(config)

    async def ask_engine(self, instructions: str, question: str, *, allow_external: bool = False) -> Answer:
        engine = self.external_engine() if allow_external else None
        if engine is None:
            engine = await self.engine()
        return await asyncio.to_thread(consult, engine, instructions, question, resolver=self.host.resolver, poster=self.poster)

    def unavailable(self, t: Translate, reason: str) -> EmbedBuilder:
        return notice("warning", t("companion.ai_unavailable_title"), t(f"companion.ai_reasons.{reason}"))

    def throttle(self, user_id: str) -> None:
        now = self.now()
        recent = [when for when in self.asked.get(user_id, []) if now - when < ASK_WINDOW]
        if len(recent) >= ASK_PER_MINUTE:
            raise InvalidArgument("companion.ask_throttled", limit=ASK_PER_MINUTE)
        recent.append(now)
        self.asked[user_id] = recent

    def give_back(self, user_id: str, reason: str) -> None:
        if reason in NEVER_ASKED and self.asked.get(user_id):
            self.asked[user_id].pop()

    async def slash_ask(self, ctx: Context, args: Args) -> None:
        question = (args.text("question") or "").strip()
        if not question:
            raise InvalidArgument("companion.ask_empty")
        await self.host.screen_text(ctx.guild_id, ctx.author_id, ctx.channel_id, question)
        self.throttle(ctx.author_id)
        private = not ctx.in_dm
        await ctx.defer(ephemeral=private)
        try:
            answer = await self.ask_engine(ASK_PROMPT, question[:ASK_MAX_CHARS], allow_external=True)
        except AiUnavailable as error:
            self.give_back(ctx.author_id, error.reason)
            await ctx.show(Panel([self.unavailable(ctx.t, error.reason)]), ephemeral=private)
            return
        external = self.host.external_ai
        source = ctx.t("companion.ask_footer_external", host=external.host) if external is not None else ctx.t("companion.ask_footer_relay" if answer.relayed else "companion.ask_footer")
        footer = f"{ctx.t('companion.ask_truncated')} {source}" if answer.truncated else source
        embed = self.companion_card(f"{ASK_EMOJI} {ctx.t('companion.ask_title')}", answer.text, [Field(ctx.t("companion.field_question"), clip(question, 200))], footer=footer)
        await ctx.answer("", embeds=[embed], ephemeral=private, allowed=AllowedMentions.nobody())

    async def open_to_ai(self, channel_id: str, fetched: list[Message]) -> list[Message]:
        try:
            since = await self.guilds.ordinary_after(channel_id)
        except RcordApiError:
            return []
        return [] if since is None else [entry for entry in fetched if int(entry["id"]) > since]

    async def slash_recap(self, ctx: Context, args: Args) -> None:
        count = int(args.text("nombre") or RECAP_CHOICES[1])
        wants_ai = bool(args.boolean("ia"))
        if wants_ai:
            self.throttle(ctx.author_id)
        await ctx.defer(ephemeral=True)
        try:
            fetched = await self.host.bot.api.messages(ctx.channel_id, limit=count)
        except RcordApiError as error:
            raise InvalidArgument("companion.recap_unreadable") from error
        fetched = [entry for entry in fetched if entry.get("automod") is None]
        digest = summarize(fetched)
        if digest.messages == 0:
            await ctx.show(Panel([self.companion_card(f"{RECAP_EMOJI} {ctx.t('companion.recap_title')}", ctx.t("companion.recap_empty"))]))
            return
        reactions = " ".join(f"{emoji} {amount}" for emoji, amount in digest.reactions.most_common(5))
        fields = [
            Field(ctx.t("companion.field_messages"), str(digest.messages), True),
            Field(ctx.t("companion.field_members"), str(len(digest.authors)), True),
            Field(ctx.t("companion.field_attachments"), str(digest.attachments), True),
            Field(ctx.t("companion.field_embeds"), str(digest.embeds), True),
            Field(ctx.t("companion.field_links"), str(digest.links), True),
            Field(ctx.t("companion.field_questions"), str(digest.questions), True),
            Field(ctx.t("companion.field_top_members"), self.ranking(digest.authors, lambda key: f"<@{key}>")),
        ]
        if digest.pinned:
            fields.append(Field(ctx.t("companion.field_pinned"), str(digest.pinned), True))
        if reactions:
            fields.append(Field(ctx.t("companion.field_reactions"), reactions))
        start = f"[{ctx.t('companion.jump')}]({self.link(ctx.guild_id, ctx.channel_id, digest.first)})" if digest.first else "—"
        description = ctx.t("companion.recap_text", count=digest.messages, channel=f"<#{ctx.channel_id}>", start=start)
        embeds = [self.companion_card(f"{RECAP_EMOJI} {ctx.t('companion.recap_title')}", description, fields)]
        names = {entry.user_id: entry.display_name or entry.username for entry in await self.guilds.roster(ctx.guild_id)} if wants_ai else {}
        told = await self.open_to_ai(ctx.channel_id, fetched) if wants_ai else []
        if wants_ai and not told:
            self.give_back(ctx.author_id, "recap_adult")
            embeds.append(self.unavailable(ctx.t, "recap_adult"))
        elif wants_ai:
            try:
                answer = await self.ask_engine(RECAP_PROMPT, transcript(told, names))
                source = ctx.t("companion.recap_footer_relay" if answer.relayed else "companion.ask_footer")
                footer = f"{ctx.t('companion.ask_truncated')} {source}" if answer.truncated else source
                embeds.append(self.companion_card(f"{ASK_EMOJI} {ctx.t('companion.recap_ai_title')}", answer.text, footer=footer))
            except AiUnavailable as error:
                self.give_back(ctx.author_id, error.reason)
                local_only = self.host.external_ai is not None and error.reason in ("missing", "disabled")
                embeds.append(self.unavailable(ctx.t, "recap_local" if local_only else error.reason))
        await ctx.show(Panel(embeds))

    async def section_panel(self, ctx: Context, note: str | None = None) -> Panel:
        settings = self.store.settings(ctx.guild_id)

        def state(value: bool) -> str:
            return ctx.t("config.enabled" if value else "config.disabled")

        fields = [
            Field(ctx.t("companion.field_notices"), state(settings.afk_notices), True),
            Field(ctx.t("companion.field_notice_seconds"), ctx.t("companion.seconds", count=settings.notice_seconds), True),
            Field(ctx.t("companion.field_activity"), state(settings.activity), True),
            Field(ctx.t("companion.field_alerts"), state(settings.channel_alerts), True),
        ]
        embeds: list[EmbedBuilder] = []
        if note:
            embeds.append(notice("success", ctx.t("config.saved"), note))
        embeds.append(card(f"{EMOJI} {ctx.t('config.sections.compagnon')}", color=category_color("community"), description=ctx.t("companion.section_text"), fields=fields))
        return Panel(embeds).with_rows(
            buttons(
                button("secondary", ctx.pid("cmp", "notices"), ctx.t("companion.notices_turn_off" if settings.afk_notices else "companion.notices_turn_on"), emoji=AFK_EMOJI),
                button("secondary", ctx.pid("cmp", "seconds"), ctx.t("companion.edit_seconds"), emoji="⏲️"),
                button("secondary", ctx.pid("cmp", "activity"), ctx.t("companion.activity_turn_off" if settings.activity else "companion.activity_turn_on"), emoji=STATS_EMOJI),
                button("secondary", ctx.pid("cmp", "alerts"), ctx.t("companion.alerts_turn_off" if settings.channel_alerts else "companion.alerts_turn_on"), emoji="⏰"),
                button("secondary", ctx.pid("cfg", "home"), ctx.t("kit.back")),
            )
        )

    async def problems(self, ctx: Context) -> list[str]:
        found: list[str] = []
        settings = self.store.settings(ctx.guild_id)
        if settings.afk_notices or settings.channel_alerts:
            granted = await self.guilds.permissions(ctx.guild_id, self.guilds.bot_id)
            if not granted & Permissions.SEND_MESSAGES:
                found.append(ctx.t("companion.problem_send"))
        if not self.host.registry.official:
            found.append(ctx.t("companion.problem_not_official"))
        else:
            try:
                await self.engine()
            except AiUnavailable as error:
                if error.reason not in ("missing", "disabled"):
                    found.append(ctx.t("companion.problem_ai", reason=ctx.t(f"companion.ai_reasons.{error.reason}")))
        if not await asyncio.to_thread(zoneinfo.available_timezones):
            found.append(ctx.t("companion.problem_zones"))
        return found

    def summary(self, ctx: Context) -> str:
        settings = self.store.settings(ctx.guild_id)
        return ctx.t("companion.summary", notices=ctx.t("config.enabled" if settings.afk_notices else "config.disabled"), activity=ctx.t("config.enabled" if settings.activity else "config.disabled"))

    async def route_notices(self, ctx: Context, parts: list[str]) -> None:
        await ctx.require(MANAGE_GUILD)
        current = self.store.settings(ctx.guild_id).afk_notices
        self.store.update(ctx.guild_id, afk_notices=not current)
        await ctx.replace(await self.section_panel(ctx, ctx.t("companion.notices_off" if current else "companion.notices_on")))

    async def route_activity(self, ctx: Context, parts: list[str]) -> None:
        await ctx.require(MANAGE_GUILD)
        current = self.store.settings(ctx.guild_id).activity
        self.store.update(ctx.guild_id, activity=not current)
        await ctx.replace(await self.section_panel(ctx, ctx.t("companion.activity_off_saved" if current else "companion.activity_on_saved")))

    async def route_alerts(self, ctx: Context, parts: list[str]) -> None:
        await ctx.require(MANAGE_GUILD)
        current = self.store.settings(ctx.guild_id).channel_alerts
        self.store.update(ctx.guild_id, channel_alerts=not current)
        await ctx.replace(await self.section_panel(ctx, ctx.t("companion.alerts_off" if current else "companion.alerts_on")))

    async def route_seconds(self, ctx: Context, parts: list[str]) -> None:
        await ctx.require(MANAGE_GUILD)
        current = self.store.settings(ctx.guild_id).notice_seconds
        await ctx.modal(modal(ctx.pid("cmp", "secondsave"), ctx.t("companion.edit_seconds"), text_field("secondes", ctx.t("companion.form_seconds", low=NOTICE_SECONDS_MIN, high=NOTICE_SECONDS_MAX), max_length=3, value=str(current), placeholder="30")))

    async def route_seconds_save(self, ctx: Context, parts: list[str]) -> None:
        await ctx.require(MANAGE_GUILD)
        raw = "" if ctx.interaction is None else (ctx.interaction.field("secondes") or "").strip()
        if not raw.isdigit() or not NOTICE_SECONDS_MIN <= int(raw) <= NOTICE_SECONDS_MAX:
            raise InvalidArgument("companion.seconds_range", low=NOTICE_SECONDS_MIN, high=NOTICE_SECONDS_MAX)
        self.store.update(ctx.guild_id, notice_seconds=int(raw))
        await ctx.replace(await self.section_panel(ctx, ctx.t("companion.seconds_saved", count=int(raw))))


def setup(host: Host) -> None:
    cog = CompanionCog(host)
    registry = host.registry
    registry.add(Command(("afk", "activer"), cog.slash_afk_start, (Param("raison", "text", max_length=AFK_REASON_MAX), Param("duree", "text", max_length=20)), cooldown=3.0, dm=True))
    registry.add(Command(("afk", "fin"), cog.slash_afk_end, cooldown=3.0, dm=True))
    registry.add(Command(("afk", "mentions"), cog.slash_afk_mentions, cooldown=3.0, dm=True))
    registry.add(Command(("stats", "moi"), cog.slash_stats_me, cooldown=3.0, dm=True))
    registry.add(Command(("stats", "salon"), cog.slash_stats_channel, (Param("salon", "channel"),), cooldown=3.0))
    registry.add(Command(("stats", "serveur"), cog.slash_stats_server, cooldown=5.0))
    registry.add(Command(("stats", "effacer"), cog.slash_stats_erase, cooldown=3.0, dm=True))
    registry.add(Command(("recap",), cog.slash_recap, (Param("nombre", "word", choices=RECAP_CHOICES), Param("ia", "boolean")), cooldown=10.0))
    registry.add(Command(("ask",), cog.slash_ask, (Param("question", "text", required=True, max_length=ASK_MAX_CHARS),), cooldown=5.0, dm=True))
    registry.public_route("afk:mentions", cog.click_mentions, cooldown=3.0, dm=True)
    registry.route("cst:erase", cog.route_erase, dm=True)
    registry.route("cmp:notices", cog.route_notices)
    registry.route("cmp:activity", cog.route_activity)
    registry.route("cmp:alerts", cog.route_alerts)
    registry.route("cmp:seconds", cog.route_seconds, answer="modal")
    registry.route("cmp:secondsave", cog.route_seconds_save)
    host.pipeline.add_observer("companion", cog.observe)
    host.events.on_voice("companion voice time", cog.voice_changed)
    host.events.every("companion voice flush", FLUSH_EVERY, cog.flush_sessions)
    host.events.every("companion retention", PURGE_EVERY, cog.purge)
    host.closers.append(cog.shutdown)
    host.sections.add(ConfigSection("compagnon", EMOJI, "community", cog.section_panel, cog.summary, cog.problems))
