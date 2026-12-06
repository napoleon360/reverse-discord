from __future__ import annotations

import asyncio
import ipaddress
import shutil
import tempfile
import unittest
from collections.abc import AsyncIterator, Awaitable, Callable
from pathlib import Path
from typing import Any, cast

from rcord_bot import OPUS_SILENCE, VoiceError, is_bot_opus_packet

from nex_rcord.core.audio_sources import (
    STATIONS,
    AudioConfig,
    Feed,
    Library,
    SourceCut,
    SourceInvalid,
    Sources,
    check_stream_url,
    demux,
    encoder_args,
    file_chunks,
    filter_chain,
    find_ffmpeg,
    ogg_duration_ms,
    open_stream,
    title_of_url,
)
from nex_rcord.core.errors import InvalidArgument
from nex_rcord.core.music import PlaybackClock, Track, Votes, format_position, gain_of, move_item, needs_encoder, parse_position, progress_bar, remove_item, vote_threshold
from nex_rcord.core.music_store import IDLE_DEFAULT, LIKES_MAX, PLAYLISTS_MAX, MusicStore, SavedTrack
from nex_rcord.core.player import RETRIES, Player, PlayOutcome, VoiceLink
from tests.support import GUILD, MEMBER, OTHER, World, quiet_logger

PACKET = b"\xfc\xff\xfe"


def track(ref: str, *, live: bool = False, requester: str = MEMBER) -> Track:
    return Track("file", ref, ref.upper(), requester, None, live)


class ClockAndPositions(unittest.TestCase):
    def test_clock_counts_real_frames_with_speed_seek_and_pause(self) -> None:
        clock = PlaybackClock()
        clock.tick(50)
        self.assertEqual(clock.position_ms, 1000)
        clock.pause()
        clock.tick(50)
        self.assertEqual(clock.position_ms, 1000)
        clock.resume()
        clock.set_speed(1.25)
        clock.tick(40)
        self.assertEqual(clock.position_ms, 2000)
        clock.seek(30_000)
        clock.tick(5)
        self.assertEqual(clock.position_ms, 30_125)
        clock.seek(-5)
        self.assertEqual(clock.position_ms, 0)

    def test_positions_parse_and_format(self) -> None:
        self.assertEqual(parse_position("83"), 83_000)
        self.assertEqual(parse_position("1:23"), 83_000)
        self.assertEqual(parse_position(" 1:02:03 "), 3_723_000)
        for wrong in ("", "abc", "1:75", "1:2:3:4", "-4", "1.5", "99999:00:00"):
            with self.assertRaises(InvalidArgument, msg=wrong):
                parse_position(wrong)
        self.assertEqual(format_position(83_000), "1:23")
        self.assertEqual(format_position(3_723_000), "1:02:03")
        self.assertEqual(progress_bar(0, 10_000).index("🔘"), 0)
        self.assertIn("🔴", progress_bar(5_000, None))

    def test_vote_threshold_is_half_rounded_up_with_a_minimum_of_one(self) -> None:
        self.assertEqual([vote_threshold(count) for count in range(0, 6)], [1, 1, 1, 2, 2, 3])

    def test_votes_count_each_listener_once_and_reset_with_the_track(self) -> None:
        votes = Votes()
        listeners = {"a", "b", "c", "d", "e"}
        self.assertEqual(votes.cast(1, "skip", "a", listeners), (1, 3))
        self.assertEqual(votes.cast(1, "skip", "a", listeners), (1, 3))
        self.assertEqual(votes.cast(1, "skip", "b", listeners), (2, 3))
        self.assertEqual(votes.cast(1, "skip", "b", {"b", "c"}), (1, 1))
        self.assertEqual(votes.cast(2, "skip", "c", listeners), (1, 3))
        self.assertEqual(votes.count("stop"), 0)

    def test_volume_maps_to_gain_and_decides_the_encoder(self) -> None:
        self.assertEqual(gain_of(100), 1.0)
        self.assertEqual(gain_of(50), 0.5)
        self.assertEqual(gain_of(250), 2.0)
        self.assertFalse(needs_encoder(100, "aucun"))
        self.assertFalse(needs_encoder(0, "aucun"))
        self.assertTrue(needs_encoder(80, "aucun"))
        self.assertTrue(needs_encoder(100, "nightcore"))
        self.assertEqual(filter_chain(100, "aucun"), "anull")
        self.assertIn("alimiter", filter_chain(150, "aucun"))
        self.assertIn("asetrate=60000", filter_chain(50, "nightcore"))
        args = encoder_args(None, 12_000, 50, "bassboost")
        self.assertEqual(args[args.index("-protocol_whitelist") + 1], "pipe")
        self.assertIn("pipe:0", args)
        self.assertNotIn("http", " ".join(args))

    def test_queue_moves_and_removals_check_bounds(self) -> None:
        items = [track("a"), track("b"), track("c")]
        self.assertEqual(move_item(items, 3, 1).ref, "c")
        self.assertEqual([item.ref for item in items], ["c", "a", "b"])
        self.assertEqual(remove_item(items, 2).ref, "a")
        with self.assertRaises(InvalidArgument):
            remove_item(items, 3)
        with self.assertRaises(InvalidArgument):
            move_item(items, 0, 1)

    def test_ffmpeg_can_be_disabled_explicitly(self) -> None:
        self.assertIsNone(find_ffmpeg("aucun"))
        self.assertIsNone(find_ffmpeg("/nulle/part/ffmpeg-absent"))


def resolver_for(table: dict[str, list[str]]) -> Callable[[str, int], list[str]]:
    def resolve(host: str, port: int) -> list[str]:
        try:
            return [str(ipaddress.ip_address(host.strip("[]")))]
        except ValueError:
            pass
        if host not in table:
            raise OSError("unknown host")
        return table[host]

    return resolve


class FakeWriter:
    def __init__(self) -> None:
        self.sent = bytearray()
        self.closed = False

    def write(self, data: bytes) -> None:
        self.sent.extend(data)

    async def drain(self) -> None:
        return None

    def close(self) -> None:
        self.closed = True

    async def wait_closed(self) -> None:
        return None


class FakeConnector:
    def __init__(self, response: bytes) -> None:
        self.response = response
        self.calls: list[tuple[str, int, str]] = []
        self.writer = FakeWriter()

    async def __call__(self, address: str, port: int, host: str) -> tuple[asyncio.StreamReader, asyncio.StreamWriter]:
        self.calls.append((address, port, host))
        reader = asyncio.StreamReader()
        reader.feed_data(self.response)
        reader.feed_eof()
        return reader, cast("asyncio.StreamWriter", self.writer)


class StreamSafety(unittest.IsolatedAsyncioTestCase):
    def test_only_public_https_addresses_pass(self) -> None:
        resolver = resolver_for({"radio.example": ["93.184.216.34"], "inside.example": ["10.0.0.7"], "mixed.example": ["93.184.216.34", "127.0.0.1"]})
        target, addresses = check_stream_url("https://radio.example/live.opus", resolver)
        self.assertEqual((target.host, target.port, addresses), ("radio.example", 443, ["93.184.216.34"]))
        for url, key in (
            ("http://radio.example/live.opus", "music.url_invalid"),
            ("file:///etc/passwd", "music.url_invalid"),
            ("https://inside.example/a", "music.url_private"),
            ("https://mixed.example/a", "music.url_private"),
            ("https://127.0.0.1/a", "music.url_private"),
            ("https://[::1]/a", "music.url_private"),
            ("https://unknown.example/a", "music.url_unreachable"),
        ):
            with self.assertRaises(InvalidArgument, msg=url) as caught:
                check_stream_url(url, resolver)
            self.assertEqual(caught.exception.key, key, url)

    async def test_the_stream_is_fetched_from_the_checked_address_and_each_redirect_is_checked(self) -> None:
        resolver = resolver_for({"radio.example": ["93.184.216.34"]})
        body = b"5\r\nhello\r\n6\r\n world\r\n0\r\n\r\n"
        connector = FakeConnector(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nContent-Type: audio/ogg\r\n\r\n" + body)
        stream = await open_stream("https://radio.example/flux/live.opus", resolver, connector)
        self.assertEqual(connector.calls, [("93.184.216.34", 443, "radio.example")])
        request = bytes(connector.writer.sent).decode("ascii")
        self.assertTrue(request.startswith("GET /flux/live.opus HTTP/1.1\r\n"))
        self.assertIn("Host: radio.example\r\n", request)
        self.assertTrue(stream.live)
        received = b"".join([chunk async for chunk in stream.chunks()])
        self.assertEqual(received, b"hello world")
        self.assertTrue(connector.writer.closed)
        for location, key in (
            ("https://10.0.0.7/", "music.url_private"),
            ("https://169.254.169.254/latest/meta-data/", "music.url_private"),
            ("http://radio.example/a", "music.url_invalid"),
            ("file:///etc/passwd", "music.url_invalid"),
            ("/loop", "music.url_redirect"),
        ):
            moved = FakeConnector(b"HTTP/1.1 302 Found\r\nLocation: " + location.encode("ascii") + b"\r\n\r\n")
            with self.assertRaises(InvalidArgument, msg=location) as caught:
                await open_stream("https://radio.example/a", resolver, moved)
            self.assertEqual(caught.exception.key, key, location)
            self.assertEqual(len(moved.calls), 4 if location == "/loop" else 1, location)
        bare = FakeConnector(b"HTTP/1.1 302 Found\r\n\r\n")
        with self.assertRaises(InvalidArgument) as caught:
            await open_stream("https://radio.example/a", resolver, bare)
        self.assertEqual(caught.exception.key, "music.url_redirect")
        missing = FakeConnector(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n")
        with self.assertRaises(InvalidArgument) as caught:
            await open_stream("https://radio.example/a", resolver, missing)
        self.assertEqual((caught.exception.key, caught.exception.values["status"]), ("music.url_status", 404))
        sized = FakeConnector(b"HTTP/1.1 200 OK\r\nContent-Length: 4\r\n\r\nabcd")
        finite = await open_stream("https://radio.example/a.opus", resolver, sized)
        self.assertFalse(finite.live)
        self.assertEqual(b"".join([chunk async for chunk in finite.chunks()]), b"abcd")
        self.assertEqual(title_of_url("https://radio.example/flux/ma%20radio.opus"), "radio.example · ma radio.opus")

    async def test_a_dropped_stream_is_a_cut(self) -> None:
        resolver = resolver_for({"radio.example": ["93.184.216.34"]})
        connector = FakeConnector(b"HTTP/1.1 200 OK\r\nContent-Length: 10\r\n\r\nabc")
        stream = await open_stream("https://radio.example/a.opus", resolver, connector)
        with self.assertRaises(SourceCut):
            async for _chunk in stream.chunks():
                pass


class Assets(unittest.IsolatedAsyncioTestCase):
    async def test_every_station_is_a_clean_loop_of_bot_opus_packets(self) -> None:
        for entry in STATIONS:
            self.assertTrue(entry.path.is_file(), entry.key)
            duration = ogg_duration_ms(entry.path)
            assert duration is not None
            self.assertGreaterEqual(duration, 15_000, entry.key)
            self.assertLess(entry.path.stat().st_size, 200_000, entry.key)
            packets = [packet async for packet in demux(file_chunks(entry.path))]
            self.assertGreater(len(packets), 700, entry.key)
            self.assertTrue(all(is_bot_opus_packet(packet) for packet in packets), entry.key)

    async def test_seeking_skips_whole_frames_and_volume_zero_is_silence(self) -> None:
        path = STATIONS[0].path
        full = [packet async for packet in demux(file_chunks(path))]
        skipped = [packet async for packet in demux(file_chunks(path), 100)]
        self.assertEqual(len(skipped), len(full) - 100)
        self.assertEqual(skipped[0], full[100])
        silent = [packet async for packet in demux(file_chunks(path), 0, True)]
        self.assertTrue(all(packet == OPUS_SILENCE for packet in silent))

    async def test_a_station_loops_forever_without_ffmpeg(self) -> None:
        sources = Sources(AudioConfig())
        duration = ogg_duration_ms(STATIONS[1].path) or 0
        frames = duration // 20 + 50
        stream = sources.packets(Track("station", STATIONS[1].key, "Pluie", MEMBER, None, True), 0, 50, "aucun")
        count = 0
        async for _packet in stream:
            count += 1
            if count >= frames:
                break
        await cast("Any", stream).aclose()
        self.assertEqual(count, frames)

    async def test_without_ffmpeg_other_formats_are_refused(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            Path(folder, "chanson.mp3").write_bytes(b"ID3")
            sources = Sources(AudioConfig(None, Path(folder)))
            self.assertEqual(sources.library.entries(), [])
            with self.assertRaises(InvalidArgument):
                await sources.describe("file", "chanson.mp3")


FFMPEG = find_ffmpeg(None)


@unittest.skipIf(FFMPEG is None, "ffmpeg is not installed")
class Encoder(unittest.IsolatedAsyncioTestCase):
    async def first_packets(self, sources: Sources, item: Track, volume: int, filter_name: str, count: int = 60) -> list[bytes]:
        stream = sources.packets(item, 2_000, volume, filter_name)
        found: list[bytes] = []
        async for packet in stream:
            found.append(packet)
            if len(found) >= count:
                break
        await cast("Any", stream).aclose()
        return found

    async def test_volume_and_filters_go_through_ffmpeg_and_stay_bot_opus(self) -> None:
        sources = Sources(AudioConfig(FFMPEG))
        self.assertTrue(sources.encoder)
        lofi = Track("station", STATIONS[0].key, "Lofi", MEMBER, None, True)
        for volume, filter_name in ((120, "aucun"), (50, "nightcore"), (80, "bassboost")):
            packets = await self.first_packets(sources, lofi, volume, filter_name)
            self.assertEqual(len(packets), 60, filter_name)
            self.assertTrue(all(is_bot_opus_packet(packet) for packet in packets), filter_name)

    async def test_other_formats_are_converted_with_ffmpeg(self) -> None:
        assert FFMPEG is not None
        with tempfile.TemporaryDirectory() as folder:
            target = Path(folder, "chanson.mp3")
            process = await asyncio.create_subprocess_exec(
                FFMPEG, "-hide_banner", "-loglevel", "error", "-f", "lavfi", "-i", "sine=frequency=440:duration=3", "-c:a", "libmp3lame", str(target),
                stdout=asyncio.subprocess.DEVNULL, stderr=asyncio.subprocess.DEVNULL,
            )
            await process.wait()
            if process.returncode != 0:
                self.skipTest("this ffmpeg build cannot write MP3")
            sources = Sources(AudioConfig(FFMPEG, Path(folder)))
            self.assertEqual(sources.library.entries(), ["chanson.mp3"])
            described = await sources.describe("file", "chanson.mp3")
            self.assertEqual(described.title, "chanson")
            packets = await self.first_packets(sources, Track("file", "chanson.mp3", "chanson", MEMBER), 50, "aucun", 40)
            self.assertEqual(len(packets), 40)
            self.assertTrue(all(is_bot_opus_packet(packet) for packet in packets))


class LibraryPaths(unittest.TestCase):
    def test_the_library_never_leaves_its_folder(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            base = Path(folder)
            root = base / "musique"
            (root / "album").mkdir(parents=True)
            shutil.copyfile(STATIONS[0].path, root / "calme.opus")
            shutil.copyfile(STATIONS[1].path, root / "album" / "pluie.ogg")
            shutil.copyfile(STATIONS[2].path, base / "dehors.opus")
            (root / "notes.txt").write_text("rien", encoding="utf-8")
            library = Library(root, encoder=False)
            self.assertEqual(library.entries(), ["album/pluie.ogg", "calme.opus"])
            self.assertIsNotNone(library.resolve("calme.opus"))
            self.assertIsNotNone(library.resolve("album/pluie.ogg"))
            for wrong in ("../dehors.opus", "album/../../dehors.opus", str(base / "dehors.opus"), "album\\pluie.ogg", "notes.txt", "absent.opus", ""):
                self.assertIsNone(library.resolve(wrong), wrong)
            self.assertIsNone(Library(None, encoder=True).resolve("calme.opus"))


async def no_wait(_seconds: float) -> None:
    await asyncio.sleep(0)


Script = list[tuple[str, int]]


class ScriptedSources(Sources):
    def __init__(self, scripts: dict[str, Script]) -> None:
        super().__init__(AudioConfig())
        self.scripts = scripts
        self.calls: list[tuple[str, int]] = []

    def packets(self, track: Track, start_ms: int, volume: int, filter_name: str) -> AsyncIterator[bytes]:
        self.calls.append((track.ref, start_ms))
        steps = self.scripts.get(track.ref, [("ok", 3)])
        step = steps.pop(0) if len(steps) > 1 else steps[0]
        return self._run(step)

    async def _run(self, step: tuple[str, int]) -> AsyncIterator[bytes]:
        action, count = step
        for _ in range(count):
            await asyncio.sleep(0)
            yield PACKET
        if action == "cut":
            raise SourceCut("music.cut")
        if action == "invalid":
            raise SourceInvalid("music.not_opus")


class FakeLink:
    def __init__(self, channel_id: str, delay: float = 0.0) -> None:
        self._channel_id = channel_id
        self.delay = delay
        self.stops = 0
        self.played: list[int] = []
        self.dropped = False
        self.left = False
        self.explode = False

    @property
    def channel_id(self) -> str:
        return self._channel_id

    @property
    def closed(self) -> bool:
        return self.dropped or self.left

    async def play(self, source: AsyncIterator[bytes]) -> PlayOutcome:
        generation = self.stops
        frames = 0
        try:
            async for _packet in source:
                frames += 1
                if self.explode and frames > 2:
                    raise VoiceError("packet refused")
                if self.stops != generation or self.dropped:
                    return PlayOutcome(frames, True)
                await asyncio.sleep(self.delay)
            return PlayOutcome(frames, False)
        finally:
            self.played.append(frames)

    def stop(self) -> None:
        self.stops += 1

    async def move(self, channel_id: str) -> None:
        self._channel_id = channel_id

    async def disconnect(self) -> None:
        self.left = True


class FakeVoice:
    def __init__(self, delay: float = 0.0) -> None:
        self.links: dict[str, FakeLink] = {}
        self.delay = delay
        self.joins: list[tuple[str, str]] = []

    def link(self, guild_id: str) -> VoiceLink | None:
        found = self.links.get(guild_id)
        return None if found is None or found.closed else found

    async def join(self, guild_id: str, channel_id: str) -> VoiceLink:
        self.joins.append((guild_id, channel_id))
        found = self.links.get(guild_id)
        if found is None or found.closed:
            found = FakeLink(channel_id, self.delay)
            self.links[guild_id] = found
        else:
            await found.move(channel_id)
        return found


async def until(condition: Callable[[], bool], rounds: int = 5000) -> None:
    for _ in range(rounds):
        if condition():
            return
        await asyncio.sleep(0)
    raise AssertionError("the condition never held")


class PlayerSessions(unittest.IsolatedAsyncioTestCase):
    async def asyncSetUp(self) -> None:
        self.voice = FakeVoice()
        await self.voice.join(GUILD, "4000")
        self.changes = 0

    def player(self, scripts: dict[str, Script]) -> tuple[Player, ScriptedSources]:
        sources = ScriptedSources(scripts)

        def changed(_player: Player) -> None:
            self.changes += 1

        return Player(GUILD, sources, self.voice, volume=50, on_change=changed, logger=quiet_logger(), sleep=cast("Callable[[float], Awaitable[None]]", no_wait)), sources

    async def test_tracks_play_in_order_and_the_queue_empties(self) -> None:
        player, sources = self.player({"a": [("ok", 4)], "b": [("ok", 2)]})
        player.enqueue([track("a"), track("b")])
        await until(lambda: player.current is None)
        self.assertEqual([ref for ref, _ in sources.calls], ["a", "b"])
        self.assertEqual(self.voice.links[GUILD].played, [4, 2])
        self.assertGreater(self.changes, 1)

    async def test_a_stale_end_never_advances_the_new_track(self) -> None:
        player, sources = self.player({"a": [("ok", 100_000)], "b": [("ok", 100_000)], "c": [("ok", 100_000)]})
        player.enqueue([track("a"), track("b"), track("c")])
        await until(lambda: len(sources.calls) == 1 and player.position_ms > 100)
        skipped = player.skip()
        assert skipped is not None
        self.assertEqual(skipped.ref, "a")
        await until(lambda: len(self.voice.links[GUILD].played) == 1 and len(sources.calls) == 2)
        for _ in range(200):
            await asyncio.sleep(0)
        current = player.current
        assert current is not None
        self.assertEqual(current.ref, "b")
        self.assertEqual([item.ref for item in player.queue], ["c"])
        await player.shutdown()

    async def test_a_cut_is_retried_from_the_same_position_then_given_up(self) -> None:
        player, sources = self.player({"a": [("cut", 50), ("cut", 0), ("ok", 5)], "b": [("cut", 1)]})
        player.enqueue([track("a"), track("b")])
        await until(lambda: player.current is not None and player.current.ref == "b")
        self.assertEqual(sources.calls[:3], [("a", 0), ("a", 1000), ("a", 1000)])
        await until(lambda: player.current is None)
        self.assertEqual([ref for ref, _ in sources.calls].count("b"), RETRIES + 1)
        assert player.notice is not None
        self.assertEqual(player.notice[0], "music.cut_gave_up")
        self.assertEqual(player.notice[1]["tries"], RETRIES)

    async def test_a_live_stream_restarts_from_now_after_a_cut(self) -> None:
        player, sources = self.player({"radio": [("cut", 25), ("ok", 2)]})
        player.enqueue([track("radio", live=True)])
        await until(lambda: player.current is None)
        self.assertEqual(sources.calls, [("radio", 0), ("radio", 0)])

    async def test_an_unreadable_track_is_skipped_with_a_notice(self) -> None:
        player, sources = self.player({"bad": [("invalid", 0)], "good": [("ok", 2)]})
        player.enqueue([track("bad"), track("good")])
        await until(lambda: player.current is None)
        self.assertEqual([ref for ref, _ in sources.calls], ["bad", "good"])

    async def test_losing_the_voice_link_stops_everything(self) -> None:
        player, _sources = self.player({"a": [("ok", 100_000)]})
        player.enqueue([track("a"), track("b")])
        await until(lambda: player.position_ms > 100)
        self.voice.links[GUILD].dropped = True
        await until(lambda: player.current is None)
        self.assertEqual(player.queue, [])
        assert player.notice is not None
        self.assertEqual(player.notice[0], "music.disconnected")

    async def test_a_refused_packet_skips_but_a_lost_link_stops(self) -> None:
        player, sources = self.player({"a": [("ok", 100)], "b": [("ok", 100_000)]})
        link = self.voice.links[GUILD]
        link.explode = True
        player.enqueue([track("a"), track("b")])
        await until(lambda: len(sources.calls) >= 2)
        assert player.notice is not None
        self.assertEqual(player.notice[0], "music.not_opus")
        link.dropped = True
        await until(lambda: player.current is None)
        assert player.notice is not None
        self.assertEqual(player.notice[0], "music.disconnected")

    async def test_seek_pause_and_filter_relaunch_with_a_new_token(self) -> None:
        player, sources = self.player({"a": [("ok", 100_000)]})
        player.enqueue([Track("file", "a", "A", MEMBER, 600_000, False)])
        await until(lambda: player.position_ms > 100)
        token = player.token
        player.seek(42_000)
        self.assertEqual(player.token, token + 1)
        await until(lambda: len(sources.calls) == 2)
        self.assertEqual(sources.calls[-1], ("a", 42_000))
        with self.assertRaises(InvalidArgument):
            player.seek(700_000)
        self.assertTrue(player.toggle_pause())
        frozen = player.position_ms
        for _ in range(100):
            await asyncio.sleep(0)
        self.assertEqual(player.position_ms, frozen)
        self.assertFalse(player.toggle_pause())
        self.assertFalse(player.set_filter("nightcore"))
        self.assertEqual(player.clock.speed, 1.25)
        self.assertFalse(player.set_volume(80))
        self.assertTrue(player.set_volume(0))
        await player.shutdown()


class MusicPersistence(unittest.TestCase):
    def test_volume_playlists_and_likes_survive_a_restart(self) -> None:
        world = World()
        try:
            store = MusicStore(world.store)
            self.assertEqual((store.settings(GUILD).volume, store.settings(GUILD).idle_secs), (100, IDLE_DEFAULT))
            store.update(GUILD, volume=140, idle_secs=600)
            with self.assertRaises(InvalidArgument):
                store.update(GUILD, volume=201)
            with self.assertRaises(InvalidArgument):
                store.update(GUILD, idle_secs=5)
            playlist = store.create_playlist(GUILD, MEMBER, "  Soirée   calme ")
            self.assertEqual(playlist.name, "Soirée calme")
            with self.assertRaises(InvalidArgument):
                store.create_playlist(GUILD, MEMBER, "soirée CALME")
            store.create_playlist(GUILD, OTHER, "Soirée calme")
            store.add_tracks(GUILD, MEMBER, playlist.playlist_id, [SavedTrack("station", "lofi", "Lofi"), SavedTrack("url", "https://radio.example/a.opus", "Radio")])
            self.assertTrue(store.toggle_like(GUILD, MEMBER, SavedTrack("station", "pluie", "Pluie")))
            world.reopen()
            store = MusicStore(world.store)
            self.assertEqual(store.settings(GUILD).volume, 140)
            self.assertEqual(store.settings(GUILD).idle_secs, 600)
            found = store.playlist(GUILD, MEMBER, "SOIRÉE CALME")
            assert found is not None
            self.assertEqual([entry.ref for entry in found.tracks], ["lofi", "https://radio.example/a.opus"])
            self.assertEqual(store.remove_track(GUILD, MEMBER, found.playlist_id, 1).ref, "lofi")
            refreshed = store.playlist_by_id(GUILD, MEMBER, found.playlist_id)
            assert refreshed is not None
            self.assertEqual([entry.ref for entry in refreshed.tracks], ["https://radio.example/a.opus"])
            self.assertIsNone(store.playlist_by_id(GUILD, OTHER, found.playlist_id))
            self.assertTrue(store.is_liked(GUILD, MEMBER, "station", "pluie"))
            self.assertFalse(store.toggle_like(GUILD, MEMBER, SavedTrack("station", "pluie", "Pluie")))
            self.assertEqual(store.likes(GUILD, MEMBER), [])
            self.assertTrue(store.delete_playlist(GUILD, MEMBER, found.playlist_id))
            self.assertIsNone(store.playlist(GUILD, MEMBER, "Soirée calme"))
            self.assertEqual(len(store.playlists(GUILD, OTHER)), 1)
        finally:
            world.close()

    def test_playlist_and_like_limits_hold(self) -> None:
        world = World()
        try:
            store = MusicStore(world.store)
            for index in range(PLAYLISTS_MAX):
                store.create_playlist(GUILD, MEMBER, f"Liste {index}")
            with self.assertRaises(InvalidArgument) as caught:
                store.create_playlist(GUILD, MEMBER, "Une de trop")
            self.assertEqual(caught.exception.key, "music.playlists_full")
            for index in range(LIKES_MAX):
                store.toggle_like(GUILD, MEMBER, SavedTrack("file", f"titre-{index}.opus", f"Titre {index}"))
            with self.assertRaises(InvalidArgument) as caught:
                store.toggle_like(GUILD, MEMBER, SavedTrack("file", "encore.opus", "Encore"))
            self.assertEqual(caught.exception.key, "music.likes_full")
        finally:
            world.close()


class FeedBuffering(unittest.IsolatedAsyncioTestCase):
    async def test_the_feed_never_blocks_and_fills_gaps_with_silence(self) -> None:
        gate = asyncio.Event()

        async def slow() -> AsyncIterator[bytes]:
            yield PACKET
            await gate.wait()
            yield PACKET

        ticks: list[int] = []
        feed = Feed(slow(), paused=lambda: False, on_packet=lambda: ticks.append(1), stall_frames=5)
        await feed.start()
        self.assertEqual(await feed.__anext__(), PACKET)
        self.assertEqual(await feed.__anext__(), OPUS_SILENCE)
        gate.set()
        await asyncio.sleep(0)
        await asyncio.sleep(0)
        self.assertEqual(await feed.__anext__(), PACKET)
        self.assertEqual(len(ticks), 2)
        await asyncio.sleep(0)
        with self.assertRaises(StopAsyncIteration):
            await feed.__anext__()
        self.assertTrue(feed.finished)
        await feed.close()

    async def test_a_long_stall_becomes_a_cut_and_pause_sends_silence(self) -> None:
        stuck = asyncio.Event()

        async def frozen() -> AsyncIterator[bytes]:
            yield PACKET
            await stuck.wait()
            yield PACKET

        paused = [True]
        feed = Feed(frozen(), paused=lambda: paused[0], on_packet=lambda: None, stall_frames=3)
        await feed.start()
        self.assertEqual(await feed.__anext__(), OPUS_SILENCE)
        paused[0] = False
        self.assertEqual(await feed.__anext__(), PACKET)
        for _ in range(3):
            self.assertEqual(await feed.__anext__(), OPUS_SILENCE)
        with self.assertRaises(SourceCut):
            await feed.__anext__()
        await feed.close()


if __name__ == "__main__":
    unittest.main()
