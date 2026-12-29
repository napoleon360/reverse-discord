from __future__ import annotations

import asyncio
import json
import logging
import time
from collections.abc import AsyncGenerator, AsyncIterable, Awaitable, Callable, Iterable
from dataclasses import dataclass
from typing import Any, Literal, cast

from .audio import assert_bot_packet
from .constants import TERMINAL_VOICE_CODES, ErrorCodes, VoiceLimits, is_bot_opus_packet, voice_url_of
from .errors import VoiceError
from .models import VoiceServerUpdate, VoiceStateRefused
from .websocket import WebSocket

Connector = Callable[[str], Awaitable[Any]]
VoiceStatus = Literal["connecting", "ready", "reconnecting", "disconnected", "destroyed"]
DisconnectReason = Literal["left", "removed", "refused", "gave_up", "stopped", "guild_left"]
RECONNECT_WINDOW = 60.0


class VoiceSession:
    def __init__(self, socket: Any, update: VoiceServerUpdate, logger: logging.Logger) -> None:
        self._socket = socket
        self.guild_id: str = update["guild_id"]
        self.channel_id: str = update["channel_id"]
        self.mode: str = update.get("mode", "p2p")
        self.listeners = 0
        self.closed = False
        self._closed_by_client = False
        self._log = logger
        self._reader: asyncio.Task[None] | None = None
        self._on_close: list[Callable[[bool], None]] = []
        self._on_listeners: list[Callable[[int], None]] = []

    @classmethod
    async def open(
        cls,
        base_url: str,
        token: str,
        update: VoiceServerUpdate,
        *,
        logger: logging.Logger,
        connect: Connector | None = None,
        timeout: float = 10.0,
    ) -> VoiceSession:
        url = voice_url_of(base_url, update["endpoint"])
        socket = await (connect(url) if connect is not None else WebSocket.connect(url, max_size=4096))
        session = cls(socket, update, logger)
        try:
            await socket.send_text(json.dumps({"op": "hello", "token": f"Bot {token}", "ticket": update["ticket"]}))
            while True:
                raw = await asyncio.wait_for(socket.recv(), timeout)
                message = cast("dict[str, Any]", json.loads(raw))
                if message.get("op") == "ready":
                    break
                if message.get("op") == "error":
                    raise VoiceError(str(message.get("message") or "voice endpoint refused the session"))
        except BaseException:
            session._closed_by_client = True
            await socket.close()
            raise
        session._reader = asyncio.get_running_loop().create_task(session._listen())
        return session

    def on_close(self, listener: Callable[[bool], None]) -> None:
        self._on_close.append(listener)

    def on_listeners(self, listener: Callable[[int], None]) -> None:
        self._on_listeners.append(listener)

    async def _listen(self) -> None:
        try:
            while True:
                message = cast("dict[str, Any]", json.loads(await self._socket.recv()))
                if message.get("op") == "listeners":
                    self.listeners = int(message.get("count", 0))
                    for listener in list(self._on_listeners):
                        listener(self.listeners)
                elif message.get("op") == "error":
                    self._log.warning("voice endpoint refused: %s", message.get("message"))
        except asyncio.CancelledError:
            raise
        except Exception:
            self.closed = True
            for listener in list(self._on_close):
                listener(self._closed_by_client)

    @property
    def open_now(self) -> bool:
        return not self.closed

    async def send(self, packet: bytes) -> bool:
        if self.closed or not is_bot_opus_packet(packet):
            return False
        try:
            await self._socket.send_bytes(packet)
        except Exception:
            self.closed = True
            return False
        return True

    async def play(self, packets: Iterable[bytes] | AsyncIterable[bytes]) -> int:
        sent = 0
        index = 0
        started = time.monotonic()
        async for packet in _frames(packets):
            if self.closed:
                break
            if await self.send(packet):
                sent += 1
            index += 1
            due = started + index * VoiceLimits.FRAME_MS / 1000 - time.monotonic()
            if due > 0:
                await asyncio.sleep(due)
        return sent

    async def close(self) -> None:
        self._closed_by_client = True
        self.closed = True
        if self._reader is not None:
            self._reader.cancel()
        await self._socket.close()


async def _frames(packets: Iterable[bytes] | AsyncIterable[bytes]) -> AsyncGenerator[bytes, None]:
    if isinstance(packets, AsyncIterable):
        async for packet in packets:
            yield packet
    else:
        for packet in packets:
            yield packet


@dataclass(frozen=True)
class VoiceDriver:
    log: logging.Logger
    send_state: Callable[[str, str | None, bool, bool], Awaitable[bool]]
    open: Callable[[VoiceServerUpdate], Awaitable[VoiceSession]]
    gateway_connected: Callable[[], bool]
    forget: Callable[[VoiceConnection], None]


@dataclass(frozen=True)
class PlaybackResult:
    frames: int
    sent: int
    dropped: int
    aborted: bool
    interruptions: int = 0


@dataclass(frozen=True)
class Disconnect:
    reason: DisconnectReason
    code: int | None
    message: str


VoiceEventName = Literal["ready", "reconnecting", "move", "listeners", "disconnect"]


class VoiceConnection:
    def __init__(
        self,
        guild_id: str,
        channel_id: str,
        driver: VoiceDriver,
        *,
        self_mute: bool = False,
        self_deaf: bool = False,
        timeout: float = 10.0,
        auto_reconnect: bool = True,
        max_reconnects: int = 3,
        move_grace: float = 1.5,
        unread_retry: float = 10.0,
    ) -> None:
        self.guild_id = guild_id
        self.channel_id = channel_id
        self.status: VoiceStatus = "connecting"
        self.self_mute = self_mute
        self.self_deaf = self_deaf
        self.disconnect_info: Disconnect | None = None
        self._driver = driver
        self._timeout = timeout
        self._auto_reconnect = auto_reconnect
        self._max_reconnects = max_reconnects
        self._move_grace = move_grace
        self._unread_retry = unread_retry
        self._session: VoiceSession | None = None
        self._removed = False
        self._gateway_lost = False
        self._attempts: list[float] = []
        self._generation = 0
        self._timer: asyncio.TimerHandle | None = None
        self._ready_event = asyncio.Event()
        self._finished_event = asyncio.Event()
        self._listeners: dict[VoiceEventName, list[Callable[[Any], object]]] = {
            "ready": [],
            "reconnecting": [],
            "move": [],
            "listeners": [],
            "disconnect": [],
        }
        self._playback: asyncio.Event | None = None
        self._tasks: set[asyncio.Task[Any]] = set()

    @property
    def ready(self) -> bool:
        return self.status == "ready" and self._session is not None and not self._session.closed

    @property
    def mode(self) -> str | None:
        return None if self._session is None else self._session.mode

    @property
    def listener_count(self) -> int:
        return 0 if self._session is None else self._session.listeners

    @property
    def playing(self) -> bool:
        return self._playback is not None

    def on(self, event: VoiceEventName, listener: Callable[[Any], object]) -> VoiceConnection:
        self._listeners[event].append(listener)
        return self

    def _emit(self, event: VoiceEventName, value: object) -> None:
        for listener in list(self._listeners[event]):
            try:
                listener(value)
            except Exception:
                self._driver.log.exception("voice %s listener failed", event)

    def _closed(self) -> bool:
        return self.status in ("destroyed", "disconnected")

    def _spawn(self, coroutine: Awaitable[object]) -> None:
        async def run() -> None:
            try:
                await coroutine
            except Exception:
                self._driver.log.exception("voice task failed")

        task = asyncio.get_running_loop().create_task(run())
        self._tasks.add(task)
        task.add_done_callback(self._tasks.discard)

    def _cancel_timer(self) -> None:
        if self._timer is not None:
            self._timer.cancel()
            self._timer = None

    def _schedule(self, delay: float, action: Callable[[], None]) -> None:
        self._cancel_timer()
        self._timer = asyncio.get_running_loop().call_later(delay, action)

    async def wait_until_ready(self, timeout: float | None = None) -> VoiceConnection:
        if self.ready:
            return self
        if self._closed():
            raise VoiceError("the voice connection is closed", None, True)
        ready = asyncio.ensure_future(self._ready_event.wait())
        finished = asyncio.ensure_future(self._finished_event.wait())
        try:
            done, _ = await asyncio.wait({ready, finished}, timeout=timeout or self._timeout, return_when=asyncio.FIRST_COMPLETED)
        finally:
            ready.cancel()
            finished.cancel()
        if self.ready:
            return self
        if finished in done and self.disconnect_info is not None:
            raise VoiceError(self.disconnect_info.message, self.disconnect_info.code, True)
        raise VoiceError("the server did not answer the voice join in time")

    async def request(self) -> bool:
        self._schedule(self._timeout, self._ticket_timeout)
        return await self._driver.send_state(self.guild_id, self.channel_id, self.self_mute, self.self_deaf)

    def _ticket_timeout(self) -> None:
        self._timer = None
        if self.status == "connecting":
            self._finish("gave_up", None, "the server did not answer the voice join in time")
        elif self.status == "reconnecting":
            self._spawn(self._rejoin())

    async def accept(self, update: VoiceServerUpdate) -> None:
        if self._closed():
            return
        self._cancel_timer()
        if update["channel_id"] != self.channel_id:
            previous_channel = self.channel_id
            self.channel_id = update["channel_id"]
            self._emit("move", (previous_channel, update["channel_id"]))
        self._removed = False
        self._gateway_lost = False
        self._generation += 1
        generation = self._generation
        previous = self._session
        self._session = None
        self._ready_event.clear()
        if previous is not None:
            await previous.close()
        try:
            session = await self._driver.open(update)
        except Exception as error:
            if generation != self._generation:
                return
            self._driver.log.warning("voice ticket refused: %s", error)
            if self.status == "connecting":
                self._finish("refused", None, str(error))
                return
            self._lost()
            return
        if generation != self._generation or self._closed():
            await session.close()
            return
        self._session = session
        session.on_listeners(lambda count: self._emit("listeners", count))
        session.on_close(lambda by_client: self._session_closed(session, by_client))
        self.status = "ready"
        self._ready_event.set()
        self._emit("ready", self)

    def _session_closed(self, session: VoiceSession, by_client: bool) -> None:
        if not by_client and self._session is session:
            self._session = None
            self._ready_event.clear()
            self._lost()

    def refuse(self, refusal: VoiceStateRefused) -> None:
        if self._closed():
            return
        self._cancel_timer()
        code = refusal["code"]
        if code in TERMINAL_VOICE_CODES or self.status == "connecting":
            self._finish("refused", code, refusal["message"])
            return
        if code == ErrorCodes.RATE_LIMITED:
            self.status = "reconnecting"
            self._schedule(3.0, lambda: self._spawn(self._rejoin()))
            return
        if code == ErrorCodes.VOICE_RIGHTS_UNREADABLE:
            self.status = "reconnecting"
            if self._attempts:
                self._attempts.pop()
            self._schedule(self._unread_retry, lambda: self._spawn(self._rejoin()))
            return
        self._finish("refused", code, refusal["message"])

    def observe_removal(self) -> None:
        if not self._closed() and not self._gateway_lost:
            self._removed = True

    def gateway_lost(self) -> None:
        self._gateway_lost = True

    async def gateway_restored(self) -> None:
        if self._closed() or not self._gateway_lost:
            return
        self._gateway_lost = False
        self._removed = False
        if not self._auto_reconnect:
            self._finish("gave_up", None, "the gateway reconnected and automatic voice reconnection is off")
            return
        self.status = "reconnecting"
        self._emit("reconnecting", self)
        await self._rejoin()

    def _lost(self) -> None:
        if self._closed():
            return
        self.status = "reconnecting"
        self._emit("reconnecting", self)
        self._schedule(self._move_grace, self._after_grace)

    def _after_grace(self) -> None:
        self._timer = None
        if self.status != "reconnecting":
            return
        if self._removed:
            self._finish("removed", None, "the bot was removed from the voice channel")
            return
        if not self._driver.gateway_connected() or self._gateway_lost:
            self._gateway_lost = True
            return
        if not self._auto_reconnect:
            self._finish("gave_up", None, "the voice connection closed and automatic reconnection is off")
            return
        self._spawn(self._rejoin())

    async def _rejoin(self) -> None:
        now = time.monotonic()
        self._attempts = [at for at in self._attempts if now - at < RECONNECT_WINDOW]
        if len(self._attempts) >= self._max_reconnects:
            self._finish("gave_up", None, f"the voice connection failed {self._max_reconnects} times within a minute")
            return
        self._attempts.append(now)
        self.status = "reconnecting"
        if not await self.request():
            self._gateway_lost = True

    def _finish(self, reason: DisconnectReason, code: int | None, message: str) -> None:
        self._cancel_timer()
        self.status = "destroyed" if reason in ("left", "stopped") else "disconnected"
        self.disconnect_info = Disconnect(reason, code, message)
        session = self._session
        self._session = None
        self._ready_event.clear()
        if session is not None:
            self._spawn(session.close())
        if self._playback is not None:
            self._playback.set()
        self._finished_event.set()
        self._driver.forget(self)
        self._emit("disconnect", self.disconnect_info)

    async def send(self, packet: bytes) -> bool:
        session = self._session
        return False if session is None else await session.send(packet)

    async def set_mute(self, self_mute: bool) -> bool:
        self.self_mute = self_mute
        return await self._driver.send_state(self.guild_id, self.channel_id, self.self_mute, self.self_deaf)

    async def set_deaf(self, self_deaf: bool) -> bool:
        self.self_deaf = self_deaf
        return await self._driver.send_state(self.guild_id, self.channel_id, self.self_mute, self.self_deaf)

    async def move(self, channel_id: str) -> VoiceConnection:
        if channel_id == self.channel_id and self.ready:
            return self
        self.channel_id = channel_id
        self.status = "connecting"
        self._ready_event.clear()
        if not await self.request():
            self._finish("gave_up", None, "the gateway is not connected")
        return await self.wait_until_ready()

    def stop(self) -> None:
        if self._playback is not None:
            self._playback.set()

    @staticmethod
    async def _first(step: asyncio.Future[Any] | None, events: list[asyncio.Event], timeout: float | None = None) -> bool:
        waiters = [asyncio.ensure_future(event.wait()) for event in events]
        pending: set[asyncio.Future[Any]] = set(waiters)
        if step is not None:
            pending.add(step)
        try:
            await asyncio.wait(pending, timeout=timeout, return_when=asyncio.FIRST_COMPLETED)
        finally:
            for waiter in waiters:
                waiter.cancel()
        return any(event.is_set() for event in events)

    async def _resumed(self, events: list[asyncio.Event]) -> bool:
        while not self.ready:
            if self._closed() or any(event.is_set() for event in events):
                return False
            self._ready_event.clear()
            await self._first(None, [self._ready_event, self._finished_event, *events])
        return not any(event.is_set() for event in events)

    async def play(
        self,
        source: Iterable[bytes] | AsyncIterable[bytes],
        *,
        strict: bool = True,
        while_reconnecting: Literal["pause", "drop"] = "pause",
        stop: asyncio.Event | None = None,
    ) -> PlaybackResult:
        self.stop()
        halt = asyncio.Event()
        self._playback = halt
        events = [halt] if stop is None else [halt, stop]
        frames = sent = dropped = interruptions = 0
        aborted = False
        iterator = _frames(source)
        step: asyncio.Future[bytes] | None = None
        started = time.monotonic()
        scheduled = 0
        try:
            while True:
                if self._closed():
                    aborted = True
                    break
                step = asyncio.ensure_future(anext(iterator))
                if await self._first(step, events):
                    aborted = True
                    break
                try:
                    packet = step.result()
                except StopAsyncIteration:
                    break
                finally:
                    step = None
                if strict:
                    assert_bot_packet(packet, frames)
                delivered = False
                while not delivered:
                    if while_reconnecting == "pause" and not self.ready:
                        if not await self._resumed(events):
                            aborted = True
                            break
                        interruptions += 1
                        started = time.monotonic()
                        scheduled = 0
                    delivered = await self.send(packet)
                    if while_reconnecting == "drop" or self.ready:
                        break
                if aborted:
                    break
                if delivered:
                    sent += 1
                else:
                    dropped += 1
                frames += 1
                scheduled += 1
                due = started + scheduled * VoiceLimits.FRAME_MS / 1000 - time.monotonic()
                if due > 0 and await self._first(None, events, due):
                    aborted = True
                    break
        finally:
            if self._playback is halt:
                self._playback = None
            if step is not None and not step.done():
                step.cancel()
                await asyncio.gather(step, return_exceptions=True)
            await iterator.aclose()
        return PlaybackResult(frames, sent, dropped, aborted, interruptions)

    async def disconnect(self) -> bool:
        if self.status == "destroyed":
            return False
        sent = await self._driver.send_state(self.guild_id, None, False, False)
        self._finish("left", None, "the bot left the voice channel")
        return sent

    def destroy(self) -> None:
        if self.status != "destroyed":
            self._finish("stopped", None, "the voice connection was destroyed")

    def guild_left(self) -> None:
        if not self._closed():
            self._finish("guild_left", None, "the bot left the server or was removed from it")
