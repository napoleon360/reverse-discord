from __future__ import annotations

import asyncio
import hashlib
import json
import re
from collections import OrderedDict
from collections.abc import Awaitable, Callable, Sequence
from dataclasses import dataclass
from typing import TypeVar

from rcord_bot import ActionRowBuilder, ButtonBuilder, EmbedBuilder, Intents, NotFoundError, Permissions, RcordApiError
from rcord_bot.files import AttachmentBuilder
from rcord_bot.models import Attachment, Message, Role

from ..core.assign import assignable_role
from ..core.commands import Args, Command, Context, Param, RouteHandler
from ..core.errors import InvalidArgument, NotFound
from ..core.events import MemberJoin, MemberLeave
from ..core.guilds import MemberInfo, VoiceMember
from ..core.host import Host
from ..core.levels import (
    ANNOUNCE_MAX,
    BOARD_KINDS,
    BOARD_PERIODS,
    FACTOR_MAX,
    FACTOR_MIN,
    LEVEL_MAX,
    MULTIPLIERS_MAX,
    XP_MAX,
    Curve,
    ImageCache,
    MultiplierEntry,
    check_announcement,
    check_curve,
    combined_percent,
    curve_table,
    decimal,
    duration_text,
    excluded,
    farm_digest,
    group_number,
    level_for,
    parse_multipliers,
    progress,
    scaled,
    too_short,
    top_level,
    total_for,
)
from ..core.media import PREVIEW_SECONDS, channel_chain, image_bytes, instance_origin, instance_path, vanish
from ..core.mentions import AllowedMentions
from ..core.permissions import GRANT_ROLES
from ..core.png_engine import CARD_HEIGHT, CARD_WIDTH, DEFAULT_ACCENT, CardData, Color, RgbaImage, active, hex_color, image_png, initials_of, load_avatar, load_image, render_card
from ..core.safe_fetch import IMAGE_BYTES_MAX, check_image_url
from ..core.sections import ConfigSection
from ..core.xp_service import LevelsService, SyncReport
from ..core.xp_store import EXCLUSIONS_MAX, REWARDS_MAX, Background, Change, Gain, Multiplier, Standing, XpSettings
from ..ui import (
    CATEGORY_EMOJIS,
    Choice,
    Field,
    Panel,
    back_button,
    button,
    buttons,
    card,
    category_color,
    channel_menu,
    clip,
    close_button,
    confirm,
    lines,
    menu,
    modal,
    notice,
    pager,
    paginate,
    role_menu,
    success,
    text_field,
)

NAME = "levels"
MANAGE_GUILD = Permissions.MANAGE_GUILD
CARD_PERMISSIONS = Permissions.VIEW_CHANNEL | Permissions.SEND_MESSAGES | Permissions.ATTACH_FILES
BOARD_PERMISSIONS = Permissions.VIEW_CHANNEL | Permissions.SEND_MESSAGES
VOICE_EVERY = 60.0
VOICE_GAP_MAX = 120
BOARD_EVERY = 60.0
BOARD_INTERVAL = 300
REWARDS_EVERY = 15.0
REWARD_BUDGET = 10
PAGE_SIZE = 10
BOARD_SIZE = 10
MEMORY_MAX = 20_000
PENDING_MAX = 500
AVATAR_SIZE = 172
STORED_WIDTH = CARD_WIDTH // 2
STORED_HEIGHT = CARD_HEIGHT // 2
ADJUST_MAX = 1_000_000
GAIN_MAX = 1_000
COOLDOWN_MIN = 5
COOLDOWN_MAX = 3_600
TEXT_MAX = 1_000
CURVE_LEVELS: tuple[int, ...] = (1, 5, 10, 20, 50, 100)
IMAGE_TYPES: tuple[str, ...] = ("image/png", "image/jpeg", "image/gif", "image/webp")
IMAGE_SUFFIXES: tuple[str, ...] = (".png", ".jpg", ".jpeg", ".gif", ".webp")
FORMULA_SLUGS: dict[str, str] = {"lineaire": "linear", "exponentielle": "exponential"}
ANNOUNCE_SLUGS: dict[str, str] = {"desactivees": "off", "salon-du-message": "current", "salon": "channel", "mp": "dm"}
STYLE_SLUGS: dict[str, str] = {"texte": "text", "embed": "embed"}
REWARD_SLUGS: dict[str, str] = {"cumuler": "stack", "remplacer": "replace"}
EXCLUDE_KINDS = ("text", "voice", "category", "forum", "stage")
RESET_WORDS = frozenset({"defaut", "default", "reset", "aucun"})
TARGET = re.compile(r"<@&(\d{1,20})>|<#(\d{1,20})>|(booster)|(\d{1,20})", re.IGNORECASE)
COLOR = re.compile(r"^#?([0-9a-fA-F]{6})$")
MEDALS = ("\U0001F947", "\U0001F948", "\U0001F949")
LEVELS_EMOJI = CATEGORY_EMOJIS["levels"]
MULTIPLIER_EMOJI = "\U0001F4C8"
REWARD_EMOJI = "\U0001F381"
ANNOUNCE_EMOJI = "\U0001F4E3"
BACKGROUND_MENU = "Fond de carte XP"
ON = chr(0x2705)
OFF = chr(0x26D4)
WARN_MARK = chr(0x26A0) + chr(0xFE0F)
K = TypeVar("K")
V = TypeVar("V")


def remember(table: OrderedDict[K, V], key: K, value: V, limit: int) -> None:
    table[key] = value
    table.move_to_end(key)
    while len(table) > limit:
        table.popitem(last=False)


def role_accent(roles: Sequence[Role], held: Sequence[str]) -> Color:
    colored = [role for role in roles if role["id"] in held and role.get("color", 0)]
    if not colored:
        return DEFAULT_ACCENT
    value = max(colored, key=lambda role: role["position"]).get("color", 0)
    return (value >> 16) & 255, (value >> 8) & 255, value & 255


def check_color(raw: str) -> str:
    found = COLOR.match(raw.strip())
    if found is None:
        raise InvalidArgument("levels.background_color")
    return "#" + found.group(1).upper()


def parse_factor(raw: str) -> int:
    text = raw.strip().replace(",", ".").lstrip("x×")
    try:
        value = float(text)
    except ValueError as error:
        raise InvalidArgument("levels.factor_range", minimum=decimal(FACTOR_MIN), maximum=decimal(FACTOR_MAX)) from error
    percent = int(value * 100 + 0.5)
    if not FACTOR_MIN <= percent <= FACTOR_MAX:
        raise InvalidArgument("levels.factor_range", minimum=decimal(FACTOR_MIN), maximum=decimal(FACTOR_MAX))
    return percent


def is_image(attachment: Attachment) -> bool:
    kind = (attachment.get("content_type") or "").split(";", 1)[0].strip().lower()
    return kind in IMAGE_TYPES or attachment["filename"].lower().endswith(IMAGE_SUFFIXES)


def board_digest(embed: EmbedBuilder) -> str:
    return hashlib.sha256(json.dumps(embed.to_dict(), sort_keys=True, ensure_ascii=False).encode("utf-8")).hexdigest()


def with_action(handler: Callable[[Context, list[str], str], Awaitable[None]], action: str) -> RouteHandler:
    async def run(ctx: Context, parts: list[str]) -> None:
        await handler(ctx, parts, action)

    return run


@dataclass(frozen=True)
class Pending:
    background: Background
    expires: float


class LevelsCog:
    def __init__(self, host: Host) -> None:
        self.host = host
        self.services = host.services
        self.service = LevelsService(host.services, host.services.log.getChild("levels"))
        self.xp = self.service.xp
        self.access = host.services.access
        self.guilds = self.access.guilds
        self.outbox = host.services.outbox
        self.catalog = host.services.catalog
        self.clock = host.services.clock
        self.events = host.events
        self.log = self.service.log
        self.cooldowns: OrderedDict[tuple[str, str], float] = OrderedDict()
        self.farm: OrderedDict[tuple[str, str], str] = OrderedDict()
        self.voice_seen: dict[tuple[str, str], tuple[str, float]] = {}
        self.voice_carry: dict[tuple[str, str], int] = {}
        self.pending: OrderedDict[tuple[str, str], Pending] = OrderedDict()
        self.images = ImageCache(64, 600.0, self.clock)
        self.origin = instance_origin(host.bot.rest.base_url)

    def text(self, locale: str, key: str, **values: object) -> str:
        return self.catalog.text(locale, key, **values)

    async def _require(self, ctx: Context) -> None:
        await ctx.require(MANAGE_GUILD)

    def _picked(self, ctx: Context) -> list[str]:
        return [] if ctx.interaction is None else list(ctx.interaction.values)

    def _field(self, ctx: Context, name: str) -> str:
        return "" if ctx.interaction is None else (ctx.interaction.field(name) or "")

    def _state(self, ctx: Context, enabled: bool) -> str:
        return f"{ON} {ctx.t('config.enabled')}" if enabled else f"{OFF} {ctx.t('config.disabled')}"

    def _back(self, ctx: Context) -> ButtonBuilder:
        return back_button(ctx.t, ctx.pid("cfg", "home"))

    def _with_note(self, ctx: Context, note: str | None, panel: Panel) -> Panel:
        if not note:
            return panel
        return Panel([notice("success", ctx.t("config.saved"), note), *panel.embeds], panel.rows, panel.content)

    def _enabled(self, guild_id: str) -> XpSettings:
        settings = self.xp.settings(guild_id)
        if not settings.enabled:
            raise InvalidArgument("levels.disabled")
        return settings

    def percent(self, guild_id: str, role_ids: Sequence[str], chain: Sequence[str], settings: XpSettings) -> int:
        entries = self.xp.multipliers(guild_id)
        roles = {entry.target_id: entry.percent for entry in entries if entry.kind == "role"}
        channels = {entry.target_id: entry.percent for entry in entries if entry.kind == "channel"}
        booster = next((entry.percent for entry in entries if entry.kind == "booster"), None)
        return combined_percent(role_ids, chain, roles, channels, settings.booster_role_id, booster)

    async def on_message(self, message: Message) -> None:
        guild_id = message.get("guild_id")
        if not guild_id:
            return
        settings = self.xp.settings(guild_id)
        if not settings.enabled:
            return
        author_id = message["author_id"]
        member = await self.guilds.member(guild_id, author_id)
        if member is None or member.bot:
            return
        chain = await channel_chain(self.guilds, guild_id, message["channel_id"], message.get("thread_id"))
        exclusions = self.xp.exclusions(guild_id)
        if excluded(member.role_ids, chain, exclusions.roles, exclusions.channels):
            return
        now = self.clock()
        key = (guild_id, author_id)
        content = message.get("content") or ""
        digest = farm_digest(content)
        last = self.cooldowns.get(key)
        cooling = last is not None and now - last < settings.cooldown_secs
        farmed = settings.antifarm and (too_short(content) or self.farm.get(key) == digest)
        amount = 0
        if not cooling and not farmed:
            amount = scaled(self.host.randomness.randint(settings.gain_min, settings.gain_max), self.percent(guild_id, member.role_ids, chain, settings))
            remember(self.cooldowns, key, now, MEMORY_MAX)
            remember(self.farm, key, digest, MEMORY_MAX)
        await self.service.grant_xp(guild_id, author_id, amount, channel_id=message["channel_id"], messages=1)

    async def voice_tick(self) -> None:
        now = self.clock()
        seen: set[tuple[str, str]] = set()
        for guild_id in self.xp.enabled_guilds():
            present = await self.guilds.voice_members(guild_id)
            if not present:
                continue
            settings = self.xp.settings(guild_id)
            exclusions = self.xp.exclusions(guild_id)
            parents = {entry.channel_id: entry.parent_id for entry in await self.guilds.channels(guild_id)}
            rooms: dict[str, list[VoiceMember]] = {}
            for entry in present:
                if not entry.bot:
                    rooms.setdefault(entry.channel_id, []).append(entry)
            gains: list[Gain] = []
            for channel_id, humans in rooms.items():
                active_count = sum(1 for entry in humans if entry.active)
                parent = parents.get(channel_id)
                chain = [channel_id] if parent is None else [channel_id, parent]
                for entry in humans:
                    gain = await self._voice_gain(guild_id, settings, exclusions.roles, exclusions.channels, chain, entry, active_count, now, seen)
                    if gain is not None:
                        gains.append(gain)
            if gains:
                for change in self.xp.grant_many(guild_id, gains, now):
                    await self.service.settle(change, None)
        for key in [key for key in self.voice_seen if key not in seen]:
            del self.voice_seen[key]
            self.voice_carry.pop(key, None)

    async def _voice_gain(
        self,
        guild_id: str,
        settings: XpSettings,
        excluded_roles: frozenset[str],
        excluded_channels: frozenset[str],
        chain: list[str],
        entry: VoiceMember,
        active_count: int,
        now: float,
        seen: set[tuple[str, str]],
    ) -> Gain | None:
        key = (guild_id, entry.user_id)
        seen.add(key)
        previous = self.voice_seen.get(key)
        self.voice_seen[key] = (entry.channel_id, now)
        if previous is None or previous[0] != entry.channel_id:
            self.voice_carry.pop(key, None)
            return None
        elapsed = int(min(VOICE_GAP_MAX, max(0.0, now - previous[1])))
        if elapsed <= 0:
            return None
        member = await self.guilds.member(guild_id, entry.user_id)
        if member is None or member.bot or excluded(member.role_ids, chain, excluded_roles, excluded_channels):
            return None
        xp = 0
        if settings.voice_enabled and entry.active and active_count >= 2:
            carry = self.voice_carry.get(key, 0) + elapsed
            minutes, rest = divmod(carry, 60)
            self.voice_carry[key] = rest
            xp = scaled(minutes * settings.voice_xp, self.percent(guild_id, member.role_ids, chain, settings))
        else:
            self.voice_carry.pop(key, None)
        return Gain(entry.user_id, xp, 0, elapsed)

    async def joined(self, event: MemberJoin) -> None:
        self.xp.mark_back(event.guild_id, event.user_id)

    async def left(self, event: MemberLeave) -> None:
        self.xp.mark_left(event.guild_id, event.user_id)
        self.cooldowns.pop((event.guild_id, event.user_id), None)
        self.farm.pop((event.guild_id, event.user_id), None)

    async def rewards_tick(self) -> None:
        for guild_id in self.xp.dirty_guilds():
            report = await self.service.resync_guild(guild_id, REWARD_BUDGET)
            if report.added or report.removed or report.failed:
                self.log.info("level rewards in %s: %s added, %s removed, %s failed", guild_id, report.added, report.removed, report.failed)

    async def target_member(self, guild_id: str, user_id: str) -> MemberInfo:
        member = await self.guilds.member(guild_id, user_id)
        if member is None:
            raise NotFound("levels.member_unknown")
        if member.bot:
            raise InvalidArgument("levels.no_bots")
        return member

    async def backdrop(self, guild_id: str, user_id: str, chosen: Background | None) -> tuple[RgbaImage | None, Color | None]:
        found = chosen if chosen is not None else self.xp.background(guild_id, user_id)
        if found is None:
            return None, None
        if found.kind == "color":
            return None, hex_color(found.value)
        if found.kind == "image" and found.image is not None:
            key = "img:" + hashlib.blake2b(found.image, digest_size=16).hexdigest()
            if key in self.images:
                return self.images.get(key), None
            loaded = await asyncio.to_thread(load_image, found.image, CARD_WIDTH, CARD_HEIGHT)
            self.images.put(key, loaded)
            return loaded, None
        if found.kind == "url":
            return await self.remote_image(found.value), None
        return None, None

    async def remote_image(self, url: str) -> RgbaImage | None:
        key = "url:" + url
        if key in self.images:
            return self.images.get(key)
        try:
            await asyncio.to_thread(check_image_url, url, self.host.image_hosts, self.host.resolver)
        except InvalidArgument:
            self.images.put(key, None)
            return None
        data = await asyncio.to_thread(self.host.fetch_image, url)
        loaded = None if data is None else await asyncio.to_thread(load_image, data, CARD_WIDTH, CARD_HEIGHT, "auto", IMAGE_BYTES_MAX)
        self.images.put(key, loaded)
        return loaded

    def rank_text(self, locale: str, guild_id: str, user_id: str) -> str:
        place = self.xp.rank(guild_id, user_id)
        if place is None:
            return self.text(locale, "levels.card_unranked")
        return self.text(locale, "levels.card_rank", rank=place[0], count=place[1])

    async def rank_file(self, guild_id: str, member: MemberInfo, locale: str, chosen: Background | None = None) -> AttachmentBuilder:
        settings = self.xp.settings(guild_id)
        profile = self.xp.profile(guild_id, member.user_id, self.clock())
        state = progress(settings.curve, profile.total_xp)
        rank = self.rank_text(locale, guild_id, member.user_id)
        roles = await self.guilds.roles(guild_id)
        avatar_data = await image_bytes(self.guilds, self.origin, self.host.fetch, member.avatar_url)
        avatar = None if avatar_data is None else await asyncio.to_thread(load_avatar, avatar_data, AVATAR_SIZE)
        backdrop, tint = await self.backdrop(guild_id, member.user_id, chosen)
        hour = self.text(locale, "levels.unit_hour")
        minute = self.text(locale, "levels.unit_minute")
        current = group_number(state.into, locale)
        needed = group_number(state.needed, locale)
        label = self.text(locale, "levels.card_top") if state.top else self.text(locale, "levels.card_progress", current=current, needed=needed)
        data = CardData(
            title=member.name,
            subtitle=self.text(locale, "levels.card_subtitle", level=state.level, rank=rank),
            lines=(
                self.text(locale, "levels.card_totals", xp=group_number(profile.total_xp, locale), messages=group_number(profile.messages, locale)),
                self.text(locale, "levels.card_activity", voice=duration_text(profile.voice_seconds, hour, minute), week=group_number(profile.week_xp, locale)),
            ),
            initials=initials_of(member.name),
            avatar=avatar,
            progress=state.ratio,
            progress_label=label,
            accent=role_accent(roles, member.role_ids),
            background=backdrop,
            tint=tint,
        )
        image = await asyncio.to_thread(render_card, data)
        return AttachmentBuilder(image, name="rang.png", description=self.text(locale, "levels.card_alt", member=member.name, level=state.level, rank=rank, progress=label))

    async def send_rank(self, ctx: Context, user_id: str) -> None:
        self._enabled(ctx.guild_id)
        member = await self.target_member(ctx.guild_id, user_id)
        await ctx.require_bot(CARD_PERMISSIONS, ctx.channel_id)
        await self.defer_public(ctx)
        image = await self.rank_file(ctx.guild_id, member, ctx.locale)
        closing = buttons(close_button(ctx.t, ctx.pid("panel", "close")))
        await self.publish(ctx, [], [] if closing is None else [closing], image)

    async def defer_public(self, ctx: Context) -> None:
        await ctx.settle()
        await ctx.defer(ephemeral=False)

    async def publish(self, ctx: Context, embeds: Sequence[EmbedBuilder], rows: Sequence[ActionRowBuilder], image: AttachmentBuilder) -> Message:
        interaction = ctx.interaction
        if interaction is None:
            raise RuntimeError("a public card needs an interaction")
        if interaction.auto_deferred:
            return await ctx.answer("", embeds=embeds, components=rows, files=[image], allowed=AllowedMentions.nobody())
        return await self.outbox.edit_original(interaction, "", embeds=embeds, components=rows, files=[image], allowed=AllowedMentions.nobody())

    async def slash_rank(self, ctx: Context, args: Args) -> None:
        await self.send_rank(ctx, args.member("membre") or ctx.author_id)

    def unreadable(self) -> InvalidArgument:
        return InvalidArgument("levels.background_unreadable_pure" if active() == "pure" else "levels.background_unreadable")

    async def url_background(self, raw: str) -> Background:
        cleaned = raw.strip()
        await asyncio.to_thread(check_image_url, cleaned, self.host.image_hosts, self.host.resolver)
        data = await asyncio.to_thread(self.host.fetch_image, cleaned)
        if data is None:
            raise InvalidArgument("levels.background_fetch")
        loaded = await asyncio.to_thread(load_image, data, CARD_WIDTH, CARD_HEIGHT, "auto", IMAGE_BYTES_MAX)
        if loaded is None:
            raise self.unreadable()
        self.images.put("url:" + cleaned, loaded)
        return Background("url", cleaned, None, 0)

    async def preview_background(self, ctx: Context, chosen: Background) -> None:
        member = await self.target_member(ctx.guild_id, ctx.author_id)
        await ctx.require_bot(CARD_PERMISSIONS, ctx.channel_id)
        await self.defer_public(ctx)
        remember(self.pending, (ctx.guild_id, ctx.author_id), Pending(chosen, self.clock() + PREVIEW_SECONDS), PENDING_MAX)
        image = await self.rank_file(ctx.guild_id, member, ctx.locale, chosen)
        head = notice("info", ctx.t("levels.background_preview_title"), ctx.t("levels.background_preview_note", minutes=int(PREVIEW_SECONDS // 60)))
        row = buttons(button("success", ctx.pid("xpf", "apply"), ctx.t("levels.background_apply")), close_button(ctx.t, ctx.pid("panel", "close")))
        sent = await self.publish(ctx, [head], [] if row is None else [row], image)
        vanish(self.events, self.guilds, self.log, sent["channel_id"], sent["id"])

    async def slash_background(self, ctx: Context, args: Args) -> None:
        colour = args.text("couleur")
        url = args.text("url")
        reset = bool(args.boolean("reinitialiser"))
        target = args.member("membre") or ctx.author_id
        if target != ctx.author_id:
            await self._require(ctx)
            if not reset:
                raise InvalidArgument("levels.background_others")
        if (colour is not None) + (url is not None) + reset != 1:
            raise InvalidArgument("levels.background_choose")
        if reset:
            removed = self.xp.clear_background(ctx.guild_id, target)
            await ctx.show(success(ctx.t("levels.background_reset_title"), ctx.t("levels.background_reset" if removed else "levels.background_none", member=f"<@{target}>")))
            return
        self._enabled(ctx.guild_id)
        if colour is not None:
            await self.preview_background(ctx, Background("color", check_color(colour), None, 0))
            return
        await self.preview_background(ctx, await self.url_background(url or ""))

    async def menu_background(self, ctx: Context) -> None:
        self._enabled(ctx.guild_id)
        interaction = ctx.interaction
        message = None if interaction is None else interaction.target_message
        if message is None:
            raise InvalidArgument("menus.no_target")
        if message["author_id"] != ctx.author_id:
            raise InvalidArgument("levels.background_not_yours")
        attachment = next((entry for entry in message.get("attachments", []) if is_image(entry)), None)
        if attachment is None:
            raise InvalidArgument("levels.background_no_image")
        if int(attachment.get("size") or 0) > IMAGE_BYTES_MAX:
            raise InvalidArgument("levels.background_too_big", maximum=IMAGE_BYTES_MAX // (1024 * 1024))
        path = instance_path(attachment.get("url") or "", self.origin)
        data = None if path is None else await self.guilds.instance_attachment(path)
        if data is None:
            raise InvalidArgument("levels.background_fetch")
        loaded = await asyncio.to_thread(load_image, data, STORED_WIDTH, STORED_HEIGHT, "auto", IMAGE_BYTES_MAX)
        if loaded is None:
            raise self.unreadable()
        blob = await asyncio.to_thread(image_png, loaded)
        await self.preview_background(ctx, Background("image", clip(attachment["filename"], 200), blob, 0))

    async def route_apply(self, ctx: Context, parts: list[str]) -> None:
        found = self.pending.pop((ctx.guild_id, ctx.author_id), None)
        if found is None or found.expires < self.clock():
            raise InvalidArgument("levels.background_expired")
        chosen = found.background
        self.xp.set_background(ctx.guild_id, ctx.author_id, chosen.kind, chosen.value, chosen.image)
        await ctx.replace(Panel([notice("success", ctx.t("levels.background_saved_title"), ctx.t("levels.background_saved"))]))

    def standing_line(self, locale: str, settings: XpSettings, kind: str, period: str, place: int, entry: Standing) -> str:
        if kind == "vocal":
            value = duration_text(entry.value, self.text(locale, "levels.unit_hour"), self.text(locale, "levels.unit_minute"))
        elif kind == "messages":
            value = self.text(locale, "levels.board_messages", count=group_number(entry.value, locale))
        elif period == "total":
            value = self.text(locale, "levels.board_level", level=level_for(settings.curve, entry.value), xp=group_number(entry.value, locale))
        else:
            value = self.text(locale, "levels.board_xp", xp=group_number(entry.value, locale))
        marker = MEDALS[place - 1] if place <= len(MEDALS) else f"**{place}.**"
        return f"{marker} <@{entry.user_id}> · {value}"

    def board_panel(self, ctx: Context, kind: str, period: str, wanted: int) -> Panel:
        if kind not in BOARD_KINDS:
            raise InvalidArgument("errors.bad_choice", value=kind, choices=", ".join(BOARD_KINDS))
        if period not in BOARD_PERIODS:
            raise InvalidArgument("errors.bad_choice", value=period, choices=", ".join(BOARD_PERIODS))
        settings = self.xp.settings(ctx.guild_id)
        _, total = self.xp.leaderboard(ctx.guild_id, kind, period, 0, 0)
        page = paginate(total, wanted, PAGE_SIZE)
        standings, _ = self.xp.leaderboard(ctx.guild_id, kind, period, page.offset, PAGE_SIZE)
        described = [self.standing_line(ctx.locale, settings, kind, period, page.offset + index + 1, entry) for index, entry in enumerate(standings)]
        mine = self.xp.rank(ctx.guild_id, ctx.author_id, kind, period)
        footer = ctx.t("levels.board_you", rank=mine[0], count=mine[1]) if mine else ctx.t("levels.board_you_none")
        embed = card(
            ctx.t("levels.board_title", kind=ctx.t(f"levels.kinds.{kind}"), period=ctx.t(f"levels.periods.{period}")),
            color=category_color("levels"),
            description="\n".join(described) or ctx.t("levels.board_empty"),
            footer=footer,
        )
        kinds = menu(ctx.pid("xpc", "kind", period), ctx.t("levels.pick_kind"), [Choice(ctx.t(f"levels.kinds.{entry}"), entry, default=entry == kind) for entry in BOARD_KINDS])
        periods = menu(ctx.pid("xpc", "period", kind), ctx.t("levels.pick_period"), [Choice(ctx.t(f"levels.periods.{entry}"), entry, default=entry == period) for entry in BOARD_PERIODS])
        nav = pager(ctx.t, page, target=lambda number: ctx.pid("xpc", "view", kind, period, number), indicator=ctx.pid("xpc", "view", kind, period, page.number))
        return Panel([embed]).with_rows(kinds, periods, nav)

    async def slash_board(self, ctx: Context, args: Args) -> None:
        self._enabled(ctx.guild_id)
        await ctx.show(self.board_panel(ctx, args.text("type") or "xp", args.text("periode") or "total", 1))

    async def route_board(self, ctx: Context, parts: list[str]) -> None:
        kind = parts[0] if parts else "xp"
        period = parts[1] if len(parts) > 1 else "total"
        number = parts[2] if len(parts) > 2 else "1"
        await ctx.replace(self.board_panel(ctx, kind, period, int(number) if number.isdigit() else 1))

    async def route_board_kind(self, ctx: Context, parts: list[str]) -> None:
        picked = self._picked(ctx)
        await ctx.replace(self.board_panel(ctx, picked[0] if picked else "xp", parts[0] if parts else "total", 1))

    async def route_board_period(self, ctx: Context, parts: list[str]) -> None:
        picked = self._picked(ctx)
        await ctx.replace(self.board_panel(ctx, parts[0] if parts else "xp", picked[0] if picked else "total", 1))

    async def board_embed(self, guild_id: str) -> EmbedBuilder:
        locale = self.service.locale(guild_id)
        settings = self.xp.settings(guild_id)
        standings, _ = self.xp.leaderboard(guild_id, "xp", "total", 0, BOARD_SIZE)
        described = [self.standing_line(locale, settings, "xp", "total", index + 1, entry) for index, entry in enumerate(standings)]
        server = await self.guilds.guild_name(guild_id)
        return card(
            self.text(locale, "levels.auto_title", server=server),
            color=category_color("levels"),
            description="\n".join(described) or self.text(locale, "levels.board_empty"),
            footer=self.text(locale, "levels.auto_footer", minutes=BOARD_INTERVAL // 60),
        )

    async def refresh_board(self, guild_id: str, *, force: bool = False) -> bool:
        settings = self.xp.settings(guild_id)
        channel_id = settings.board_channel_id
        if channel_id is None:
            return False
        now = int(self.clock())
        embed = await self.board_embed(guild_id)
        digest = board_digest(embed)
        if not force and settings.board_message_id is not None and digest == settings.board_digest:
            self.xp.update(guild_id, board_edited_at=now)
            return False
        message_id = settings.board_message_id
        if message_id is not None:
            try:
                await self.outbox.edit(channel_id, message_id, "", embeds=[embed], allowed=AllowedMentions.nobody())
            except NotFoundError:
                message_id = None
        if message_id is None:
            sent = await self.outbox.send(channel_id, "", embeds=[embed], allowed=AllowedMentions.nobody())
            message_id = sent["id"]
        self.xp.update(guild_id, board_message_id=message_id, board_digest=digest, board_edited_at=now)
        return True

    async def board_tick(self) -> None:
        now = int(self.clock())
        for guild_id in self.xp.board_guilds():
            settings = self.xp.settings(guild_id)
            if settings.board_message_id is not None and now - settings.board_edited_at < BOARD_INTERVAL:
                continue
            try:
                await self.refresh_board(guild_id)
            except RcordApiError as error:
                self.log.warning("the auto leaderboard of %s was not refreshed: %s", guild_id, error)
                self.xp.update(guild_id, board_edited_at=now)

    def admin_panel(self, ctx: Context, action: str, ids: tuple[object, ...], title: str, body: str, *, tone: str = "warning") -> Panel:
        return confirm(
            ctx.t,
            title,
            body,
            confirm_id=ctx.pid("xpa", action, *ids),
            cancel_id=ctx.pid("xpa", "cancel"),
            confirm_label=ctx.t(f"levels.confirm_{action}"),
            tone="error" if tone == "error" else "warning",
        )

    def forecast(self, ctx: Context, user_id: str, total: int) -> str:
        settings = self.xp.settings(ctx.guild_id)
        before = self.xp.profile(ctx.guild_id, user_id)
        after = max(0, min(XP_MAX, total))
        return ctx.t(
            "levels.forecast",
            member=f"<@{user_id}>",
            old_level=before.level,
            new_level=level_for(settings.curve, after),
            old_xp=group_number(before.total_xp, ctx.locale),
            new_xp=group_number(after, ctx.locale),
        )

    async def slash_add(self, ctx: Context, args: Args) -> None:
        user_id = args.member("membre") or ""
        amount = args.integer("quantite") or 0
        if amount == 0:
            raise InvalidArgument("levels.amount_zero")
        await self.target_member(ctx.guild_id, user_id)
        before = self.xp.profile(ctx.guild_id, user_id).total_xp
        body = self.forecast(ctx, user_id, before + amount)
        await ctx.show(self.admin_panel(ctx, "add", (user_id, amount), ctx.t("levels.add_title", amount=group_number(amount, ctx.locale)), body))

    async def slash_set(self, ctx: Context, args: Args) -> None:
        user_id = args.member("membre") or ""
        xp = args.integer("xp")
        level = args.integer("niveau")
        if (xp is None) == (level is None):
            raise InvalidArgument("levels.set_choose")
        await self.target_member(ctx.guild_id, user_id)
        total = xp if xp is not None else total_for(self.xp.settings(ctx.guild_id).curve, level or 0)
        if not 0 <= total <= XP_MAX:
            raise InvalidArgument("levels.xp_range", maximum=group_number(XP_MAX, ctx.locale))
        await ctx.show(self.admin_panel(ctx, "set", (user_id, total), ctx.t("levels.set_title"), self.forecast(ctx, user_id, total)))

    async def slash_reset(self, ctx: Context, args: Args) -> None:
        user_id = args.member("membre")
        if user_id is None:
            body = ctx.t("levels.wipe_body", count=self.xp.leaderboard(ctx.guild_id, "xp", "total", 0, 0)[1])
            await ctx.show(self.admin_panel(ctx, "wipe", (), ctx.t("levels.wipe_title"), body, tone="error"))
            return
        await ctx.show(self.admin_panel(ctx, "reset", (user_id,), ctx.t("levels.reset_title"), self.forecast(ctx, user_id, 0), tone="error"))

    async def slash_transfer(self, ctx: Context, args: Args) -> None:
        source = args.member("source") or ""
        target = args.member("cible") or ""
        if source == target:
            raise InvalidArgument("levels.transfer_same")
        await self.target_member(ctx.guild_id, target)
        moved = self.xp.profile(ctx.guild_id, source).total_xp
        if moved == 0:
            raise InvalidArgument("levels.transfer_empty", member=f"<@{source}>")
        after = self.xp.profile(ctx.guild_id, target).total_xp + moved
        body = lines(ctx.t("levels.transfer_body", source=f"<@{source}>", target=f"<@{target}>", xp=group_number(moved, ctx.locale)), self.forecast(ctx, target, after))
        await ctx.show(self.admin_panel(ctx, "move", (source, target), ctx.t("levels.transfer_title"), body, tone="error"))

    async def route_admin(self, ctx: Context, parts: list[str], action: str) -> None:
        await self._require(ctx)
        guild_id = ctx.guild_id
        now = self.clock()
        if action == "add" and len(parts) >= 2:
            change = self.xp.grant(guild_id, parts[0], int(parts[1]), now=now, period=False)
            await self.service.settle(change, announce=False)
            note = self.change_text(ctx, change)
        elif action == "set" and len(parts) >= 2:
            change = self.xp.set_total(guild_id, parts[0], int(parts[1]), now=now)
            await self.service.settle(change, announce=False)
            note = self.change_text(ctx, change)
        elif action == "reset" and parts:
            change = self.xp.reset_member(guild_id, parts[0])
            await self.service.settle(change, announce=False)
            note = self.change_text(ctx, change)
        elif action == "wipe":
            removed = self.xp.reset_guild(guild_id)
            note = ctx.t("levels.wiped", count=removed)
        elif action == "move" and len(parts) >= 2:
            emptied, filled = self.xp.transfer(guild_id, parts[0], parts[1], now=now)
            await self.service.settle(emptied, announce=False)
            await self.service.settle(filled, announce=False)
            note = lines(self.change_text(ctx, emptied), self.change_text(ctx, filled))
        else:
            raise InvalidArgument("levels.expired")
        await ctx.replace(Panel([notice("success", ctx.t("levels.done_title"), note)]))

    def change_text(self, ctx: Context, change: Change) -> str:
        return ctx.t(
            "levels.changed",
            member=f"<@{change.user_id}>",
            old_level=change.old_level,
            new_level=change.new_level,
            old_xp=group_number(change.old_total, ctx.locale),
            new_xp=group_number(change.new_total, ctx.locale),
        )

    async def route_cancel(self, ctx: Context, parts: list[str]) -> None:
        await ctx.replace(Panel([notice("neutral", ctx.t("levels.cancelled"))]))

    def describe_curve(self, ctx: Context, curve: Curve) -> str:
        if curve.formula == "exponential":
            return ctx.t("levels.formula_exponential", base=group_number(curve.base, ctx.locale), factor=decimal(curve.factor_pct))
        return ctx.t("levels.formula_linear", base=group_number(curve.base, ctx.locale))

    def curve_lines(self, ctx: Context, curve: Curve, other: Curve | None = None) -> str:
        rows: list[str] = []
        for level, total, _step in curve_table(curve, CURVE_LEVELS):
            if other is None:
                rows.append(ctx.t("levels.curve_row", level=level, xp=group_number(total, ctx.locale)))
                continue
            compared = curve_table(other, (level,))
            after = group_number(compared[0][1], ctx.locale) if compared else "-"
            rows.append(ctx.t("levels.curve_compare", level=level, before=group_number(total, ctx.locale), after=after))
        return "\n".join(rows)

    def curve_confirm(self, ctx: Context, new: Curve) -> Panel:
        old = self.xp.settings(ctx.guild_id).curve
        totals = self.xp.totals(ctx.guild_id)
        moved = sum(1 for total in totals.values() if level_for(old, total) != level_for(new, total))
        fields = [
            Field(ctx.t("levels.curve_before"), self.describe_curve(ctx, old), True),
            Field(ctx.t("levels.curve_after"), self.describe_curve(ctx, new), True),
            Field(ctx.t("levels.curve_table"), self.curve_lines(ctx, old, new)),
        ]
        return confirm(
            ctx.t,
            ctx.t("levels.curve_title"),
            ctx.t("levels.curve_consequence", count=moved),
            confirm_id=ctx.pid("xpg", "curve", new.formula, new.base, new.factor_pct),
            cancel_id=ctx.pid("xpg", "home"),
            confirm_label=ctx.t("levels.curve_apply"),
            tone="warning",
            fields=fields,
        )

    def voice_warning(self, ctx: Context) -> str | None:
        if self.host.intents() & Intents.GUILD_VOICE_STATES:
            return None
        return WARN_MARK + " " + ctx.t("levels.no_voice_intent")

    async def levels_panel(self, ctx: Context, note: str | None = None) -> Panel:
        settings = self.xp.settings(ctx.guild_id)
        gain = ctx.t("levels.gain_value", minimum=settings.gain_min, maximum=settings.gain_max, seconds=settings.cooldown_secs)
        voice = ctx.t("levels.voice_value", xp=settings.voice_xp) if settings.voice_enabled else self._state(ctx, False)
        fields = [
            Field(ctx.t("levels.field_state"), self._state(ctx, settings.enabled), True),
            Field(ctx.t("levels.field_formula"), self.describe_curve(ctx, settings.curve), True),
            Field(ctx.t("levels.field_gain"), gain, True),
            Field(ctx.t("levels.field_voice"), voice, True),
            Field(ctx.t("levels.field_antifarm"), self._state(ctx, settings.antifarm), True),
            Field(ctx.t("levels.field_curve"), self.curve_lines(ctx, settings.curve)),
        ]
        description = lines(ctx.t("levels.section_intro"), self.voice_warning(ctx))
        embed = card(ctx.t("config.sections.niveaux"), color=category_color("levels"), description=description, fields=fields)
        toggles = buttons(
            button("danger" if settings.enabled else "success", ctx.pid("xpg", "toggle"), ctx.t("levels.disable" if settings.enabled else "levels.enable")),
            button("secondary", ctx.pid("xpg", "formform"), ctx.t("levels.button_formula")),
            button("secondary", ctx.pid("xpg", "gainform"), ctx.t("levels.button_gains")),
            button("secondary", ctx.pid("xpg", "voice"), ctx.t("levels.voice_off" if settings.voice_enabled else "levels.voice_on")),
            button("secondary", ctx.pid("xpg", "farm"), ctx.t("levels.farm_off" if settings.antifarm else "levels.farm_on")),
        )
        return self._with_note(ctx, note, Panel([embed]).with_rows(toggles, buttons(self._back(ctx))))

    def levels_summary(self, ctx: Context) -> str:
        settings = self.xp.settings(ctx.guild_id)
        if not settings.enabled:
            return ctx.t("config.disabled")
        return f"{ctx.t('config.enabled')} · {self.describe_curve(ctx, settings.curve)}"

    async def route_levels_home(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        await ctx.replace(await self.levels_panel(ctx))

    async def route_toggle(self, ctx: Context, parts: list[str], column: str) -> None:
        await self._require(ctx)
        settings = self.xp.settings(ctx.guild_id)
        current = {"enabled": settings.enabled, "voice_enabled": settings.voice_enabled, "antifarm": settings.antifarm}[column]
        self.xp.update(ctx.guild_id, **{column: not current})
        await ctx.replace(await self.levels_panel(ctx, ctx.t(f"levels.toggled_{column}_{'off' if current else 'on'}")))

    async def route_formula_form(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        settings = self.xp.settings(ctx.guild_id)
        slug = next(name for name, value in FORMULA_SLUGS.items() if value == settings.formula)
        fields = (
            text_field("formule", ctx.t("levels.formula_label"), placeholder="lineaire / exponentielle", max_length=20, value=slug),
            text_field("base", ctx.t("levels.base_label"), max_length=6, value=str(settings.base)),
            text_field("facteur", ctx.t("levels.factor_label"), max_length=6, value=decimal(settings.factor_pct), required=False),
        )
        await ctx.modal(modal(ctx.pid("xpg", "formsave"), ctx.t("levels.formula_title"), *fields))

    def read_curve(self, formula: str, base: str, factor: str) -> Curve:
        chosen = FORMULA_SLUGS.get(formula.strip().lower(), formula.strip().lower())
        if not base.strip().isdigit():
            raise InvalidArgument("levels.base_range", minimum=10, maximum=100_000)
        factor_pct = parse_factor(factor) if factor.strip() else 110
        return check_curve(chosen, int(base.strip()), factor_pct)

    async def route_formula_save(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        new = self.read_curve(self._field(ctx, "formule"), self._field(ctx, "base"), self._field(ctx, "facteur"))
        if new == self.xp.settings(ctx.guild_id).curve:
            await ctx.replace(await self.levels_panel(ctx, ctx.t("levels.curve_same")))
            return
        await ctx.replace(self.curve_confirm(ctx, new))

    async def route_curve(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        if len(parts) < 3 or not parts[1].isdigit() or not parts[2].isdigit():
            raise InvalidArgument("levels.expired")
        new = check_curve(parts[0], int(parts[1]), int(parts[2]))
        changed = self.xp.apply_curve(ctx.guild_id, new)
        await ctx.replace(await self.levels_panel(ctx, ctx.t("levels.curve_applied", count=changed)))

    async def route_gain_form(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        settings = self.xp.settings(ctx.guild_id)
        fields = (
            text_field("minimum", ctx.t("levels.gain_min_label"), max_length=4, value=str(settings.gain_min)),
            text_field("maximum", ctx.t("levels.gain_max_label"), max_length=4, value=str(settings.gain_max)),
            text_field("delai", ctx.t("levels.cooldown_label"), max_length=4, value=str(settings.cooldown_secs)),
            text_field("vocal", ctx.t("levels.voice_xp_label"), max_length=4, value=str(settings.voice_xp)),
        )
        await ctx.modal(modal(ctx.pid("xpg", "gainsave"), ctx.t("levels.gains_title"), *fields))

    def check_gains(self, minimum: int, maximum: int, cooldown: int, voice: int) -> dict[str, object]:
        if not 1 <= minimum <= GAIN_MAX or not 1 <= maximum <= GAIN_MAX or not 1 <= voice <= GAIN_MAX:
            raise InvalidArgument("levels.gain_range", maximum=GAIN_MAX)
        if minimum > maximum:
            raise InvalidArgument("levels.gain_order")
        if not COOLDOWN_MIN <= cooldown <= COOLDOWN_MAX:
            raise InvalidArgument("levels.cooldown_range", minimum=COOLDOWN_MIN, maximum=COOLDOWN_MAX)
        return {"gain_min": minimum, "gain_max": maximum, "cooldown_secs": cooldown, "voice_xp": voice}

    async def route_gain_save(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        raw = [self._field(ctx, name).strip() for name in ("minimum", "maximum", "delai", "vocal")]
        if not all(value.isdigit() for value in raw):
            raise InvalidArgument("levels.gain_range", maximum=GAIN_MAX)
        values = self.check_gains(*(int(value) for value in raw))
        self.xp.update(ctx.guild_id, **values)
        await ctx.replace(await self.levels_panel(ctx, ctx.t("levels.gains_saved")))

    async def slash_general(self, ctx: Context, args: Args) -> None:
        settings = self.xp.settings(ctx.guild_id)
        updates: dict[str, object] = {}
        enabled = args.boolean("actif")
        if enabled is not None:
            updates["enabled"] = enabled
        farm = args.boolean("anti_farm")
        if farm is not None:
            updates["antifarm"] = farm
        cooldown = args.duration("delai")
        if any(args.has(name) for name in ("gain_min", "gain_max", "delai")):
            updates.update(self.check_gains(args.integer("gain_min") or settings.gain_min, args.integer("gain_max") or settings.gain_max, cooldown if cooldown is not None else settings.cooldown_secs, settings.voice_xp))
        new: Curve | None = None
        if any(args.has(name) for name in ("formule", "base", "facteur")):
            formula = FORMULA_SLUGS.get(args.text("formule") or "", settings.formula)
            factor = args.text("facteur")
            new = check_curve(formula, args.integer("base") or settings.base, settings.factor_pct if factor is None else parse_factor(factor))
        if updates:
            self.xp.update(ctx.guild_id, **updates)
        if new is not None and new != settings.curve:
            await ctx.show(self.curve_confirm(ctx, new))
            return
        await ctx.show(await self.levels_panel(ctx, ctx.t("levels.general_saved") if updates else None))

    async def slash_voice(self, ctx: Context, args: Args) -> None:
        settings = self.xp.settings(ctx.guild_id)
        updates: dict[str, object] = {}
        enabled = args.boolean("actif")
        if enabled is not None:
            updates["voice_enabled"] = enabled
        xp = args.integer("xp")
        if xp is not None:
            updates.update(self.check_gains(settings.gain_min, settings.gain_max, settings.cooldown_secs, xp))
        if updates:
            self.xp.update(ctx.guild_id, **updates)
        await ctx.show(await self.levels_panel(ctx, ctx.t("levels.voice_saved") if updates else None))

    async def resolve_entries(self, ctx: Context, entries: Sequence[MultiplierEntry], booster_role: str | None) -> list[Multiplier]:
        roles = {role["id"] for role in await self.guilds.roles(ctx.guild_id) if role["id"] != ctx.guild_id}
        channels = {channel.channel_id for channel in await self.guilds.channels(ctx.guild_id)}
        resolved: list[Multiplier] = []
        for entry in entries:
            kind = entry.kind
            if kind == "any":
                kind = "role" if entry.target_id in roles else "channel" if entry.target_id in channels else "any"
            if kind == "role" and entry.target_id not in roles or kind == "channel" and entry.target_id not in channels or kind == "any":
                raise InvalidArgument("levels.multiplier_unknown", target=entry.target_id)
            if kind == "booster" and booster_role is None:
                raise InvalidArgument("levels.booster_missing")
            resolved.append(Multiplier(kind, entry.target_id, entry.percent))
        return resolved

    def save_multipliers(self, guild_id: str, entries: Sequence[Multiplier]) -> int:
        try:
            return self.xp.set_multipliers(guild_id, entries, MULTIPLIERS_MAX * 2)
        except OverflowError as error:
            raise InvalidArgument("levels.multiplier_count", maximum=MULTIPLIERS_MAX * 2) from error

    def remove_targets(self, guild_id: str, text: str) -> int:
        removed = 0
        for match in TARGET.finditer(text):
            role, channel, booster, raw = match.groups()
            if booster:
                removed += self.xp.remove_multiplier(guild_id, "booster", "booster")
            elif role:
                removed += self.xp.remove_multiplier(guild_id, "role", role)
            elif channel:
                removed += self.xp.remove_multiplier(guild_id, "channel", channel)
            elif raw:
                removed += self.xp.remove_multiplier(guild_id, "role", raw) + self.xp.remove_multiplier(guild_id, "channel", raw)
        return removed

    async def check_booster_role(self, ctx: Context, role_id: str) -> None:
        roles = await self.guilds.roles(ctx.guild_id)
        if role_id == ctx.guild_id or not any(role["id"] == role_id for role in roles):
            raise InvalidArgument("config.role_invalid")

    async def slash_multipliers(self, ctx: Context, args: Args) -> None:
        notes: list[str] = []
        booster = args.role("booster")
        if booster is not None:
            await self.check_booster_role(ctx, booster)
            self.xp.update(ctx.guild_id, booster_role_id=booster)
            notes.append(ctx.t("levels.booster_set", role=f"<@&{booster}>"))
        if args.boolean("vider"):
            notes.append(ctx.t("levels.multipliers_cleared", count=self.xp.clear_multipliers(ctx.guild_id)))
        removing = args.text("retirer")
        if removing:
            notes.append(ctx.t("levels.multipliers_removed", count=self.remove_targets(ctx.guild_id, removing)))
        values = args.text("valeurs")
        if values:
            entries = await self.resolve_entries(ctx, parse_multipliers(values), self.xp.settings(ctx.guild_id).booster_role_id)
            self.save_multipliers(ctx.guild_id, entries)
            notes.append(ctx.t("levels.multipliers_saved", count=len(entries)))
        await ctx.show(await self.multipliers_panel(ctx, " ".join(notes) or None))

    async def slash_exclusions(self, ctx: Context, args: Args) -> None:
        action = args.text("action") or "voir"
        channel = args.channel("salon")
        role = args.role("role")
        if action != "voir" and channel is None and role is None:
            raise InvalidArgument("levels.exclusion_target")
        current = self.xp.exclusions(ctx.guild_id)
        if channel is not None and action != "voir":
            chosen = set(current.channels) | {channel} if action == "ajouter" else set(current.channels) - {channel}
            if len(chosen) > EXCLUSIONS_MAX:
                raise InvalidArgument("levels.exclusion_count", maximum=EXCLUSIONS_MAX)
            self.xp.set_exclusions(ctx.guild_id, "channel", sorted(chosen))
        if role is not None and action != "voir":
            chosen = set(current.roles) | {role} if action == "ajouter" else set(current.roles) - {role}
            if len(chosen) > EXCLUSIONS_MAX:
                raise InvalidArgument("levels.exclusion_count", maximum=EXCLUSIONS_MAX)
            self.xp.set_exclusions(ctx.guild_id, "role", sorted(chosen))
        await ctx.show(await self.multipliers_panel(ctx, None if action == "voir" else ctx.t("levels.exclusions_saved")))

    def multiplier_label(self, ctx: Context, entry: Multiplier, names: dict[str, str]) -> str:
        if entry.kind == "booster":
            return ctx.t("levels.booster_label", value=decimal(entry.percent))
        prefix = "@" if entry.kind == "role" else "#"
        return f"{prefix}{names.get(entry.target_id, entry.target_id)} ×{decimal(entry.percent)}"

    async def multipliers_panel(self, ctx: Context, note: str | None = None) -> Panel:
        settings = self.xp.settings(ctx.guild_id)
        entries = self.xp.multipliers(ctx.guild_id)
        exclusions = self.xp.exclusions(ctx.guild_id)
        none = ctx.t("config.none")
        role_lines = [f"<@&{entry.target_id}> ×{decimal(entry.percent)}" for entry in entries if entry.kind == "role"]
        channel_lines = [f"<#{entry.target_id}> ×{decimal(entry.percent)}" for entry in entries if entry.kind == "channel"]
        booster = next((entry for entry in entries if entry.kind == "booster"), None)
        booster_text = none if settings.booster_role_id is None else f"<@&{settings.booster_role_id}>" + ("" if booster is None else f" ×{decimal(booster.percent)}")
        fields = [
            Field(ctx.t("levels.field_role_multipliers"), "\n".join(role_lines) or none, True),
            Field(ctx.t("levels.field_channel_multipliers"), "\n".join(channel_lines) or none, True),
            Field(ctx.t("levels.field_booster"), booster_text, True),
            Field(ctx.t("levels.field_excluded_channels"), " ".join(f"<#{entry}>" for entry in sorted(exclusions.channels)) or none, True),
            Field(ctx.t("levels.field_excluded_roles"), " ".join(f"<@&{entry}>" for entry in sorted(exclusions.roles)) or none, True),
        ]
        embed = card(ctx.t("config.sections.multiplicateurs"), color=category_color("levels"), description=ctx.t("levels.multipliers_intro"), fields=fields)
        actions = buttons(
            button("primary", ctx.pid("xpm", "form"), ctx.t("levels.multipliers_add")),
            button("danger", ctx.pid("xpm", "clear"), ctx.t("levels.multipliers_clear"), disabled=not entries),
            self._back(ctx),
        )
        rows: list[ActionRowBuilder | None] = [actions]
        if entries:
            roles = {role["id"]: role["name"] for role in await self.guilds.roles(ctx.guild_id)}
            names = {**roles, **{channel.channel_id: channel.name for channel in await self.guilds.channels(ctx.guild_id)}}
            choices = [Choice(clip(self.multiplier_label(ctx, entry, names), 100), f"{entry.kind}:{entry.target_id}") for entry in entries[:25]]
            rows.append(menu(ctx.pid("xpm", "remove"), ctx.t("levels.multipliers_remove"), choices))
        rows.append(channel_menu(ctx.pid("xpm", "exch"), ctx.t("levels.pick_excluded_channels"), kinds=EXCLUDE_KINDS, current=sorted(exclusions.channels), min_values=0, max_values=EXCLUSIONS_MAX))
        rows.append(role_menu(ctx.pid("xpm", "exrole"), ctx.t("levels.pick_excluded_roles"), current=sorted(exclusions.roles), min_values=0, max_values=EXCLUSIONS_MAX))
        rows.append(role_menu(ctx.pid("xpm", "booster"), ctx.t("levels.pick_booster"), current=[] if settings.booster_role_id is None else [settings.booster_role_id], min_values=0, max_values=1))
        return self._with_note(ctx, note, Panel([embed]).with_rows(*rows))

    def multipliers_summary(self, ctx: Context) -> str:
        exclusions = self.xp.exclusions(ctx.guild_id)
        return ctx.t("levels.multipliers_summary", multipliers=len(self.xp.multipliers(ctx.guild_id)), exclusions=len(exclusions.roles) + len(exclusions.channels))

    async def route_multipliers_home(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        await ctx.replace(await self.multipliers_panel(ctx))

    async def route_multipliers_form(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        field = text_field("valeurs", ctx.t("levels.multipliers_label"), placeholder=ctx.t("levels.multipliers_placeholder"), max_length=TEXT_MAX, paragraph=True)
        await ctx.modal(modal(ctx.pid("xpm", "save"), ctx.t("levels.multipliers_title"), field))

    async def route_multipliers_save(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        entries = await self.resolve_entries(ctx, parse_multipliers(self._field(ctx, "valeurs")), self.xp.settings(ctx.guild_id).booster_role_id)
        self.save_multipliers(ctx.guild_id, entries)
        await ctx.replace(await self.multipliers_panel(ctx, ctx.t("levels.multipliers_saved", count=len(entries))))

    async def route_multipliers_clear(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        removed = self.xp.clear_multipliers(ctx.guild_id)
        await ctx.replace(await self.multipliers_panel(ctx, ctx.t("levels.multipliers_cleared", count=removed)))

    async def route_multipliers_remove(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        removed = 0
        for value in self._picked(ctx):
            kind, _, target = value.partition(":")
            removed += self.xp.remove_multiplier(ctx.guild_id, kind, target)
        await ctx.replace(await self.multipliers_panel(ctx, ctx.t("levels.multipliers_removed", count=removed)))

    async def route_exclusions(self, ctx: Context, parts: list[str], kind: str) -> None:
        await self._require(ctx)
        picked = self._picked(ctx)[:EXCLUSIONS_MAX]
        self.xp.set_exclusions(ctx.guild_id, kind, picked)
        await ctx.replace(await self.multipliers_panel(ctx, ctx.t("levels.exclusions_saved")))

    async def route_booster(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        picked = self._picked(ctx)
        if picked:
            await self.check_booster_role(ctx, picked[0])
        self.xp.update(ctx.guild_id, booster_role_id=picked[0] if picked else None)
        note = ctx.t("levels.booster_set", role=f"<@&{picked[0]}>") if picked else ctx.t("levels.booster_cleared")
        await ctx.replace(await self.multipliers_panel(ctx, note))

    async def check_reward(self, ctx: Context, level: int, role_id: str) -> None:
        if not 1 <= level <= LEVEL_MAX:
            raise InvalidArgument("levels.reward_level", maximum=LEVEL_MAX)
        await ctx.require_bot(GRANT_ROLES)
        await assignable_role(self.access, ctx.guild_id, role_id)
        rewards = self.xp.rewards(ctx.guild_id)
        if len(rewards) >= REWARDS_MAX and not any(reward.level == level or reward.role_id == role_id for reward in rewards):
            raise InvalidArgument("levels.reward_count", maximum=REWARDS_MAX)

    async def rewards_panel(self, ctx: Context, note: str | None = None) -> Panel:
        settings = self.xp.settings(ctx.guild_id)
        rewards = self.xp.rewards(ctx.guild_id)
        blocked = {entry.role_id: entry for entry in await self.service.blocked_rewards(ctx.guild_id, rewards)}
        described: list[str] = []
        for reward in rewards:
            line = ctx.t("levels.reward_line", level=reward.level, role=f"<@&{reward.role_id}>")
            problem = blocked.get(reward.role_id)
            if problem is not None:
                line += f"\n{WARN_MARK} {ctx.t(problem.key, **problem.values)}"
            described.append(line)
        status: list[str | None] = [ctx.t("levels.rewards_intro")]
        if settings.rewards_dirty:
            status.append(ctx.t("levels.rewards_syncing"))
        if await self.access.bot_missing(ctx.guild_id, GRANT_ROLES):
            status.append(f"{WARN_MARK} {ctx.t('security.bot_lacks', permissions=ctx.t('permissions.MANAGE_GUILD'))}")
        fields = [
            Field(ctx.t("levels.field_reward_mode"), ctx.t(f"levels.reward_modes.{settings.reward_mode}"), True),
            Field(ctx.t("levels.field_rewards"), "\n".join(described) or ctx.t("levels.rewards_empty")),
        ]
        embed = card(ctx.t("config.sections.recompenses"), color=category_color("levels"), description=lines(*status), fields=fields)
        rows: list[ActionRowBuilder | None] = [role_menu(ctx.pid("xpr", "pick"), ctx.t("levels.reward_pick"))]
        if rewards:
            choices = [Choice(ctx.t("levels.reward_choice", level=reward.level), str(reward.level), description=clip(reward.role_id, 100)) for reward in rewards]
            rows.append(menu(ctx.pid("xpr", "remove"), ctx.t("levels.reward_remove"), choices))
        other = "replace" if settings.reward_mode == "stack" else "stack"
        rows.append(
            buttons(
                button("secondary", ctx.pid("xpr", "mode"), ctx.t("levels.reward_mode_button", mode=ctx.t(f"levels.reward_modes.{other}"))),
                button("secondary", ctx.pid("xpr", "sync"), ctx.t("levels.reward_sync"), disabled=not rewards),
                self._back(ctx),
            )
        )
        return self._with_note(ctx, note, Panel([embed]).with_rows(*rows))

    def rewards_summary(self, ctx: Context) -> str:
        settings = self.xp.settings(ctx.guild_id)
        return ctx.t("levels.rewards_summary", count=len(self.xp.rewards(ctx.guild_id)), mode=ctx.t(f"levels.reward_modes.{settings.reward_mode}"))

    async def route_rewards_home(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        await ctx.replace(await self.rewards_panel(ctx))

    async def route_reward_pick(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        picked = self._picked(ctx)
        if not picked:
            raise InvalidArgument("config.role_invalid")
        field = text_field("niveau", ctx.t("levels.reward_level_label"), placeholder="5", max_length=4)
        await ctx.modal(modal(ctx.pid("xpr", "levelsave", picked[0]), ctx.t("levels.reward_title"), field))

    async def route_reward_save(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        raw = self._field(ctx, "niveau").strip()
        if not parts or not raw.isdigit():
            raise InvalidArgument("levels.reward_level", maximum=LEVEL_MAX)
        level = int(raw)
        await self.check_reward(ctx, level, parts[0])
        self.xp.set_reward(ctx.guild_id, level, parts[0])
        await ctx.replace(await self.rewards_panel(ctx, ctx.t("levels.reward_saved", level=level, role=f"<@&{parts[0]}>")))

    async def route_reward_remove(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        removed = sum(1 for value in self._picked(ctx) if value.isdigit() and self.xp.remove_reward(ctx.guild_id, int(value)))
        await ctx.replace(await self.rewards_panel(ctx, ctx.t("levels.rewards_removed", count=removed)))

    async def route_reward_mode(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        settings = self.xp.settings(ctx.guild_id)
        mode = "replace" if settings.reward_mode == "stack" else "stack"
        self.xp.update(ctx.guild_id, reward_mode=mode, rewards_dirty=True)
        await ctx.replace(await self.rewards_panel(ctx, ctx.t("levels.reward_mode_set", mode=ctx.t(f"levels.reward_modes.{mode}"))))

    async def run_sync(self, ctx: Context) -> SyncReport:
        await ctx.require_bot(GRANT_ROLES)
        self.xp.update(ctx.guild_id, rewards_dirty=True)
        return await self.service.resync_guild(ctx.guild_id, REWARD_BUDGET)

    async def route_reward_sync(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        report = await self.run_sync(ctx)
        await ctx.replace(await self.rewards_panel(ctx, self.sync_note(ctx, report)))

    def sync_note(self, ctx: Context, report: SyncReport) -> str:
        key = "levels.sync_done" if report.finished else "levels.sync_partial"
        return ctx.t(key, added=report.added, removed=report.removed, failed=report.failed)

    async def slash_rewards(self, ctx: Context, args: Args) -> None:
        action = args.text("action") or "voir"
        note: str | None = None
        if action == "ajouter":
            level = args.integer("niveau")
            role = args.role("role")
            if level is None or role is None:
                raise InvalidArgument("levels.reward_needs")
            await self.check_reward(ctx, level, role)
            self.xp.set_reward(ctx.guild_id, level, role)
            note = ctx.t("levels.reward_saved", level=level, role=f"<@&{role}>")
        elif action == "retirer":
            level = args.integer("niveau")
            if level is None:
                raise InvalidArgument("levels.reward_level", maximum=LEVEL_MAX)
            note = ctx.t("levels.rewards_removed", count=int(self.xp.remove_reward(ctx.guild_id, level)))
        elif action == "mode":
            slug = args.text("mode")
            if slug not in REWARD_SLUGS:
                raise InvalidArgument("errors.bad_choice", value=slug or "", choices=", ".join(REWARD_SLUGS))
            self.xp.update(ctx.guild_id, reward_mode=REWARD_SLUGS[slug], rewards_dirty=True)
            note = ctx.t("levels.reward_mode_set", mode=ctx.t(f"levels.reward_modes.{REWARD_SLUGS[slug]}"))
        elif action == "synchroniser":
            note = self.sync_note(ctx, await self.run_sync(ctx))
        await ctx.show(await self.rewards_panel(ctx, note))

    async def check_channel(self, ctx: Context, channel_id: str) -> None:
        channel = next((entry for entry in await self.guilds.channels(ctx.guild_id) if entry.channel_id == channel_id), None)
        if channel is None:
            raise InvalidArgument("config.channel_foreign")
        if channel.kind != "text":
            raise InvalidArgument("config.channel_not_text")
        await ctx.require_bot(BOARD_PERMISSIONS, channel_id)

    def announce_template(self, ctx: Context, settings: XpSettings) -> str:
        return settings.announce_text or ctx.t("levels.announce_default")

    async def announce_panel(self, ctx: Context, note: str | None = None) -> Panel:
        settings = self.xp.settings(ctx.guild_id)
        none = ctx.t("config.none")
        fields = [
            Field(ctx.t("levels.field_announce_mode"), ctx.t(f"levels.announce_modes.{settings.announce_mode}"), True),
            Field(ctx.t("levels.field_announce_channel"), f"<#{settings.announce_channel_id}>" if settings.announce_channel_id else none, True),
            Field(ctx.t("levels.field_announce_style"), ctx.t(f"levels.announce_styles.{settings.announce_style}"), True),
            Field(ctx.t("levels.field_announce_text"), clip(self.announce_template(ctx, settings), 1000)),
            Field(ctx.t("levels.field_board"), f"<#{settings.board_channel_id}>" if settings.board_channel_id else none, True),
        ]
        description = lines(ctx.t("levels.announce_intro"), ctx.t("levels.announce_variables_hint"))
        embed = card(ctx.t("config.sections.annonces"), color=category_color("levels"), description=description, fields=fields)
        modes = menu(
            ctx.pid("xpn", "mode"),
            ctx.t("levels.pick_announce_mode"),
            [Choice(ctx.t(f"levels.announce_modes.{mode}"), mode, default=mode == settings.announce_mode) for mode in ANNOUNCE_SLUGS.values()],
        )
        target = channel_menu(ctx.pid("xpn", "chan"), ctx.t("levels.pick_announce_channel"), current=[] if settings.announce_channel_id is None else [settings.announce_channel_id], min_values=0)
        board = channel_menu(ctx.pid("xpb", "chan"), ctx.t("levels.pick_board_channel"), current=[] if settings.board_channel_id is None else [settings.board_channel_id], min_values=0)
        other = "embed" if settings.announce_style == "text" else "text"
        actions = buttons(
            button("secondary", ctx.pid("xpn", "style"), ctx.t("levels.style_button", style=ctx.t(f"levels.announce_styles.{other}"))),
            button("secondary", ctx.pid("xpn", "textform"), ctx.t("levels.text_button")),
            button("secondary", ctx.pid("xpn", "test"), ctx.t("levels.test_button")),
            button("secondary", ctx.pid("xpb", "now"), ctx.t("levels.board_now"), disabled=settings.board_channel_id is None),
            self._back(ctx),
        )
        return self._with_note(ctx, note, Panel([embed]).with_rows(modes, target, board, actions))

    def announce_summary(self, ctx: Context) -> str:
        settings = self.xp.settings(ctx.guild_id)
        board = f"<#{settings.board_channel_id}>" if settings.board_channel_id else ctx.t("config.none")
        return ctx.t("levels.announce_summary", mode=ctx.t(f"levels.announce_modes.{settings.announce_mode}"), board=board)

    async def route_announce_home(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        await ctx.replace(await self.announce_panel(ctx))

    async def set_announce_mode(self, ctx: Context, mode: str) -> str:
        settings = self.xp.settings(ctx.guild_id)
        if mode == "channel" and settings.announce_channel_id is None:
            raise InvalidArgument("levels.announce_channel_missing")
        self.xp.update(ctx.guild_id, announce_mode=mode)
        return ctx.t("levels.announce_mode_set", mode=ctx.t(f"levels.announce_modes.{mode}"))

    async def route_announce_mode(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        picked = self._picked(ctx)
        mode = picked[0] if picked else "off"
        if mode not in ANNOUNCE_SLUGS.values():
            raise InvalidArgument("errors.bad_choice", value=mode, choices=", ".join(ANNOUNCE_SLUGS.values()))
        await ctx.replace(await self.announce_panel(ctx, await self.set_announce_mode(ctx, mode)))

    async def set_announce_channel(self, ctx: Context, channel_id: str | None) -> str:
        if channel_id is None:
            settings = self.xp.settings(ctx.guild_id)
            self.xp.update(ctx.guild_id, announce_channel_id=None, announce_mode="current" if settings.announce_mode == "channel" else settings.announce_mode)
            return ctx.t("levels.announce_channel_cleared")
        await self.check_channel(ctx, channel_id)
        self.xp.update(ctx.guild_id, announce_channel_id=channel_id)
        return ctx.t("levels.announce_channel_set", channel=f"<#{channel_id}>")

    async def route_announce_channel(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        picked = self._picked(ctx)
        await ctx.replace(await self.announce_panel(ctx, await self.set_announce_channel(ctx, picked[0] if picked else None)))

    async def route_announce_style(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        style = "embed" if self.xp.settings(ctx.guild_id).announce_style == "text" else "text"
        self.xp.update(ctx.guild_id, announce_style=style)
        await ctx.replace(await self.announce_panel(ctx, ctx.t("levels.announce_style_set", style=ctx.t(f"levels.announce_styles.{style}"))))

    async def route_announce_form(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        settings = self.xp.settings(ctx.guild_id)
        field = text_field("texte", ctx.t("levels.announce_label"), placeholder=ctx.t("levels.announce_placeholder"), max_length=ANNOUNCE_MAX, paragraph=True, required=False, value=self.announce_template(ctx, settings))
        await ctx.modal(modal(ctx.pid("xpn", "textsave"), ctx.t("levels.announce_form_title"), field))

    def read_template(self, raw: str) -> str | None:
        cleaned = raw.strip()
        if not cleaned or cleaned.lower() in RESET_WORDS:
            return None
        return check_announcement(cleaned)

    async def route_announce_save(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        value = self.read_template(self._field(ctx, "texte"))
        self.xp.update(ctx.guild_id, announce_text=value)
        await ctx.replace(await self.announce_panel(ctx, ctx.t("levels.announce_saved" if value else "levels.announce_reset")))

    async def route_announce_test(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        settings = self.xp.settings(ctx.guild_id)
        profile = self.xp.profile(ctx.guild_id, ctx.author_id)
        old_level = level_for(settings.curve, profile.total_xp)
        new_level = min(old_level + 1, top_level(settings.curve))
        sample = Change(ctx.guild_id, ctx.author_id, profile.total_xp, max(profile.total_xp, total_for(settings.curve, new_level)), old_level, new_level)
        member = await self.guilds.member(ctx.guild_id, ctx.author_id)
        name = ctx.author_id if member is None else member.name
        server = await self.guilds.guild_name(ctx.guild_id)
        mention = name if settings.announce_mode == "dm" else f"<@{ctx.author_id}>"
        rendered = self.service.announce_text(settings, ctx.locale, sample, mention=mention, name=name, server=server)
        head = notice("info", ctx.t("levels.test_title"), ctx.t("levels.test_note", mode=ctx.t(f"levels.announce_modes.{settings.announce_mode}")))
        embeds: list[EmbedBuilder] = [head]
        if settings.announce_style == "embed" and settings.announce_mode != "dm":
            embeds.append(self.service.announce_embed(settings, ctx.locale, sample, rendered))
            rendered = f"<@{ctx.author_id}>"
        await ctx.answer(rendered, embeds=embeds, ephemeral=True, allowed=AllowedMentions.nobody())

    async def set_board_channel(self, ctx: Context, channel_id: str | None) -> str:
        if channel_id is None:
            self.xp.update(ctx.guild_id, board_channel_id=None, board_message_id=None, board_digest=None)
            return ctx.t("levels.board_cleared")
        self._enabled(ctx.guild_id)
        await self.check_channel(ctx, channel_id)
        self.xp.update(ctx.guild_id, board_channel_id=channel_id, board_message_id=None, board_digest=None, board_edited_at=0)
        await self.refresh_board(ctx.guild_id, force=True)
        return ctx.t("levels.board_set", channel=f"<#{channel_id}>")

    async def route_board_channel(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        picked = self._picked(ctx)
        await ctx.replace(await self.announce_panel(ctx, await self.set_board_channel(ctx, picked[0] if picked else None)))

    async def route_board_now(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        self._enabled(ctx.guild_id)
        changed = await self.refresh_board(ctx.guild_id, force=True)
        await ctx.replace(await self.announce_panel(ctx, ctx.t("levels.board_published" if changed else "levels.board_missing")))

    async def slash_announce(self, ctx: Context, args: Args) -> None:
        notes: list[str] = []
        channel = args.channel("salon")
        if channel is not None:
            notes.append(await self.set_announce_channel(ctx, channel))
        slug = args.text("mode")
        if slug is not None:
            if slug not in ANNOUNCE_SLUGS:
                raise InvalidArgument("errors.bad_choice", value=slug, choices=", ".join(ANNOUNCE_SLUGS))
            notes.append(await self.set_announce_mode(ctx, ANNOUNCE_SLUGS[slug]))
        style = args.text("style")
        if style is not None:
            if style not in STYLE_SLUGS:
                raise InvalidArgument("errors.bad_choice", value=style, choices=", ".join(STYLE_SLUGS))
            self.xp.update(ctx.guild_id, announce_style=STYLE_SLUGS[style])
            notes.append(ctx.t("levels.announce_style_set", style=ctx.t(f"levels.announce_styles.{STYLE_SLUGS[style]}")))
        text = args.text("texte")
        if text is not None:
            value = self.read_template(text)
            self.xp.update(ctx.guild_id, announce_text=value)
            notes.append(ctx.t("levels.announce_saved" if value else "levels.announce_reset"))
        await ctx.show(await self.announce_panel(ctx, " ".join(notes) or None))

    async def slash_board_auto(self, ctx: Context, args: Args) -> None:
        if args.boolean("desactiver"):
            note = await self.set_board_channel(ctx, None)
        else:
            channel = args.channel("salon")
            if channel is None:
                raise InvalidArgument("levels.board_needs_channel")
            note = await self.set_board_channel(ctx, channel)
        await ctx.show(await self.announce_panel(ctx, note))


def setup(host: Host) -> None:
    cog = LevelsCog(host)
    host.levels = cog.service
    registry = host.registry
    guard = (MANAGE_GUILD,)
    member = Param("membre", "member")
    registry.add(Command(("xp", "rang"), cog.slash_rank, (member,), cooldown=10.0))
    registry.add(Command(("xp", "classement"), cog.slash_board, (Param("type", "word", choices=BOARD_KINDS), Param("periode", "word", choices=BOARD_PERIODS)), cooldown=5.0))
    registry.add(
        Command(
            ("xp", "fond"),
            cog.slash_background,
            (Param("couleur", "word", max_length=7), Param("url", "text", max_length=400), Param("reinitialiser", "boolean"), member),
            cooldown=15.0,
        )
    )
    registry.add(Command(("xp", "add"), cog.slash_add, (Param("membre", "member", required=True), Param("quantite", "integer", required=True, min_value=-ADJUST_MAX, max_value=ADJUST_MAX)), permissions=guard))
    registry.add(
        Command(
            ("xp", "set"),
            cog.slash_set,
            (Param("membre", "member", required=True), Param("xp", "integer", min_value=0, max_value=XP_MAX), Param("niveau", "integer", min_value=0, max_value=LEVEL_MAX)),
            permissions=guard,
        )
    )
    registry.add(Command(("xp", "reset"), cog.slash_reset, (member,), permissions=guard, cooldown=10.0))
    registry.add(Command(("xp", "transfer"), cog.slash_transfer, (Param("source", "member", required=True), Param("cible", "member", required=True)), permissions=guard, cooldown=10.0))
    registry.add(
        Command(
            ("xp", "recompenses"),
            cog.slash_rewards,
            (
                Param("action", "word", required=True, choices=("voir", "ajouter", "retirer", "mode", "synchroniser")),
                Param("niveau", "integer", min_value=1, max_value=LEVEL_MAX),
                Param("role", "role"),
                Param("mode", "word", choices=tuple(REWARD_SLUGS)),
            ),
            permissions=guard,
        )
    )
    registry.add(
        Command(
            ("xp", "config", "general"),
            cog.slash_general,
            (
                Param("actif", "boolean"),
                Param("formule", "word", choices=tuple(FORMULA_SLUGS)),
                Param("base", "integer", min_value=10, max_value=100_000),
                Param("facteur", "word", max_length=6),
                Param("gain_min", "integer", min_value=1, max_value=GAIN_MAX),
                Param("gain_max", "integer", min_value=1, max_value=GAIN_MAX),
                Param("delai", "duration"),
                Param("anti_farm", "boolean"),
            ),
            permissions=guard,
        )
    )
    registry.add(Command(("xp", "config", "vocal"), cog.slash_voice, (Param("actif", "boolean"), Param("xp", "integer", min_value=1, max_value=GAIN_MAX)), permissions=guard))
    registry.add(
        Command(
            ("xp", "config", "multiplicateurs"),
            cog.slash_multipliers,
            (Param("valeurs", "text", max_length=TEXT_MAX), Param("retirer", "text", max_length=TEXT_MAX), Param("booster", "role"), Param("vider", "boolean")),
            permissions=guard,
        )
    )
    registry.add(
        Command(
            ("xp", "config", "exclusions"),
            cog.slash_exclusions,
            (Param("action", "word", required=True, choices=("voir", "ajouter", "retirer")), Param("salon", "channel"), Param("role", "role")),
            permissions=guard,
        )
    )
    registry.add(
        Command(
            ("xp", "config", "annonces"),
            cog.slash_announce,
            (Param("mode", "word", choices=tuple(ANNOUNCE_SLUGS)), Param("salon", "channel"), Param("style", "word", choices=tuple(STYLE_SLUGS)), Param("texte", "text", max_length=ANNOUNCE_MAX)),
            permissions=guard,
        )
    )
    registry.add(Command(("xp", "config", "classement-auto"), cog.slash_board_auto, (Param("salon", "channel"), Param("desactiver", "boolean")), permissions=guard))
    registry.message_menu(BACKGROUND_MENU, cog.menu_background)
    registry.route("xpc:view", cog.route_board)
    registry.route("xpc:kind", cog.route_board_kind)
    registry.route("xpc:period", cog.route_board_period)
    registry.route("xpf:apply", cog.route_apply)
    for action in ("add", "set", "reset", "wipe", "move"):
        registry.route(f"xpa:{action}", with_action(cog.route_admin, action))
    registry.route("xpa:cancel", cog.route_cancel)
    registry.route("xpg:home", cog.route_levels_home)
    registry.route("xpg:toggle", with_action(cog.route_toggle, "enabled"))
    registry.route("xpg:voice", with_action(cog.route_toggle, "voice_enabled"))
    registry.route("xpg:farm", with_action(cog.route_toggle, "antifarm"))
    registry.route("xpg:formform", cog.route_formula_form, answer="modal")
    registry.route("xpg:formsave", cog.route_formula_save)
    registry.route("xpg:curve", cog.route_curve)
    registry.route("xpg:gainform", cog.route_gain_form, answer="modal")
    registry.route("xpg:gainsave", cog.route_gain_save)
    registry.route("xpm:home", cog.route_multipliers_home)
    registry.route("xpm:form", cog.route_multipliers_form, answer="modal")
    registry.route("xpm:save", cog.route_multipliers_save)
    registry.route("xpm:clear", cog.route_multipliers_clear)
    registry.route("xpm:remove", cog.route_multipliers_remove)
    registry.route("xpm:exch", with_action(cog.route_exclusions, "channel"))
    registry.route("xpm:exrole", with_action(cog.route_exclusions, "role"))
    registry.route("xpm:booster", cog.route_booster)
    registry.route("xpr:home", cog.route_rewards_home)
    registry.route("xpr:pick", cog.route_reward_pick, answer="modal")
    registry.route("xpr:levelsave", cog.route_reward_save)
    registry.route("xpr:remove", cog.route_reward_remove)
    registry.route("xpr:mode", cog.route_reward_mode)
    registry.route("xpr:sync", cog.route_reward_sync)
    registry.route("xpn:home", cog.route_announce_home)
    registry.route("xpn:mode", cog.route_announce_mode)
    registry.route("xpn:chan", cog.route_announce_channel)
    registry.route("xpn:style", cog.route_announce_style)
    registry.route("xpn:textform", cog.route_announce_form, answer="modal")
    registry.route("xpn:textsave", cog.route_announce_save)
    registry.route("xpn:test", cog.route_announce_test, answer="reply")
    registry.route("xpb:chan", cog.route_board_channel)
    registry.route("xpb:now", cog.route_board_now)
    host.pipeline.add_xp("levels", cog.on_message)
    host.events.on_join("levels", cog.joined)
    host.events.on_leave("levels", cog.left)
    host.events.every("voice xp", VOICE_EVERY, cog.voice_tick)
    host.events.every("auto leaderboard", BOARD_EVERY, cog.board_tick)
    host.events.every("level rewards", REWARDS_EVERY, cog.rewards_tick)
    sections = (
        ("niveaux", LEVELS_EMOJI, cog.levels_panel, cog.levels_summary),
        ("multiplicateurs", MULTIPLIER_EMOJI, cog.multipliers_panel, cog.multipliers_summary),
        ("recompenses", REWARD_EMOJI, cog.rewards_panel, cog.rewards_summary),
        ("annonces", ANNOUNCE_EMOJI, cog.announce_panel, cog.announce_summary),
    )
    for name, emoji, build, summary in sections:
        host.sections.add(ConfigSection(name, emoji, "levels", build, summary))
