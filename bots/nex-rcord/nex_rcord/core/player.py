from __future__ import annotations

import asyncio
import logging
import random
from collections.abc import AsyncIterator, Awaitable, Callable
from dataclasses import dataclass
from typing import Protocol

from rcord_bot import RcordBot, VoiceConnection, VoiceError

from .audio_sources import Feed, SourceError, SourceInvalid, Sources
from .errors import InvalidArgument
from .music import LOOP_MODES, QUEUE_MAX, SPEEDS, LoopMode, PlaybackClock, Track, Votes, needs_encoder
from .waiting import settle

RETRIES = 3
VOICE_REFUSALS = (40087, 40088, 40032)


@dataclass(frozen=True)
class PlayOutcome:
    frames: int
    aborted: bool


class VoiceLink(Protocol):
    @property
    def channel_id(self) -> str: ...

    @property
    def closed(self) -> bool: ...

    async def play(self, source: AsyncIterator[bytes]) -> PlayOutcome: ...

    def stop(self) -> None: ...

    async def move(self, channel_id: str) -> None: ...

    async def disconnect(self) -> None: ...


class VoicePort(Protocol):
    def link(self, guild_id: str) -> VoiceLink | None: ...

    async def join(self, guild_id: str, channel_id: str) -> VoiceLink: ...


def voice_refusal(error: VoiceError) -> InvalidArgument:
    code = error.code or 0
    return InvalidArgument(f"music.voice_refused_{code}" if code in VOICE_REFUSALS else "music.voice_failed")


class SdkLink:
    def __init__(self, connection: VoiceConnection) -> None:
        self._connection = connection

    @property
    def channel_id(self) -> str:
        return self._connection.channel_id

    @property
    def closed(self) -> bool:
        return self._connection.status in ("destroyed", "disconnected")

    async def play(self, source: AsyncIterator[bytes]) -> PlayOutcome:
        result = await self._connection.play(source, strict=True, while_reconnecting="pause")
        return PlayOutcome(result.frames, result.aborted)

    def stop(self) -> None:
        self._connection.stop()

    async def move(self, channel_id: str) -> None:
        try:
            await self._connection.move(channel_id)
        except VoiceError as error:
            raise voice_refusal(error) from error

    async def disconnect(self) -> None:
        await self._connection.disconnect()


class BotVoice:
    def __init__(self, bot: RcordBot) -> None:
        self._bot = bot

    def link(self, guild_id: str) -> VoiceLink | None:
        connection = self._bot.voice_connection(guild_id)
        if connection is None or connection.status in ("destroyed", "disconnected"):
            return None
        return SdkLink(connection)

    async def join(self, guild_id: str, channel_id: str) -> VoiceLink:
        try:
            connection = await self._bot.join_voice(guild_id, channel_id, self_deaf=True)
        except VoiceError as error:
            raise voice_refusal(error) from error
        return SdkLink(connection)


Notice = tuple[str, dict[str, object]]


class Player:
    def __init__(
        self,
        guild_id: str,
        sources: Sources,
        voice: VoicePort,
        *,
        volume: int,
        on_change: Callable[[Player], None],
        logger: logging.Logger,
        sleep: Callable[[float], Awaitable[None]] = asyncio.sleep,
        randomness: random.Random | None = None,
    ) -> None:
        self.guild_id = guild_id
        self.sources = sources
        self.voice = voice
        self.volume = volume
        self.filter_name = "aucun"
        self.loop: LoopMode = "off"
        self.queue: list[Track] = []
        self.current: Track | None = None
        self.clock = PlaybackClock()
        self.token = 0
        self.votes = Votes()
        self.notice: Notice | None = None
        self.text_channel_id: str | None = None
        self.controller_id: str | None = None
        self.idle_since: float | None = None
        self.failures = 0
        self.lock = asyncio.Lock()
        self._on_change = on_change
        self._log = logger
        self._sleep = sleep
        self._random = randomness or random.Random()
        self._task: asyncio.Task[None] | None = None
        self._switch: asyncio.Task[None] | None = None

    @property
    def link(self) -> VoiceLink | None:
        return self.voice.link(self.guild_id)

    @property
    def connected(self) -> bool:
        link = self.link
        return link is not None and not link.closed

    @property
    def paused(self) -> bool:
        return self.clock.paused

    @property
    def position_ms(self) -> int:
        return self.clock.position_ms

    def tracks(self) -> list[Track]:
        return ([self.current] if self.current is not None else []) + self.queue

    def _changed(self) -> None:
        try:
            self._on_change(self)
        except Exception:
            self._log.exception("music controller refresh failed in %s", self.guild_id)

    def enqueue(self, tracks: list[Track]) -> int:
        room = QUEUE_MAX - len(self.queue)
        if room <= 0:
            raise InvalidArgument("music.queue_full", maximum=QUEUE_MAX)
        added = tracks[:room]
        self.queue.extend(added)
        if self.current is None:
            self._next()
        else:
            self._changed()
        return len(added)

    def play_now(self, track: Track) -> None:
        self.queue.insert(0, track)
        self._next()

    def _next(self, finished: Track | None = None) -> None:
        if finished is not None and self.loop == "track":
            self.queue.insert(0, finished)
        elif finished is not None and self.loop == "queue":
            self.queue.append(finished)
        self.current = self.queue.pop(0) if self.queue else None
        self.clock = PlaybackClock(SPEEDS.get(self.filter_name, 1.0))
        self.failures = 0
        if self.current is None:
            self._halt()
            return
        self.idle_since = None
        self._launch(0)

    def _halt(self) -> None:
        self.token += 1
        self.votes.reset(self.token)
        link = self.link
        if link is not None:
            link.stop()
        self._hand_over(self.token, None, 0)
        self._changed()

    def _launch(self, start_ms: int) -> None:
        track = self.current
        if track is None:
            return
        self.token += 1
        token = self.token
        self.votes.reset(token)
        self.clock.seek(start_ms)
        link = self.link
        if link is not None:
            link.stop()
        self._hand_over(token, track, start_ms)
        self._changed()

    def _hand_over(self, token: int, track: Track | None, start_ms: int) -> asyncio.Task[None]:
        self._switch = asyncio.get_running_loop().create_task(self._take_over(self._switch, token, track, start_ms))
        return self._switch

    async def _take_over(self, previous: asyncio.Task[None] | None, token: int, track: Track | None, start_ms: int) -> None:
        await settle(previous, cancel=False)
        session = self._task
        self._task = None
        if session is not None:
            try:
                await settle(session)
            finally:
                self._reap(session)
        if track is not None and token == self.token:
            self._task = asyncio.get_running_loop().create_task(self._session(token, track, start_ms))

    def _reap(self, session: asyncio.Task[None]) -> None:
        if session.cancelled():
            return
        error = session.exception()
        if error is not None:
            self._log.error("music session of %s failed", self.guild_id, exc_info=error)

    def _tick(self, token: int) -> None:
        if token == self.token:
            self.clock.tick()

    async def _session(self, token: int, track: Track, start_ms: int) -> None:
        position = start_ms
        while token == self.token:
            link = self.link
            if link is None or link.closed:
                self._lost(token)
                return
            feed = Feed(self.sources.packets(track, position, self.volume, self.filter_name), paused=lambda: self.clock.paused, on_packet=lambda: self._tick(token))
            outcome: PlayOutcome | None = None
            failure: SourceError | None = None
            try:
                await feed.start()
                if token != self.token:
                    return
                outcome = await link.play(feed)
            except SourceError as error:
                failure = error
            except InvalidArgument as error:
                failure = SourceInvalid(error.key, **error.values)
            except VoiceError:
                failure = SourceInvalid("music.not_opus")
            finally:
                await feed.close()
            if token != self.token:
                return
            if failure is None and outcome is not None and not outcome.aborted and feed.finished:
                self._advance(token, track)
                return
            if link.closed:
                self._lost(token)
                return
            if isinstance(failure, SourceInvalid):
                self.notice = (failure.key, {**failure.values, "title": track.title})
                self._advance(token)
                return
            self.failures += 1
            if self.failures > RETRIES:
                self.notice = ("music.cut_gave_up", {"title": track.title, "tries": RETRIES})
                self._advance(token)
                return
            position = self.clock.position_ms if track.seekable else 0
            self.clock.seek(position)
            self.notice = ("music.cut_retry", {"title": track.title, "attempt": self.failures, "tries": RETRIES})
            self._changed()
            await self._sleep(0.5 * 2 ** (self.failures - 1))

    def _advance(self, token: int, finished: Track | None = None) -> None:
        if token != self.token:
            return
        self._next(finished)

    def _lost(self, token: int) -> None:
        if token != self.token:
            return
        self.queue.clear()
        self.current = None
        self.notice = ("music.disconnected", {})
        self._halt()

    def skip(self) -> Track | None:
        skipped = self.current
        self._next(skipped if self.loop == "queue" else None)
        return skipped

    def cycle_loop(self) -> LoopMode:
        self.loop = LOOP_MODES[(LOOP_MODES.index(self.loop) + 1) % len(LOOP_MODES)]
        self._changed()
        return self.loop

    def shuffle(self) -> int:
        self._random.shuffle(self.queue)
        self._changed()
        return len(self.queue)

    def stop(self) -> None:
        self.queue.clear()
        self.current = None
        self.clock = PlaybackClock(SPEEDS.get(self.filter_name, 1.0))
        self._halt()

    def clear_queue(self) -> int:
        count = len(self.queue)
        self.queue.clear()
        self._changed()
        return count

    def seek(self, position_ms: int) -> None:
        track = self.current
        if track is None:
            raise InvalidArgument("music.nothing_playing")
        if not track.seekable:
            raise InvalidArgument("music.not_seekable")
        if track.duration_ms is not None and position_ms >= track.duration_ms:
            raise InvalidArgument("music.seek_beyond", duration=track.duration_ms // 1000)
        self._launch(position_ms)

    def toggle_pause(self) -> bool:
        if self.current is None:
            raise InvalidArgument("music.nothing_playing")
        if self.clock.paused:
            self.clock.resume()
        else:
            self.clock.pause()
        self._changed()
        return self.clock.paused

    def set_filter(self, name: str) -> bool:
        previous = self.filter_name
        self.filter_name = name
        if self.current is None or previous == name:
            self.clock.set_speed(SPEEDS.get(name, 1.0))
            self._changed()
            return False
        self.clock.set_speed(SPEEDS.get(name, 1.0))
        if not self.sources.encoder:
            self._changed()
            return False
        self._launch(self.clock.position_ms if self.current.seekable or self.current.kind == "station" else 0)
        return True

    def set_volume(self, volume: int) -> bool:
        previous = self.volume
        self.volume = volume
        if self.current is None or previous == volume:
            self._changed()
            return False
        audible_change = (previous == 0) != (volume == 0)
        encoded_change = self.sources.encoder and (needs_encoder(previous, self.filter_name) or needs_encoder(volume, self.filter_name))
        if not audible_change and not encoded_change:
            self._changed()
            return False
        self._launch(self.clock.position_ms if self.current.seekable or self.current.kind == "station" else 0)
        return True

    async def shutdown(self) -> None:
        self.queue.clear()
        self.current = None
        self.token += 1
        link = self.link
        if link is not None:
            link.stop()
        await settle(self._hand_over(self.token, None, 0), cancel=False)
