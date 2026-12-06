from __future__ import annotations

import asyncio
import contextlib
import importlib.util
import json
import logging
import os
import re
import shutil
import sys
import time
from collections.abc import Awaitable, Callable, Mapping
from dataclasses import dataclass
from typing import Any, Literal, cast
from urllib.parse import urlsplit

from .errors import InvalidArgument
from .safe_fetch import Resolver, parse_target, public_addresses, system_resolver
from .waiting import within

SEARCH_TIMEOUT = 20.0
DESCRIBE_TIMEOUT = 30.0
RESOLVE_TIMEOUT = 30.0
OUTPUT_MAX = 12 * 1024 * 1024
STDERR_MAX = 64 * 1024
SEARCH_MAX = 5
PLAYLIST_MAX = 50
QUERY_MAX = 200
PAGE_URL_MAX = 400
STREAM_URL_MAX = 4096
TITLE_MAX = 100
AUTHOR_MAX = 80
DURATION_MAX_SECONDS = 3 * 3600
CONCURRENCY = 2
CACHE_TTL = 300.0
CACHE_MAX = 128
HEADER_VALUE_MAX = 512
WEB_HOSTS: tuple[str, ...] = ("youtube.com", "youtu.be", "soundcloud.com", "bandcamp.com")
THUMBNAIL_HOSTS: tuple[str, ...] = ("ytimg.com", "ggpht.com", "sndcdn.com", "bcbits.com")
EXTRACTORS: tuple[str, ...] = (
    "youtube",
    "youtube:search",
    "youtube:playlist",
    "youtube:tab",
    "youtube:clip",
    "YoutubeYtBe",
    "soundcloud",
    "soundcloud:set",
    "soundcloud:playlist",
    "soundcloud:search",
    "Bandcamp",
    "Bandcamp:album",
)
SEARCH_PREFIXES: dict[str, str] = {"youtube": "ytsearch", "soundcloud": "scsearch"}
FORMAT = "bestaudio[acodec=opus][protocol=https]/bestaudio[protocol=https]/bestaudio[protocol=m3u8_native]/best[protocol=https][height<=360]/best[protocol=m3u8_native][height<=360]/best[protocol=https]/best[protocol=m3u8_native]"
STREAM_PROTOCOLS: tuple[str, ...] = ("https", "m3u8_native")
FORWARDED_HEADERS: tuple[str, ...] = ("User-Agent", "Accept", "Accept-Language", "Referer", "Origin")
CHILD_ENVIRONMENT: tuple[str, ...] = (
    "PATH",
    "SYSTEMROOT",
    "SYSTEMDRIVE",
    "WINDIR",
    "TEMP",
    "TMP",
    "TMPDIR",
    "HOME",
    "USERPROFILE",
    "LANG",
    "LC_ALL",
    "SSL_CERT_FILE",
    "SSL_CERT_DIR",
    "HTTPS_PROXY",
    "https_proxy",
    "NO_PROXY",
    "no_proxy",
)
YOUTUBE_ID = re.compile(r"^[A-Za-z0-9_-]{11}$")
CONTROL = re.compile(r"[\x00-\x1f\x7f]")
DISABLED_WORDS: tuple[str, ...] = ("aucun", "none", "off", "0", "non", "no")
JS_RUNTIMES: tuple[str, ...] = ("deno", "node", "bun", "quickjs")
JS_SOLVER_HINTS: tuple[str, ...] = ("challenge solving failed", "signature solving failed")
JS_HINTS: tuple[str, ...] = ("no supported javascript runtime", "without a js runtime", *JS_SOLVER_HINTS)
OUTDATED_HINT = "confirm you are on the latest version"
FORMAT_HINTS: tuple[str, ...] = ("requested format is not available", "no video formats found", "only images are available")
ADMIN_KEYS: frozenset[str] = frozenset({"music.web_failed", "music.web_outdated", "music.web_needs_js"})
ERROR_TAIL = 400
ERROR_KEYS: tuple[tuple[str, str], ...] = (
    ("sign in to confirm your age", "music.web_age"),
    ("age-restricted", "music.web_age"),
    ("confirm you’re not a bot", "music.web_blocked"),
    ("confirm you're not a bot", "music.web_blocked"),
    ("http error 429", "music.web_blocked"),
    ("private video", "music.web_private"),
    ("members-only", "music.web_private"),
    ("available in your country", "music.web_region"),
    ("blocked it in your country", "music.web_region"),
    ("no suitable extractor", "music.web_unsupported"),
    ("unsupported url", "music.web_unsupported"),
    ("is not a valid url", "music.web_unsupported"),
    ("drm", "music.web_no_audio"),
    ("requested format is not available", "music.web_no_audio"),
    ("no video formats found", "music.web_no_audio"),
    ("only images are available", "music.web_no_audio"),
    ("is not available", "music.web_unavailable"),
    ("video unavailable", "music.web_unavailable"),
    ("is unavailable", "music.web_unavailable"),
    ("has been removed", "music.web_unavailable"),
    ("does not exist", "music.web_unavailable"),
    ("http error 404", "music.web_unavailable"),
)

Source = Literal["youtube", "soundcloud", "bandcamp"]


@dataclass(frozen=True)
class RunResult:
    code: int
    output: bytes
    errors: str


Runner = Callable[[list[str], float], Awaitable[RunResult]]


@dataclass(frozen=True)
class WebEntry:
    url: str
    title: str
    author: str
    duration_ms: int | None
    live: bool
    thumbnail: str | None
    source: Source


@dataclass(frozen=True)
class WebListing:
    entries: tuple[WebEntry, ...]
    title: str | None
    total: int
    truncated: bool


@dataclass(frozen=True)
class WebStream:
    url: str
    protocol: str
    codec: str
    headers: tuple[tuple[str, str], ...]
    size: int | None
    duration_ms: int | None
    live: bool


def host_in(host: str, suffixes: tuple[str, ...]) -> bool:
    return any(host == suffix or host.endswith("." + suffix) for suffix in suffixes)


def source_of(host: str) -> Source | None:
    if host_in(host, ("youtube.com", "youtu.be")):
        return "youtube"
    if host_in(host, ("soundcloud.com",)):
        return "soundcloud"
    if host_in(host, ("bandcamp.com",)):
        return "bandcamp"
    return None


def web_page(url: str) -> Source | None:
    try:
        target = parse_target(url, ("https",))
    except InvalidArgument:
        return None
    if target.port != 443:
        return None
    return source_of(target.host)


def clean_query(raw: str) -> str:
    text = " ".join(raw.split())
    if not text or len(text) > QUERY_MAX or CONTROL.search(raw) is not None or text.startswith("-"):
        raise InvalidArgument("music.query_invalid", maximum=QUERY_MAX)
    return text


def clean_page(raw: str) -> str:
    text = raw.strip()
    if CONTROL.search(text) is not None or text.startswith("-") or len(text) > PAGE_URL_MAX or web_page(text) is None:
        raise InvalidArgument("music.web_unsupported")
    return text


def child_environment(environ: Mapping[str, str] | None = None) -> dict[str, str]:
    source = os.environ if environ is None else environ
    kept = {name: source[name] for name in CHILD_ENVIRONMENT if source.get(name)}
    kept["PYTHONIOENCODING"] = "utf-8"
    kept["PYTHONUTF8"] = "1"
    kept["PYTHONDONTWRITEBYTECODE"] = "1"
    return kept


def find_js_runtime(configured: str | None) -> str | None:
    if configured is not None and configured.strip().lower() in DISABLED_WORDS:
        return None
    names = JS_RUNTIMES if configured is None else (configured.strip(),)
    for name in names:
        program = shutil.which(name)
        if program is None:
            continue
        kind = next((runtime for runtime in JS_RUNTIMES if runtime in os.path.basename(program).lower()), None)
        if kind is not None:
            return f"{kind}:{program}"
    return None


def module_available() -> bool:
    return importlib.util.find_spec("yt_dlp") is not None


def base_arguments(js_runtime: str | None) -> list[str]:
    arguments = [
        "--ignore-config",
        "--no-plugin-dirs",
        "--no-cache-dir",
        "--no-color",
        "--no-progress",
        "--quiet",
        "--skip-download",
        "--no-playlist",
        "--no-mark-watched",
        "--force-ipv4",
        "--socket-timeout",
        "10",
        "--retries",
        "1",
        "--extractor-retries",
        "1",
        "--use-extractors",
        ",".join(EXTRACTORS),
        "--dump-single-json",
    ]
    if js_runtime is not None:
        arguments += ["--js-runtimes", js_runtime]
    return arguments


def search_arguments(js_runtime: str | None, source: str, query: str, limit: int) -> list[str]:
    prefix = SEARCH_PREFIXES.get(source)
    if prefix is None:
        raise InvalidArgument("music.web_unsupported")
    count = max(1, min(SEARCH_MAX, limit))
    return [*base_arguments(js_runtime), "--flat-playlist", "--playlist-end", str(count), "--", f"{prefix}{count}:{clean_query(query)}"]


def describe_arguments(js_runtime: str | None, url: str) -> list[str]:
    return [*base_arguments(js_runtime), "--flat-playlist", "--playlist-end", str(PLAYLIST_MAX), "--", clean_page(url)]


def resolve_arguments(js_runtime: str | None, url: str) -> list[str]:
    return [*base_arguments(js_runtime), "--format", FORMAT, "--", clean_page(url)]


async def _collect(stream: asyncio.StreamReader | None, limit: int) -> bytes | None:
    if stream is None:
        return b""
    parts: list[bytes] = []
    size = 0
    while True:
        data = await stream.read(64 * 1024)
        if not data:
            return b"".join(parts)
        size += len(data)
        if size > limit:
            return None
        parts.append(data)


async def run_module(arguments: list[str], timeout: float) -> RunResult:
    try:
        process = await asyncio.create_subprocess_exec(
            sys.executable,
            "-I",
            "-m",
            "yt_dlp",
            *arguments,
            stdin=asyncio.subprocess.DEVNULL,
            stdout=asyncio.subprocess.PIPE,
            stderr=asyncio.subprocess.PIPE,
            env=child_environment(),
        )
    except OSError as error:
        raise InvalidArgument("music.web_missing") from error
    try:
        output, errors = await within(asyncio.gather(_collect(process.stdout, OUTPUT_MAX), _collect(process.stderr, STDERR_MAX)), timeout)
        if output is None:
            raise InvalidArgument("music.web_failed")
        code = await within(process.wait(), 5.0)
    except asyncio.TimeoutError as error:
        raise InvalidArgument("music.web_timeout") from error
    finally:
        if process.returncode is None:
            with contextlib.suppress(ProcessLookupError):
                process.kill()
            with contextlib.suppress(asyncio.TimeoutError):
                await within(process.wait(), 5.0)
    return RunResult(code, output, (errors or b"").decode("utf-8", "replace"))


def error_lines(errors: str) -> str:
    return "\n".join(line for line in errors.lower().splitlines() if not line.lstrip().startswith("warning:"))


def error_key(errors: str) -> str:
    lowered = errors.lower()
    failures = error_lines(errors)
    found = next((key for needle, key in ERROR_KEYS if needle in failures), "music.web_failed")
    starved = any(hint in lowered for hint in JS_HINTS) and any(hint in failures for hint in FORMAT_HINTS)
    unsolved = any(hint in lowered for hint in JS_SOLVER_HINTS) and found == "music.web_failed"
    if "drm" not in failures and (starved or unsolved):
        return "music.web_needs_js"
    if found == "music.web_failed" and OUTDATED_HINT in lowered:
        return "music.web_outdated"
    return found


def error_tail(errors: str) -> str:
    return CONTROL.sub(" ", errors).strip()[-ERROR_TAIL:]


def _text(value: object, limit: int) -> str:
    if not isinstance(value, str):
        return ""
    return " ".join(CONTROL.sub(" ", value).split())[:limit]


def _duration_ms(value: object) -> int | None:
    if isinstance(value, bool) or not isinstance(value, (int, float)) or value <= 0:
        return None
    return int(value * 1000)


def _thumbnail(source: Source, data: Mapping[str, Any]) -> str | None:
    identifier = data.get("id")
    if source == "youtube" and isinstance(identifier, str) and YOUTUBE_ID.fullmatch(identifier):
        return f"https://i.ytimg.com/vi/{identifier}/hqdefault.jpg"
    candidates: list[object] = [data.get("thumbnail")]
    listed = data.get("thumbnails")
    if isinstance(listed, list):
        candidates += [cast("dict[str, Any]", item).get("url") for item in reversed(cast("list[object]", listed)) if isinstance(item, dict)]
    for candidate in candidates:
        if not isinstance(candidate, str) or len(candidate) > PAGE_URL_MAX:
            continue
        try:
            target = parse_target(candidate, ("https",))
        except InvalidArgument:
            continue
        path = urlsplit(candidate).path.lower()
        if target.port == 443 and host_in(target.host, THUMBNAIL_HOSTS) and path.endswith((".jpg", ".jpeg", ".png")):
            return candidate
    return None


def entry_of(data: Mapping[str, Any]) -> WebEntry | None:
    url = data.get("webpage_url") or data.get("url")
    if not isinstance(url, str) or len(url) > PAGE_URL_MAX:
        return None
    source = web_page(url)
    if source is None:
        return None
    title = _text(data.get("title"), TITLE_MAX)
    if not title or title in ("[Deleted video]", "[Private video]"):
        return None
    live = data.get("is_live") is True or data.get("live_status") in ("is_live", "is_upcoming")
    author = _text(data.get("channel") or data.get("uploader") or data.get("artist") or data.get("creator"), AUTHOR_MAX)
    return WebEntry(url, title, author, None if live else _duration_ms(data.get("duration")), live, _thumbnail(source, data), source)


def listing_of(payload: object) -> WebListing:
    if not isinstance(payload, dict):
        raise InvalidArgument("music.web_failed")
    data = cast("dict[str, Any]", payload)
    if data.get("_type") != "playlist":
        entry = entry_of(data)
        if entry is None:
            raise InvalidArgument("music.web_unavailable")
        return WebListing((entry,), None, 1, False)
    raw = data.get("entries")
    items = cast("list[object]", raw) if isinstance(raw, list) else []
    entries = [entry for entry in (entry_of(cast("dict[str, Any]", item)) for item in items if isinstance(item, dict)) if entry is not None]
    declared = data.get("playlist_count")
    total = declared if isinstance(declared, int) and not isinstance(declared, bool) and declared >= len(entries) else len(entries)
    kept = tuple(entries[:PLAYLIST_MAX])
    return WebListing(kept, _text(data.get("title"), TITLE_MAX) or None, total, total > len(kept))


def _headers(value: object) -> tuple[tuple[str, str], ...]:
    if not isinstance(value, dict):
        return ()
    found: list[tuple[str, str]] = []
    listed = cast("dict[object, object]", value)
    for name in FORWARDED_HEADERS:
        text = listed.get(name)
        if isinstance(text, str) and 0 < len(text) <= HEADER_VALUE_MAX and CONTROL.search(text) is None and text.isascii():
            found.append((name, text))
    return tuple(found)


def stream_of(payload: object) -> WebStream:
    if not isinstance(payload, dict):
        raise InvalidArgument("music.web_failed")
    data = cast("dict[str, Any]", payload)
    if data.get("_type") == "playlist":
        raise InvalidArgument("music.web_unavailable")
    url = data.get("url")
    protocol = data.get("protocol")
    if not isinstance(url, str) or not isinstance(protocol, str) or protocol not in STREAM_PROTOCOLS:
        raise InvalidArgument("music.web_no_audio")
    try:
        parse_target(url, ("https",), max_length=STREAM_URL_MAX)
    except InvalidArgument as error:
        raise InvalidArgument("music.web_no_audio") from error
    live = data.get("is_live") is True
    size = data.get("filesize")
    codec = data.get("acodec")
    return WebStream(
        url,
        protocol,
        codec.lower() if isinstance(codec, str) else "",
        _headers(data.get("http_headers")),
        size if isinstance(size, int) and not isinstance(size, bool) and size > 0 else None,
        None if live else _duration_ms(data.get("duration")),
        live,
    )


class WebMusic:
    def __init__(
        self,
        *,
        enabled: bool = True,
        js_runtime: str | None = None,
        js_disabled: bool = False,
        logger: logging.Logger | None = None,
        runner: Runner = run_module,
        resolver: Resolver = system_resolver,
        clock: Callable[[], float] = time.monotonic,
        max_seconds: int = DURATION_MAX_SECONDS,
    ) -> None:
        self.enabled = enabled
        self.js_runtime = js_runtime
        self.js_disabled = js_disabled
        self.max_seconds = max_seconds
        self._log = logger or logging.getLogger("nex.music.web")
        self._runner = runner
        self._resolver = resolver
        self._clock = clock
        self._slots = asyncio.Semaphore(CONCURRENCY)
        self._cache: dict[str, tuple[float, WebListing]] = {}

    def _require(self) -> None:
        if not self.enabled:
            raise InvalidArgument("music.web_missing")

    async def _public(self, url: str) -> None:
        target = parse_target(url, ("https",))
        try:
            await asyncio.to_thread(public_addresses, target, self._resolver)
        except InvalidArgument as error:
            raise InvalidArgument("music.url_private" if error.key == "welcome.url_private" else "music.url_unreachable") from error

    async def _json(self, arguments: list[str], timeout: float) -> object:
        async with self._slots:
            result = await self._runner(arguments, timeout)
        if result.code != 0:
            key = error_key(result.errors)
            if key in ADMIN_KEYS:
                self._log.warning("yt-dlp failed (%s, javascript runtime: %s): %s", key, self.js_runtime or ("disabled" if self.js_disabled else "none"), error_tail(result.errors) or "no error output")
            raise InvalidArgument(key)
        try:
            return cast("object", json.loads(result.output))
        except (ValueError, UnicodeDecodeError) as error:
            raise InvalidArgument("music.web_failed") from error

    def _remember(self, key: str, listing: WebListing) -> WebListing:
        now = self._clock()
        for stale in [name for name, (stamp, _) in self._cache.items() if now - stamp >= CACHE_TTL]:
            del self._cache[stale]
        while len(self._cache) >= CACHE_MAX:
            del self._cache[next(iter(self._cache))]
        self._cache[key] = (now, listing)
        return listing

    def _recall(self, key: str) -> WebListing | None:
        found = self._cache.get(key)
        if found is None or self._clock() - found[0] >= CACHE_TTL:
            return None
        return found[1]

    def checked(self, entry: WebEntry) -> WebEntry:
        if entry.duration_ms is not None and entry.duration_ms > self.max_seconds * 1000:
            raise InvalidArgument("music.too_long", title=entry.title, maximum=self.max_seconds // 60)
        return entry

    async def search(self, query: str, limit: int = SEARCH_MAX, source: str = "youtube") -> WebListing:
        self._require()
        arguments = search_arguments(self.js_runtime, source, query, limit)
        key = arguments[-1]
        cached = self._recall(key)
        if cached is not None:
            return cached
        listing = listing_of(await self._json(arguments, SEARCH_TIMEOUT))
        if not listing.entries:
            raise InvalidArgument("music.web_no_result", value=clean_query(query)[:80])
        return self._remember(key, listing)

    async def describe(self, url: str) -> WebListing:
        self._require()
        arguments = describe_arguments(self.js_runtime, url)
        key = arguments[-1]
        cached = self._recall(key)
        if cached is not None:
            return cached
        await self._public(key)
        listing = listing_of(await self._json(arguments, DESCRIBE_TIMEOUT))
        if not listing.entries:
            raise InvalidArgument("music.web_unavailable")
        return self._remember(key, listing)

    async def resolve(self, url: str) -> WebStream:
        self._require()
        arguments = resolve_arguments(self.js_runtime, url)
        await self._public(arguments[-1])
        stream = stream_of(await self._json(arguments, RESOLVE_TIMEOUT))
        if stream.duration_ms is not None and stream.duration_ms > self.max_seconds * 1000:
            raise InvalidArgument("music.too_long", title=url, maximum=self.max_seconds // 60)
        return stream
