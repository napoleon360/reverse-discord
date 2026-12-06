from __future__ import annotations

import asyncio
import json
import sqlite3
import sys
import tempfile
import unittest
from collections.abc import AsyncGenerator, AsyncIterator, Callable
from pathlib import Path
from typing import Any, cast
from unittest import mock

from rcord_bot import Permissions

from nex_rcord.cogs.music import MusicCog
from nex_rcord.core import audio_sources, ytdlp
from nex_rcord.core.audio_sources import AudioConfig, SourceCut, SourceInvalid, Sources, hls_chunks, is_ogg_opus, parse_hls, ranged_chunks, web_args
from nex_rcord.core.db import Database
from nex_rcord.core.errors import InvalidArgument
from nex_rcord.core.guilds import VoiceMember
from nex_rcord.core.migrations import MIGRATIONS
from nex_rcord.core.music import QUEUE_MAX, Track
from nex_rcord.core.player import Player
from nex_rcord.core.ytdlp import (
    EXTRACTORS,
    PLAYLIST_MAX,
    RunResult,
    WebMusic,
    child_environment,
    clean_page,
    clean_query,
    describe_arguments,
    error_key,
    find_js_runtime,
    listing_of,
    resolve_arguments,
    run_module,
    search_arguments,
    stream_of,
    web_page,
)
from tests.slash import PANEL_MESSAGE, Panels, Reply
from tests.support import BOT, BOT_ROLE, GUILD, MEMBER, OTHER, OWNER, Clock, quiet_logger, role
from tests.test_music import FakeVoice, FakeWriter, no_wait, resolver_for, until

VOICE = "4000"
STEP = 3.5
PACKET = b"\xfc\xff\xfe"
BOT_BITS = Permissions.VIEW_CHANNEL | Permissions.SEND_MESSAGES | Permissions.CONNECT | Permissions.SPEAK
PUBLIC = "93.184.216.34"
HOSTS = {
    "www.youtube.com": [PUBLIC],
    "youtube.com": [PUBLIC],
    "youtu.be": [PUBLIC],
    "soundcloud.com": [PUBLIC],
    "media.example": ["2001:4860:4860::8888", PUBLIC],
    "cdn.example": [PUBLIC],
    "inside.example": ["10.0.0.7"],
    "rebind.youtube.com": ["127.0.0.1"],
}
INJECTIONS = (
    "--exec touch pwned",
    "-o /tmp/pwned",
    "--config-locations /etc/passwd",
    "--batch-file /etc/passwd",
    "-- --exec id",
    "--load-info-json x",
)


def video(identifier: str, title: str, seconds: float | None = 200, **extra: object) -> dict[str, Any]:
    return {"_type": "url", "ie_key": "Youtube", "id": identifier, "url": f"https://www.youtube.com/watch?v={identifier}", "title": title, "duration": seconds, "channel": "Artiste", **extra}


def playlist(entries: list[dict[str, Any]], title: str = "Ma liste", count: int | None = None) -> dict[str, Any]:
    return {"_type": "playlist", "title": title, "entries": entries, "playlist_count": len(entries) if count is None else count}


def stream(url: str = "https://media.example/audio?expire=1", **extra: object) -> dict[str, Any]:
    return {"_type": "video", "id": "aaaaaaaaaaa", "url": url, "protocol": "https", "acodec": "opus", "filesize": 10, "duration": 200, "http_headers": {"User-Agent": "UA/1", "Cookie": "secret=1", "X-Evil": "a\r\nb"}, **extra}


class FakeRunner:
    def __init__(self) -> None:
        self.calls: list[list[str]] = []
        self.payloads: dict[str, object] = {}
        self.failures: dict[str, str] = {}
        self.streams: list[dict[str, Any]] = []

    async def __call__(self, arguments: list[str], timeout: float) -> RunResult:
        self.calls.append(arguments)
        target = arguments[-1]
        if target in self.failures:
            return RunResult(1, b"", self.failures[target])
        if "--format" in arguments:
            payload: object = self.streams.pop(0) if len(self.streams) > 1 else (self.streams[0] if self.streams else stream())
        else:
            payload = self.payloads.get(target, playlist([video("aaaaaaaaaaa", "Premier titre")]))
        return RunResult(0, json.dumps(payload).encode("utf-8"), "")

    def resolves(self) -> list[str]:
        return [call[-1] for call in self.calls if "--format" in call]

    def listings(self) -> list[str]:
        return [call[-1] for call in self.calls if "--format" not in call]


class Arguments(unittest.TestCase):
    def test_every_run_ends_with_a_separator_then_one_checked_target(self) -> None:
        for arguments in (
            search_arguments(None, "youtube", "daft punk  one more time", 5),
            describe_arguments(None, "https://www.youtube.com/watch?v=aaaaaaaaaaa"),
            resolve_arguments("deno:/usr/bin/deno", "https://youtu.be/aaaaaaaaaaa"),
        ):
            self.assertEqual(arguments[-2], "--")
            self.assertEqual(arguments.count("--"), 1)
            for flag in ("--ignore-config", "--no-plugin-dirs", "--no-cache-dir", "--skip-download", "--no-playlist", "--dump-single-json"):
                self.assertIn(flag, arguments)
            extractors = arguments[arguments.index("--use-extractors") + 1]
            self.assertEqual(extractors.split(","), list(EXTRACTORS))
            self.assertNotIn("generic", extractors.lower())
            for forbidden in ("--exec", "-o", "--output", "--config-locations", "--enable-file-urls", "--cookies", "--cookies-from-browser", "--batch-file", "--load-info-json", "--paths"):
                self.assertNotIn(forbidden, arguments)
        self.assertEqual(search_arguments(None, "youtube", "daft punk  one more time", 5)[-1], "ytsearch5:daft punk one more time")
        self.assertEqual(search_arguments(None, "soundcloud", "lofi", 99)[-1], "scsearch5:lofi")
        self.assertEqual(describe_arguments(None, "https://www.youtube.com/playlist?list=PL1")[-5:], ["--flat-playlist", "--playlist-end", str(PLAYLIST_MAX), "--", "https://www.youtube.com/playlist?list=PL1"])
        resolved = resolve_arguments("deno:/usr/bin/deno", "https://youtu.be/aaaaaaaaaaa")
        self.assertEqual(resolved[resolved.index("--js-runtimes") + 1], "deno:/usr/bin/deno")
        self.assertIn("protocol=https", resolved[resolved.index("--format") + 1])
        with self.assertRaises(InvalidArgument):
            search_arguments(None, "vimeo", "x", 1)

    def test_option_injection_is_refused_before_any_process(self) -> None:
        for text in (*INJECTIONS, "", "   ", "a\x00b", "titre\nsuite", "x" * 201):
            with self.assertRaises(InvalidArgument, msg=text) as caught:
                clean_query(text)
            self.assertEqual(caught.exception.key, "music.query_invalid", text)
        self.assertEqual(clean_query("  AC/DC   Back in Black "), "AC/DC Back in Black")
        for url in (
            *INJECTIONS,
            "file:///etc/passwd",
            "file:///C:/Windows/win.ini",
            "http://www.youtube.com/watch?v=aaaaaaaaaaa",
            "https://127.0.0.1/watch?v=aaaaaaaaaaa",
            "https://169.254.169.254/latest/meta-data/",
            "https://[::1]/watch",
            "https://evil.example/watch?v=aaaaaaaaaaa",
            "https://youtube.com.evil.example/watch",
            "https://notyoutube.com/watch",
            "https://user:secret@www.youtube.com/watch?v=aaaaaaaaaaa",
            "https://www.youtube.com:8443/watch?v=aaaaaaaaaaa",
            "https://www.youtube.com/watch?v=a b",
            "ftp://www.youtube.com/x",
            "https://www.youtube.com/" + "a" * 400,
        ):
            self.assertIsNone(web_page(url) if url.startswith("http") else None, url)
            with self.assertRaises(InvalidArgument, msg=url) as caught:
                clean_page(url)
            self.assertEqual(caught.exception.key, "music.web_unsupported", url)
        for url, source in (("https://www.youtube.com/watch?v=aaaaaaaaaaa", "youtube"), ("https://music.youtube.com/watch?v=aaaaaaaaaaa", "youtube"), ("https://youtu.be/aaaaaaaaaaa", "youtube"), ("https://soundcloud.com/a/b", "soundcloud"), ("https://artiste.bandcamp.com/track/x", "bandcamp")):
            self.assertEqual(web_page(url), source)
            self.assertEqual(clean_page(f"  {url} "), url)

    def test_children_never_see_the_bot_secrets(self) -> None:
        environment = child_environment({"PATH": "/usr/bin", "NEX_TOKEN": "jeton-secret", "RCORD_BOT_TOKEN": "jeton-secret", "NEX_DEEPL_KEY": "cle", "HOME": "/home/nex", "PYTHONPATH": "/tmp/evil"})
        self.assertEqual(environment["PATH"], "/usr/bin")
        self.assertEqual(environment["HOME"], "/home/nex")
        self.assertNotIn("jeton-secret", str(environment))
        self.assertNotIn("NEX_DEEPL_KEY", environment)
        self.assertNotIn("PYTHONPATH", environment)

    def test_the_javascript_runtime_is_named_by_kind_and_path(self) -> None:
        self.assertIsNone(find_js_runtime("aucun"))
        self.assertIsNone(find_js_runtime("programme-introuvable-nex"))
        def only_deno(name: str) -> str | None:
            return "/opt/bin/deno" if name == "deno" else None

        def only_python(name: str) -> str | None:
            return "/opt/bin/python3" if name == "python3" else None

        with mock.patch.object(ytdlp.shutil, "which", only_deno):
            self.assertEqual(find_js_runtime(None), "deno:/opt/bin/deno")
            self.assertEqual(find_js_runtime("deno"), "deno:/opt/bin/deno")
            self.assertIsNone(find_js_runtime("node"))
        with mock.patch.object(ytdlp.shutil, "which", only_python):
            self.assertIsNone(find_js_runtime("python3"))

    def test_error_lines_become_plain_messages(self) -> None:
        for line, key in (
            ("ERROR: [youtube] x: Private video. Sign in if you've been granted access", "music.web_private"),
            ("ERROR: [youtube] x: Sign in to confirm your age. This video may be inappropriate", "music.web_age"),
            ("ERROR: [youtube] x: Sign in to confirm you’re not a bot", "music.web_blocked"),
            ("ERROR: unable to download: HTTP Error 429: Too Many Requests", "music.web_blocked"),
            ("ERROR: No suitable extractor found for URL https://example.com/a", "music.web_unsupported"),
            ("ERROR: [youtube] x: Requested format is not available", "music.web_no_audio"),
            ("ERROR: [youtube] x: The uploader has not made this video available in your country", "music.web_region"),
            ("ERROR: [youtube] x: This video is unavailable", "music.web_unavailable"),
            ("ERROR: [youtube] x: This live stream recording is not available.", "music.web_unavailable"),
            ("Traceback (most recent call last): boom", "music.web_failed"),
        ):
            self.assertEqual(error_key(line), key, line)


class Parsing(unittest.TestCase):
    def test_a_listing_keeps_only_allowed_pages_and_caps_a_playlist(self) -> None:
        entries = [video(f"{index:011d}", f"Titre {index}") for index in range(80)]
        entries[3] = {**entries[3], "url": "https://169.254.169.254/latest", "id": "x"}
        entries[4] = {**entries[4], "url": "file:///etc/passwd"}
        entries[5] = {**entries[5], "title": "[Private video]"}
        entries[6] = {**entries[6], "title": "ligne\r\ncoupée\x00" + "x" * 300}
        listing = listing_of(playlist(entries, count=120))
        self.assertEqual(len(listing.entries), PLAYLIST_MAX)
        self.assertTrue(listing.truncated)
        self.assertEqual(listing.total, 120)
        self.assertEqual(listing.title, "Ma liste")
        urls = [entry.url for entry in listing.entries]
        self.assertTrue(all(url.startswith("https://www.youtube.com/watch?v=") for url in urls))
        cut = next(entry for entry in listing.entries if entry.title.startswith("ligne"))
        self.assertEqual(len(cut.title), 100)
        self.assertNotIn("\n", cut.title)
        first = listing.entries[0]
        self.assertEqual((first.author, first.duration_ms, first.live, first.source), ("Artiste", 200_000, False, "youtube"))
        self.assertEqual(first.thumbnail, "https://i.ytimg.com/vi/00000000000/hqdefault.jpg")

    def test_a_single_page_a_live_and_foreign_covers(self) -> None:
        single = listing_of({"_type": "video", "id": "bbbbbbbbbbb", "webpage_url": "https://www.youtube.com/watch?v=bbbbbbbbbbb", "title": "Seul", "duration": 61.4, "uploader": "Chaîne", "is_live": False})
        self.assertEqual((len(single.entries), single.title, single.truncated), (1, None, False))
        self.assertEqual(single.entries[0].duration_ms, 61_400)
        live = listing_of({"_type": "video", "id": "ccccccccccc", "webpage_url": "https://www.youtube.com/watch?v=ccccccccccc", "title": "Direct", "duration": None, "is_live": True})
        self.assertTrue(live.entries[0].live)
        self.assertIsNone(live.entries[0].duration_ms)
        cloud = listing_of({"_type": "video", "id": "42", "webpage_url": "https://soundcloud.com/a/b", "title": "Nuage", "duration": 10, "thumbnails": [{"url": "https://evil.example/a.jpg"}, {"url": "https://i1.sndcdn.com/artworks-x-large.jpg"}, {"url": "http://i1.sndcdn.com/b.jpg"}]})
        self.assertEqual(cloud.entries[0].thumbnail, "https://i1.sndcdn.com/artworks-x-large.jpg")
        self.assertEqual(cloud.entries[0].source, "soundcloud")
        with self.assertRaises(InvalidArgument):
            listing_of({"_type": "video", "webpage_url": "https://evil.example/x", "title": "Non"})
        with self.assertRaises(InvalidArgument):
            listing_of(["pas", "un", "objet"])

    def test_a_resolved_stream_is_checked_and_its_headers_filtered(self) -> None:
        found = stream_of(stream("https://media.example/audio?" + "x" * 1500))
        self.assertEqual((found.protocol, found.codec, found.size, found.duration_ms, found.live), ("https", "opus", 10, 200_000, False))
        self.assertEqual(found.headers, (("User-Agent", "UA/1"),))
        refused: list[dict[str, Any]] = [
            stream("file:///etc/passwd"),
            stream("http://media.example/audio"),
            stream("https://user:pw@media.example/audio"),
            stream("https://media.example/a b"),
            stream(protocol="http_dash_segments"),
            stream(protocol="file"),
            {"_type": "playlist", "entries": []},
            stream("https://media.example/" + "x" * 5000),
        ]
        for broken in refused:
            with self.assertRaises(InvalidArgument, msg=str(broken)[:60]):
                stream_of(broken)
        live = stream_of(stream("https://media.example/live.m3u8", protocol="m3u8_native", is_live=True, acodec="mp4a.40.2", filesize=None))
        self.assertEqual((live.protocol, live.live, live.duration_ms, live.size, live.codec), ("m3u8_native", True, None, None, "mp4a.40.2"))


class WebRuns(unittest.IsolatedAsyncioTestCase):
    def setUp(self) -> None:
        self.runner = FakeRunner()
        self.clock = Clock()
        self.web = WebMusic(runner=self.runner, resolver=resolver_for(HOSTS), clock=self.clock, max_seconds=600)

    async def test_a_search_is_cached_and_a_disabled_instance_refuses(self) -> None:
        self.runner.payloads["ytsearch5:daft punk"] = playlist([video(f"{index:011d}", f"Titre {index}") for index in range(5)])
        first = await self.web.search("daft  punk")
        again = await self.web.search("daft punk")
        self.assertEqual(len(first.entries), 5)
        self.assertIs(first, again)
        self.assertEqual(self.runner.listings(), ["ytsearch5:daft punk"])
        self.clock.advance(301)
        await self.web.search("daft punk")
        self.assertEqual(len(self.runner.calls), 2)
        self.runner.payloads["ytsearch1:rien"] = playlist([])
        with self.assertRaises(InvalidArgument) as caught:
            await self.web.search("rien", 1)
        self.assertEqual(caught.exception.key, "music.web_no_result")
        off = WebMusic(enabled=False, runner=self.runner)
        for call in (off.search("x"), off.describe("https://youtu.be/aaaaaaaaaaa"), off.resolve("https://youtu.be/aaaaaaaaaaa")):
            with self.assertRaises(InvalidArgument) as caught:
                await call
            self.assertEqual(caught.exception.key, "music.web_missing")

    async def test_no_process_runs_for_an_injection_or_a_private_address(self) -> None:
        for text in INJECTIONS:
            with self.assertRaises(InvalidArgument):
                await self.web.search(text)
            with self.assertRaises(InvalidArgument):
                await self.web.describe(text)
            with self.assertRaises(InvalidArgument):
                await self.web.resolve(text)
        for url, key in (("https://rebind.youtube.com/watch?v=aaaaaaaaaaa", "music.url_private"), ("https://absent.youtube.com/watch?v=aaaaaaaaaaa", "music.url_unreachable"), ("file:///etc/passwd", "music.web_unsupported"), ("https://127.0.0.1/a", "music.web_unsupported"), ("https://169.254.169.254/a", "music.web_unsupported")):
            for call in (self.web.describe, self.web.resolve):
                with self.assertRaises(InvalidArgument, msg=url) as caught:
                    await call(url)
                self.assertEqual(caught.exception.key, key, url)
        self.assertEqual(self.runner.calls, [])

    async def test_failures_durations_and_broken_output(self) -> None:
        page = "https://www.youtube.com/watch?v=aaaaaaaaaaa"
        self.runner.failures[page] = "ERROR: [youtube] aaaaaaaaaaa: Private video"
        with self.assertRaises(InvalidArgument) as caught:
            await self.web.describe(page)
        self.assertEqual(caught.exception.key, "music.web_private")
        del self.runner.failures[page]
        self.runner.streams = [stream(duration=601)]
        with self.assertRaises(InvalidArgument) as caught:
            await self.web.resolve(page)
        self.assertEqual((caught.exception.key, caught.exception.values["maximum"]), ("music.too_long", 10))
        long = listing_of(playlist([video("ddddddddddd", "Long", 601)])).entries[0]
        with self.assertRaises(InvalidArgument):
            self.web.checked(long)

        async def garbage(arguments: list[str], timeout: float) -> RunResult:
            return RunResult(0, b"<html>not json", "")

        with self.assertRaises(InvalidArgument) as caught:
            await WebMusic(runner=garbage, resolver=resolver_for(HOSTS)).search("x")
        self.assertEqual(caught.exception.key, "music.web_failed")

    async def test_at_most_two_extractions_run_at_once(self) -> None:
        running = 0
        peak = 0

        async def slow(arguments: list[str], timeout: float) -> RunResult:
            nonlocal running, peak
            running += 1
            peak = max(peak, running)
            await asyncio.sleep(0.01)
            running -= 1
            return RunResult(0, json.dumps(playlist([video("aaaaaaaaaaa", "Titre")])).encode(), "")

        web = WebMusic(runner=slow, resolver=resolver_for(HOSTS))
        await asyncio.gather(*(web.search(f"titre {index}") for index in range(6)))
        self.assertEqual(peak, 2)


class FakeProcess:
    def __init__(self, output: bytes, errors: bytes, code: int, hang: bool) -> None:
        self.stdout = asyncio.StreamReader()
        self.stderr = asyncio.StreamReader()
        self.returncode: int | None = None
        self.killed = False
        self._code = code
        self._hang = hang
        self._done = asyncio.Event()
        if not hang:
            self.stdout.feed_data(output)
            self.stdout.feed_eof()
            self.stderr.feed_data(errors)
            self.stderr.feed_eof()
            self._done.set()

    async def wait(self) -> int:
        await self._done.wait()
        if self.returncode is None:
            self.returncode = self._code
        return self.returncode

    def kill(self) -> None:
        self.killed = True
        self.returncode = -9
        self.stdout.feed_eof()
        self.stderr.feed_eof()
        self._done.set()


class Subprocess(unittest.IsolatedAsyncioTestCase):
    async def run_with(self, process: FakeProcess, timeout: float = 5.0) -> tuple[RunResult | None, list[Any], dict[str, Any]]:
        seen: list[Any] = []
        options: dict[str, Any] = {}

        async def spawn(*argv: str, **kwargs: Any) -> FakeProcess:
            seen.extend(argv)
            options.update(kwargs)
            return process

        with mock.patch.object(ytdlp.asyncio, "create_subprocess_exec", spawn), mock.patch.dict(ytdlp.os.environ, {"NEX_TOKEN": "jeton-secret-de-test"}):
            try:
                result = await run_module(search_arguments(None, "youtube", "titre", 1), timeout)
            except InvalidArgument as error:
                options["error"] = error.key
                result = None
        return result, seen, options

    async def test_the_module_runs_as_an_argument_list_without_a_shell_or_secrets(self) -> None:
        result, argv, options = await self.run_with(FakeProcess(b"{}", b"", 0, False))
        assert result is not None
        self.assertEqual((result.code, result.output), (0, b"{}"))
        self.assertEqual(argv[:4], [sys.executable, "-I", "-m", "yt_dlp"])
        self.assertEqual(argv[-2:], ["--", "ytsearch1:titre"])
        self.assertTrue(all(isinstance(part, str) for part in argv))
        self.assertNotIn("shell", options)
        self.assertEqual(options["stdin"], asyncio.subprocess.DEVNULL)
        self.assertNotIn("jeton-secret-de-test", str(options["env"]))
        self.assertNotIn("jeton-secret-de-test", " ".join(argv))

    async def test_a_hung_extraction_is_killed_at_the_deadline(self) -> None:
        process = FakeProcess(b"", b"", 0, True)
        result, _argv, options = await self.run_with(process, 0.05)
        self.assertIsNone(result)
        self.assertEqual(options["error"], "music.web_timeout")
        self.assertTrue(process.killed)

    async def test_an_oversized_answer_is_refused(self) -> None:
        with mock.patch.object(ytdlp, "OUTPUT_MAX", 16):
            process = FakeProcess(b"x" * 64, b"", 0, False)
            result, _argv, options = await self.run_with(process)
        self.assertIsNone(result)
        self.assertEqual(options["error"], "music.web_failed")

    async def test_a_missing_interpreter_is_reported(self) -> None:
        async def spawn(*argv: str, **kwargs: Any) -> FakeProcess:
            raise FileNotFoundError("python")

        with mock.patch.object(ytdlp.asyncio, "create_subprocess_exec", spawn):
            with self.assertRaises(InvalidArgument) as caught:
                await run_module(["--version"], 1.0)
        self.assertEqual(caught.exception.key, "music.web_missing")


Handler = Callable[[str, str, dict[str, str]], bytes]


class RoutedWriter(FakeWriter):
    def __init__(self, reader: asyncio.StreamReader, host: str, handler: Handler, log: list[tuple[str, str, dict[str, str]]]) -> None:
        super().__init__()
        self._reader = reader
        self._host = host
        self._handler = handler
        self._log = log

    def write(self, data: bytes) -> None:
        super().write(data)
        text = bytes(self.sent).decode("latin-1")
        if "\r\n\r\n" not in text:
            return
        lines = text.split("\r\n")
        path = lines[0].split(" ")[1]
        headers = {name.strip().lower(): value.strip() for name, _, value in (line.partition(":") for line in lines[1:]) if value}
        self._log.append((self._host, path, headers))
        self._reader.feed_data(self._handler(self._host, path, headers))
        self._reader.feed_eof()


class RoutedConnector:
    def __init__(self, handler: Handler) -> None:
        self.handler = handler
        self.connections: list[tuple[str, int, str]] = []
        self.requests: list[tuple[str, str, dict[str, str]]] = []

    async def __call__(self, address: str, port: int, host: str) -> tuple[asyncio.StreamReader, asyncio.StreamWriter]:
        self.connections.append((address, port, host))
        reader = asyncio.StreamReader()
        return reader, cast("asyncio.StreamWriter", RoutedWriter(reader, host, self.handler, self.requests))


def ok(body: bytes, extra: str = "") -> bytes:
    return f"HTTP/1.1 200 OK\r\nContent-Length: {len(body)}\r\n{extra}\r\n".encode("ascii") + body


def ranged(data: bytes) -> Handler:
    def handler(host: str, path: str, headers: dict[str, str]) -> bytes:
        first, _, last = headers["range"].removeprefix("bytes=").partition("-")
        start, end = int(first), min(int(last), len(data) - 1)
        if start >= len(data):
            return b"HTTP/1.1 416 Range Not Satisfiable\r\nContent-Length: 0\r\n\r\n"
        part = data[start : end + 1]
        return f"HTTP/1.1 206 Partial Content\r\nContent-Length: {len(part)}\r\nContent-Range: bytes {start}-{end}/{len(data)}\r\n\r\n".encode("ascii") + part

    return handler


class Fetching(unittest.IsolatedAsyncioTestCase):
    async def collect(self, chunks: AsyncIterator[bytes]) -> bytes:
        return b"".join([chunk async for chunk in chunks])

    async def test_a_signed_url_is_read_by_ranges_from_the_checked_ipv4_address(self) -> None:
        data = bytes(range(256)) * 10
        connector = RoutedConnector(ranged(data))
        url = "https://media.example/audio?expire=1&sig=" + "s" * 900
        received = await self.collect(ranged_chunks(url, resolver_for(HOSTS), connector, (("User-Agent", "UA/1"),), len(data), 1000))
        self.assertEqual(received, data)
        self.assertEqual({connection for connection in connector.connections}, {(PUBLIC, 443, "media.example")})
        self.assertEqual([request[2]["range"] for request in connector.requests], ["bytes=0-999", "bytes=1000-1999", "bytes=2000-2559"])
        self.assertTrue(all(request[2]["user-agent"] == "UA/1" for request in connector.requests))
        unknown = RoutedConnector(ranged(data))
        self.assertEqual(await self.collect(ranged_chunks(url, resolver_for(HOSTS), unknown, (), None, 1000)), data)

    async def test_a_refusal_a_private_redirect_or_a_bad_header_cuts_the_source(self) -> None:
        for response in (b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\n\r\n", b"HTTP/1.1 302 Found\r\nLocation: https://inside.example/audio\r\n\r\n", b"HTTP/1.1 302 Found\r\nLocation: https://169.254.169.254/latest/meta-data/\r\n\r\n"):
            connector = RoutedConnector(lambda host, path, headers, response=response: response)
            with self.assertRaises(SourceCut):
                await self.collect(ranged_chunks("https://media.example/audio", resolver_for(HOSTS), connector, (), 100))
            self.assertEqual(connector.connections, [(PUBLIC, 443, "media.example")])
        idle = RoutedConnector(ranged(b"x"))
        for url in ("https://inside.example/audio", "https://127.0.0.1/audio", "https://[fc00::1]/audio", "file:///etc/passwd", "http://media.example/audio"):
            with self.assertRaises(SourceCut, msg=url):
                await self.collect(ranged_chunks(url, resolver_for(HOSTS), idle, (), 100))
        with self.assertRaises(SourceCut):
            await self.collect(ranged_chunks("https://media.example/audio", resolver_for(HOSTS), idle, (("X-Test", "a\r\nHost: evil"),), 100))
        self.assertEqual(idle.connections, [])

    async def test_a_public_redirect_is_followed_to_a_checked_host(self) -> None:
        def handler(host: str, path: str, headers: dict[str, str]) -> bytes:
            if host == "media.example":
                return b"HTTP/1.1 302 Found\r\nLocation: https://cdn.example/final\r\n\r\n"
            return ranged(b"abcdef")(host, path, headers)

        connector = RoutedConnector(handler)
        self.assertEqual(await self.collect(ranged_chunks("https://media.example/audio", resolver_for(HOSTS), connector, (), 6)), b"abcdef")
        self.assertEqual([connection[2] for connection in connector.connections], ["media.example", "cdn.example"])

    def test_an_hls_playlist_is_parsed(self) -> None:
        master = parse_hls("#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=900000\nhigh/index.m3u8\n#EXT-X-STREAM-INF:BANDWIDTH=120000,CODECS=\"mp4a\"\nlow/index.m3u8\n", "https://cdn.example/live/master.m3u8")
        self.assertEqual(min(master.variants), (120000, "https://cdn.example/live/low/index.m3u8"))
        media = parse_hls('#EXTM3U\n#EXT-X-TARGETDURATION:4\n#EXT-X-MEDIA-SEQUENCE:7\n#EXT-X-MAP:URI="init.mp4",BYTERANGE="100@0"\n#EXTINF:4,\n#EXT-X-BYTERANGE:50@100\nall.mp4\n#EXTINF:4,\n#EXT-X-BYTERANGE:60\nall.mp4\n#EXT-X-ENDLIST\n', "https://cdn.example/a/index.m3u8")
        self.assertEqual((media.sequence, media.target, media.ended, media.encrypted), (7, 4.0, True, False))
        assert media.init is not None
        self.assertEqual((media.init.url, media.init.byte_range), ("https://cdn.example/a/init.mp4", (0, 99)))
        self.assertEqual([part.byte_range for part in media.parts], [(100, 149), (150, 209)])
        self.assertTrue(parse_hls('#EXTM3U\n#EXT-X-KEY:METHOD=AES-128,URI="k"\n#EXTINF:1,\na.ts\n', "https://cdn.example/x.m3u8").encrypted)
        with self.assertRaises(SourceInvalid):
            parse_hls("<html>", "https://cdn.example/x.m3u8")

    async def test_a_live_playlist_is_followed_segment_by_segment(self) -> None:
        rounds = 0

        def handler(host: str, path: str, headers: dict[str, str]) -> bytes:
            nonlocal rounds
            if path == "/live/master.m3u8":
                return ok(b"#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=900000\nhigh.m3u8\n#EXT-X-STREAM-INF:BANDWIDTH=64000\nlow.m3u8\n")
            if path == "/live/low.m3u8":
                rounds += 1
                first = 10 + rounds
                names = "".join(f"#EXTINF:2,\nseg{index}.ts\n" for index in range(first, first + 5))
                end = "#EXT-X-ENDLIST\n" if rounds >= 3 else ""
                return ok(f"#EXTM3U\n#EXT-X-TARGETDURATION:2\n#EXT-X-MEDIA-SEQUENCE:{first}\n{names}{end}".encode("ascii"))
            return ok(path.rsplit("/", 1)[1].encode("ascii") + b";")

        connector = RoutedConnector(handler)
        received = await self.collect(hls_chunks("https://cdn.example/live/master.m3u8", resolver_for(HOSTS), connector, (), True, no_wait))
        self.assertEqual(received, b"seg13.ts;seg14.ts;seg15.ts;seg16.ts;seg17.ts;")
        self.assertNotIn("/live/high.m3u8", [request[1] for request in connector.requests])

    async def test_an_encrypted_or_private_playlist_is_refused(self) -> None:
        locked = RoutedConnector(lambda host, path, headers: ok(b'#EXTM3U\n#EXT-X-KEY:METHOD=AES-128,URI="https://cdn.example/key"\n#EXTINF:2,\na.ts\n#EXT-X-ENDLIST\n'))
        with self.assertRaises(SourceInvalid):
            await self.collect(hls_chunks("https://cdn.example/a.m3u8", resolver_for(HOSTS), locked, (), False, no_wait))
        inside = RoutedConnector(lambda host, path, headers: ok(b"#EXTM3U\n#EXTINF:2,\nhttps://inside.example/secret.ts\n#EXT-X-ENDLIST\n"))
        with self.assertRaises(SourceCut):
            await self.collect(hls_chunks("https://cdn.example/a.m3u8", resolver_for(HOSTS), inside, (), False, no_wait))
        self.assertEqual({connection[2] for connection in inside.connections}, {"cdn.example"})

    def test_ffmpeg_copies_native_opus_and_encodes_the_rest(self) -> None:
        copy = web_args(True, 0, 100, "aucun")
        self.assertEqual(copy[copy.index("-c:a") + 1], "copy")
        self.assertNotIn("libopus", copy)
        self.assertNotIn("-af", copy)
        self.assertNotIn("-ss", copy)
        encode = web_args(False, 83_500, 150, "bassboost")
        self.assertEqual(encode[encode.index("-c:a") + 1], "libopus")
        self.assertEqual(encode[encode.index("-ss") + 1], "83.500")
        self.assertIn("volume=1.500", encode[encode.index("-af") + 1])
        for arguments in (copy, encode):
            self.assertEqual(arguments[arguments.index("-protocol_whitelist") + 1], "pipe")
            self.assertEqual(arguments[arguments.index("-i") + 1], "pipe:0")
            self.assertEqual(arguments[-3:], ["-f", "ogg", "pipe:1"])
            self.assertFalse(any(part.startswith(("http", "file:", "concat:")) for part in arguments))
        self.assertTrue(is_ogg_opus(b"OggS" + bytes(24) + b"OpusHead" + bytes(20)))
        self.assertFalse(is_ogg_opus(b"ID3\x04" + bytes(60)))


class FakeEncoder:
    def __init__(self) -> None:
        self.runs: list[list[str]] = []
        self.fed: list[bytes] = []
        self.script: list[str] = []
        self.packets = 3

    def __call__(self, ffmpeg: str, args: list[str], feed: AsyncIterator[bytes] | None) -> AsyncGenerator[bytes, None]:
        self.runs.append(args)
        return self._run(feed)

    async def _run(self, feed: AsyncIterator[bytes] | None) -> AsyncGenerator[bytes, None]:
        step = self.script.pop(0) if self.script else "ok"
        consumed = b""
        try:
            if feed is not None:
                async for chunk in feed:
                    consumed += chunk
        finally:
            closer = getattr(feed, "aclose", None)
            if closer is not None:
                await closer()
        self.fed.append(consumed)
        if step == "not_opus":
            raise SourceInvalid("music.not_opus")
        for _ in range(self.packets):
            await asyncio.sleep(0)
            yield PACKET
        if step == "cut":
            raise SourceCut("music.cut")


def web_sources(runner: FakeRunner, connector: RoutedConnector, *, ffmpeg: str | None = "ffmpeg-de-test") -> Sources:
    web = WebMusic(runner=runner, resolver=resolver_for(HOSTS), max_seconds=600)
    sources = Sources(AudioConfig(ffmpeg, None, resolver_for(HOSTS), web))
    sources.connect = connector
    return sources


def web_track(identifier: str = "aaaaaaaaaaa", title: str = "Premier titre") -> Track:
    return Track("web", f"https://www.youtube.com/watch?v={identifier}", title, MEMBER, 200_000, False, "Artiste", f"https://i.ytimg.com/vi/{identifier}/hqdefault.jpg")


class JustInTime(unittest.IsolatedAsyncioTestCase):
    def setUp(self) -> None:
        self.runner = FakeRunner()
        self.connector = RoutedConnector(ranged(b"0123456789"))
        self.encoder = FakeEncoder()
        patcher = mock.patch.object(audio_sources, "encoded", self.encoder)
        patcher.start()
        self.addCleanup(patcher.stop)
        self.sources = web_sources(self.runner, self.connector)

    async def drain(self, track: Track, start_ms: int = 0, volume: int = 100, filter_name: str = "aucun") -> list[bytes]:
        return [packet async for packet in self.sources.packets(track, start_ms, volume, filter_name)]

    async def test_native_opus_is_copied_and_fetched_through_the_checked_address(self) -> None:
        packets = await self.drain(web_track())
        self.assertEqual(packets, [PACKET] * 3)
        self.assertEqual(self.runner.resolves(), ["https://www.youtube.com/watch?v=aaaaaaaaaaa"])
        self.assertEqual(self.encoder.runs[0][self.encoder.runs[0].index("-c:a") + 1], "copy")
        self.assertEqual(self.encoder.fed, [b"0123456789"])
        self.assertEqual(self.connector.connections[0], (PUBLIC, 443, "media.example"))
        self.assertEqual(self.connector.requests[0][2]["user-agent"], "UA/1")
        self.assertNotIn("cookie", self.connector.requests[0][2])

    async def test_volume_filter_seek_or_another_codec_go_through_the_encoder(self) -> None:
        for volume, filter_name, start in ((150, "aucun", 0), (100, "nightcore", 0), (60, "bassboost", 42_000)):
            self.encoder.runs.clear()
            await self.drain(web_track(), start, volume, filter_name)
            run = self.encoder.runs[0]
            self.assertEqual(run[run.index("-c:a") + 1], "libopus", filter_name)
            self.assertEqual("-ss" in run, start > 0)
        self.encoder.runs.clear()
        await self.drain(web_track(), 42_000)
        self.assertEqual(self.encoder.runs[0][self.encoder.runs[0].index("-c:a") + 1], "copy")
        self.assertEqual(self.encoder.runs[0][self.encoder.runs[0].index("-ss") + 1], "42.000")
        self.runner.streams = [stream(acodec="mp4a.40.2")]
        self.encoder.runs.clear()
        await self.drain(web_track())
        self.assertEqual(self.encoder.runs[0][self.encoder.runs[0].index("-c:a") + 1], "libopus")
        self.runner.streams = [stream()]
        self.encoder.runs.clear()
        self.assertEqual(await self.drain(web_track(), 0, 0), [audio_sources.OPUS_SILENCE] * 3)

    async def test_a_copy_that_is_not_bot_opus_falls_back_to_the_encoder(self) -> None:
        self.encoder.script = ["not_opus", "ok"]
        self.assertEqual(await self.drain(web_track()), [PACKET] * 3)
        self.assertEqual([run[run.index("-c:a") + 1] for run in self.encoder.runs], ["copy", "libopus"])
        self.assertEqual(len(self.runner.resolves()), 1)

    async def test_failures_are_sorted_into_retry_or_skip(self) -> None:
        page = "https://www.youtube.com/watch?v=aaaaaaaaaaa"
        for line, kind, key in (("ERROR: Private video", SourceInvalid, "music.web_private"), ("ERROR: something odd", SourceCut, "music.web_failed")):
            self.runner.failures[page] = line
            with self.assertRaises(kind) as caught:
                await self.drain(web_track())
            self.assertEqual(cast("Any", caught.exception).key, key)
        del self.runner.failures[page]
        self.runner.streams = [stream("https://inside.example/audio")]
        with self.assertRaises(SourceCut):
            await self.drain(web_track())
        self.assertEqual([connection[2] for connection in self.connector.connections], [])
        without = web_sources(self.runner, self.connector, ffmpeg=None)
        with self.assertRaises(SourceInvalid) as caught:
            [packet async for packet in without.packets(web_track(), 0, 100, "aucun")]
        self.assertEqual(caught.exception.key, "music.needs_ffmpeg")

    async def test_the_queue_holds_pages_only_and_each_launch_resolves_again(self) -> None:
        voice = FakeVoice()
        await voice.join(GUILD, VOICE)
        player = Player(GUILD, self.sources, voice, volume=100, on_change=lambda _player: None, logger=quiet_logger(), sleep=no_wait)
        self.encoder.packets = 40
        self.encoder.script = ["cut", "ok", "ok"]
        self.runner.streams = [stream("https://media.example/audio?expire=1"), stream("https://media.example/audio?expire=2"), stream("https://media.example/audio?expire=3")]
        player.enqueue([web_track("aaaaaaaaaaa", "Un"), web_track("bbbbbbbbbbb", "Deux")])
        self.assertEqual(self.runner.resolves(), [])
        self.assertTrue(all(entry.ref.startswith("https://www.youtube.com/watch?v=") for entry in player.tracks()))
        await until(lambda: player.current is None, 200_000)
        self.assertEqual(self.runner.resolves(), ["https://www.youtube.com/watch?v=aaaaaaaaaaa", "https://www.youtube.com/watch?v=aaaaaaaaaaa", "https://www.youtube.com/watch?v=bbbbbbbbbbb"])
        self.assertEqual([request[1] for request in self.connector.requests], ["/audio?expire=1", "/audio?expire=2", "/audio?expire=3"])
        self.assertEqual(self.encoder.runs[1][self.encoder.runs[1].index("-ss") + 1], "0.800")
        await player.shutdown()

    async def test_repeat_and_shuffle(self) -> None:
        voice = FakeVoice()
        await voice.join(GUILD, VOICE)
        changes: list[str] = []
        player = Player(GUILD, self.sources, voice, volume=100, on_change=lambda entry: changes.append(entry.loop), logger=quiet_logger(), sleep=no_wait)
        self.assertEqual([player.cycle_loop(), player.cycle_loop(), player.cycle_loop()], ["track", "queue", "off"])
        player.loop = "track"
        player.enqueue([web_track("aaaaaaaaaaa", "Un"), web_track("bbbbbbbbbbb", "Deux")])
        await until(lambda: len(self.runner.resolves()) >= 3, 200_000)
        self.assertEqual(set(self.runner.resolves()), {"https://www.youtube.com/watch?v=aaaaaaaaaaa"})
        player.loop = "queue"
        skipped = player.skip()
        assert skipped is not None and player.current is not None
        self.assertEqual((skipped.title, player.current.title, [entry.title for entry in player.queue]), ("Un", "Deux", ["Un"]))
        player.loop = "off"
        player.queue.extend(web_track(f"{index:011d}", f"T{index}") for index in range(20))
        before = [entry.title for entry in player.queue]
        self.assertEqual(player.shuffle(), 21)
        self.assertNotEqual([entry.title for entry in player.queue], before)
        self.assertEqual(sorted(entry.title for entry in player.queue), sorted(before))
        await player.shutdown()


class WebCommands(unittest.IsolatedAsyncioTestCase):
    async def asyncSetUp(self) -> None:
        self.panels = Panels()
        guilds = self.panels.world.guilds
        guilds.role_list = [role(BOT_ROLE, "Nex", 5, BOT_BITS) if entry["id"] == BOT_ROLE else entry for entry in guilds.role_list]
        self.voice = FakeVoice(delay=0.002)
        self.panels.host.voice = self.voice
        command = self.panels.registry.command(("music", "play"))
        assert command is not None
        self.cog = cast("MusicCog", getattr(command.handler, "__self__"))
        self.runner = FakeRunner()
        self.connector = RoutedConnector(ranged(b"0123456789"))
        self.encoder = FakeEncoder()
        self.encoder.packets = 100_000
        patcher = mock.patch.object(audio_sources, "encoded", self.encoder)
        patcher.start()
        self.addCleanup(patcher.stop)
        self.cog.sources = web_sources(self.runner, self.connector)
        self.listen(MEMBER, OTHER, OWNER)

    async def asyncTearDown(self) -> None:
        await self.cog.shutdown()
        self.panels.close()

    def listen(self, *users: str) -> None:
        self.panels.world.guilds.voice = [VoiceMember(BOT, VOICE, True, True), *(VoiceMember(user, VOICE, False, True) for user in users)]

    async def slash(self, author: str, path: str, **options: object) -> Reply:
        self.panels.world.clock.advance(STEP)
        return await self.panels.slash(author, path, **options)

    async def click(self, author: str, custom_id: str, values: list[str] | None = None) -> Reply:
        self.panels.world.clock.advance(STEP)
        player = self.cog.player(GUILD)
        controller = None if player is None else player.controller_id
        return await self.panels.click(author, custom_id, values, message_id=controller or PANEL_MESSAGE)

    def player(self) -> Player:
        found = self.cog.player(GUILD)
        assert found is not None
        return found

    def controller(self) -> dict[str, Any]:
        post = self.panels.world.sender.posts[-1]
        return cast("dict[str, Any]", cast("Any", post.embeds[0]).to_dict())

    async def test_a_title_is_searched_queued_and_played_with_its_cover(self) -> None:
        self.runner.payloads["ytsearch1:daft punk one more time"] = playlist([video("FGBhQbmPwH8", "Daft Punk - One More Time", 322, channel="Daft Punk")])
        reply = await self.slash(MEMBER, "music play", titre="daft punk  one more time")
        self.assertTrue(reply.ephemeral)
        self.assertIn("Daft Punk - One More Time", reply.text)
        self.assertEqual(self.voice.joins, [(GUILD, VOICE)])
        player = self.player()
        current = player.current
        assert current is not None
        self.assertEqual((current.kind, current.ref, current.duration_ms, current.author), ("web", "https://www.youtube.com/watch?v=FGBhQbmPwH8", 322_000, "Daft Punk"))
        await until(lambda: player.position_ms > 0, 50_000)
        self.assertEqual(self.runner.listings(), ["ytsearch1:daft punk one more time"])
        self.assertEqual(self.runner.resolves(), ["https://www.youtube.com/watch?v=FGBhQbmPwH8"])
        embed = self.controller()
        self.assertEqual(embed["thumbnail"]["url"], "https://i.ytimg.com/vi/FGBhQbmPwH8/hqdefault.jpg")
        self.assertIn("**Daft Punk - One More Time**", embed["description"])
        self.assertIn("par Daft Punk", embed["description"])
        self.assertIn("/ 5:22", embed["description"])
        self.assertEqual([field["inline"] for field in embed["fields"][:3]], [True, True, True])
        second = await self.slash(OTHER, "music play", titre="https://youtu.be/bbbbbbbbbbb")
        self.assertIn("position 1", second.text)
        self.assertEqual(self.runner.resolves(), ["https://www.youtube.com/watch?v=FGBhQbmPwH8"])
        self.assertEqual([entry.requester_id for entry in player.queue], [OTHER])

    async def test_a_playlist_link_is_capped_and_says_so(self) -> None:
        link = "https://www.youtube.com/playlist?list=PLx"
        entries = [video(f"{index:011d}", f"Titre {index}", 100) for index in range(60)]
        entries[2] = video("00000000002", "Trop long", 5000)
        self.runner.payloads[link] = playlist(entries, "Soirée", 300)
        reply = await self.slash(MEMBER, "music play", titre=link)
        self.assertIn("49 titre(s) de « Soirée »", reply.text)
        self.assertIn("50 premiers", reply.text)
        self.assertIn("1 titre(s) trop long(s)", reply.text)
        player = self.player()
        self.assertEqual(len(player.queue) + 1, 49)
        await until(lambda: player.position_ms > 0, 50_000)
        self.assertEqual(self.runner.resolves(), ["https://www.youtube.com/watch?v=00000000000"])
        self.assertLessEqual(len(player.queue), QUEUE_MAX)

    async def test_search_shows_five_results_and_the_pick_joins_the_queue(self) -> None:
        self.runner.payloads["ytsearch5:lofi"] = playlist([video(f"{index:011d}", f"Lofi {index}", 60 * (index + 1)) for index in range(5)])
        found = await self.slash(MEMBER, "music search", requete="lofi")
        self.assertTrue(found.ephemeral)
        self.assertEqual(found.option_values("mu:pick"), ["1", "2", "3", "4", "5"])
        self.assertIn("Lofi 4", found.text)
        self.assertIsNone(self.cog.player(GUILD))
        self.assertEqual(self.voice.joins, [])
        picked = await self.click(MEMBER, found.control("mu:pick")["custom_id"], ["3"])
        self.assertIn("Lofi 2", picked.text)
        current = self.player().current
        assert current is not None
        self.assertEqual((current.ref, current.duration_ms), ("https://www.youtube.com/watch?v=00000000002", 180_000))
        stolen = await self.click(OTHER, found.control("mu:pick")["custom_id"], ["1"])
        self.assertNotIn("Lofi 0", stolen.text)
        cloud = await self.slash(MEMBER, "music search", requete="lofi", source="soundcloud")
        self.assertEqual(self.runner.listings()[-1], "scsearch5:lofi")
        self.assertTrue(cloud.ephemeral)

    async def test_injection_private_links_and_plain_http_never_reach_a_process(self) -> None:
        for text in INJECTIONS:
            reply = await self.slash(MEMBER, "music play", titre=text)
            self.assertTrue(reply.ephemeral, text)
            self.assertIn("recherche", reply.text.lower(), text)
        for text, needle in (
            ("http://www.youtube.com/watch?v=aaaaaaaaaaa", "https://"),
            ("file:///etc/passwd", "https://"),
            ("FILE:///C:/Windows/win.ini", "https://"),
            ("ftp://radio.example/a.opus", "https://"),
            ("https://127.0.0.1/a.opus", "privée"),
            ("https://169.254.169.254/latest/meta-data/", "privée"),
            ("https://inside.example/a.opus", "privée"),
            ("https://rebind.youtube.com/watch?v=aaaaaaaaaaa", "privée"),
        ):
            reply = await self.slash(MEMBER, "music play", titre=text)
            self.assertTrue(reply.ephemeral, text)
            self.assertIn(needle, reply.text, text)
            self.assertNotIn("Traceback", reply.text, text)
        self.assertEqual(self.runner.calls, [])
        self.assertEqual(self.connector.connections, [])
        self.assertIsNone(self.cog.player(GUILD))
        self.assertEqual(self.voice.joins, [])

    async def test_the_player_adds_repeats_and_shuffles_from_its_buttons(self) -> None:
        await self.slash(MEMBER, "music play", titre="premier")
        player = self.player()
        opened = await self.click(OTHER, "nexp:mu:add")
        self.assertEqual(opened.kind, "modal")
        self.runner.payloads["ytsearch1:second titre"] = playlist([video("bbbbbbbbbbb", "Second titre")])
        self.panels.world.clock.advance(STEP)
        await self.panels.submit(OTHER, "nexp:mu:addsave", {"titre": "second titre"})
        self.assertEqual([entry.title for entry in player.queue], ["Second titre"])
        assert player.notice is not None
        self.assertEqual(player.notice[0], "music.notice_added")
        refused = await self.click(OTHER, "nexp:mu:loop")
        self.assertIn("DJ", refused.text)
        self.assertEqual(player.loop, "off")
        await self.click(OWNER, "nexp:mu:loop")
        self.assertEqual(player.loop, "track")
        looped = await self.slash(OWNER, "music loop", mode="queue")
        self.assertIn("Répéter la file", looped.text)
        alone = await self.slash(OWNER, "music shuffle")
        self.assertIn("deux titres", alone.text)
        player.queue.append(web_track("ccccccccccc", "Troisième"))
        shuffled = await self.slash(OWNER, "music shuffle")
        self.assertIn("2 titres", shuffled.text)
        rows = str([cast("Any", row).to_dict() for row in self.cog.controller_rows(GUILD, player)])
        self.assertNotIn("mu:station", rows)
        self.assertIn("Répéter la file", rows)

    async def test_a_refused_cover_is_dropped_and_the_player_still_shows(self) -> None:
        from rcord_bot import ErrorCodes, RcordApiError

        sender = self.panels.world.sender
        original = sender.send_message
        refusals = 0

        async def picky(channel_id: str, content: str, **options: Any) -> Any:
            nonlocal refusals
            embeds = [embed.to_dict() for embed in cast("list[Any]", options.get("embeds") or [])]
            if any("thumbnail" in embed for embed in embeds):
                refusals += 1
                raise RcordApiError(400, ErrorCodes.MEDIA_URL_REFUSED, "media refused")
            return await original(channel_id, content, **options)

        with mock.patch.object(sender, "send_message", picky):
            reply = await self.slash(MEMBER, "music play", titre="premier")
        self.assertIn("Premier titre", reply.text)
        self.assertEqual(refusals, 1)
        self.assertNotIn("thumbnail", self.controller())
        self.assertEqual(self.player().controller_id, sender.posts[-1].message_id)

    async def test_without_web_music_names_still_match_stations_and_the_modal_explains(self) -> None:
        self.cog.sources = Sources(AudioConfig())
        reply = await self.slash(MEMBER, "music play", titre="lofi")
        current = self.player().current
        assert current is not None
        self.assertEqual((current.kind, current.ref), ("station", "lofi"))
        self.assertIn("Lofi calme", reply.text)
        refused = await self.slash(MEMBER, "music search", requete="daft punk")
        self.assertIn("yt-dlp", refused.text)
        link = await self.slash(MEMBER, "music play", titre="https://youtu.be/aaaaaaaaaaa")
        self.assertIn("yt-dlp", link.text)
        self.assertEqual(self.runner.calls, [])
        choices = await self.panels.autocomplete(MEMBER, "music play", "titre", "daft")
        self.assertFalse(any("🔎" in str(choice["name"]) for choice in choices))

    async def test_autocomplete_offers_the_search_first(self) -> None:
        choices = await self.panels.autocomplete(MEMBER, "music play", "titre", "daft punk")
        self.assertEqual(choices[0]["value"], "daft punk")
        self.assertIn("🔎", str(choices[0]["name"]))
        self.assertEqual(self.runner.calls, [])
        stations = await self.panels.autocomplete(MEMBER, "music play", "titre", "lofi")
        self.assertIn("station:lofi", [choice["value"] for choice in stations])
        self.assertEqual(stations[0]["value"], "lofi")


class MigrationTen(unittest.TestCase):
    def test_volumes_double_and_saved_tracks_accept_web_pages(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder)
            clock = Clock()
            ninth = Database(path / "nex.db", path / "backups", clock=clock, logger=quiet_logger(), migrations=MIGRATIONS[:9])
            ninth.open()
            ninth.execute("INSERT INTO guild_settings (guild_id, created_at, updated_at) VALUES (?, 0, 0)", (GUILD,))
            ninth.execute("INSERT INTO guild_settings (guild_id, created_at, updated_at) VALUES ('2', 0, 0)")
            ninth.execute("INSERT INTO music_settings (guild_id, volume, dj_role_id, idle_secs, updated_at) VALUES (?, 50, '77', 600, 5)", (GUILD,))
            ninth.execute("INSERT INTO music_settings (guild_id, volume, updated_at) VALUES ('2', 140, 5)")
            ninth.execute("INSERT INTO music_playlists (guild_id, user_id, name, name_key, created_at) VALUES (?, ?, 'Soirée', 'soirée', 0)", (GUILD, MEMBER))
            ninth.execute("INSERT INTO music_tracks (guild_id, playlist_id, position, kind, ref, title, added_at) VALUES (?, 1, 0, 'station', 'lofi', 'Lofi', 0)", (GUILD,))
            ninth.execute("INSERT INTO music_likes (guild_id, user_id, kind, ref, title, liked_at) VALUES (?, ?, 'url', 'https://radio.example/a.opus', 'Radio', 0)", (GUILD, MEMBER))
            ninth.execute("INSERT INTO fun_polls (guild_id, channel_id, author_id, question, answers, answer_count, status, created_at, ends_at) VALUES (?, '2001', ?, 'Pizza ?', '[\"Oui\",\"Non\"]', 2, 'open', 0, 10)", (GUILD, MEMBER))
            ninth.execute("INSERT INTO fun_poll_votes (guild_id, poll_id, user_id, choice, voted_at) VALUES (?, 1, ?, 1, 0)", (GUILD, MEMBER))
            with self.assertRaises(sqlite3.IntegrityError):
                ninth.execute("INSERT INTO music_likes (guild_id, user_id, kind, ref, title, liked_at) VALUES (?, ?, 'web', 'https://youtu.be/a', 'Titre', 0)", (GUILD, MEMBER))
            ninth.close()
            tenth = Database(path / "nex.db", path / "backups", clock=clock, logger=quiet_logger(), migrations=MIGRATIONS[:10])
            tenth.open()
            try:
                self.assertEqual(tenth.version, 10)
                backup = tenth.migration_backup
                assert backup is not None
                self.assertTrue(backup.name.startswith("pre-migration-v9-to-v10-"))
                copy = sqlite3.connect(str(backup))
                try:
                    self.assertEqual(copy.execute("SELECT volume FROM music_settings WHERE guild_id = ?", (GUILD,)).fetchone()[0], 50)
                finally:
                    copy.close()
                rows = {str(row["guild_id"]): (int(row["volume"]), row["dj_role_id"], int(row["idle_secs"])) for row in tenth.all("SELECT * FROM music_settings")}
                self.assertEqual(rows, {GUILD: (100, "77", 600), "2": (200, None, 180)})
                tenth.execute("INSERT INTO guild_settings (guild_id, created_at, updated_at) VALUES ('3', 0, 0)")
                tenth.execute("INSERT INTO music_settings (guild_id, updated_at) VALUES ('3', 0)")
                fresh = tenth.one("SELECT volume FROM music_settings WHERE guild_id = '3'")
                assert fresh is not None
                self.assertEqual(fresh["volume"], 100)
                tenth.execute("INSERT INTO music_likes (guild_id, user_id, kind, ref, title, liked_at) VALUES (?, ?, 'web', 'https://youtu.be/a', 'Titre', 0)", (GUILD, MEMBER))
                tenth.execute("INSERT INTO music_tracks (guild_id, playlist_id, position, kind, ref, title, added_at) VALUES (?, 1, 1, 'web', 'https://youtu.be/a', 'Titre', 0)", (GUILD,))
                kept = [(row["kind"], row["ref"]) for row in tenth.all("SELECT kind, ref FROM music_tracks ORDER BY position")]
                self.assertEqual(kept, [("station", "lofi"), ("web", "https://youtu.be/a")])
                self.assertEqual(len(tenth.all("SELECT 1 FROM music_likes")), 2)
                with self.assertRaises(sqlite3.IntegrityError):
                    tenth.execute("INSERT INTO music_likes (guild_id, user_id, kind, ref, title, liked_at) VALUES (?, ?, 'torrent', 'x', 'Titre', 0)", (GUILD, MEMBER))
                tenth.execute("DELETE FROM music_playlists WHERE playlist_id = 1")
                self.assertEqual(tenth.all("SELECT 1 FROM music_tracks"), [])
                tenth.execute("INSERT INTO fun_polls (guild_id, channel_id, author_id, question, answers, answer_count, status, created_at, ends_at, multiple) VALUES (?, '2001', ?, 'Soirs libres ?', '[\"Lundi\",\"Mardi\"]', 2, 'open', 0, 10, 1)", (GUILD, MEMBER))
                vote = "INSERT INTO fun_poll_votes (guild_id, poll_id, user_id, choice, voted_at) VALUES (?, 2, ?, ?, 0)"
                tenth.execute(vote, (GUILD, MEMBER, 0))
                tenth.execute(vote, (GUILD, MEMBER, 1))
                with self.assertRaises(sqlite3.IntegrityError):
                    tenth.execute(vote, (GUILD, MEMBER, 1))
                with self.assertRaises(sqlite3.IntegrityError):
                    tenth.execute("UPDATE fun_polls SET multiple = 2 WHERE poll_id = 2")
                old = tenth.one("SELECT multiple FROM fun_polls WHERE poll_id = 1")
                assert old is not None
                self.assertEqual(old["multiple"], 0)
                self.assertEqual([(row["user_id"], row["choice"]) for row in tenth.all("SELECT user_id, choice FROM fun_poll_votes WHERE poll_id = 1")], [(MEMBER, 1)])
                self.assertEqual(tenth.integrity(), "ok")
                self.assertEqual(tenth.all("PRAGMA foreign_key_check"), [])
            finally:
                tenth.close()
