from __future__ import annotations

import asyncio
from collections.abc import Awaitable, Callable
from dataclasses import dataclass
from typing import Final

from rcord_bot import ErrorCodes, Permissions, RcordApiError, RcordNetworkError, WebSocketClosed
from rcord_bot.models import CommandChoice, Message
from rcord_bot.builders import ActionRowBuilder, EmbedBuilder

from ..core.audio_sources import STATION_KEYS, STATIONS, Sources, station
from ..core.commands import Args, Command, Context, Param
from ..core.errors import InvalidArgument
from ..core.host import Host
from ..core.mentions import AllowedMentions
from ..core.music import FILTERS, LOOP_MODES, QUEUE_MAX, VOLUME_DEFAULT, VOLUME_MAX, Track, VoteAction, format_position, move_item, needs_encoder, parse_position, progress_bar, remove_item
from ..core.music_store import IDLE_MAX, IDLE_MIN, NAME_MAX, MusicStore, Playlist, SavedTrack
from ..core.parsers import fold
from ..core.player import BotVoice, Player, VoicePort
from ..core.sections import ConfigSection
from ..core.waiting import within
from ..core.ytdlp import PLAYLIST_MAX, QUERY_MAX, SEARCH_MAX, SEARCH_PREFIXES, WebEntry, WebMusic, web_page
from ..ui import Choice, Field, Panel, button, buttons, card, category_color, clip, close_button, confirm, lines, menu, modal, notice, pager, paginate, public_id, role_menu, text_field

NAME = "music"
EMOJI: Final = "🎵"
STAFF_BITS: Final[tuple[int, ...]] = (Permissions.ADMINISTRATOR, Permissions.MANAGE_GUILD, Permissions.MANAGE_CHANNELS, Permissions.MOVE_MEMBERS)
VOICE_BITS: Final = Permissions.VIEW_CHANNEL | Permissions.CONNECT | Permissions.SPEAK
CONTROLLER_BITS: Final = Permissions.VIEW_CHANNEL | Permissions.SEND_MESSAGES
EDIT_GAP: Final = 4.0
REFRESH_GAP: Final = 10.0
FLUSH_EVERY: Final = 1.0
IDLE_EVERY: Final = 15.0
QUEUE_PAGE: Final = 10
SEEK_STEP_MS: Final = 10_000
VOLUME_STEP: Final = 10
CHOICES_MAX: Final = 25
CHOICE_VALUE_MAX: Final = 100
IDLE_PRESETS: Final[tuple[int, ...]] = (60, 120, 180, 300, 600, 900, 1800, 3600)
VOLUME_PRESETS: Final[tuple[int, ...]] = (0, 10, 25, 50, 75, 100, 125, 150, 200)
KIND_EMOJIS: Final[dict[str, str]] = {"station": "📻", "file": "🎵", "url": "🔗", "web": "🎶"}
LOOP_EMOJIS: Final[dict[str, str]] = {"off": "➡️", "track": "🔂", "queue": "🔁"}
SEARCH_SOURCES: Final[tuple[str, ...]] = tuple(SEARCH_PREFIXES)
SEARCHES_MAX: Final = 500
COVERS_MAX: Final = 500
LEAVE_GRACE: Final = 2.0
RETIRE_GRACE: Final = 3.0


@dataclass(frozen=True)
class Found:
    tracks: list[Track]
    listing: str | None = None
    truncated: bool = False
    skipped: int = 0
FILTER_EMOJIS: Final[dict[str, str]] = {"aucun": "🎚️", "bassboost": "🔊", "nightcore": "⚡"}


class MusicCog:
    def __init__(self, host: Host) -> None:
        self.host = host
        self.services = host.services
        self.store = MusicStore(host.services.store)
        self.access = host.services.access
        self.guilds = host.services.access.guilds
        self.outbox = host.services.outbox
        self.clock = host.services.clock
        self.log = host.services.log.getChild("music")
        self.sources = Sources(host.audio)
        self.players: dict[str, Player] = {}
        self.last_edit: dict[str, float] = {}
        self.dirty: set[str] = set()
        self.searches: dict[tuple[str, str], tuple[WebEntry, ...]] = {}
        self.no_cover: set[str] = set()
        self._voice: VoicePort | None = None

    @property
    def voice(self) -> VoicePort:
        if self.host.voice is not None:
            return self.host.voice
        if self._voice is None:
            self._voice = BotVoice(self.host.bot)
        return self._voice

    def guild_t(self, guild_id: str, key: str, **values: object) -> str:
        return self.services.catalog.text(self.services.store.settings(guild_id).locale, key, **values)

    def _picked(self, ctx: Context) -> list[str]:
        return [] if ctx.interaction is None else list(ctx.interaction.values)

    def _field(self, ctx: Context, name: str) -> str:
        return "" if ctx.interaction is None else (ctx.interaction.field(name) or "")

    def player(self, guild_id: str) -> Player | None:
        return self.players.get(guild_id)

    def ensure_player(self, guild_id: str) -> Player:
        found = self.players.get(guild_id)
        if found is None:
            found = Player(guild_id, self.sources, self.voice, volume=self.store.settings(guild_id).volume, on_change=self.mark, logger=self.log, randomness=self.host.randomness)
            self.players[guild_id] = found
        return found

    def mark(self, player: Player) -> None:
        self.dirty.add(player.guild_id)

    async def member_channel(self, guild_id: str, user_id: str) -> str | None:
        for member in await self.guilds.voice_members(guild_id):
            if member.user_id == user_id:
                return member.channel_id
        return None

    async def listeners(self, guild_id: str, channel_id: str) -> set[str]:
        return {member.user_id for member in await self.guilds.voice_members(guild_id) if member.channel_id == channel_id and not member.bot and not member.deaf}

    async def privileged(self, ctx: Context) -> bool:
        if await self.access.has_any(ctx.guild_id, ctx.author_id, STAFF_BITS):
            return True
        dj = self.store.settings(ctx.guild_id).dj_role_id
        if dj is None:
            return False
        member = await self.guilds.member(ctx.guild_id, ctx.author_id)
        return member is not None and dj in member.role_ids

    async def controlled(self, ctx: Context) -> Player:
        player = self.player(ctx.guild_id)
        link = None if player is None else player.link
        if player is None or link is None or link.closed:
            raise InvalidArgument("music.not_connected")
        if await self.member_channel(ctx.guild_id, ctx.author_id) != link.channel_id:
            raise InvalidArgument("music.not_with_bot", channel=f"<#{link.channel_id}>")
        return player

    async def connect(self, ctx: Context, wanted: str | None = None) -> Player:
        member_channel = await self.member_channel(ctx.guild_id, ctx.author_id)
        target = wanted or member_channel
        if target is None:
            raise InvalidArgument("music.join_voice_first")
        player = self.ensure_player(ctx.guild_id)
        link = player.link
        if link is not None and not link.closed:
            if link.channel_id != target:
                raise InvalidArgument("music.not_with_bot", channel=f"<#{link.channel_id}>")
        else:
            await ctx.require_bot(VOICE_BITS, target)
            async with player.lock:
                if player.link is None or player.link.closed:
                    await self.voice.join(ctx.guild_id, target)
        if player.text_channel_id is None:
            player.text_channel_id = ctx.channel_id
        return player

    def _station_title(self, guild_id: str, key: str) -> str:
        return self.guild_t(guild_id, f"music.stations.{key}")

    def label_of(self, ctx: Context, track: Track | SavedTrack) -> str:
        if track.kind == "station":
            found = station(track.ref)
            emoji = found.emoji if found is not None else KIND_EMOJIS["station"]
            return f"{emoji} {ctx.t(f'music.stations.{track.ref}') if found is not None else track.title}"
        author = track.author if isinstance(track, Track) else ""
        suffix = f" · {clip(author, 40)}" if author else ""
        return f"{KIND_EMOJIS.get(track.kind, '🎵')} {track.title}{suffix}"

    def require_web(self) -> WebMusic:
        web = self.sources.web
        if not web.enabled:
            raise InvalidArgument("music.web_missing")
        if not self.sources.encoder:
            raise InvalidArgument("music.web_needs_ffmpeg")
        return web

    def web_track(self, ctx: Context, entry: WebEntry) -> Track:
        checked = self.sources.web.checked(entry)
        return Track("web", checked.url, checked.title, ctx.author_id, checked.duration_ms, checked.live, checked.author, checked.thumbnail)

    async def web_page_tracks(self, ctx: Context, url: str) -> Found:
        listing = await self.require_web().describe(url)
        tracks: list[Track] = []
        skipped = 0
        for entry in listing.entries:
            try:
                tracks.append(self.web_track(ctx, entry))
            except InvalidArgument:
                if len(listing.entries) == 1:
                    raise
                skipped += 1
        if not tracks:
            raise InvalidArgument("music.web_unavailable")
        return Found(tracks, listing.title if len(listing.entries) > 1 else None, listing.truncated, skipped)

    async def resolve(self, ctx: Context, raw: str) -> Found:
        text = raw.strip()
        lowered = text.lower()
        if "://" in lowered and not lowered.startswith("https://"):
            raise InvalidArgument("music.url_https")
        kind, _, rest = text.partition(":")
        if kind == "station" and rest:
            return Found([await self.track(ctx, "station", rest)])
        if kind == "file" and rest:
            return Found([await self.track(ctx, "file", rest)])
        if kind == "playlist" and rest.isdigit():
            found = self.store.playlist_by_id(ctx.guild_id, ctx.author_id, int(rest))
            if found is None:
                raise InvalidArgument("music.unknown_playlist")
            return Found(await self.saved(ctx, list(found.tracks)))
        if kind == "likes":
            return Found(await self.saved(ctx, self.store.likes(ctx.guild_id, ctx.author_id)))
        if lowered.startswith("https://"):
            if web_page(text) is not None:
                return await self.web_page_tracks(ctx, text)
            return Found([await self.track(ctx, "url", text)])
        if self.sources.web.enabled:
            listing = await self.require_web().search(text, 1)
            return Found([self.web_track(ctx, listing.entries[0])])
        wanted = fold(text)
        for entry in STATIONS:
            if wanted in (fold(entry.key), fold(ctx.t(f"music.stations.{entry.key}"))):
                return Found([await self.track(ctx, "station", entry.key)])
        for ref in self.sources.library.entries():
            if wanted and wanted in fold(ref):
                return Found([await self.track(ctx, "file", ref)])
        playlist = self.store.playlist(ctx.guild_id, ctx.author_id, text)
        if playlist is not None:
            return Found(await self.saved(ctx, list(playlist.tracks)))
        raise InvalidArgument("music.not_found", value=clip(text, 80))

    async def track(self, ctx: Context, kind: str, ref: str) -> Track:
        described = await self.sources.describe(kind, ref)
        title = ctx.t(f"music.stations.{ref}") if kind == "station" else described.title
        if kind == "station":
            return Track("station", ref, title, ctx.author_id, None, True)
        if kind == "file":
            return Track("file", ref, title, ctx.author_id, described.duration_ms, False)
        return Track("url", ref, title, ctx.author_id, described.duration_ms, described.live)

    async def saved(self, ctx: Context, saved: list[SavedTrack]) -> list[Track]:
        if not saved:
            raise InvalidArgument("music.empty_selection")
        tracks: list[Track] = []
        for entry in saved[:QUEUE_MAX]:
            if entry.kind == "url":
                tracks.append(Track("url", entry.ref, entry.title, ctx.author_id, None, True))
                continue
            if entry.kind == "web":
                if self.sources.web.enabled and self.sources.encoder and web_page(entry.ref) is not None:
                    tracks.append(Track("web", entry.ref, entry.title, ctx.author_id, None, False))
                continue
            try:
                tracks.append(await self.track(ctx, entry.kind, entry.ref))
            except InvalidArgument:
                continue
        if not tracks:
            raise InvalidArgument("music.empty_selection")
        return tracks

    def can_edit_now(self, guild_id: str) -> bool:
        return self.clock() - self.last_edit.get(guild_id, float("-inf")) >= EDIT_GAP

    def controller(self, guild_id: str, player: Player) -> Panel:
        def t(key: str, **values: object) -> str:
            return self.guild_t(guild_id, key, **values)

        color = category_color("music")
        track = player.current
        fields: list[Field] = []
        volume_text = f"{player.volume} %"
        if needs_encoder(player.volume, "aucun") and not self.sources.encoder:
            volume_text += f" · {t('music.needs_ffmpeg_short')}"
        filter_text = f"{FILTER_EMOJIS[player.filter_name]} {t(f'music.filters.{player.filter_name}')}"
        if player.filter_name != "aucun" and not self.sources.encoder:
            filter_text += f" · {t('music.needs_ffmpeg_short')}"
        cover: str | None = None
        if track is None:
            description = t("music.idle_hint")
        else:
            emoji = KIND_EMOJIS.get(track.kind, "🎵")
            found = station(track.ref) if track.kind == "station" else None
            if found is not None:
                emoji = found.emoji
            position = player.position_ms
            total = format_position(track.duration_ms) if track.duration_ms else t("music.live")
            state = t("music.state_paused") if player.paused else t("music.state_playing")
            if player.loop != "off":
                state = f"{state} · {LOOP_EMOJIS[player.loop]} {t(f'music.loop.{player.loop}')}"
            description = lines(
                f"{emoji} **{clip(track.title, 90)}**",
                t("music.by_author", author=clip(track.author, 80)) if track.author else None,
                f"{progress_bar(position, track.duration_ms)} `{format_position(position)} / {total}`",
                t("music.requested_by", user=f"<@{track.requester_id}>"),
                state,
            )
            if track.thumbnail is not None and track.thumbnail not in self.no_cover:
                cover = track.thumbnail
        link = player.link
        waiting = t("music.queue_count", count=len(player.queue))
        known = sum(entry.duration_ms or 0 for entry in player.queue)
        if known:
            waiting = f"{waiting} · {format_position(known)}"
        fields.append(Field(t("music.field_volume"), volume_text, True))
        fields.append(Field(t("music.field_filter"), filter_text, True))
        fields.append(Field(t("music.field_queue"), waiting, True))
        if link is not None and not link.closed:
            fields.append(Field(t("music.field_channel"), f"<#{link.channel_id}>", True))
        if player.queue:
            upcoming = [f"`{index}.` {clip(entry.title, 60)}" for index, entry in enumerate(player.queue[:3], start=1)]
            fields.append(Field(t("music.field_next"), "\n".join(upcoming)))
        footer = None
        if player.notice is not None:
            key, values = player.notice
            footer = t(key, **values)
            title = values.get("title")
            if isinstance(title, str) and title not in footer:
                footer = t("music.track_skipped", title=title, reason=footer)
        embed = card(f"{EMOJI} {t('music.player_title')}", color=color, description=description, fields=fields, footer=footer)
        if cover is not None:
            embed.set_thumbnail(cover)
        return Panel([embed], self.controller_rows(guild_id, player))

    def controller_rows(self, guild_id: str, player: Player) -> list[ActionRowBuilder]:
        def t(key: str, **values: object) -> str:
            return self.guild_t(guild_id, key, **values)

        current = player.current
        idle = current is None
        current_station = current.ref if current is not None and current.kind == "station" else None
        playback = buttons(
            button("primary", public_id("mu", "pause"), t("music.resume") if player.paused else t("music.pause"), emoji="▶️" if player.paused else "⏸️", disabled=idle),
            button("secondary", public_id("mu", "skip"), t("music.skip"), emoji="⏭️", disabled=idle),
            button("danger", public_id("mu", "stop"), t("music.stop"), emoji="⏹️", disabled=idle),
            button("secondary", public_id("mu", "loop"), t(f"music.loop.{player.loop}"), emoji=LOOP_EMOJIS[player.loop]),
            button("secondary", public_id("mu", "shuffle"), t("music.shuffle"), emoji="🔀", disabled=len(player.queue) < 2),
        )
        seekable = current is not None and current.seekable
        tuning = buttons(
            button("secondary", public_id("mu", "back"), t("music.back10"), emoji="⏪", disabled=not seekable),
            button("secondary", public_id("mu", "fwd"), t("music.fwd10"), emoji="⏩", disabled=not seekable),
            button("secondary", public_id("mu", "voldown"), t("music.vol_down"), emoji="🔉", disabled=player.volume <= 0),
            button("secondary", public_id("mu", "volup"), t("music.vol_up"), emoji="🔊", disabled=player.volume >= VOLUME_MAX),
            button("secondary", public_id("mu", "like"), t("music.like"), emoji="❤️", disabled=idle),
        )
        library = buttons(
            button("success", public_id("mu", "add"), t("music.add_title"), emoji="➕"),
            button("secondary", public_id("mu", "queue"), t("music.queue_button"), emoji="📜"),
            button("secondary", public_id("mu", "leave"), t("music.leave"), emoji="🚪"),
        )
        rows: list[ActionRowBuilder] = [row for row in (playback, tuning, library) if row is not None]
        filters = [Choice(t(f"music.filters.{name}"), name, description=t(f"music.filter_blurb.{name}"), emoji=FILTER_EMOJIS[name], default=name == player.filter_name) for name in FILTERS]
        rows.append(menu(public_id("mu", "filter"), t("music.pick_filter"), filters))
        if current_station is not None:
            rows.append(self.station_menu(t, public_id("mu", "station"), current_station))
        return rows

    def station_menu(self, t: Callable[..., str], custom_id: str, current: str | None) -> ActionRowBuilder:
        stations = [Choice(t(f"music.stations.{entry.key}"), entry.key, description=t(f"music.station_blurb.{entry.key}"), emoji=entry.emoji, default=entry.key == current) for entry in STATIONS]
        return menu(custom_id, t("music.pick_station"), stations)

    async def publish(self, guild_id: str, player: Player, send: Callable[[Panel], Awaitable[Message]]) -> Message:
        try:
            return await send(self.controller(guild_id, player))
        except RcordApiError as error:
            track = player.current
            if error.code != ErrorCodes.MEDIA_URL_REFUSED or track is None or track.thumbnail is None or track.thumbnail in self.no_cover:
                raise
            if len(self.no_cover) >= COVERS_MAX:
                self.no_cover.clear()
            self.no_cover.add(track.thumbnail)
            self.log.info("cover of %s refused by the instance, player shown without it", track.ref)
            return await send(self.controller(guild_id, player))

    def retired(self, guild_id: str, key: str) -> Panel:
        embed = card(f"{EMOJI} {self.guild_t(guild_id, 'music.player_title')}", color=category_color("music"), description=self.guild_t(guild_id, key))
        return Panel([embed], [])

    async def render(self, guild_id: str) -> None:
        player = self.players.get(guild_id)
        self.dirty.discard(guild_id)
        if player is None or player.controller_id is None or player.text_channel_id is None:
            return
        self.last_edit[guild_id] = self.clock()
        channel_id, message_id = player.text_channel_id, player.controller_id
        try:
            await self.publish(guild_id, player, lambda panel: self.outbox.edit(channel_id, message_id, "", embeds=panel.embeds, components=panel.rows, allowed=AllowedMentions.nobody()))
        except RcordApiError as error:
            self.log.info("music controller of %s not edited: %s", guild_id, error)
            if error.status == 404:
                player.controller_id = None

    async def flush(self) -> None:
        now = self.clock()
        for guild_id, player in list(self.players.items()):
            if player.controller_id is None:
                self.dirty.discard(guild_id)
                continue
            last = self.last_edit.get(guild_id, float("-inf"))
            due = guild_id in self.dirty and now - last >= EDIT_GAP
            progress = player.current is not None and not player.paused and now - last >= REFRESH_GAP
            if due or progress:
                await self.render(guild_id)

    async def post_controller(self, ctx: Context, player: Player) -> None:
        await ctx.require_bot(CONTROLLER_BITS, ctx.channel_id)
        previous = (player.text_channel_id, player.controller_id)
        message = await self.publish(ctx.guild_id, player, lambda panel: self.outbox.send(ctx.channel_id, "", embeds=panel.embeds, components=panel.rows, allowed=AllowedMentions.nobody()))
        player.text_channel_id = ctx.channel_id
        player.controller_id = str(message["id"])
        self.last_edit[ctx.guild_id] = self.clock()
        self.dirty.discard(ctx.guild_id)
        await self.retire(ctx.guild_id, previous, "music.moved_player")

    async def retire(self, guild_id: str, previous: tuple[str | None, str | None], key: str) -> None:
        channel_id, message_id = previous
        if channel_id is None or message_id is None:
            return
        panel = self.retired(guild_id, key)
        try:
            await self.outbox.edit(channel_id, message_id, "", embeds=panel.embeds, components=[], allowed=AllowedMentions.nobody())
        except (RcordApiError, RcordNetworkError) as error:
            self.log.info("old music controller of %s not retired: %s", guild_id, error)

    async def answer_click(self, ctx: Context, player: Player) -> None:
        message = None if ctx.interaction is None else ctx.interaction.message
        clicked = None if message is None else str(message.get("id"))
        if clicked is not None and player.controller_id is None:
            player.text_channel_id = ctx.channel_id
            player.controller_id = clicked
        if clicked is not None and clicked != player.controller_id:
            self.dirty.add(ctx.guild_id)
            await ctx.replace(self.retired(ctx.guild_id, "music.moved_player"))
            return
        if clicked is not None and self.can_edit_now(ctx.guild_id):
            self.last_edit[ctx.guild_id] = self.clock()
            self.dirty.discard(ctx.guild_id)
            await self.publish(ctx.guild_id, player, ctx.replace)
            return
        self.dirty.add(ctx.guild_id)
        await ctx.acknowledge()

    async def ensure_controller(self, ctx: Context, player: Player) -> None:
        if player.controller_id is None or player.text_channel_id is None:
            await self.post_controller(ctx, player)

    async def vote(self, ctx: Context, player: Player, action: VoteAction) -> tuple[bool, int, int]:
        link = player.link
        if link is None:
            raise InvalidArgument("music.not_connected")
        listeners = await self.listeners(ctx.guild_id, link.channel_id)
        count, needed = player.votes.cast(player.token, action, ctx.author_id, listeners | {ctx.author_id})
        return count >= needed, count, needed

    def owns(self, ctx: Context, tracks: list[Track]) -> bool:
        return bool(tracks) and all(entry.requester_id == ctx.author_id for entry in tracks)

    async def do_skip(self, ctx: Context, player: Player) -> str:
        current = player.current
        if current is None:
            raise InvalidArgument("music.nothing_playing")
        if await self.privileged(ctx) or current.requester_id == ctx.author_id:
            player.skip()
            return ctx.t("music.skipped", title=current.title)
        passed, count, needed = await self.vote(ctx, player, "skip")
        if passed:
            player.skip()
            return ctx.t("music.skipped_vote", title=current.title, count=count, needed=needed)
        self.dirty.add(ctx.guild_id)
        return ctx.t("music.vote_recorded", action=ctx.t("music.actions.skip"), count=count, needed=needed)

    async def do_stop(self, ctx: Context, player: Player) -> str:
        if player.current is None and not player.queue:
            raise InvalidArgument("music.nothing_playing")
        if await self.privileged(ctx) or self.owns(ctx, player.tracks()):
            player.stop()
            return ctx.t("music.stopped")
        passed, count, needed = await self.vote(ctx, player, "stop")
        if passed:
            player.stop()
            return ctx.t("music.stopped_vote", count=count, needed=needed)
        self.dirty.add(ctx.guild_id)
        return ctx.t("music.vote_recorded", action=ctx.t("music.actions.stop"), count=count, needed=needed)

    async def do_clear(self, ctx: Context, player: Player) -> str:
        if not player.queue:
            raise InvalidArgument("music.queue_empty")
        if await self.privileged(ctx) or self.owns(ctx, player.queue):
            count = player.clear_queue()
            return ctx.t("music.cleared", count=count)
        passed, count, needed = await self.vote(ctx, player, "clearqueue")
        if passed:
            removed = player.clear_queue()
            return ctx.t("music.cleared_vote", count=removed, votes=count, needed=needed)
        self.dirty.add(ctx.guild_id)
        return ctx.t("music.vote_recorded", action=ctx.t("music.actions.clearqueue"), count=count, needed=needed)

    async def do_leave(self, ctx: Context, player: Player) -> None:
        link = player.link
        if link is not None and not await self.privileged(ctx):
            others = await self.listeners(ctx.guild_id, link.channel_id) - {ctx.author_id}
            if others:
                raise InvalidArgument("music.leave_needs_dj")
        await self.disconnect(ctx.guild_id, "music.left")

    async def disconnect(self, guild_id: str, key: str) -> None:
        player = self.players.pop(guild_id, None)
        if player is None:
            return
        await player.shutdown()
        await self.leave(player)
        self.dirty.discard(guild_id)
        await self.retire(guild_id, (player.text_channel_id, player.controller_id), key)

    async def leave(self, player: Player) -> None:
        link = player.link
        if link is None or link.closed:
            return
        try:
            await within(link.disconnect(), LEAVE_GRACE)
        except (RcordApiError, RcordNetworkError, WebSocketClosed, OSError, asyncio.TimeoutError) as error:
            self.log.info("leaving voice in %s failed: %r", player.guild_id, error)

    async def idle_check(self) -> None:
        now = self.clock()
        for guild_id, player in list(self.players.items()):
            link = player.link
            connected = link is not None and not link.closed
            listeners = await self.listeners(guild_id, link.channel_id) if link is not None and connected else set[str]()
            if connected and player.current is not None and not player.paused and listeners:
                player.idle_since = None
                continue
            if player.idle_since is None:
                player.idle_since = now
                continue
            if now - player.idle_since >= self.store.settings(guild_id).idle_secs:
                await self.disconnect(guild_id, "music.left_alone" if connected and not listeners else "music.left_idle")

    def added_text(self, ctx: Context, player: Player, found: Found, was_idle: bool, added: int) -> str:
        first = found.tracks[0]
        if found.listing is not None:
            text = ctx.t("music.queued_playlist", count=added, name=clip(found.listing, 80))
        elif was_idle and added == 1:
            text = ctx.t("music.now_playing", title=self.label_of(ctx, first))
        elif added == 1:
            text = ctx.t("music.queued", title=self.label_of(ctx, first), position=len(player.queue))
        else:
            text = ctx.t("music.queued_many", count=added)
        return lines(
            text,
            ctx.t("music.playlist_truncated", maximum=PLAYLIST_MAX) if found.truncated else None,
            ctx.t("music.playlist_skipped", count=found.skipped) if found.skipped else None,
            ctx.t("music.queue_truncated", maximum=QUEUE_MAX) if added < len(found.tracks) else None,
        )

    async def add_and_report(self, ctx: Context, player: Player, found: Found) -> None:
        was_idle = player.current is None
        added = player.enqueue(found.tracks)
        await self.ensure_controller(ctx, player)
        await ctx.show(Panel([notice("success", self.added_text(ctx, player, found, was_idle, added))]))

    async def slash_play(self, ctx: Context, args: Args) -> None:
        raw = args.text("titre") or ""
        await self.member_voice(ctx)
        found = await self.resolve(ctx, raw)
        player = await self.connect(ctx)
        await self.add_and_report(ctx, player, found)

    async def member_voice(self, ctx: Context) -> str:
        channel = await self.member_channel(ctx.guild_id, ctx.author_id)
        if channel is None:
            raise InvalidArgument("music.join_voice_first")
        return channel

    def search_panel(self, ctx: Context, query: str, entries: tuple[WebEntry, ...]) -> Panel:
        rows: list[str] = []
        choices: list[Choice] = []
        for index, entry in enumerate(entries, start=1):
            length = ctx.t("music.live") if entry.live else (format_position(entry.duration_ms) if entry.duration_ms else "—")
            author = f" · {clip(entry.author, 40)}" if entry.author else ""
            rows.append(f"`{index}.` **{clip(entry.title, 80)}**{author} · `{length}`")
            choices.append(Choice(clip(entry.title, 90), str(index), description=clip(f"{entry.author or '—'} · {length}", 90), emoji=KIND_EMOJIS["web"]))
        embed = card(f"🔎 {ctx.t('music.search_title', query=clip(query, 60))}", color=category_color("music"), description="\n".join(rows), footer=ctx.t("music.search_footer"))
        panel = Panel([embed], [menu(ctx.pid("mu", "pick"), ctx.t("music.pick_result"), choices)])
        return panel.with_rows(buttons(close_button(ctx.t, ctx.pid("panel", "close"))))

    async def slash_search(self, ctx: Context, args: Args) -> None:
        query = args.text("requete") or ""
        source = args.text("source") or SEARCH_SOURCES[0]
        listing = await self.require_web().search(query, SEARCH_MAX, source)
        if len(self.searches) >= SEARCHES_MAX:
            del self.searches[next(iter(self.searches))]
        self.searches.pop((ctx.guild_id, ctx.author_id), None)
        self.searches[(ctx.guild_id, ctx.author_id)] = listing.entries
        await ctx.show(self.search_panel(ctx, query, listing.entries))

    async def route_pick(self, ctx: Context, parts: list[str]) -> None:
        picked = self._picked(ctx)
        entries = self.searches.get((ctx.guild_id, ctx.author_id), ())
        index = int(picked[0]) if picked and picked[0].isdigit() else 0
        if not 1 <= index <= len(entries):
            raise InvalidArgument("music.search_expired")
        await self.member_voice(ctx)
        found = Found([self.web_track(ctx, entries[index - 1])])
        player = await self.connect(ctx)
        was_idle = player.current is None
        added = player.enqueue(found.tracks)
        await self.ensure_controller(ctx, player)
        await ctx.replace(Panel([notice("success", self.added_text(ctx, player, found, was_idle, added))]))

    async def slash_radio(self, ctx: Context, args: Args) -> None:
        wanted = args.text("station")
        if wanted is None:
            embed = card(f"📻 {ctx.t('music.radio_title')}", color=category_color("music"), description=ctx.t("music.radio_intro"))
            panel = Panel([embed], [self.station_menu(ctx.t, ctx.pid("mu", "radiopick"), None)])
            await ctx.show(panel.with_rows(buttons(close_button(ctx.t, ctx.pid("panel", "close")))))
            return
        await ctx.require_bot(CONTROLLER_BITS, ctx.channel_id)
        player = await self.connect(ctx)
        text = await self.switch_station(ctx, player, wanted)
        await self.ensure_controller(ctx, player)
        await ctx.show(Panel([notice("success", text)]))

    async def route_radio_pick(self, ctx: Context, parts: list[str]) -> None:
        picked = self._picked(ctx)
        key = picked[0] if picked else ""
        if key not in STATION_KEYS:
            raise InvalidArgument("music.unknown_station", value=key)
        await ctx.require_bot(CONTROLLER_BITS, ctx.channel_id)
        player = await self.connect(ctx)
        text = await self.switch_station(ctx, player, key)
        await self.ensure_controller(ctx, player)
        await ctx.replace(Panel([notice("success", text)]))

    async def switch_station(self, ctx: Context, player: Player, key: str) -> str:
        if station(key) is None:
            raise InvalidArgument("music.unknown_station", value=key)
        track = await self.track(ctx, "station", key)
        current = player.current
        if current is None or current.requester_id == ctx.author_id or await self.privileged(ctx):
            player.play_now(track)
            return ctx.t("music.now_playing", title=self.label_of(ctx, track))
        player.enqueue([track])
        return ctx.t("music.queued", title=self.label_of(ctx, track), position=len(player.queue))

    async def may_arrange(self, ctx: Context, player: Player) -> None:
        if await self.privileged(ctx) or self.owns(ctx, player.tracks()):
            return
        link = player.link
        others = set[str]() if link is None else await self.listeners(ctx.guild_id, link.channel_id) - {ctx.author_id}
        if others:
            raise InvalidArgument("music.arrange_needs_dj")

    async def slash_loop(self, ctx: Context, args: Args) -> None:
        player = await self.controlled(ctx)
        await self.may_arrange(ctx, player)
        wanted = args.text("mode")
        if wanted is None:
            player.cycle_loop()
        else:
            player.loop = next(mode for mode in LOOP_MODES if mode == wanted)
            self.mark(player)
        await ctx.show(Panel([notice("success", ctx.t("music.loop_set", mode=ctx.t(f"music.loop.{player.loop}")))]))

    async def slash_shuffle(self, ctx: Context, args: Args) -> None:
        player = await self.controlled(ctx)
        await self.may_arrange(ctx, player)
        if len(player.queue) < 2:
            raise InvalidArgument("music.shuffle_needs_two")
        await ctx.show(Panel([notice("success", ctx.t("music.shuffled", count=player.shuffle()))]))

    async def slash_join(self, ctx: Context, args: Args) -> None:
        wanted = args.channel("salon")
        target = wanted or await self.member_channel(ctx.guild_id, ctx.author_id)
        if target is None:
            raise InvalidArgument("music.join_voice_first")
        player = self.ensure_player(ctx.guild_id)
        link = player.link
        if link is not None and not link.closed:
            if link.channel_id == target:
                await ctx.show(Panel([notice("info", ctx.t("music.already_here", channel=f"<#{target}>"))]))
                return
            others = await self.listeners(ctx.guild_id, link.channel_id) - {ctx.author_id}
            if others and not await self.privileged(ctx):
                raise InvalidArgument("music.move_needs_dj", channel=f"<#{link.channel_id}>")
            await ctx.require_bot(VOICE_BITS, target)
            async with player.lock:
                await link.move(target)
            player.notice = ("music.moved", {"channel": f"<#{target}>"})
            self.mark(player)
            await ctx.show(Panel([notice("success", ctx.t("music.moved", channel=f"<#{target}>"))]))
            return
        await ctx.require_bot(VOICE_BITS, target)
        async with player.lock:
            await self.voice.join(ctx.guild_id, target)
        if player.text_channel_id is None:
            player.text_channel_id = ctx.channel_id
        await ctx.show(Panel([notice("success", ctx.t("music.joined", channel=f"<#{target}>"))]))

    async def slash_leave(self, ctx: Context, args: Args) -> None:
        player = await self.controlled(ctx)
        await self.do_leave(ctx, player)
        await ctx.show(Panel([notice("success", ctx.t("music.left"))]))

    async def slash_stop(self, ctx: Context, args: Args) -> None:
        player = await self.controlled(ctx)
        await ctx.show(Panel([notice("success", await self.do_stop(ctx, player))]))

    async def slash_skip(self, ctx: Context, args: Args) -> None:
        player = await self.controlled(ctx)
        await ctx.show(Panel([notice("success", await self.do_skip(ctx, player))]))

    async def slash_clear(self, ctx: Context, args: Args) -> None:
        player = await self.controlled(ctx)
        await ctx.show(Panel([notice("success", await self.do_clear(ctx, player))]))

    async def slash_seek(self, ctx: Context, args: Args) -> None:
        player = await self.controlled(ctx)
        position = parse_position(args.text("position") or "")
        player.seek(position)
        await ctx.show(Panel([notice("success", ctx.t("music.seeked", position=format_position(position)))]))

    async def slash_nowplaying(self, ctx: Context, args: Args) -> None:
        player = self.player(ctx.guild_id)
        if player is None or player.current is None:
            raise InvalidArgument("music.nothing_playing")
        await self.post_controller(ctx, player)
        await ctx.show(Panel([notice("info", ctx.t("music.player_posted"))]))

    def queue_panel(self, ctx: Context, player: Player | None, page_number: int) -> Panel:
        tracks = [] if player is None else player.queue
        page = paginate(len(tracks), page_number, QUEUE_PAGE)
        current = None if player is None else player.current
        rows: list[str] = []
        if current is not None:
            rows.append(ctx.t("music.queue_current", title=self.label_of(ctx, current), user=f"<@{current.requester_id}>"))
        for index, entry in enumerate(tracks[page.offset : page.offset + page.size], start=page.offset + 1):
            duration = f" · `{format_position(entry.duration_ms)}`" if entry.duration_ms else ""
            rows.append(f"`{index}.` {self.label_of(ctx, entry)}{duration} · <@{entry.requester_id}>")
        description = "\n".join(rows) if rows else ctx.t("music.queue_empty")
        embed = card(f"📜 {ctx.t('music.queue_title')}", color=category_color("music"), description=description, footer=ctx.t("music.queue_footer", count=len(tracks), maximum=QUEUE_MAX))
        nav = pager(ctx.t, page, target=lambda number: ctx.pid("mu", "queue", max(1, number)), indicator=ctx.pid("mu", "queuepage"))
        panel = Panel([embed])
        return panel.with_rows(nav, buttons(close_button(ctx.t, ctx.pid("panel", "close"))))

    async def slash_queue(self, ctx: Context, args: Args) -> None:
        await ctx.show(self.queue_panel(ctx, self.player(ctx.guild_id), args.integer("page") or 1))

    async def route_queue_page(self, ctx: Context, parts: list[str]) -> None:
        number = int(parts[0]) if parts and parts[0].isdigit() else 1
        await ctx.replace(self.queue_panel(ctx, self.player(ctx.guild_id), number))

    async def slash_remove(self, ctx: Context, args: Args) -> None:
        player = await self.controlled(ctx)
        index = args.integer("position") or 0
        if not 1 <= index <= len(player.queue):
            raise InvalidArgument("music.bad_index", size=len(player.queue))
        target = player.queue[index - 1]
        if target.requester_id != ctx.author_id and not await self.privileged(ctx):
            raise InvalidArgument("music.not_your_track")
        removed = remove_item(player.queue, index)
        self.mark(player)
        await ctx.show(Panel([notice("success", ctx.t("music.removed", title=removed.title, position=index))]))

    async def slash_move(self, ctx: Context, args: Args) -> None:
        player = await self.controlled(ctx)
        source = args.integer("de") or 0
        target = args.integer("vers") or 0
        if 1 <= source <= len(player.queue) and player.queue[source - 1].requester_id != ctx.author_id and not await self.privileged(ctx):
            raise InvalidArgument("music.not_your_track")
        moved = move_item(player.queue, source, target)
        self.mark(player)
        await ctx.show(Panel([notice("success", ctx.t("music.moved_track", title=moved.title, position=target))]))

    def volume_note(self, ctx: Context, volume: int) -> str | None:
        if self.sources.encoder or not needs_encoder(volume, "aucun"):
            return None
        return ctx.t("music.volume_needs_ffmpeg")

    async def set_volume(self, ctx: Context, volume: int) -> str:
        bounded = max(0, min(VOLUME_MAX, volume))
        self.store.update(ctx.guild_id, volume=bounded)
        player = self.player(ctx.guild_id)
        if player is not None:
            player.set_volume(bounded)
        return lines(ctx.t("music.volume_set", volume=bounded), self.volume_note(ctx, bounded))

    async def slash_volume(self, ctx: Context, args: Args) -> None:
        wanted = args.integer("valeur")
        if wanted is None:
            current = self.store.settings(ctx.guild_id).volume
            await ctx.show(Panel([notice("info", lines(ctx.t("music.volume_current", volume=current), self.volume_note(ctx, current)))]))
            return
        await self.controlled_or_idle(ctx)
        await ctx.show(Panel([notice("success", await self.set_volume(ctx, wanted))]))

    async def controlled_or_idle(self, ctx: Context) -> None:
        player = self.player(ctx.guild_id)
        if player is not None and player.connected:
            await self.controlled(ctx)

    def filter_text(self, ctx: Context, name: str, applied: bool) -> str:
        text = ctx.t("music.filter_set", filter=ctx.t(f"music.filters.{name}"))
        if name != "aucun" and not self.sources.encoder:
            return lines(text, ctx.t("music.filter_needs_ffmpeg"))
        if applied:
            return lines(text, ctx.t("music.filter_applied"))
        return text

    async def slash_filter(self, ctx: Context, args: Args) -> None:
        name = args.text("filtre") or "aucun"
        player = await self.controlled(ctx)
        applied = player.set_filter(name)
        await ctx.show(Panel([notice("success", self.filter_text(ctx, name, applied))]))

    async def slash_djrole(self, ctx: Context, args: Args) -> None:
        role = args.role("role")
        self.store.update(ctx.guild_id, dj_role_id=role)
        text = ctx.t("music.dj_set", role=f"<@&{role}>") if role else ctx.t("music.dj_cleared")
        await ctx.show(Panel([notice("success", text)]))

    async def slash_idle(self, ctx: Context, args: Args) -> None:
        seconds = args.duration("delai") or 0
        if not IDLE_MIN <= seconds <= IDLE_MAX:
            raise InvalidArgument("music.bad_idle", minimum=IDLE_MIN, maximum=IDLE_MAX // 60)
        self.store.update(ctx.guild_id, idle_secs=seconds)
        await ctx.show(Panel([notice("success", ctx.t("music.idle_set", delay=self.delay_text(ctx, seconds)))]))

    def delay_text(self, ctx: Context, seconds: int) -> str:
        if seconds % 60 == 0:
            return ctx.t("music.minutes", count=seconds // 60)
        return ctx.t("music.seconds", count=seconds)

    async def complete_play(self, ctx: Context, option: str, typed: str) -> list[CommandChoice]:
        needle = fold(typed)
        choices: list[CommandChoice] = []
        text = " ".join(typed.split())
        if text.lower().startswith("https://") and len(text) <= CHOICE_VALUE_MAX:
            choices.append({"name": clip(f"🔗 {text}", 100), "value": text})
        elif text and len(text) <= CHOICE_VALUE_MAX and self.sources.web.enabled and not text.lower().startswith("http"):
            choices.append({"name": clip(ctx.t("music.search_choice", query=text), 100), "value": text})
        for playlist in self.store.playlists(ctx.guild_id, ctx.author_id):
            if not needle or needle in fold(playlist.name):
                choices.append({"name": clip(f"📁 {playlist.name} · {ctx.t('music.track_count', count=len(playlist.tracks))}", 100), "value": f"playlist:{playlist.playlist_id}"})
        likes = self.store.likes(ctx.guild_id, ctx.author_id)
        liked_label = ctx.t("music.liked_tracks")
        if likes and (not needle or needle in fold(liked_label)):
            choices.append({"name": clip(f"❤️ {liked_label} · {ctx.t('music.track_count', count=len(likes))}", 100), "value": "likes:all"})
        for ref in self.sources.library.entries():
            if len(choices) >= CHOICES_MAX:
                break
            value = f"file:{ref}"
            if len(value) <= CHOICE_VALUE_MAX and (not needle or needle in fold(ref)):
                choices.append({"name": clip(f"🎵 {ref}", 100), "value": value})
        for entry in STATIONS:
            label = ctx.t(f"music.stations.{entry.key}")
            if len(choices) < CHOICES_MAX and (not needle or needle in fold(label) or needle in entry.key):
                choices.append({"name": clip(f"{entry.emoji} {label} · {ctx.t('music.kind_station')}", 100), "value": f"station:{entry.key}"})
        return choices[:CHOICES_MAX]

    async def complete_playlist(self, ctx: Context, option: str, typed: str) -> list[CommandChoice]:
        needle = fold(typed)
        choices: list[CommandChoice] = []
        for entry in self.store.playlists(ctx.guild_id, ctx.author_id):
            if not needle or needle in fold(entry.name):
                choices.append({"name": clip(f"📁 {entry.name} · {ctx.t('music.track_count', count=len(entry.tracks))}", 100), "value": entry.name})
        return choices[:CHOICES_MAX]

    def playlists_panel(self, ctx: Context, note: str | None = None) -> Panel:
        playlists = self.store.playlists(ctx.guild_id, ctx.author_id)
        likes = self.store.likes(ctx.guild_id, ctx.author_id)
        rows = [f"📁 **{entry.name}** · {ctx.t('music.track_count', count=len(entry.tracks))}" for entry in playlists]
        rows.append(f"❤️ **{ctx.t('music.liked_tracks')}** · {ctx.t('music.track_count', count=len(likes))}")
        embeds: list[EmbedBuilder] = []
        if note:
            embeds.append(notice("success", note))
        embeds.append(card(f"📁 {ctx.t('music.playlists_title')}", color=category_color("music"), description="\n".join(rows), footer=ctx.t("music.playlists_footer")))
        choices = [Choice(entry.name, str(entry.playlist_id), description=ctx.t("music.track_count", count=len(entry.tracks)), emoji="📁") for entry in playlists]
        choices.append(Choice(ctx.t("music.liked_tracks"), "likes", description=ctx.t("music.track_count", count=len(likes)), emoji="❤️"))
        panel = Panel(embeds, [menu(ctx.pid("mu", "plopen"), ctx.t("music.pick_playlist"), choices)])
        return panel.with_rows(buttons(button("success", ctx.pid("mu", "plnew"), ctx.t("music.new_playlist"), emoji="➕"), close_button(ctx.t, ctx.pid("panel", "close"))))

    def playlist_panel(self, ctx: Context, playlist: Playlist | None, note: str | None = None) -> Panel:
        tracks = list(playlist.tracks) if playlist is not None else self.store.likes(ctx.guild_id, ctx.author_id)
        name = playlist.name if playlist is not None else ctx.t("music.liked_tracks")
        target = str(playlist.playlist_id) if playlist is not None else "likes"
        rows = [f"`{index}.` {self.label_of(ctx, entry)}" for index, entry in enumerate(tracks[:25], start=1)]
        if len(tracks) > 25:
            rows.append(ctx.t("music.more_tracks", count=len(tracks) - 25))
        embeds: list[EmbedBuilder] = []
        if note:
            embeds.append(notice("success", note))
        embeds.append(card(f"{'📁' if playlist is not None else '❤️'} {name}", color=category_color("music"), description="\n".join(rows) or ctx.t("music.playlist_empty"), footer=ctx.t("music.track_count", count=len(tracks))))
        panel = Panel(embeds)
        if tracks:
            choices = [Choice(clip(entry.title, 90), str(index), emoji=KIND_EMOJIS.get(entry.kind)) for index, entry in enumerate(tracks[:25], start=1)]
            panel = panel.with_rows(menu(ctx.pid("mu", "plrm", target), ctx.t("music.pick_remove"), choices))
        panel = panel.with_rows(
            buttons(
                button("primary", ctx.pid("mu", "plplay", target), ctx.t("music.play_list"), emoji="▶️", disabled=not tracks),
                button("success", ctx.pid("mu", "pladd", target), ctx.t("music.add_current"), emoji="➕") if playlist is not None else None,
                button("danger", ctx.pid("mu", "pldel", target), ctx.t("music.delete_playlist"), emoji="🗑️") if playlist is not None else None,
                button("secondary", ctx.pid("mu", "plhome"), ctx.t("kit.back")),
            )
        )
        return panel

    def _playlist(self, ctx: Context, target: str) -> Playlist | None:
        if target == "likes":
            return None
        found = self.store.playlist_by_id(ctx.guild_id, ctx.author_id, int(target)) if target.isdigit() else None
        if found is None:
            raise InvalidArgument("music.unknown_playlist")
        return found

    async def slash_playlist(self, ctx: Context, args: Args) -> None:
        wanted = args.text("nom")
        if wanted is None:
            await ctx.show(self.playlists_panel(ctx))
            return
        found = self.store.playlist(ctx.guild_id, ctx.author_id, wanted)
        note = None
        if found is None:
            found = self.store.create_playlist(ctx.guild_id, ctx.author_id, wanted)
            note = ctx.t("music.playlist_created", name=found.name)
        await ctx.show(self.playlist_panel(ctx, found, note))

    async def route_pl_home(self, ctx: Context, parts: list[str]) -> None:
        await ctx.replace(self.playlists_panel(ctx))

    async def route_pl_open(self, ctx: Context, parts: list[str]) -> None:
        picked = self._picked(ctx)
        await ctx.replace(self.playlist_panel(ctx, self._playlist(ctx, picked[0] if picked else "likes")))

    async def route_pl_new(self, ctx: Context, parts: list[str]) -> None:
        await ctx.modal(modal(ctx.pid("mu", "plcreate"), ctx.t("music.new_playlist"), text_field("nom", ctx.t("music.playlist_name"), max_length=NAME_MAX, placeholder=ctx.t("music.playlist_name_hint"))))

    async def route_pl_create(self, ctx: Context, parts: list[str]) -> None:
        created = self.store.create_playlist(ctx.guild_id, ctx.author_id, self._field(ctx, "nom"))
        await ctx.replace(self.playlist_panel(ctx, created, ctx.t("music.playlist_created", name=created.name)))

    async def route_pl_add(self, ctx: Context, parts: list[str]) -> None:
        target = self._playlist(ctx, parts[0] if parts else "likes")
        player = self.player(ctx.guild_id)
        current = None if player is None else player.current
        if target is None or current is None:
            raise InvalidArgument("music.nothing_playing")
        self.store.add_tracks(ctx.guild_id, ctx.author_id, target.playlist_id, [SavedTrack(current.kind, current.ref, current.title)])
        refreshed = self._playlist(ctx, str(target.playlist_id))
        await ctx.replace(self.playlist_panel(ctx, refreshed, ctx.t("music.playlist_added", title=current.title, name=target.name)))

    async def route_pl_remove(self, ctx: Context, parts: list[str]) -> None:
        target = parts[0] if parts else "likes"
        picked = self._picked(ctx)
        index = int(picked[0]) if picked and picked[0].isdigit() else 0
        playlist = self._playlist(ctx, target)
        if playlist is None:
            likes = self.store.likes(ctx.guild_id, ctx.author_id)
            if not 1 <= index <= len(likes):
                raise InvalidArgument("music.bad_index", size=len(likes))
            removed = likes[index - 1]
            self.store.toggle_like(ctx.guild_id, ctx.author_id, removed)
            await ctx.replace(self.playlist_panel(ctx, None, ctx.t("music.unliked", title=removed.title)))
            return
        removed = self.store.remove_track(ctx.guild_id, ctx.author_id, playlist.playlist_id, index)
        await ctx.replace(self.playlist_panel(ctx, self._playlist(ctx, target), ctx.t("music.playlist_removed", title=removed.title)))

    async def route_pl_delete(self, ctx: Context, parts: list[str]) -> None:
        playlist = self._playlist(ctx, parts[0] if parts else "likes")
        if playlist is None:
            raise InvalidArgument("music.unknown_playlist")
        await ctx.replace(
            confirm(
                ctx.t,
                ctx.t("music.delete_title", name=playlist.name),
                ctx.t("music.delete_consequence", count=len(playlist.tracks)),
                confirm_id=ctx.pid("mu", "pldelok", playlist.playlist_id),
                cancel_id=ctx.pid("mu", "plopenid", playlist.playlist_id),
                confirm_label=ctx.t("music.delete_playlist"),
            )
        )

    async def route_pl_open_id(self, ctx: Context, parts: list[str]) -> None:
        await ctx.replace(self.playlist_panel(ctx, self._playlist(ctx, parts[0] if parts else "likes")))

    async def route_pl_delete_ok(self, ctx: Context, parts: list[str]) -> None:
        playlist = self._playlist(ctx, parts[0] if parts else "likes")
        if playlist is None:
            raise InvalidArgument("music.unknown_playlist")
        self.store.delete_playlist(ctx.guild_id, ctx.author_id, playlist.playlist_id)
        await ctx.replace(self.playlists_panel(ctx, ctx.t("music.playlist_deleted", name=playlist.name)))

    async def route_pl_play(self, ctx: Context, parts: list[str]) -> None:
        playlist = self._playlist(ctx, parts[0] if parts else "likes")
        saved = list(playlist.tracks) if playlist is not None else self.store.likes(ctx.guild_id, ctx.author_id)
        player = await self.connect(ctx)
        tracks = await self.saved(ctx, saved)
        added = player.enqueue(tracks)
        await self.ensure_controller(ctx, player)
        await ctx.replace(self.playlist_panel(ctx, playlist, ctx.t("music.queued_many", count=added)))

    async def click_station(self, ctx: Context, parts: list[str]) -> None:
        picked = self._picked(ctx)
        key = picked[0] if picked else ""
        if key not in STATION_KEYS:
            raise InvalidArgument("music.unknown_station", value=key)
        player = await self.connect(ctx)
        player.notice = ("music.notice_station", {"user": self.member_label(ctx), "station": self._station_title(ctx.guild_id, key)})
        await self.switch_station(ctx, player, key)
        await self.answer_click(ctx, player)

    def member_label(self, ctx: Context) -> str:
        return ctx.author_id if ctx.interaction is None else ctx.interaction.user_name

    async def click_pause(self, ctx: Context, parts: list[str]) -> None:
        player = await self.controlled(ctx)
        paused = player.toggle_pause()
        player.notice = ("music.notice_paused" if paused else "music.notice_resumed", {"user": self.member_label(ctx)})
        await self.answer_click(ctx, player)

    async def click_skip(self, ctx: Context, parts: list[str]) -> None:
        player = await self.controlled(ctx)
        text = await self.do_skip(ctx, player)
        await self.click_feedback(ctx, player, text)

    async def click_stop(self, ctx: Context, parts: list[str]) -> None:
        player = await self.controlled(ctx)
        text = await self.do_stop(ctx, player)
        await self.click_feedback(ctx, player, text)

    async def click_feedback(self, ctx: Context, player: Player, text: str) -> None:
        if player.votes.count("skip") or player.votes.count("stop") or player.votes.count("clearqueue"):
            self.dirty.add(ctx.guild_id)
            await ctx.answer(text, ephemeral=True, allowed=AllowedMentions.nobody())
            return
        player.notice = ("music.notice_action", {"user": self.member_label(ctx), "action": text})
        await self.answer_click(ctx, player)

    async def click_loop(self, ctx: Context, parts: list[str]) -> None:
        player = await self.controlled(ctx)
        await self.may_arrange(ctx, player)
        mode = player.cycle_loop()
        player.notice = ("music.notice_loop", {"user": self.member_label(ctx), "mode": self.guild_t(ctx.guild_id, f"music.loop.{mode}")})
        await self.answer_click(ctx, player)

    async def click_shuffle(self, ctx: Context, parts: list[str]) -> None:
        player = await self.controlled(ctx)
        await self.may_arrange(ctx, player)
        player.shuffle()
        player.notice = ("music.notice_shuffle", {"user": self.member_label(ctx)})
        await self.answer_click(ctx, player)

    async def click_add(self, ctx: Context, parts: list[str]) -> None:
        await self.member_voice(ctx)
        await ctx.modal(modal(public_id("mu", "addsave"), ctx.t("music.add_title"), text_field("titre", ctx.t("music.add_field"), max_length=QUERY_MAX, placeholder=ctx.t("music.add_hint"))))

    async def submit_add(self, ctx: Context, parts: list[str]) -> None:
        await self.member_voice(ctx)
        found = await self.resolve(ctx, self._field(ctx, "titre"))
        player = await self.connect(ctx)
        added = player.enqueue(found.tracks)
        first = found.tracks[0]
        if found.listing is not None or added > 1:
            player.notice = ("music.notice_added_many", {"user": self.member_label(ctx), "count": added})
        else:
            player.notice = ("music.notice_added", {"user": self.member_label(ctx), "title": clip(first.title, 80)})
        await self.answer_click(ctx, player)

    async def click_like(self, ctx: Context, parts: list[str]) -> None:
        player = self.player(ctx.guild_id)
        current = None if player is None else player.current
        if current is None:
            raise InvalidArgument("music.nothing_playing")
        liked = self.store.toggle_like(ctx.guild_id, ctx.author_id, SavedTrack(current.kind, current.ref, current.title))
        await ctx.answer(ctx.t("music.liked" if liked else "music.unliked", title=current.title), ephemeral=True, allowed=AllowedMentions.nobody())

    async def click_queue(self, ctx: Context, parts: list[str]) -> None:
        await ctx.show(self.queue_panel(ctx, self.player(ctx.guild_id), 1))

    async def click_seek(self, ctx: Context, delta: int) -> None:
        player = await self.controlled(ctx)
        current = player.current
        if current is None:
            raise InvalidArgument("music.nothing_playing")
        target = max(0, player.position_ms + delta)
        if current.duration_ms is not None:
            target = min(target, max(0, current.duration_ms - 1000))
        player.seek(target)
        player.notice = ("music.notice_seek", {"user": self.member_label(ctx), "position": format_position(target)})
        await self.answer_click(ctx, player)

    async def click_back(self, ctx: Context, parts: list[str]) -> None:
        await self.click_seek(ctx, -SEEK_STEP_MS)

    async def click_forward(self, ctx: Context, parts: list[str]) -> None:
        await self.click_seek(ctx, SEEK_STEP_MS)

    async def click_volume(self, ctx: Context, step: int) -> None:
        player = await self.controlled(ctx)
        volume = max(0, min(VOLUME_MAX, player.volume + step))
        self.store.update(ctx.guild_id, volume=volume)
        player.set_volume(volume)
        player.notice = ("music.notice_volume", {"user": self.member_label(ctx), "volume": volume})
        await self.answer_click(ctx, player)

    async def click_volume_down(self, ctx: Context, parts: list[str]) -> None:
        await self.click_volume(ctx, -VOLUME_STEP)

    async def click_volume_up(self, ctx: Context, parts: list[str]) -> None:
        await self.click_volume(ctx, VOLUME_STEP)

    async def click_filter(self, ctx: Context, parts: list[str]) -> None:
        picked = self._picked(ctx)
        name = picked[0] if picked and picked[0] in FILTERS else "aucun"
        player = await self.controlled(ctx)
        player.set_filter(name)
        player.notice = ("music.notice_filter", {"user": self.member_label(ctx), "filter": self.guild_t(ctx.guild_id, f"music.filters.{name}")})
        await self.answer_click(ctx, player)

    async def click_leave(self, ctx: Context, parts: list[str]) -> None:
        player = await self.controlled(ctx)
        await self.do_leave(ctx, player)
        await ctx.acknowledge()

    def summary(self, ctx: Context) -> str:
        settings = self.store.settings(ctx.guild_id)
        playing = len([entry for entry in self.players.values() if entry.current is not None and entry.guild_id == ctx.guild_id])
        return ctx.t(
            "music.summary",
            volume=settings.volume,
            idle=self.delay_text(ctx, settings.idle_secs),
            state=ctx.t("music.summary_playing" if playing else "music.summary_idle"),
        )

    async def section_panel(self, ctx: Context, note: str | None = None) -> Panel:
        settings = self.store.settings(ctx.guild_id)
        encoder = ctx.t("music.ffmpeg_ready") if self.sources.encoder else ctx.t("music.ffmpeg_missing")
        web = self.sources.web
        if not web.enabled:
            online = ctx.t("music.web_off")
        elif not self.sources.encoder:
            online = ctx.t("music.web_needs_ffmpeg")
        else:
            online = ctx.t("music.web_ready" if web.js_runtime is not None else "music.web_ready_plain", minutes=web.max_seconds // 60)
        library = self.sources.library
        files = ctx.t("music.library_count", count=len(library.entries())) if library.available() else ctx.t("music.library_none")
        fields = [
            Field(ctx.t("music.field_volume"), lines(f"{settings.volume} %", self.volume_note(ctx, settings.volume)), True),
            Field(ctx.t("music.field_dj"), f"<@&{settings.dj_role_id}>" if settings.dj_role_id else ctx.t("music.dj_none"), True),
            Field(ctx.t("music.field_idle"), self.delay_text(ctx, settings.idle_secs), True),
            Field(ctx.t("music.field_encoder"), encoder),
            Field(ctx.t("music.field_web"), online),
            Field(ctx.t("music.field_sources"), lines(ctx.t("music.stations_count", count=len(STATIONS)), files)),
        ]
        embeds: list[EmbedBuilder] = []
        if note:
            embeds.append(notice("success", ctx.t("config.saved"), note))
        embeds.append(card(f"{EMOJI} {ctx.t('config.sections.musique')}", color=category_color("music"), description=ctx.t("music.section_intro"), fields=fields))
        idle_choices = [Choice(self.delay_text(ctx, seconds), str(seconds), default=seconds == settings.idle_secs) for seconds in IDLE_PRESETS]
        volume_choices = [Choice(f"{volume} %", str(volume), default=volume == settings.volume) for volume in VOLUME_PRESETS]
        panel = Panel(embeds, [role_menu(ctx.pid("mu", "cfgdj"), ctx.t("music.pick_dj"), current=[settings.dj_role_id] if settings.dj_role_id else [], min_values=0)])
        return panel.with_rows(
            menu(ctx.pid("mu", "cfgidle"), ctx.t("music.pick_idle"), idle_choices),
            menu(ctx.pid("mu", "cfgvol"), ctx.t("music.pick_volume"), volume_choices),
            buttons(button("secondary", ctx.pid("cfg", "home"), ctx.t("kit.back"))),
        )

    async def _require_admin(self, ctx: Context) -> None:
        await ctx.require(Permissions.MANAGE_GUILD)

    async def route_cfg_dj(self, ctx: Context, parts: list[str]) -> None:
        await self._require_admin(ctx)
        picked = self._picked(ctx)
        role = picked[0] if picked else None
        self.store.update(ctx.guild_id, dj_role_id=role)
        await ctx.replace(await self.section_panel(ctx, ctx.t("music.dj_set", role=f"<@&{role}>") if role else ctx.t("music.dj_cleared")))

    async def route_cfg_idle(self, ctx: Context, parts: list[str]) -> None:
        await self._require_admin(ctx)
        picked = self._picked(ctx)
        seconds = int(picked[0]) if picked and picked[0].isdigit() else 180
        if seconds not in IDLE_PRESETS:
            raise InvalidArgument("music.bad_idle", minimum=IDLE_MIN, maximum=IDLE_MAX // 60)
        self.store.update(ctx.guild_id, idle_secs=seconds)
        await ctx.replace(await self.section_panel(ctx, ctx.t("music.idle_set", delay=self.delay_text(ctx, seconds))))

    async def route_cfg_volume(self, ctx: Context, parts: list[str]) -> None:
        await self._require_admin(ctx)
        picked = self._picked(ctx)
        volume = int(picked[0]) if picked and picked[0].isdigit() else VOLUME_DEFAULT
        if volume not in VOLUME_PRESETS:
            raise InvalidArgument("music.bad_volume", maximum=VOLUME_MAX)
        await ctx.replace(await self.section_panel(ctx, await self.set_volume(ctx, volume)))

    async def shutdown(self) -> None:
        players = list(self.players.values())
        self.players.clear()
        for player in players:
            self.dirty.discard(player.guild_id)
        stopped = await asyncio.gather(*(player.shutdown() for player in players), return_exceptions=True)
        for player, outcome in zip(players, stopped):
            if isinstance(outcome, Exception):
                self.log.error("music player of %s did not stop cleanly", player.guild_id, exc_info=outcome)
        left = await asyncio.gather(*(self.leave(player) for player in players), return_exceptions=True)
        self.report(players, left, "leaving voice in %s failed")
        retiring = asyncio.gather(
            *(self.retire(player.guild_id, (player.text_channel_id, player.controller_id), "music.left") for player in players),
            return_exceptions=True,
        )
        try:
            retired = await within(retiring, RETIRE_GRACE)
        except asyncio.TimeoutError:
            self.log.info("%d old music controller(s) left unchanged, the instance did not answer in time", len(players))
            return
        self.report(players, retired, "old music controller of %s not retired")

    def report(self, players: list[Player], outcomes: list[None | BaseException], message: str) -> None:
        for player, outcome in zip(players, outcomes):
            if isinstance(outcome, Exception):
                self.log.error(message, player.guild_id, exc_info=outcome)


def setup(host: Host) -> None:
    cog = MusicCog(host)
    registry = host.registry
    manage = (Permissions.MANAGE_GUILD,)
    position = Param("position", "integer", required=True, min_value=1, max_value=QUEUE_MAX)
    registry.add(Command(("music", "join"), cog.slash_join, (Param("salon", "channel"),), cooldown=3.0))
    registry.add(Command(("music", "leave"), cog.slash_leave, cooldown=3.0))
    registry.add(Command(("music", "play"), cog.slash_play, (Param("titre", "text", required=True, autocomplete=True, max_length=512),), cooldown=3.0, completer=cog.complete_play))
    registry.add(Command(("music", "search"), cog.slash_search, (Param("requete", "text", required=True, max_length=QUERY_MAX), Param("source", "word", choices=SEARCH_SOURCES)), cooldown=5.0))
    registry.add(Command(("music", "loop"), cog.slash_loop, (Param("mode", "word", choices=LOOP_MODES),), cooldown=3.0))
    registry.add(Command(("music", "shuffle"), cog.slash_shuffle, cooldown=3.0))
    registry.add(Command(("music", "radio"), cog.slash_radio, (Param("station", "word", choices=STATION_KEYS),), cooldown=3.0))
    registry.add(Command(("music", "stop"), cog.slash_stop, cooldown=3.0))
    registry.add(Command(("music", "skip"), cog.slash_skip, cooldown=3.0))
    registry.add(Command(("music", "seek"), cog.slash_seek, (Param("position", "text", required=True, max_length=12),), cooldown=3.0))
    registry.add(Command(("music", "nowplaying"), cog.slash_nowplaying, cooldown=5.0))
    registry.add(Command(("music", "queue"), cog.slash_queue, (Param("page", "integer", min_value=1, max_value=QUEUE_MAX // QUEUE_PAGE),), cooldown=3.0))
    registry.add(Command(("music", "clearqueue"), cog.slash_clear, cooldown=3.0))
    registry.add(Command(("music", "remove"), cog.slash_remove, (position,), cooldown=3.0))
    registry.add(Command(("music", "move"), cog.slash_move, (Param("de", "integer", required=True, min_value=1, max_value=QUEUE_MAX), Param("vers", "integer", required=True, min_value=1, max_value=QUEUE_MAX)), cooldown=3.0))
    registry.add(Command(("music", "volume"), cog.slash_volume, (Param("valeur", "integer", min_value=0, max_value=VOLUME_MAX),), cooldown=3.0))
    registry.add(Command(("music", "filter"), cog.slash_filter, (Param("filtre", "word", required=True, choices=FILTERS),), cooldown=3.0))
    registry.add(Command(("music", "playlist"), cog.slash_playlist, (Param("nom", "text", autocomplete=True, max_length=NAME_MAX),), cooldown=3.0, completer=cog.complete_playlist))
    registry.add(Command(("music", "djrole"), cog.slash_djrole, (Param("role", "role"),), permissions=manage, cooldown=3.0))
    registry.add(Command(("music", "idle"), cog.slash_idle, (Param("delai", "duration", required=True),), permissions=manage, cooldown=3.0))
    registry.route("mu:queue", cog.route_queue_page)
    registry.route("mu:pick", cog.route_pick)
    registry.route("mu:radiopick", cog.route_radio_pick)
    registry.route("mu:plhome", cog.route_pl_home)
    registry.route("mu:plopen", cog.route_pl_open)
    registry.route("mu:plopenid", cog.route_pl_open_id)
    registry.route("mu:plnew", cog.route_pl_new, answer="modal")
    registry.route("mu:plcreate", cog.route_pl_create)
    registry.route("mu:pladd", cog.route_pl_add)
    registry.route("mu:plrm", cog.route_pl_remove)
    registry.route("mu:pldel", cog.route_pl_delete)
    registry.route("mu:pldelok", cog.route_pl_delete_ok)
    registry.route("mu:plplay", cog.route_pl_play)
    registry.route("mu:cfgdj", cog.route_cfg_dj)
    registry.route("mu:cfgidle", cog.route_cfg_idle)
    registry.route("mu:cfgvol", cog.route_cfg_volume)
    registry.public_route("mu:station", cog.click_station, answer="update", cooldown=1.0)
    registry.public_route("mu:pause", cog.click_pause, answer="update", cooldown=1.0)
    registry.public_route("mu:skip", cog.click_skip, answer="update", cooldown=1.0)
    registry.public_route("mu:stop", cog.click_stop, answer="update", cooldown=1.0)
    registry.public_route("mu:like", cog.click_like, answer="reply", cooldown=1.0)
    registry.public_route("mu:loop", cog.click_loop, answer="update", cooldown=1.0)
    registry.public_route("mu:shuffle", cog.click_shuffle, answer="update", cooldown=1.0)
    registry.public_route("mu:add", cog.click_add, answer="modal", cooldown=2.0)
    registry.public_route("mu:addsave", cog.submit_add, answer="update", cooldown=2.0)
    registry.public_route("mu:queue", cog.click_queue, answer="reply", cooldown=1.0)
    registry.public_route("mu:back", cog.click_back, answer="update", cooldown=1.0)
    registry.public_route("mu:fwd", cog.click_forward, answer="update", cooldown=1.0)
    registry.public_route("mu:voldown", cog.click_volume_down, answer="update", cooldown=1.0)
    registry.public_route("mu:volup", cog.click_volume_up, answer="update", cooldown=1.0)
    registry.public_route("mu:filter", cog.click_filter, answer="update", cooldown=1.0)
    registry.public_route("mu:leave", cog.click_leave, answer="update", cooldown=1.0)
    host.events.every("music controller", FLUSH_EVERY, cog.flush)
    host.events.every("music idle", IDLE_EVERY, cog.idle_check)
    host.sections.add(ConfigSection("musique", EMOJI, "music", cog.section_panel, cog.summary))
    host.closers.append(cog.shutdown)
