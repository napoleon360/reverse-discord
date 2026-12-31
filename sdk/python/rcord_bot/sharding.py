from __future__ import annotations

import asyncio
import math
from collections.abc import Sequence
from dataclasses import dataclass, field
from typing import Any, Literal, Unpack, cast

from .cache import BotCache
from .client import BotOptions, RcordBot
from .constants import CloseCode, Opcode
from .errors import BuilderError, GatewayFatalError, RateLimitError, RcordNetworkError, ServerError
from .gateway import GatewayConnection, GatewayHooks, GatewayLink, GuildFilter, IdentifyGate, LinkSettings, backoff_delay, shard_index
from .models import GatewayBot, ReadyPayload

IDENTIFY_INTERVAL = 5.25
LARGE_MEMBERS = 50_000

ShardStatus = Literal["waiting", "ready", "reconnecting", "stopped"]


@dataclass(frozen=True)
class ShardInfo:
    id: int
    status: ShardStatus
    latency: float | None
    guilds: int


@dataclass(frozen=True)
class ShardPlan:
    count: int | None
    ids: tuple[int, ...] | None
    interval: float


@dataclass
class _Shard:
    id: int
    connection: GatewayConnection
    status: ShardStatus = "waiting"
    guilds: set[str] = field(default_factory=set[str])
    ready: ReadyPayload | None = None


def _shard_ids(count: int, wanted: Sequence[int] | None) -> tuple[int, ...]:
    if count < 1:
        raise BuilderError("shard_count is a whole number, 1 or more")
    ids = tuple(range(count)) if wanted is None else tuple(wanted)
    if not ids or len(set(ids)) != len(ids) or any(shard_id < 0 or shard_id >= count for shard_id in ids):
        raise BuilderError(f"shard_ids holds distinct whole numbers from 0 to {count - 1}")
    return ids


class ShardGroup:
    def __init__(self, link: LinkSettings, hooks: GatewayHooks, plan: ShardPlan) -> None:
        self._link = link
        self._hooks = hooks
        self._plan = plan
        self._log = link.logger
        self._shards: dict[int, _Shard] = {}
        self._stopped = True
        self._announced = False
        self._carrier: int | None = None
        self._ended: asyncio.Future[None] | None = None
        self.count = 0

    @property
    def session_id(self) -> str | None:
        return None

    @property
    def infos(self) -> list[ShardInfo]:
        return [ShardInfo(shard.id, shard.status, shard.connection.latency, len(shard.guilds)) for shard in self._shards.values()]

    @property
    def latency(self) -> float | None:
        known = [shard.connection.latency for shard in self._shards.values() if shard.connection.latency is not None]
        return sum(known) / len(known) if known else None

    @property
    def connected(self) -> bool:
        return any(self._live(shard) for shard in self._shards.values())

    @staticmethod
    def _live(shard: _Shard) -> bool:
        return shard.status == "ready" and shard.connection.connected

    def _shard_of(self, guild_id: str) -> _Shard | None:
        return self._shards.get(shard_index(guild_id, self.count)) if self.count else None

    def connected_for(self, guild_id: str) -> bool:
        shard = self._shard_of(guild_id)
        return shard is not None and self._live(shard)

    async def send(self, op: int, data: Any, guild_id: str | None = None) -> bool:
        if guild_id is not None:
            target = self._shard_of(guild_id)
            return target is not None and self._live(target) and await target.connection.send(op, data)
        if op != Opcode.PRESENCE_UPDATE:
            return False
        ordered = sorted(self._shards.values(), key=lambda shard: shard.id != self._carrier)
        carrier = next((shard for shard in ordered if self._live(shard)), None)
        self._carrier = None if carrier is None else carrier.id
        return carrier is not None and await carrier.connection.send(op, data)

    async def run(self) -> None:
        self._stopped = False
        self._announced = False
        self._carrier = None
        self._shards.clear()
        self.count = 0
        ended: asyncio.Future[None] = asyncio.get_running_loop().create_future()
        self._ended = ended
        work = asyncio.create_task(self._drive_all())
        try:
            await asyncio.wait({work, ended}, return_when=asyncio.FIRST_COMPLETED)
            if ended.done():
                ended.result()
            else:
                work.result()
        finally:
            self._end(None)
            work.cancel()
            await asyncio.gather(work, return_exceptions=True)

    async def _drive_all(self) -> None:
        advice = await self._advice()
        count = self._plan.count or advice["shards"]
        ids = _shard_ids(count, self._plan.ids)
        limit = advice["session_start_limit"]
        if limit["remaining"] < len(ids):
            wait = math.ceil(limit["reset_after"] / 1000)
            raise GatewayFatalError(f"{len(ids)} shard(s) to start but {limit['remaining']} session start(s) left: retry in {wait} s", None)
        gate = IdentifyGate(limit["max_concurrency"], self._plan.interval)
        self.count = count
        for shard_id in ids:
            self._shards[shard_id] = self._shard(shard_id, gate)
        async with asyncio.TaskGroup() as group:
            for shard in list(self._shards.values()):
                group.create_task(self._drive(shard))

    async def _advice(self) -> GatewayBot:
        attempt = 0
        while True:
            try:
                return await self._hooks.advice()
            except (RcordNetworkError, ServerError, RateLimitError) as error:
                delay = backoff_delay(attempt, self._link.backoff_base, self._link.backoff_ceiling)
                attempt += 1
                self._log.warning("the instance does not say how many shards to start (%s), retrying in %.1f s", error, delay)
                await asyncio.sleep(delay)

    def _shard(self, shard_id: int, gate: IdentifyGate) -> _Shard:
        connection = GatewayConnection(
            self._link.url,
            self._link.token,
            self._link.intents,
            lambda event, data: self._dispatch(shard_id, event, data),
            connect=self._link.connect,
            logger=self._log,
            backoff_base=self._link.backoff_base,
            backoff_ceiling=self._link.backoff_ceiling,
            on_disconnect=lambda code, reason: self._lost(shard_id, code, reason),
            shard=(shard_id, self.count),
            gate=gate,
        )
        return _Shard(shard_id, connection)

    async def _drive(self, shard: _Shard) -> None:
        try:
            await shard.connection.run()
        except GatewayFatalError as error:
            self._failed(shard, error, error.close_code in (CloseCode.SHARD_REFUSED, CloseCode.SHARD_REPLACED))
        except Exception as error:
            self._log.exception("shard %d failed", shard.id)
            self._failed(shard, GatewayFatalError(f"shard {shard.id} failed: {error}", None), True)

    def _covers(self, shard_id: int) -> GuildFilter:
        return lambda guild_id: shard_index(guild_id, self.count) == shard_id

    def _dispatch(self, shard_id: int, event: str, data: Any) -> None:
        if self._stopped:
            return
        shard = self._shards[shard_id]
        place = [shard_id, self.count]
        if event == "READY":
            ready = cast("ReadyPayload", {**data, "shard": place})
            shard.status = "ready"
            shard.guilds = {guild["id"] for guild in ready["guilds"]}
            if not self._announced:
                shard.ready = ready
            self._hooks.shard_ready(ready)
            self._restore(shard_id)
            self._hooks.emit("SHARD_READY", {"shard": place, "ready": ready})
            self._settle()
            return
        if event == "RESUMED":
            shard.status = "ready"
            self._restore(shard_id)
            self._hooks.emit("SHARD_RESUMED", {"shard": place})
            self._hooks.emit("RESUMED", data)
            return
        if event == "GUILD_CREATE":
            shard.guilds.add(data["guild"]["id"])
        elif event == "GUILD_DELETE":
            shard.guilds.discard(data["id"])
        self._hooks.dispatch(event, data)

    def _restore(self, shard_id: int) -> None:
        self._hooks.restored(self._covers(shard_id))
        if self._carrier is None or self._carrier == shard_id:
            self._hooks.restore_presence()

    def _lost(self, shard_id: int, code: int, reason: str) -> None:
        if self._stopped:
            return
        shard = self._shards[shard_id]
        if shard.status == "ready":
            shard.status = "reconnecting"
        self._hooks.lost(self._covers(shard_id))
        if self._carrier == shard_id:
            self._carrier = None
            self._hooks.restore_presence()
        self._hooks.emit("SHARD_DISCONNECT", {"shard": [shard_id, self.count], "code": code, "reason": reason})

    def _failed(self, shard: _Shard, error: GatewayFatalError, alone: bool) -> None:
        if self._stopped:
            return
        shard.status = "stopped"
        shard.guilds.clear()
        shard.ready = None
        if not alone or all(other.status == "stopped" for other in self._shards.values()):
            self._end(error)
            return
        self._log.error("shard %d stopped, the others go on: %s", shard.id, error)
        self._hooks.emit("SHARD_ERROR", {"shard": [shard.id, self.count], "error": error})
        self._settle()

    def _settle(self) -> None:
        shards = list(self._shards.values())
        if self._announced or any(shard.ready is None and shard.status != "stopped" for shard in shards):
            return
        listed = [shard.ready for shard in shards if shard.ready is not None]
        if not listed:
            return
        self._announced = True
        for shard in shards:
            shard.ready = None
        whole = cast("ReadyPayload", {key: value for key, value in listed[0].items() if key != "shard"})
        whole["guilds"] = [guild for ready in listed for guild in ready["guilds"]]
        whole["channels"] = [channel for ready in listed for channel in ready.get("channels", [])]
        whole["voice_states"] = [state for ready in listed for state in ready.get("voice_states", [])]
        self._hooks.ready(whole)

    def _end(self, error: GatewayFatalError | None) -> None:
        self._stopped = True
        self._carrier = None
        for shard in self._shards.values():
            shard.status = "stopped"
            shard.connection.stop()
        ended = self._ended
        if ended is None or ended.done() or ended.get_loop().is_closed():
            return
        if error is None:
            ended.set_result(None)
        else:
            ended.set_exception(error)

    def stop(self) -> None:
        self._end(None)


class ShardedBotClient(RcordBot):
    def __init__(
        self,
        token: str,
        base_url: str,
        *,
        shard_count: int | None,
        shard_ids: Sequence[int] | None = None,
        identify_interval: float = IDENTIFY_INTERVAL,
        **options: Unpack[BotOptions],
    ) -> None:
        ids = None if shard_ids is None else tuple(shard_ids)
        if shard_count is not None:
            _shard_ids(shard_count, ids)
        self._plan = ShardPlan(shard_count, ids, identify_interval)
        self._group: ShardGroup | None = None
        options.setdefault("max_cached_members", LARGE_MEMBERS)
        super().__init__(token, base_url, **options)

    def _create_cache(self, enabled: bool, max_members: int) -> BotCache:
        return BotCache(self.api, enabled=enabled, max_guilds=10_000, max_channels=100_000, max_roles=100_000, max_members=max_members)

    def _create_link(self, link: LinkSettings, hooks: GatewayHooks) -> GatewayLink:
        self._group = ShardGroup(link, hooks, self._plan)
        return self._group

    @property
    def shard_count(self) -> int:
        return 0 if self._group is None else self._group.count

    @property
    def shards(self) -> list[ShardInfo]:
        return [] if self._group is None else self._group.infos

    @property
    def latencies(self) -> dict[int, float | None]:
        return {shard.id: shard.latency for shard in self.shards}

    def shard_of(self, guild_id: str) -> int:
        if self.shard_count == 0:
            raise RuntimeError("the number of shards is known once start() has asked the server")
        return shard_index(guild_id, self.shard_count)


class AutoShardedClient(ShardedBotClient):
    def __init__(self, token: str, base_url: str, *, shard_count: int | None = None, identify_interval: float = IDENTIFY_INTERVAL, **options: Unpack[BotOptions]) -> None:
        super().__init__(token, base_url, shard_count=shard_count, identify_interval=identify_interval, **options)
