from __future__ import annotations

import asyncio
import gc
import logging
import unittest
from collections.abc import AsyncGenerator, AsyncIterator, Callable
from typing import Any, NoReturn, cast
from unittest import mock

from rcord_bot import RcordNetworkError, ServerError, WebSocketClosed

from nex_rcord.cogs import music
from nex_rcord.cogs.music import MusicCog
from nex_rcord.core import audio_sources
from nex_rcord.core.audio_sources import STATIONS, AudioConfig, Feed, Sources
from nex_rcord.core.music import Track
from nex_rcord.core.player import Player
from nex_rcord.core.waiting import within
from tests.slash import CHANNEL, Panels
from tests.support import GUILD
from tests.test_music import FakeVoice, FakeWriter, no_wait, track, until
from tests.test_web_music import FakeRunner, RoutedConnector, ranged, web_sources, web_track

VOICE = "4000"
SECOND_GUILD = "1900"
PACKET = b"\xfc\xff\xfe"
OPUS = STATIONS[0].path.read_bytes()


class Recorder(logging.Handler):
    def __init__(self) -> None:
        super().__init__(logging.DEBUG)
        self.records: list[logging.LogRecord] = []

    def emit(self, record: logging.LogRecord) -> None:
        self.records.append(record)


async def reach(condition: Callable[[], bool]) -> None:
    while not condition():
        await asyncio.sleep(0.001)


class TrackedSources(Sources):
    def __init__(self, held: frozenset[str] = frozenset(), cleanup: float = 0.0) -> None:
        super().__init__(AudioConfig())
        self.held = held
        self.cleanup = cleanup
        self.release = asyncio.Event()
        self.live = 0
        self.peak = 0
        self.closing = 0
        self.opened: list[str] = []
        self.closed: list[str] = []

    def packets(self, track: Track, start_ms: int, volume: int, filter_name: str) -> AsyncIterator[bytes]:
        return self._run(track.ref)

    async def _run(self, ref: str) -> AsyncGenerator[bytes, None]:
        self.live += 1
        self.peak = max(self.peak, self.live)
        self.opened.append(ref)
        try:
            if ref in self.held:
                await self.release.wait()
            while True:
                await asyncio.sleep(0)
                yield PACKET
        finally:
            self.closing += 1
            await asyncio.sleep(self.cleanup)
            self.live -= 1
            self.closed.append(ref)


class FakeStdin:
    def __init__(self, stuck: bool, first: Callable[[], None] | None = None) -> None:
        self.stuck = stuck
        self.first = first
        self.received = 0
        self.closed = False
        self.waiting = False

    def write(self, data: bytes) -> None:
        if self.closed:
            raise BrokenPipeError("stdin closed")
        self.received += len(data)
        if self.first is not None:
            self.first()
            self.first = None

    async def drain(self) -> None:
        if self.stuck:
            self.waiting = True
            await asyncio.Event().wait()
        await asyncio.sleep(0)

    def close(self) -> None:
        self.closed = True


class FakeEncoderProcess:
    def __init__(self, stuck: bool, fed: bool) -> None:
        self.returncode: int | None = None
        self.stdout = asyncio.StreamReader()
        self.stdin = FakeStdin(stuck, self.answer if fed else None)
        if not fed:
            self.answer()
        self.killed = False
        self.waited = False

    def answer(self) -> None:
        if self.returncode is None:
            self.stdout.feed_data(OPUS)

    def kill(self) -> None:
        self.killed = True
        if self.returncode is None:
            self.returncode = -9
            self.stdout.feed_eof()

    async def wait(self) -> int:
        while not self.stdout.at_eof():
            await asyncio.sleep(0.005)
        self.waited = True
        return -9 if self.returncode is None else self.returncode


class Spawner:
    def __init__(self, stuck: bool = False, fed: bool = False) -> None:
        self.stuck = stuck
        self.fed = fed
        self.processes: list[FakeEncoderProcess] = []
        self.peak = 0

    async def __call__(self, *_arguments: object, **_options: object) -> FakeEncoderProcess:
        process = FakeEncoderProcess(self.stuck, self.fed)
        self.processes.append(process)
        self.peak = max(self.peak, sum(1 for entry in self.processes if not entry.waited))
        return process


class Upstream:
    def __init__(self) -> None:
        self.opened = 0
        self.closed = 0

    async def chunks(self) -> AsyncGenerator[bytes, None]:
        self.opened += 1
        try:
            while True:
                await asyncio.sleep(0)
                yield b"\x00" * 1024
        finally:
            self.closed += 1


class KeptConnector(RoutedConnector):
    def __init__(self, data: bytes) -> None:
        super().__init__(ranged(data))
        self.writers: list[FakeWriter] = []

    async def __call__(self, address: str, port: int, host: str) -> tuple[asyncio.StreamReader, asyncio.StreamWriter]:
        reader, writer = await super().__call__(address, port, host)
        self.writers.append(cast("FakeWriter", writer))
        return reader, writer


class Lifecycle(unittest.IsolatedAsyncioTestCase):
    async def asyncSetUp(self) -> None:
        self.voice = FakeVoice()
        await self.voice.join(GUILD, VOICE)
        self.recorder = Recorder()
        self.logger = logging.getLogger("nex.test.lifecycle")
        self.logger.propagate = False
        self.logger.setLevel(logging.DEBUG)
        self.logger.handlers = [self.recorder]
        self.failures: list[dict[str, Any]] = []
        asyncio.get_running_loop().set_exception_handler(lambda _loop, context: self.failures.append(context))

    def player(self, sources: Sources, volume: int = 50) -> Player:
        return Player(GUILD, sources, self.voice, volume=volume, on_change=lambda _player: None, logger=self.logger, sleep=no_wait)

    async def assert_clean(self) -> None:
        gc.collect()
        await asyncio.sleep(0)
        self.assertEqual(asyncio.all_tasks() - {asyncio.current_task()}, set())
        self.assertEqual(self.failures, [])
        self.assertEqual([record.getMessage() for record in self.recorder.records if record.levelno >= logging.WARNING], [])


class FastTransitions(Lifecycle):
    async def test_skips_and_a_stop_in_a_row_leave_no_session_behind(self) -> None:
        sources = TrackedSources(frozenset({"b", "c"}))
        player = self.player(sources)
        player.enqueue([track("a"), track("b"), track("c"), track("d")])
        await until(lambda: player.position_ms > 100)
        player.skip()
        player.skip()
        player.skip()
        player.stop()
        await until(lambda: sources.live == 0)
        self.assertIsNone(player.current)
        self.assertEqual(sources.peak, 1)
        await within(player.shutdown(), 5.0)
        self.assertEqual(sorted(sources.opened), sorted(sources.closed))
        await self.assert_clean()

    async def test_a_session_waiting_for_its_first_packet_is_closed_before_the_next_opens(self) -> None:
        sources = TrackedSources(frozenset({"b"}))
        player = self.player(sources)
        player.enqueue([track("a"), track("b"), track("c")])
        await until(lambda: player.position_ms > 100)
        player.skip()
        await until(lambda: sources.opened[-1:] == ["b"])
        player.skip()
        await until(lambda: sources.opened[-1:] == ["c"] and player.position_ms > 100)
        self.assertEqual(sources.closed, ["a", "b"])
        self.assertEqual(sources.peak, 1)
        current = player.current
        assert current is not None
        self.assertEqual(current.ref, "c")
        await within(player.shutdown(), 5.0)
        self.assertEqual(sources.live, 0)
        await self.assert_clean()

    async def test_a_shutdown_right_after_skips_waits_for_every_session(self) -> None:
        sources = TrackedSources(frozenset({"b", "c"}))
        player = self.player(sources)
        player.enqueue([track("a"), track("b"), track("c")])
        await until(lambda: player.position_ms > 100)
        player.skip()
        await until(lambda: sources.opened[-1:] == ["b"])
        player.skip()
        player.stop()
        player.enqueue([track("d")])
        await within(player.shutdown(), 5.0)
        self.assertEqual(sources.live, 0)
        self.assertEqual(sources.peak, 1)
        self.assertEqual(sorted(sources.opened), sorted(sources.closed))
        self.assertIsNone(player.current)
        await self.assert_clean()

    async def test_web_tracks_skipped_in_a_row_kill_and_drain_each_encoder(self) -> None:
        spawner = Spawner(fed=True)
        connector = KeptConnector(b"0123456789" * 50)
        sources = web_sources(FakeRunner(), connector)
        player = self.player(sources, volume=100)
        with mock.patch.object(audio_sources.asyncio, "create_subprocess_exec", spawner):
            player.enqueue([web_track("aaaaaaaaaaa", "Un"), web_track("bbbbbbbbbbb", "Deux"), web_track("ccccccccccc", "Trois"), web_track("ddddddddddd", "Quatre")])
            await until(lambda: player.position_ms > 100, 200_000)
            player.skip()
            await until(lambda: len(spawner.processes) == 2 and player.position_ms > 100, 200_000)
            player.skip()
            player.skip()
            player.stop()
            await within(player.shutdown(), 5.0)
        self.assertEqual(spawner.peak, 1)
        self.assertGreaterEqual(len(spawner.processes), 2)
        for process in spawner.processes:
            self.assertTrue(process.killed and process.waited and process.stdin.closed)
            self.assertTrue(process.stdout.at_eof())
        self.assertTrue(connector.writers)
        self.assertTrue(all(writer.closed for writer in connector.writers))
        await self.assert_clean()


    async def test_a_slow_cleanup_ends_before_the_next_session_opens(self) -> None:
        sources = TrackedSources(cleanup=0.05)
        player = self.player(sources)
        player.enqueue([track("a"), track("b"), track("c")])
        await until(lambda: player.position_ms > 100)
        player.skip()
        await within(reach(lambda: sources.opened[-1:] == ["b"] and player.position_ms > 100), 5.0)
        player.skip()
        await within(reach(lambda: sources.opened[-1:] == ["c"] and player.position_ms > 100), 5.0)
        self.assertEqual(sources.closed, ["a", "b"])
        self.assertEqual(sources.peak, 1)
        await within(player.shutdown(), 5.0)
        self.assertEqual(sources.live, 0)
        await self.assert_clean()

    async def test_a_cancelled_shutdown_still_waits_for_the_cleanup(self) -> None:
        sources = TrackedSources(cleanup=0.05)
        player = self.player(sources)
        player.enqueue([track("a")])
        await until(lambda: player.position_ms > 100)
        stopping = asyncio.get_running_loop().create_task(player.shutdown())
        seen: list[int] = []
        stopping.add_done_callback(lambda _task: seen.append(sources.live))
        await within(reach(lambda: sources.closing == 1), 5.0)
        stopping.cancel()
        await within(asyncio.wait({stopping}), 5.0)
        self.assertTrue(stopping.cancelled())
        self.assertEqual(seen, [0])
        self.assertEqual(sources.closed, ["a"])
        await self.assert_clean()


class EncoderCleanup(Lifecycle):
    async def test_closing_an_encoder_mid_track_kills_drains_and_closes_its_input(self) -> None:
        spawner = Spawner()
        upstream = Upstream()
        received: list[bytes] = []
        with mock.patch.object(audio_sources.asyncio, "create_subprocess_exec", spawner):
            source = audio_sources.encoded("ffmpeg-de-test", [], upstream.chunks())
            async for packet in source:
                received.append(packet)
                if len(received) >= 20:
                    break
            process = spawner.processes[0]
            await until(lambda: process.stdin.received > 0 and upstream.opened == 1)
            await within(source.aclose(), 5.0)
        self.assertEqual(len(received), 20)
        self.assertTrue(process.killed and process.waited and process.stdin.closed)
        self.assertTrue(process.stdout.at_eof())
        self.assertEqual((upstream.opened, upstream.closed), (1, 1))
        await self.assert_clean()

    async def test_a_feed_over_a_stuck_encoder_closes_every_pipe_and_generator(self) -> None:
        spawner = Spawner(stuck=True)
        upstream = Upstream()
        with mock.patch.object(audio_sources.asyncio, "create_subprocess_exec", spawner):
            feed = Feed(audio_sources.encoded("ffmpeg-de-test", [], upstream.chunks()), paused=lambda: False, on_packet=lambda: None, buffer=8)
            await feed.start()
            self.assertNotEqual(await feed.__anext__(), b"")
            await until(lambda: spawner.processes[0].stdin.waiting)
            await within(feed.close(), 5.0)
        process = spawner.processes[0]
        self.assertTrue(process.killed and process.waited and process.stdin.closed)
        self.assertTrue(process.stdout.at_eof())
        self.assertEqual((upstream.opened, upstream.closed), (1, 1))
        await self.assert_clean()


class ShutdownWithoutRest(unittest.IsolatedAsyncioTestCase):
    async def asyncSetUp(self) -> None:
        self.panels = Panels()
        self.voice = FakeVoice()
        self.panels.host.voice = self.voice
        command = self.panels.registry.command(("music", "radio"))
        assert command is not None
        self.cog = cast("MusicCog", getattr(command.handler, "__self__"))
        self.sources = TrackedSources()
        self.cog.sources = self.sources
        self.players: list[Player] = []
        self.calls: list[tuple[str, int, int]] = []
        for index, guild_id in enumerate((GUILD, SECOND_GUILD)):
            await self.voice.join(guild_id, VOICE)
            player = self.cog.ensure_player(guild_id)
            player.text_channel_id = CHANNEL
            player.controller_id = str(9900 + index)
            player.enqueue([track(f"titre-{index}")])
            self.players.append(player)
        await until(lambda: all(entry.position_ms > 100 for entry in self.players))

    async def asyncTearDown(self) -> None:
        self.panels.close()

    def observe(self, message_id: str) -> None:
        self.calls.append((message_id, self.sources.live, sum(1 for link in self.voice.links.values() if link.left)))

    async def test_refused_edits_and_a_broken_gateway_never_stop_the_shutdown(self) -> None:
        async def refused(channel_id: str, message_id: str, content: str | None = None, **_options: object) -> NoReturn:
            self.observe(message_id)
            if message_id == "9900":
                raise RcordNetworkError("PATCH", f"/channels/{channel_id}/messages/{message_id}", False, ConnectionRefusedError(10061, "refused"))
            raise ServerError(503, None, "unavailable", method="PATCH", path=f"/channels/{channel_id}/messages/{message_id}")

        async def broken() -> NoReturn:
            raise WebSocketClosed(1006, "socket closing")

        with mock.patch.object(self.panels.world.sender, "edit_message", refused), mock.patch.object(self.voice.links[SECOND_GUILD], "disconnect", broken):
            await within(self.cog.shutdown(), 5.0)
        self.assertEqual(sorted(call[0] for call in self.calls), ["9900", "9901"])
        self.assertTrue(all(live == 0 for _, live, _ in self.calls))
        self.assertEqual(self.cog.players, {})
        self.assertEqual(self.sources.live, 0)
        self.assertEqual(sorted(self.sources.closed), ["titre-0", "titre-1"])
        self.assertTrue(self.voice.links[GUILD].left)
        self.assertEqual(asyncio.all_tasks() - {asyncio.current_task()}, set())

    async def test_a_hanging_edit_is_abandoned_within_the_bound(self) -> None:
        async def hanging(channel_id: str, message_id: str, content: str | None = None, **_options: object) -> NoReturn:
            self.observe(message_id)
            await asyncio.Event().wait()
            raise AssertionError(f"the edit of {channel_id}/{message_id} was never abandoned")

        loop = asyncio.get_running_loop()
        with mock.patch.object(self.panels.world.sender, "edit_message", hanging), mock.patch.object(music, "RETIRE_GRACE", 0.05):
            started = loop.time()
            await within(self.cog.shutdown(), 5.0)
            elapsed = loop.time() - started
        self.assertLess(elapsed, 2.0)
        self.assertEqual(sorted(call[0] for call in self.calls), ["9900", "9901"])
        self.assertTrue(all(live == 0 and left == 2 for _, live, left in self.calls))
        self.assertEqual(self.sources.live, 0)
        self.assertEqual(self.cog.players, {})
        self.assertEqual(asyncio.all_tasks() - {asyncio.current_task()}, set())


if __name__ == "__main__":
    unittest.main()
