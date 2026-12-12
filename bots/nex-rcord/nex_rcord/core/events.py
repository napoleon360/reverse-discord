from __future__ import annotations

import asyncio
import heapq
import itertools
import logging
import time
from collections.abc import Awaitable, Callable, Mapping
from dataclasses import dataclass, field
from typing import Any, cast

from rcord_bot.constants import RCORD_EPOCH_MS

from .ownership import CORE, OwnedList, Rank, Restore

TICK_SECONDS = 1.0
HUSH_SECONDS = 60.0


def snowflake_ms(identifier: str) -> int | None:
    try:
        value = int(identifier)
    except ValueError:
        return None
    return (value >> 22) + RCORD_EPOCH_MS if value > 0 else None


@dataclass
class MemberJoin:
    guild_id: str
    user_id: str
    username: str
    display_name: str
    bot: bool
    avatar_url: str | None = None
    stopped: bool = False
    verification_pending: bool = False
    raid: bool = False

    @property
    def created_ms(self) -> int | None:
        return snowflake_ms(self.user_id)


@dataclass(frozen=True)
class MemberLeave:
    guild_id: str
    user_id: str
    username: str | None = None
    quiet: bool = False


@dataclass(frozen=True)
class MessageEdit:
    guild_id: str
    channel_id: str
    message_id: str
    content: str
    thread_id: str | None = None
    spoiler: bool = False


@dataclass(frozen=True)
class MemberVerified:
    guild_id: str
    user_id: str


@dataclass(frozen=True)
class VoiceChange:
    guild_id: str
    user_id: str
    channel_id: str | None
    bot: bool = False


def _text(data: Mapping[str, Any], key: str) -> str | None:
    value: object = data.get(key)
    return value if isinstance(value, str) and value else None


def join_event(payload: object) -> MemberJoin | None:
    if not isinstance(payload, Mapping):
        return None
    data = cast("Mapping[str, Any]", payload)
    guild_id = _text(data, "guild_id")
    user: object = data.get("user")
    if guild_id is None or not isinstance(user, Mapping):
        return None
    details = cast("Mapping[str, Any]", user)
    user_id = _text(details, "id")
    if user_id is None:
        return None
    username = _text(details, "username") or user_id
    return MemberJoin(guild_id, user_id, username, _text(details, "display_name") or username, details.get("bot") is True, _text(details, "avatar_url"))


def leave_event(payload: object) -> MemberLeave | None:
    if not isinstance(payload, Mapping):
        return None
    data = cast("Mapping[str, Any]", payload)
    guild_id = _text(data, "guild_id")
    user_id = _text(data, "user_id")
    if guild_id is None or user_id is None:
        return None
    return MemberLeave(guild_id, user_id)


def edit_event(payload: object) -> MessageEdit | None:
    if not isinstance(payload, Mapping):
        return None
    data = cast("Mapping[str, Any]", payload)
    guild_id = _text(data, "guild_id")
    channel_id = _text(data, "channel_id")
    message_id = _text(data, "id")
    content: object = data.get("content")
    if guild_id is None or channel_id is None or message_id is None or not isinstance(content, str) or data.get("edited") is False:
        return None
    return MessageEdit(guild_id, channel_id, message_id, content, _text(data, "thread_id"), data.get("spoiler") is True)


def voice_event(payload: object) -> VoiceChange | None:
    if not isinstance(payload, Mapping):
        return None
    data = cast("Mapping[str, Any]", payload)
    guild_id = _text(data, "guild_id")
    user_id = _text(data, "user_id")
    if guild_id is None or user_id is None:
        return None
    return VoiceChange(guild_id, user_id, _text(data, "channel_id"), data.get("bot") is True)


JoinHandler = Callable[[MemberJoin], Awaitable[None]]
LeaveHandler = Callable[[MemberLeave], Awaitable[None]]
EditHandler = Callable[[MessageEdit], Awaitable[None]]
VerifiedHandler = Callable[[MemberVerified], Awaitable[None]]
VoiceHandler = Callable[[VoiceChange], Awaitable[None]]
Job = Callable[[], Awaitable[None]]


@dataclass
class _Periodic:
    name: str
    every: float
    job: Job
    due: float = 0.0


@dataclass(order=True)
class _Once:
    due: float
    order: int
    name: str = field(compare=False)
    job: Job = field(compare=False)


class EventHub:
    def __init__(self, clock: Callable[[], float] = time.time, logger: logging.Logger | None = None) -> None:
        self._clock = clock
        self._log = logger or logging.getLogger("nex.events")
        self.owner = CORE
        self._joins: OwnedList[tuple[str, JoinHandler]] = OwnedList()
        self._leaves: OwnedList[tuple[str, LeaveHandler]] = OwnedList()
        self._edits: OwnedList[tuple[str, EditHandler]] = OwnedList()
        self._verified: OwnedList[tuple[str, VerifiedHandler]] = OwnedList()
        self._voice: OwnedList[tuple[str, VoiceHandler]] = OwnedList()
        self._periodic: OwnedList[_Periodic] = OwnedList()
        self._once: list[_Once] = []
        self._order = itertools.count()
        self._ticking = False
        self._hushed: dict[tuple[str, str], float] = {}

    def on_join(self, name: str, handler: JoinHandler) -> None:
        self._joins.add(self.owner, (name, handler))

    def on_leave(self, name: str, handler: LeaveHandler) -> None:
        self._leaves.add(self.owner, (name, handler))

    def on_edit(self, name: str, handler: EditHandler) -> None:
        self._edits.add(self.owner, (name, handler))

    def on_verified(self, name: str, handler: VerifiedHandler) -> None:
        self._verified.add(self.owner, (name, handler))

    def on_voice(self, name: str, handler: VoiceHandler) -> None:
        self._voice.add(self.owner, (name, handler))

    def every(self, name: str, seconds: float, job: Job) -> None:
        if seconds < TICK_SECONDS:
            raise ValueError("a periodic job runs at most once per tick")
        self._periodic.add(self.owner, _Periodic(name, seconds, job))

    def later(self, name: str, seconds: float, job: Job) -> None:
        heapq.heappush(self._once, _Once(self._clock() + max(0.0, seconds), next(self._order), name, job))

    def forget(self, owner: str) -> Restore:
        restores = [lists.forget(owner) for lists in (self._joins, self._leaves, self._edits, self._verified, self._voice)]
        restores.append(self._periodic.forget(owner))

        def restore() -> None:
            for step in restores:
                step()

        return restore

    def reorder(self, rank: Rank) -> None:
        for lists in (self._joins, self._leaves, self._edits, self._verified, self._voice):
            lists.reorder(rank)
        self._periodic.reorder(rank)

    @property
    def registered(self) -> dict[str, list[str]]:
        return {
            "join": [name for name, _ in self._joins],
            "leave": [name for name, _ in self._leaves],
            "edit": [name for name, _ in self._edits],
            "verified": [name for name, _ in self._verified],
            "voice": [name for name, _ in self._voice],
            "periodic": [entry.name for entry in self._periodic],
        }

    @property
    def pending_once(self) -> int:
        return len(self._once)

    async def _guarded(self, kind: str, name: str, work: Awaitable[None]) -> None:
        try:
            await work
        except Exception:
            self._log.exception("%s handler %s failed", kind, name)

    async def member_joined(self, event: MemberJoin) -> None:
        for name, handler in self._joins:
            if event.stopped:
                return
            await self._guarded("join", name, handler(event))

    def hush(self, guild_id: str, user_id: str) -> None:
        now = self._clock()
        self._hushed = {key: until for key, until in self._hushed.items() if until > now}
        self._hushed[(guild_id, user_id)] = now + HUSH_SECONDS

    async def member_left(self, event: MemberLeave) -> None:
        until = self._hushed.pop((event.guild_id, event.user_id), None)
        if until is not None and until > self._clock() and not event.quiet:
            event = MemberLeave(event.guild_id, event.user_id, event.username, True)
        for name, handler in self._leaves:
            await self._guarded("leave", name, handler(event))

    async def message_edited(self, event: MessageEdit) -> None:
        for name, handler in self._edits:
            await self._guarded("edit", name, handler(event))

    async def member_verified(self, event: MemberVerified) -> None:
        for name, handler in self._verified:
            await self._guarded("verified", name, handler(event))

    async def voice_changed(self, event: VoiceChange) -> None:
        for name, handler in self._voice:
            await self._guarded("voice", name, handler(event))

    async def tick(self) -> None:
        if self._ticking:
            return
        self._ticking = True
        try:
            now = self._clock()
            for entry in self._periodic:
                if entry.due <= now:
                    entry.due = now + entry.every
                    await self._guarded("periodic", entry.name, entry.job())
            while self._once and self._once[0].due <= self._clock():
                once = heapq.heappop(self._once)
                await self._guarded("delayed", once.name, once.job())
        finally:
            self._ticking = False

    async def run(self, stop: asyncio.Event) -> None:
        while not stop.is_set():
            await self.tick()
            try:
                await asyncio.wait_for(stop.wait(), TICK_SECONDS)
            except asyncio.TimeoutError:
                continue
