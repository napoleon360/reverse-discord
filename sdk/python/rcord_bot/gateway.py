from __future__ import annotations

import asyncio
import json
import logging
import random
import re
import time
from collections.abc import Awaitable, Callable
from dataclasses import dataclass
from typing import Any, Protocol, cast

from .constants import CloseCode, Opcode
from .errors import BuilderError, GatewayFatalError, HandshakeRefused, WebSocketClosed
from .models import GatewayBot, ReadyPayload
from .websocket import WebSocket

CLIENT_RESTART = 4000
NORMAL_CLOSURE = 1000
SHARD_BITS = 22

Connector = Callable[[str], Awaitable[Any]]
DispatchHandler = Callable[[str, Any], None]
DisconnectHandler = Callable[[int, str], None]
GuildFilter = Callable[[str], bool]


@dataclass(frozen=True)
class LinkSettings:
    url: str
    token: str
    intents: int
    connect: Connector | None
    logger: logging.Logger
    backoff_base: float = 1.0
    backoff_ceiling: float = 60.0


@dataclass(frozen=True)
class GatewayHooks:
    advice: Callable[[], Awaitable[GatewayBot]]
    dispatch: DispatchHandler
    shard_ready: Callable[[ReadyPayload], None]
    restored: Callable[[GuildFilter], None]
    restore_presence: Callable[[], None]
    lost: Callable[[GuildFilter], None]
    emit: DispatchHandler
    ready: Callable[[ReadyPayload], None]


class GatewayLink(Protocol):
    @property
    def session_id(self) -> str | None: ...

    @property
    def latency(self) -> float | None: ...

    @property
    def connected(self) -> bool: ...

    def connected_for(self, guild_id: str) -> bool: ...

    async def send(self, op: int, data: Any, guild_id: str | None = None) -> bool: ...

    async def run(self) -> None: ...

    def stop(self) -> None: ...


@dataclass(frozen=True)
class CloseDecision:
    kind: str
    wait: float | None = None
    reason: str = ""


def backoff_delay(attempt: int, base: float = 1.0, ceiling: float = 60.0, rng: Callable[[], float] = random.random) -> float:
    top = min(ceiling, base * 2 ** min(attempt, 30))
    return top / 2 + rng() * top / 2


def shard_index(guild_id: str | int, num_shards: int) -> int:
    if num_shards < 1:
        raise BuilderError("the number of shards is a whole number, 1 or more")
    return (int(guild_id) >> SHARD_BITS) % num_shards


class IdentifyGate:
    def __init__(self, lanes: int, interval: float) -> None:
        self.lanes = max(1, lanes)
        self.interval = interval
        self._locks: dict[int, asyncio.Lock] = {}
        self._last: dict[int, float] = {}

    async def enter(self, shard_id: int) -> None:
        lane = shard_id % self.lanes
        lock = self._locks.setdefault(lane, asyncio.Lock())
        await lock.acquire()
        try:
            last = self._last.get(lane)
            if last is not None:
                await asyncio.sleep(max(0.0, last + self.interval - time.monotonic()))
        except BaseException:
            lock.release()
            raise

    def leave(self, shard_id: int, sent: bool) -> None:
        lane = shard_id % self.lanes
        if sent:
            self._last[lane] = time.monotonic()
        self._locks[lane].release()


def close_decision(code: int, reason: str) -> CloseDecision:
    if code == CloseCode.TOO_MANY_SESSIONS:
        told = f"{reason} (close 4014)" if "shard" in reason else "two gateway sessions are already open for this bot (close 4014)"
        return CloseDecision("fatal", reason=told)
    if code in (CloseCode.SHARD_REFUSED, CloseCode.SHARD_REPLACED):
        return CloseDecision("fatal", reason=f"{reason or 'the gateway refused this shard'} (close {code})")
    if code in (CloseCode.RECONNECT_BACKOFF, CloseCode.SHARD_CONFLICT):
        matched = re.search(r"retry_after=(\d+)", reason)
        return CloseDecision("identify", wait=float(matched.group(1)) if matched else None)
    return CloseDecision("resume")


class GatewayConnection:
    def __init__(
        self,
        url: str,
        token: str,
        intents: int,
        on_dispatch: DispatchHandler,
        *,
        connect: Connector | None = None,
        logger: logging.Logger | None = None,
        backoff_base: float = 1.0,
        backoff_ceiling: float = 60.0,
        on_disconnect: DisconnectHandler | None = None,
        shard: tuple[int, int] | None = None,
        gate: IdentifyGate | None = None,
    ) -> None:
        self.url = url
        self._token = token
        self._intents = intents
        self._on_dispatch = on_dispatch
        self._connect = connect or WebSocket.connect
        self._log = logger or logging.getLogger("rcord_bot")
        self._backoff_base = backoff_base
        self._backoff_ceiling = backoff_ceiling
        self.session_id: str | None = None
        self.sequence: int | None = None
        self._last_auth: str | None = None
        self._acknowledged = True
        self._attempt = 0
        self._stopped = False
        self._socket: Any = None
        self._on_disconnect = on_disconnect
        self.shard = shard
        self._gate = gate
        self._in_gate = False
        self._beat_sent: float | None = None
        self.latency: float | None = None
        self.last_close: tuple[int, str] | None = None

    @property
    def connected(self) -> bool:
        return self._socket is not None

    def connected_for(self, guild_id: str) -> bool:
        return self.connected

    @property
    def stopped(self) -> bool:
        return self._stopped

    def stop(self) -> None:
        self._stopped = True
        if self._socket is not None:
            self._socket.abort()

    async def _enter_gate(self) -> None:
        if self._gate is None or self.shard is None or (self.session_id is not None and self.sequence is not None):
            return
        await self._gate.enter(self.shard[0])
        self._in_gate = True

    def _leave_gate(self, sent: bool) -> None:
        if self._gate is not None and self.shard is not None and self._in_gate:
            self._in_gate = False
            self._gate.leave(self.shard[0], sent)

    async def run(self) -> None:
        self._stopped = False
        try:
            await self._keep_connected()
        finally:
            self._leave_gate(False)

    async def _keep_connected(self) -> None:
        while not self._stopped:
            await self._enter_gate()
            try:
                socket = await self._connect(self.url)
            except HandshakeRefused as refused:
                self._leave_gate(False)
                if 400 <= refused.status < 500:
                    raise GatewayFatalError(f"{refused} (use https:// and wss:// outside this machine)", None) from refused
                delay = backoff_delay(self._attempt, self._backoff_base, self._backoff_ceiling)
                self._attempt += 1
                self._log.warning("%s, retrying in %.1f s", refused, delay)
                await asyncio.sleep(delay)
                continue
            except (OSError, ConnectionError, asyncio.TimeoutError) as error:
                self._leave_gate(False)
                delay = backoff_delay(self._attempt, self._backoff_base, self._backoff_ceiling)
                self._attempt += 1
                self._log.warning("gateway unreachable (%s), retrying in %.1f s", error, delay)
                await asyncio.sleep(delay)
                continue
            self._socket = socket
            decision = await self._session(socket)
            self._socket = None
            self._leave_gate(False)
            if self._stopped:
                return
            code, reason = self.last_close or (1006, "")
            if self._on_disconnect is not None:
                try:
                    self._on_disconnect(code, reason)
                except Exception:
                    self._log.exception("disconnect listener failed")
            if decision.kind == "fatal":
                raise GatewayFatalError(decision.reason, code)
            if decision.kind == "identify":
                self.session_id = None
                self.sequence = None
            delay = decision.wait if decision.wait is not None else backoff_delay(self._attempt, self._backoff_base, self._backoff_ceiling)
            self._attempt += 1
            self._log.warning("gateway closed, reconnecting in %.1f s", delay)
            await asyncio.sleep(delay)

    async def _send(self, socket: Any, op: int, data: Any) -> None:
        await socket.send_text(json.dumps({"op": op, "d": data}))

    async def send(self, op: int, data: Any, guild_id: str | None = None) -> bool:
        socket = self._socket
        if socket is None:
            return False
        await self._send(socket, op, data)
        return True

    async def _identify(self, socket: Any) -> None:
        self._last_auth = "identify"
        identity: dict[str, Any] = {"token": f"Bot {self._token}", "intents": self._intents}
        if self.shard is not None:
            identity["shard"] = list(self.shard)
        await self._send(socket, Opcode.IDENTIFY, identity)
        self._leave_gate(True)

    async def _authenticate(self, socket: Any) -> None:
        if self.session_id is not None and self.sequence is not None:
            self._last_auth = "resume"
            await self._send(socket, Opcode.RESUME, {"token": f"Bot {self._token}", "session_id": self.session_id, "seq": self.sequence})
            return
        await self._identify(socket)

    async def _heartbeat(self, socket: Any, interval: float) -> None:
        await asyncio.sleep(interval * random.random())
        while True:
            if not self._acknowledged:
                self._log.warning("heartbeat not acknowledged, reconnecting")
                socket.abort()
                return
            self._acknowledged = False
            self._beat_sent = time.monotonic()
            await self._send(socket, Opcode.HEARTBEAT, self.sequence)
            await asyncio.sleep(interval)

    async def _session(self, socket: Any) -> CloseDecision:
        beat: asyncio.Task[None] | None = None
        try:
            while True:
                frame = json.loads(await socket.recv())
                op = frame.get("op")
                if op == Opcode.HELLO:
                    hello = cast("dict[str, Any]", frame.get("d") or {})
                    interval = float(hello.get("heartbeat_interval", 45_000)) / 1000
                    if beat is not None:
                        beat.cancel()
                    self._acknowledged = True
                    beat = asyncio.create_task(self._heartbeat(socket, interval))
                    await self._authenticate(socket)
                elif op == Opcode.HEARTBEAT:
                    await self._send(socket, Opcode.HEARTBEAT, self.sequence)
                elif op == Opcode.HEARTBEAT_ACK:
                    self._acknowledged = True
                    if self._beat_sent is not None:
                        self.latency = time.monotonic() - self._beat_sent
                        self._beat_sent = None
                elif op == Opcode.RECONNECT:
                    await socket.close(CLIENT_RESTART, "server asked to reconnect")
                    self.last_close = (CLIENT_RESTART, "server asked to reconnect")
                    return CloseDecision("resume")
                elif op == Opcode.INVALID_SESSION:
                    if self._last_auth != "resume":
                        await socket.close(NORMAL_CLOSURE, "token refused")
                        return CloseDecision("fatal", reason="the gateway refused the bot token (invalid session)")
                    if self._gate is not None:
                        await socket.close(CLIENT_RESTART, "session expired")
                        self.last_close = (CLIENT_RESTART, "session expired")
                        return CloseDecision("identify")
                    self.session_id = None
                    self.sequence = None
                    await asyncio.sleep(1 + random.random() * 2)
                    await self._identify(socket)
                elif op == Opcode.DISPATCH:
                    self._dispatch(frame)
        except WebSocketClosed as closed:
            self.last_close = (closed.code, closed.reason)
            return close_decision(closed.code, closed.reason)
        finally:
            if beat is not None:
                beat.cancel()

    def _dispatch(self, frame: dict[str, Any]) -> None:
        if isinstance(frame.get("s"), int):
            self.sequence = frame["s"]
        event = frame.get("t") or ""
        data = frame.get("d")
        if event == "READY":
            ready = cast("dict[str, Any]", data or {})
            self.session_id = ready.get("session_id")
            self._attempt = 0
        elif event == "RESUMED":
            self._attempt = 0
        try:
            self._on_dispatch(event, data)
        except Exception:
            self._log.exception("listener for %s failed", event)
