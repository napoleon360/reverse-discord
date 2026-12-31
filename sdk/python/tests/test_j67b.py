from __future__ import annotations

import asyncio
import dataclasses
import inspect
import json
import logging
import time
import unittest
from collections.abc import Callable
from pathlib import Path
from typing import Any, cast

from rcord_bot import (
    AutoShardedClient,
    BuilderError,
    CloseCode,
    GatewayFatalError,
    GatewayHooks,
    GatewayLink,
    IdentifyGate,
    LinkSettings,
    Opcode,
    RcordBot,
    RcordNetworkError,
    ServerError,
    ShardedBotClient,
    close_decision,
    shard_index,
)
from rcord_bot.client import BotOptions
from rcord_bot.errors import WebSocketClosed
from rcord_bot.models import GatewayBot

VECTORS = Path(__file__).resolve().parents[3] / "docs" / "protocol" / "sharding-vectors.json"
TOKEN = "jeton"
EVEN = str(8 << 22)
ODD = str(9 << 22)
QUIET = logging.getLogger("rcord_bot.quiet")
QUIET.setLevel(logging.CRITICAL + 1)
INTENTS = 513


class FakeSocket:
    def __init__(self) -> None:
        self.incoming: asyncio.Queue[object] = asyncio.Queue()
        self.sent: list[dict[str, Any]] = []
        self.opened_at = time.monotonic()
        self.closed_with: int | None = None
        self.aborted = False
        self.told = asyncio.Event()

    def frame(self, value: dict[str, Any]) -> None:
        self.incoming.put_nowait(json.dumps(value))

    def event(self, name: str, data: object, seq: int) -> None:
        self.frame({"op": Opcode.DISPATCH, "t": name, "s": seq, "d": data})

    def drop(self, code: int, reason: str = "") -> None:
        self.incoming.put_nowait(WebSocketClosed(code, reason))

    async def hello(self) -> dict[str, Any]:
        self.told.clear()
        self.frame({"op": Opcode.HELLO, "d": {"heartbeat_interval": 60_000}})
        await asyncio.wait_for(self.told.wait(), 5)
        return self.sent[-1]

    def ready(self, guilds: list[str]) -> None:
        identify = next(frame for frame in self.sent if frame["op"] == Opcode.IDENTIFY)
        shard = identify["d"].get("shard")
        data: dict[str, Any] = {
            "session_id": f"s{'x' if shard is None else shard[0]}",
            "user": {"id": "900", "username": "robot"},
            "guilds": [{"id": guild, "name": f"g{guild}", "owner_id": "1"} for guild in guilds],
            "channels": [{"id": f"{guild}1", "guild_id": guild, "name": "salon", "kind": "text"} for guild in guilds],
            "application": {"id": "7", "intents": INTENTS, "sessions": 1},
        }
        if shard is not None:
            data["shard"] = shard
        self.event("READY", data, 1)

    async def send_text(self, text: str) -> None:
        self.sent.append(json.loads(text))
        self.told.set()

    async def recv(self) -> str:
        item = await self.incoming.get()
        if isinstance(item, WebSocketClosed):
            raise item
        return str(item)

    async def close(self, code: int = 1000, reason: str = "") -> None:
        self.closed_with = code

    def abort(self) -> None:
        self.aborted = True
        self.incoming.put_nowait(WebSocketClosed(1006, "aborted"))


class Instance:
    def __init__(self, shards: int, **limit: int) -> None:
        self.sockets: list[FakeSocket] = []
        self.asked: list[str] = []
        self.advice = {
            "url": "/gateway",
            "shards": shards,
            "session_start_limit": {"total": 1_000, "remaining": 1_000, "reset_after": 0, "max_concurrency": 2, **limit},
        }

    async def connect(self, url: str) -> FakeSocket:
        socket = FakeSocket()
        self.sockets.append(socket)
        return socket

    def transport(self, method: str, url: str, data: bytes | None, headers: dict[str, str], timeout: float) -> tuple[int, dict[str, str], str]:
        self.asked.append(url)
        return 200, {"content-type": "application/json"}, json.dumps(self.advice)

    async def count(self, wanted: int) -> list[FakeSocket]:
        await until(lambda: len(self.sockets) >= wanted)
        return self.sockets


async def until(check: Callable[[], bool]) -> None:
    async def wait() -> None:
        while not check():
            await asyncio.sleep(0.001)

    await asyncio.wait_for(wait(), 5)


def quick(link: LinkSettings) -> LinkSettings:
    return dataclasses.replace(link, backoff_base=0.001, backoff_ceiling=0.002)


class Sharded(ShardedBotClient):
    def _create_link(self, link: LinkSettings, hooks: GatewayHooks) -> GatewayLink:
        return super()._create_link(quick(link), hooks)


class Automatic(AutoShardedClient):
    def _create_link(self, link: LinkSettings, hooks: GatewayHooks) -> GatewayLink:
        return super()._create_link(quick(link), hooks)


class Alone(RcordBot):
    def _create_link(self, link: LinkSettings, hooks: GatewayHooks) -> GatewayLink:
        return super()._create_link(quick(link), hooks)


class ShardIndexTest(unittest.TestCase):
    def test_the_shard_of_a_server_follows_the_shared_examples(self) -> None:
        cases = cast("list[dict[str, Any]]", json.loads(VECTORS.read_text(encoding="utf-8"))["cases"])
        self.assertGreaterEqual(len(cases), 10)
        for case in cases:
            self.assertEqual(shard_index(case["guild_id"], case["num_shards"]), case["shard_id"], case)
        with self.assertRaises(BuilderError):
            shard_index("1", 0)

    def test_the_options_of_a_sharded_client_are_those_of_a_robot(self) -> None:
        parameters = inspect.signature(RcordBot.__init__).parameters.values()
        named = {parameter.name for parameter in parameters if parameter.kind is inspect.Parameter.KEYWORD_ONLY}
        self.assertEqual(named, set(BotOptions.__annotations__))

    def test_wrong_shard_settings_are_refused_before_the_start(self) -> None:
        for count, ids in ((0, None), (2, [2]), (2, []), (2, [1, 1])):
            with self.assertRaises(BuilderError):
                ShardedBotClient(TOKEN, "http://127.0.0.1:9", shard_count=count, shard_ids=ids)

    def test_the_new_close_codes_say_what_to_do(self) -> None:
        self.assertEqual(close_decision(CloseCode.SHARD_CONFLICT, "close them first, retry_after=5").wait, 5.0)
        self.assertEqual(close_decision(CloseCode.SHARD_REPLACED, "taken").kind, "fatal")
        self.assertIn("runs with shard", close_decision(CloseCode.TOO_MANY_SESSIONS, "this bot already runs with shard").reason)
        self.assertIn("two gateway sessions", close_decision(CloseCode.TOO_MANY_SESSIONS, "").reason)


class ShardedTest(unittest.IsolatedAsyncioTestCase):
    async def asyncSetUp(self) -> None:
        self.bots: list[tuple[RcordBot, asyncio.Task[None]]] = []

    async def asyncTearDown(self) -> None:
        for bot, task in self.bots:
            bot.stop()
            await asyncio.wait({task}, timeout=5)

    def start(self, bot: RcordBot) -> asyncio.Task[None]:
        task = asyncio.create_task(bot.start())
        self.bots.append((bot, task))
        return task

    def automatic(self, instance: Instance, interval: float = 0.04, **options: Any) -> Automatic:
        return Automatic(TOKEN, "http://127.0.0.1:9", identify_interval=interval, connect=instance.connect, transport=instance.transport, logger=QUIET, **options)

    def sharded(self, instance: Instance, count: int, ids: list[int] | None = None) -> Sharded:
        return Sharded(TOKEN, "http://127.0.0.1:9", shard_count=count, shard_ids=ids, identify_interval=0.04, connect=instance.connect, transport=instance.transport, logger=QUIET)

    async def pair(self) -> tuple[Automatic, Instance, asyncio.Task[None], list[str]]:
        instance = Instance(2)
        bot = self.automatic(instance)
        seen: list[str] = []
        for name in ("READY", "RESUMED"):
            bot.add_listener(name, lambda data, name=name: seen.append(name))
        for name in ("SHARD_READY", "SHARD_RESUMED", "SHARD_DISCONNECT", "SHARD_ERROR"):
            bot.add_listener(name, lambda data, name=name: seen.append(f"{name}:{data['shard'][0]}"))
        bot.on_fatal(lambda error: seen.append("FATAL"))
        task = self.start(bot)
        first, second = await instance.count(2)
        await first.hello()
        await second.hello()
        first.ready([EVEN])
        await until(lambda: "SHARD_READY:0" in seen)
        second.ready([ODD])
        await bot.wait_until_ready(5)
        await until(lambda: "READY" in seen)
        return bot, instance, task, seen

    async def test_a_start_waits_its_turn_for_each_half_of_the_shards(self) -> None:
        gate = IdentifyGate(2, 0.2)
        order: list[tuple[int, float]] = []

        async def start(shard_id: int) -> None:
            await gate.enter(shard_id)
            order.append((shard_id, time.monotonic()))
            gate.leave(shard_id, True)

        await asyncio.gather(*(start(shard_id) for shard_id in range(4)))
        self.assertEqual(sorted(shard_id for shard_id, _ in order[:2]), [0, 1])
        self.assertGreaterEqual(order[2][1] - order[0][1], 0.15)
        waiting = asyncio.create_task(gate.enter(0))
        await asyncio.sleep(0)
        waiting.cancel()
        await asyncio.wait({waiting})
        await asyncio.wait_for(gate.enter(0), 1)
        gate.leave(0, False)

    async def test_ready_comes_once_with_every_server(self) -> None:
        instance = Instance(3)
        bot = self.automatic(instance, 0.4)
        readies: list[int] = []
        bot.on_ready(lambda ready: readies.append(len(ready["guilds"])))
        task = self.start(bot)
        first, second = await instance.count(2)
        self.assertEqual(await first.hello(), {"op": Opcode.IDENTIFY, "d": {"token": f"Bot {TOKEN}", "intents": INTENTS, "shard": [0, 3]}})
        identified = time.monotonic()
        await second.hello()
        first.ready(["100"])
        second.ready(["200", "300"])
        third = (await instance.count(3))[2]
        self.assertGreaterEqual(third.opened_at - identified, 0.3)
        self.assertEqual((await third.hello())["d"]["shard"], [2, 3])
        self.assertEqual(readies, [])
        third.ready([])
        await bot.wait_until_ready(5)
        self.assertEqual(readies, [3])
        self.assertEqual((bot.shard_count, bot.application_id), (3, "7"))
        self.assertEqual([(shard.id, shard.status, shard.guilds) for shard in bot.shards], [(0, "ready", 1), (1, "ready", 2), (2, "ready", 0)])
        self.assertTrue(instance.asked[0].endswith("/api/v1/gateway/bot"))
        bot.stop()
        await asyncio.wait_for(task, 5)
        self.assertTrue(all(socket.aborted for socket in instance.sockets))
        self.assertEqual({shard.status for shard in bot.shards}, {"stopped"})

    async def test_each_shard_resumes_on_its_own(self) -> None:
        bot, instance, _, seen = await self.pair()
        self.assertEqual(seen, ["SHARD_READY:0", "SHARD_READY:1", "READY"])
        seen.clear()
        first, second = instance.sockets
        second.event("GUILD_UPDATE", {"id": ODD, "name": "avant", "owner_id": "1"}, 5)
        second.drop(4009)
        back = (await instance.count(3))[2]
        self.assertEqual(await back.hello(), {"op": Opcode.RESUME, "d": {"token": f"Bot {TOKEN}", "session_id": "s1", "seq": 5}})
        self.assertEqual([shard.status for shard in bot.shards], ["ready", "reconnecting"])
        self.assertFalse(first.aborted)
        back.event("RESUMED", {}, 6)
        await until(lambda: "RESUMED" in seen)
        self.assertEqual(seen, ["SHARD_DISCONNECT:1", "SHARD_RESUMED:1", "RESUMED"])
        guild = bot.cache.get_guild(ODD)
        self.assertEqual(None if guild is None else guild["name"], "avant")

    async def test_a_session_that_is_too_old_refreshes_its_own_servers_only(self) -> None:
        bot, instance, _, seen = await self.pair()
        seen.clear()
        instance.sockets[1].drop(4009)
        late = (await instance.count(3))[2]
        self.assertEqual((await late.hello())["op"], Opcode.RESUME)
        late.frame({"op": Opcode.INVALID_SESSION, "d": False})
        fresh = (await instance.count(4))[3]
        self.assertIsNotNone(late.closed_with)
        self.assertEqual((await fresh.hello())["d"]["shard"], [1, 2])
        other = str(11 << 22)
        fresh.ready([other])
        await until(lambda: "SHARD_READY:1" in seen)
        self.assertNotIn("READY", seen)
        self.assertIsNotNone(bot.cache.get_guild(EVEN))
        self.assertIsNone(bot.cache.get_guild(ODD))
        self.assertIsNotNone(bot.cache.get_guild(other))

    async def test_a_shard_that_stops_for_good_leaves_the_others_alone(self) -> None:
        bot, instance, task, seen = await self.pair()
        errors: list[str] = []
        bot.add_listener("SHARD_ERROR", lambda data: errors.append(str(data["error"])))
        first, second = instance.sockets
        first.drop(CloseCode.SHARD_REPLACED, "another connection took this shard")
        await until(lambda: bool(errors))
        self.assertIn("another connection took this shard", errors[0])
        self.assertEqual([shard.status for shard in bot.shards], ["stopped", "ready"])
        self.assertFalse(task.done() or second.aborted or "FATAL" in seen)
        await asyncio.sleep(0.02)
        self.assertEqual(len(instance.sockets), 2)
        second.drop(CloseCode.SHARD_REFUSED, "num_shards must be between 1 and 1 on this instance")
        with self.assertRaises(GatewayFatalError):
            await asyncio.wait_for(asyncio.shield(task), 5)
        self.assertEqual(seen.count("FATAL"), 1)

    async def test_a_revoked_token_stops_every_shard_and_is_said_once(self) -> None:
        _, instance, task, seen = await self.pair()
        for socket in list(instance.sockets):
            socket.frame({"op": Opcode.INVALID_SESSION, "d": False})
        with self.assertRaises(GatewayFatalError):
            await asyncio.wait_for(asyncio.shield(task), 5)
        self.assertEqual(seen.count("FATAL"), 1)
        self.assertEqual(len(instance.sockets), 2)

    async def test_a_shard_refused_at_the_start_does_not_hold_the_others_back(self) -> None:
        instance = Instance(1)
        bot = self.sharded(instance, 4, [0, 1])
        self.start(bot)
        first, second = await instance.count(2)
        await first.hello()
        await second.hello()
        first.drop(CloseCode.SHARD_REFUSED, "no")
        second.ready([ODD])
        await bot.wait_until_ready(5)
        self.assertEqual(bot.shard_of(str(2 << 22)), 2)
        self.assertEqual(list(bot.latencies), [0, 1])
        self.assertEqual([shard.status for shard in bot.shards], ["stopped", "ready"])

    async def test_the_number_of_starts_left_is_told_before_any_connection(self) -> None:
        instance = Instance(4, remaining=3, reset_after=61_500)
        bot = self.automatic(instance)
        with self.assertRaisesRegex(GatewayFatalError, r"4 shard\(s\).*3 session start\(s\) left: retry in 62 s"):
            await asyncio.wait_for(bot.start(), 5)
        self.assertEqual(instance.sockets, [])

    async def test_an_instance_that_does_not_answer_yet_is_asked_again(self) -> None:
        instance = Instance(1)
        refused: list[Exception] = [RcordNetworkError("GET", "/gateway/bot", False, OSError("refused")), ServerError(503, None, "busy")]

        class Late(Automatic):
            def _create_link(self, link: LinkSettings, hooks: GatewayHooks) -> GatewayLink:
                async def advice() -> GatewayBot:
                    if refused:
                        raise refused.pop(0)
                    return await hooks.advice()

                return super()._create_link(link, dataclasses.replace(hooks, advice=advice))

        self.start(Late(TOKEN, "http://127.0.0.1:9", connect=instance.connect, transport=instance.transport, logger=QUIET))
        only = (await instance.count(1))[0]
        self.assertEqual((await only.hello())["d"]["shard"], [0, 1])
        self.assertEqual((refused, len(instance.asked)), ([], 1))

    async def test_voice_follows_the_server_and_the_presence_uses_one_shard(self) -> None:
        bot, instance, _, _ = await self.pair()
        first, second = instance.sockets

        def states(socket: FakeSocket, op: int) -> list[Any]:
            return [frame["d"] for frame in socket.sent if frame["op"] == op]

        joining = asyncio.create_task(bot.join_voice(ODD, "42"))
        await until(lambda: bool(states(second, Opcode.VOICE_STATE_UPDATE)))
        self.assertEqual(states(first, Opcode.VOICE_STATE_UPDATE), [])
        self.assertTrue(await bot.set_presence({"status": "idle"}))
        self.assertEqual((states(first, Opcode.PRESENCE_UPDATE), states(second, Opcode.PRESENCE_UPDATE)), ([{"status": "idle"}], []))
        first.drop(4009)
        await until(lambda: states(second, Opcode.PRESENCE_UPDATE) == [{"status": "idle"}])
        with self.assertRaisesRegex(Exception, "not connected"):
            await bot.join_voice(EVEN, "41")
        self.assertFalse(joining.done())
        joining.cancel()
        await asyncio.wait({joining})

    async def test_a_robot_with_one_connection_sends_no_shard(self) -> None:
        instance = Instance(1)
        bot = Alone(TOKEN, "http://127.0.0.1:9", connect=instance.connect, transport=instance.transport, logger=QUIET)
        self.start(bot)
        only = (await instance.count(1))[0]
        self.assertEqual((await only.hello())["d"], {"token": f"Bot {TOKEN}", "intents": INTENTS})
        only.ready([EVEN, ODD])
        await bot.wait_until_ready(5)
        self.assertEqual(instance.asked, [])


if __name__ == "__main__":
    unittest.main()
