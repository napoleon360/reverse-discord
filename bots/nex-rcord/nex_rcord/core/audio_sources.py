from __future__ import annotations

import asyncio
import contextlib
import shutil
import ssl
import struct
import time
from collections.abc import AsyncGenerator, AsyncIterator, Awaitable, Callable
from dataclasses import dataclass, field
from pathlib import Path, PurePosixPath
from urllib.parse import unquote, urlsplit

from rcord_bot import OPUS_SILENCE, OggOpusDemuxer, VoiceError, is_bot_opus_packet

from .errors import InvalidArgument, NexError
from .music import FRAME_MS, Track, gain_of, needs_encoder
from .safe_fetch import Resolver, Target, parse_target, public_addresses, system_resolver

STATION_DIR = Path(__file__).resolve().parent.parent / "assets" / "stations"
OPUS_EXTENSIONS: tuple[str, ...] = (".opus", ".ogg", ".oga")
ENCODED_EXTENSIONS: tuple[str, ...] = (".mp3", ".flac", ".wav", ".m4a", ".aac", ".webm", ".mka")
LIBRARY_MAX = 500
LIBRARY_DEPTH = 4
LIBRARY_TTL = 30.0
READ_CHUNK = 32 * 1024
HEADER_MAX = 16 * 1024
CONNECT_TIMEOUT = 8.0
READ_TIMEOUT = 15.0
FIRST_PACKET_TIMEOUT = 12.0
BUFFER_PACKETS = 250
STALL_FRAMES = 400
TITLE_MAX = 100
ENCODER_BITRATE = "128k"
Connector = Callable[[str, int, str], Awaitable[tuple[asyncio.StreamReader, asyncio.StreamWriter]]]


class SourceError(NexError):
    pass


class SourceCut(SourceError):
    pass


class SourceInvalid(SourceError):
    pass


@dataclass(frozen=True)
class Station:
    key: str
    emoji: str

    @property
    def path(self) -> Path:
        return STATION_DIR / f"{self.key}.opus"


STATIONS: tuple[Station, ...] = (
    Station("lofi", "🎹"),
    Station("pluie", "🌧️"),
    Station("vagues", "🌊"),
    Station("carillon", "🔔"),
)
STATION_KEYS: tuple[str, ...] = tuple(entry.key for entry in STATIONS)


def station(key: str) -> Station | None:
    return next((entry for entry in STATIONS if entry.key == key), None)


def find_ffmpeg(configured: str | None) -> str | None:
    if configured is None:
        return shutil.which("ffmpeg")
    if configured.strip().lower() in ("aucun", "none", "off", "0", "non", "no"):
        return None
    found = shutil.which(configured)
    if found is not None:
        return found
    candidate = Path(configured)
    return str(candidate) if candidate.is_file() else None


@dataclass(frozen=True)
class AudioConfig:
    ffmpeg: str | None = None
    music_dir: Path | None = None
    resolver: Resolver = system_resolver


def ogg_duration_ms(path: Path) -> int | None:
    try:
        with path.open("rb") as handle:
            head = handle.read(4096)
            size = handle.seek(0, 2)
            handle.seek(max(0, size - 65536))
            tail = handle.read()
    except OSError:
        return None
    marker = head.find(b"OpusHead")
    last = tail.rfind(b"OggS")
    if marker < 0 or last < 0 or len(head) < marker + 12 or len(tail) < last + 14:
        return None
    pre_skip = struct.unpack_from("<H", head, marker + 10)[0]
    granule = struct.unpack_from("<q", tail, last + 6)[0]
    if granule <= pre_skip:
        return None
    return (granule - pre_skip) * 1000 // 48_000


class Library:
    def __init__(self, root: Path | None, encoder: bool, clock: Callable[[], float] = time.monotonic) -> None:
        self.root = root
        self.encoder = encoder
        self._clock = clock
        self._cached: tuple[float, list[str]] | None = None

    def extensions(self) -> tuple[str, ...]:
        return OPUS_EXTENSIONS + ENCODED_EXTENSIONS if self.encoder else OPUS_EXTENSIONS

    def available(self) -> bool:
        return self.root is not None and self.root.is_dir()

    def entries(self) -> list[str]:
        now = self._clock()
        if self._cached is not None and now - self._cached[0] < LIBRARY_TTL:
            return self._cached[1]
        found: list[str] = []
        root = self.root
        if root is not None and root.is_dir():
            base = root.resolve()
            allowed = self.extensions()
            for path in sorted(base.rglob("*")):
                if len(found) >= LIBRARY_MAX:
                    break
                relative = path.relative_to(base)
                if len(relative.parts) > LIBRARY_DEPTH or path.suffix.lower() not in allowed or not path.is_file():
                    continue
                if not path.resolve().is_relative_to(base):
                    continue
                found.append(relative.as_posix())
        self._cached = (now, found)
        return found

    def resolve(self, ref: str) -> Path | None:
        root = self.root
        if root is None or not ref or len(ref) > 512 or "\\" in ref or "\x00" in ref:
            return None
        relative = PurePosixPath(ref)
        if relative.is_absolute() or ".." in relative.parts:
            return None
        base = root.resolve()
        candidate = (base / Path(*relative.parts)).resolve()
        if not candidate.is_relative_to(base) or candidate.suffix.lower() not in self.extensions() or not candidate.is_file():
            return None
        return candidate


def title_of_file(ref: str) -> str:
    stem = PurePosixPath(ref).stem.replace("_", " ").strip() or ref
    return stem[:TITLE_MAX]


def title_of_url(url: str) -> str:
    parts = urlsplit(url)
    segment = unquote(parts.path.rstrip("/").rsplit("/", 1)[-1]) if parts.path.strip("/") else ""
    label = f"{parts.hostname or url} · {segment}" if segment else (parts.hostname or url)
    return label[:TITLE_MAX]


def check_stream_url(url: str, resolver: Resolver) -> tuple[Target, list[str]]:
    try:
        target = parse_target(url, ("https",))
    except InvalidArgument as error:
        raise InvalidArgument("music.url_invalid") from error
    try:
        addresses = public_addresses(target, resolver)
    except InvalidArgument as error:
        raise InvalidArgument("music.url_private" if error.key == "welcome.url_private" else "music.url_unreachable") from error
    return target, addresses


async def tls_connect(address: str, port: int, host: str) -> tuple[asyncio.StreamReader, asyncio.StreamWriter]:
    context = ssl.create_default_context()
    return await asyncio.open_connection(address, port, ssl=context, server_hostname=host, limit=HEADER_MAX * 4)


@dataclass
class HttpStream:
    reader: asyncio.StreamReader
    writer: asyncio.StreamWriter
    length: int | None
    chunked: bool
    live: bool

    async def chunks(self) -> AsyncGenerator[bytes, None]:
        try:
            if self.chunked:
                async for data in self._chunked():
                    yield data
            elif self.length is not None:
                remaining = self.length
                while remaining > 0:
                    data = await asyncio.wait_for(self.reader.read(min(READ_CHUNK, remaining)), READ_TIMEOUT)
                    if not data:
                        raise SourceCut("music.cut")
                    remaining -= len(data)
                    yield data
            else:
                while True:
                    data = await asyncio.wait_for(self.reader.read(READ_CHUNK), READ_TIMEOUT)
                    if not data:
                        raise SourceCut("music.cut")
                    yield data
        except (OSError, asyncio.IncompleteReadError, asyncio.TimeoutError, ssl.SSLError, ValueError) as error:
            raise SourceCut("music.cut") from error
        finally:
            await self.close()

    async def _chunked(self) -> AsyncGenerator[bytes, None]:
        while True:
            line = await asyncio.wait_for(self.reader.readline(), READ_TIMEOUT)
            if not line:
                raise SourceCut("music.cut")
            size = int(line.split(b";", 1)[0].strip() or b"0", 16)
            if size == 0:
                return
            data = await asyncio.wait_for(self.reader.readexactly(size), READ_TIMEOUT)
            await asyncio.wait_for(self.reader.readexactly(2), READ_TIMEOUT)
            yield data

    async def close(self) -> None:
        self.writer.close()
        with contextlib.suppress(OSError, ssl.SSLError, asyncio.TimeoutError):
            await asyncio.wait_for(self.writer.wait_closed(), 2.0)


async def open_stream(url: str, resolver: Resolver, connect: Connector = tls_connect) -> HttpStream:
    target, addresses = await asyncio.to_thread(check_stream_url, url, resolver)
    try:
        reader, writer = await asyncio.wait_for(connect(addresses[0], target.port, target.host), CONNECT_TIMEOUT)
    except (OSError, ssl.SSLError, asyncio.TimeoutError) as error:
        raise InvalidArgument("music.url_unreachable") from error
    host_header = target.host if target.port == 443 else f"{target.host}:{target.port}"
    request = (
        f"GET {target.path} HTTP/1.1\r\nHost: {host_header}\r\nUser-Agent: nex-rcord\r\n"
        "Accept: audio/ogg, audio/*;q=0.9, */*;q=0.1\r\nIcy-MetaData: 0\r\nConnection: close\r\n\r\n"
    )
    try:
        writer.write(request.encode("ascii"))
        await writer.drain()
        raw = await asyncio.wait_for(reader.readuntil(b"\r\n\r\n"), READ_TIMEOUT)
    except (OSError, ssl.SSLError, asyncio.TimeoutError, asyncio.IncompleteReadError, asyncio.LimitOverrunError, UnicodeError) as error:
        writer.close()
        raise InvalidArgument("music.url_unreachable") from error
    if len(raw) > HEADER_MAX:
        writer.close()
        raise InvalidArgument("music.url_unreachable")
    lines = raw.decode("latin-1").split("\r\n")
    status_parts = lines[0].split(" ", 2)
    status = int(status_parts[1]) if len(status_parts) >= 2 and status_parts[1].isdigit() else 0
    if 300 <= status < 400:
        writer.close()
        raise InvalidArgument("music.url_redirect")
    if status != 200:
        writer.close()
        raise InvalidArgument("music.url_status", status=status)
    headers: dict[str, str] = {}
    for line in lines[1:]:
        name, separator, value = line.partition(":")
        if separator:
            headers[name.strip().lower()] = value.strip()
    chunked = "chunked" in headers.get("transfer-encoding", "").lower()
    declared = headers.get("content-length", "")
    length = int(declared) if declared.isdigit() and not chunked else None
    live = length is None or any(name.startswith("icy-") for name in headers)
    return HttpStream(reader, writer, length, chunked, live)


async def file_chunks(path: Path) -> AsyncGenerator[bytes, None]:
    with path.open("rb") as handle:
        while True:
            data = await asyncio.to_thread(handle.read, READ_CHUNK)
            if not data:
                return
            yield data


async def demux(chunks: AsyncIterator[bytes], skip_frames: int = 0, silent: bool = False) -> AsyncGenerator[bytes, None]:
    demuxer = OggOpusDemuxer()
    skipped = 0
    try:
        async for chunk in chunks:
            for packet in demuxer.push(chunk):
                if skipped < skip_frames:
                    skipped += 1
                    continue
                if not is_bot_opus_packet(packet):
                    raise SourceInvalid("music.not_opus")
                yield OPUS_SILENCE if silent else packet
        demuxer.end()
    except VoiceError as error:
        raise SourceInvalid("music.not_opus") from error
    finally:
        closer = getattr(chunks, "aclose", None)
        if closer is not None:
            await closer()


def filter_chain(volume: int, filter_name: str) -> str:
    steps: list[str] = []
    if filter_name == "nightcore":
        steps.append("aresample=48000,asetrate=60000,aresample=48000")
    elif filter_name == "bassboost":
        steps.append("bass=g=9:f=110:w=0.6")
    gain = gain_of(volume)
    if gain != 1.0:
        steps.append(f"volume={gain:.3f}")
    if gain > 1.0 or filter_name == "bassboost":
        steps.append("alimiter=limit=0.95:level=0")
    return ",".join(steps) or "anull"


def encoder_args(source: Path | None, start_ms: int, volume: int, filter_name: str) -> list[str]:
    args = ["-hide_banner", "-loglevel", "error"]
    seek = ["-ss", f"{start_ms / 1000:.3f}"] if start_ms > 0 else []
    if source is not None:
        args += ["-protocol_whitelist", "file", *seek, "-i", str(source)]
    else:
        args += ["-protocol_whitelist", "pipe", "-i", "pipe:0", *seek]
    args += [
        "-vn",
        "-af",
        filter_chain(volume, filter_name),
        "-ac",
        "2",
        "-ar",
        "48000",
        "-c:a",
        "libopus",
        "-b:a",
        ENCODER_BITRATE,
        "-frame_duration",
        "20",
        "-application",
        "audio",
        "-page_duration",
        "100000",
        "-flush_packets",
        "1",
        "-f",
        "ogg",
        "pipe:1",
    ]
    return args


async def encoded(ffmpeg: str, args: list[str], feed: AsyncIterator[bytes] | None) -> AsyncGenerator[bytes, None]:
    try:
        process = await asyncio.create_subprocess_exec(
            ffmpeg,
            *args,
            stdin=asyncio.subprocess.PIPE if feed is not None else asyncio.subprocess.DEVNULL,
            stdout=asyncio.subprocess.PIPE,
            stderr=asyncio.subprocess.DEVNULL,
        )
    except OSError as error:
        raise SourceInvalid("music.ffmpeg_failed") from error
    failure: list[BaseException] = []

    async def pump() -> None:
        stdin = process.stdin
        if stdin is None or feed is None:
            return
        try:
            async for chunk in feed:
                stdin.write(chunk)
                await stdin.drain()
        except (BrokenPipeError, ConnectionResetError):
            return
        except SourceError as error:
            failure.append(error)
        finally:
            with contextlib.suppress(OSError, RuntimeError):
                stdin.close()

    async def output() -> AsyncGenerator[bytes, None]:
        stdout = process.stdout
        if stdout is None:
            return
        while True:
            data = await stdout.read(READ_CHUNK)
            if not data:
                return
            yield data

    pumping = asyncio.get_running_loop().create_task(pump())
    finished = False
    try:
        async with contextlib.aclosing(demux(output())) as packets:
            async for packet in packets:
                yield packet
        finished = True
    except SourceInvalid:
        if failure:
            raise failure[0] from None
        raise
    finally:
        if not pumping.done():
            pumping.cancel()
        await asyncio.gather(pumping, return_exceptions=True)
        if process.returncode is None:
            with contextlib.suppress(ProcessLookupError):
                process.kill()
        await process.wait()
        if feed is not None:
            closer = getattr(feed, "aclose", None)
            if closer is not None:
                await closer()
    if failure:
        raise failure[0]
    if finished and process.returncode not in (0, None):
        raise SourceInvalid("music.ffmpeg_failed")


@dataclass(frozen=True)
class Described:
    title: str
    duration_ms: int | None
    live: bool


@dataclass
class Sources:
    config: AudioConfig
    connect: Connector = tls_connect
    library: Library = field(init=False)

    def __post_init__(self) -> None:
        self.library = Library(self.config.music_dir, self.config.ffmpeg is not None)

    @property
    def encoder(self) -> bool:
        return self.config.ffmpeg is not None

    async def describe(self, kind: str, ref: str) -> Described:
        if kind == "station":
            found = station(ref)
            if found is None or not found.path.is_file():
                raise InvalidArgument("music.unknown_station", value=ref)
            return Described(ref, None, True)
        if kind == "file":
            path = self.library.resolve(ref)
            if path is None:
                raise InvalidArgument("music.unknown_file", value=ref)
            duration = ogg_duration_ms(path) if path.suffix.lower() in OPUS_EXTENSIONS else None
            return Described(title_of_file(ref), duration, False)
        stream = await open_stream(ref, self.config.resolver, self.connect)
        await stream.close()
        return Described(title_of_url(ref), None, stream.live)

    def packets(self, track: Track, start_ms: int, volume: int, filter_name: str) -> AsyncIterator[bytes]:
        encode = self.encoder and needs_encoder(volume, filter_name) and volume > 0
        silent = volume == 0
        if track.kind == "station":
            return self._station(track.ref, start_ms, volume, filter_name, encode, silent)
        if track.kind == "file":
            return self._file(track.ref, start_ms, volume, filter_name, encode, silent)
        return self._url(track.ref, 0 if track.live else start_ms, volume, filter_name, encode, silent)

    async def _station(self, key: str, start_ms: int, volume: int, filter_name: str, encode: bool, silent: bool) -> AsyncGenerator[bytes, None]:
        found = station(key)
        if found is None:
            raise SourceInvalid("music.unknown_station", value=key)
        loop_ms = ogg_duration_ms(found.path) or 0
        offset = start_ms % loop_ms if loop_ms else 0
        while True:
            produced = 0
            if encode and self.config.ffmpeg is not None:
                source = encoded(self.config.ffmpeg, encoder_args(found.path, offset, volume, filter_name), None)
            else:
                source = demux(file_chunks(found.path), offset // FRAME_MS, silent)
            async with contextlib.aclosing(source) as packets:
                async for packet in packets:
                    produced += 1
                    yield packet
            if produced == 0:
                raise SourceInvalid("music.not_opus")
            offset = 0

    async def _file(self, ref: str, start_ms: int, volume: int, filter_name: str, encode: bool, silent: bool) -> AsyncGenerator[bytes, None]:
        path = self.library.resolve(ref)
        if path is None:
            raise SourceInvalid("music.unknown_file", value=ref)
        opus = path.suffix.lower() in OPUS_EXTENSIONS
        if not opus and self.config.ffmpeg is None:
            raise SourceInvalid("music.needs_ffmpeg")
        if (encode or not opus) and self.config.ffmpeg is not None:
            source = encoded(self.config.ffmpeg, encoder_args(path, start_ms, volume if volume > 0 else 50, filter_name), None)
            async with contextlib.aclosing(source) as packets:
                async for packet in packets:
                    yield OPUS_SILENCE if silent else packet
            return
        async with contextlib.aclosing(demux(file_chunks(path), start_ms // FRAME_MS, silent)) as packets:
            async for packet in packets:
                yield packet

    async def _url(self, url: str, start_ms: int, volume: int, filter_name: str, encode: bool, silent: bool) -> AsyncGenerator[bytes, None]:
        stream = await open_stream(url, self.config.resolver, self.connect)
        if encode and self.config.ffmpeg is not None:
            source = encoded(self.config.ffmpeg, encoder_args(None, start_ms, volume, filter_name), stream.chunks())
        else:
            source = demux(stream.chunks(), start_ms // FRAME_MS, silent)
        try:
            async with contextlib.aclosing(source) as packets:
                async for packet in packets:
                    yield packet
        finally:
            await stream.close()


class Feed:
    def __init__(
        self,
        packets: AsyncIterator[bytes],
        *,
        paused: Callable[[], bool],
        on_packet: Callable[[], None],
        buffer: int = BUFFER_PACKETS,
        stall_frames: int = STALL_FRAMES,
    ) -> None:
        self._packets = packets
        self._paused = paused
        self._on_packet = on_packet
        self._queue: asyncio.Queue[bytes | None] = asyncio.Queue(buffer)
        self._stall_frames = stall_frames
        self._stalled = 0
        self._error: BaseException | None = None
        self._task: asyncio.Task[None] | None = None
        self._first = asyncio.Event()
        self.finished = False
        self.delivered = 0

    async def _produce(self) -> None:
        try:
            async for packet in self._packets:
                await self._queue.put(packet)
                self._first.set()
        except asyncio.CancelledError:
            raise
        except SourceError as error:
            self._error = error
        except InvalidArgument as error:
            self._error = SourceInvalid(error.key, **error.values)
        except (OSError, ValueError, VoiceError) as error:
            self._error = SourceCut("music.cut")
            self._error.__cause__ = error
        finally:
            self._first.set()
        await self._queue.put(None)

    async def start(self, timeout: float = FIRST_PACKET_TIMEOUT) -> None:
        self._task = asyncio.get_running_loop().create_task(self._produce())
        try:
            await asyncio.wait_for(self._first.wait(), timeout)
        except asyncio.TimeoutError as error:
            raise SourceCut("music.cut") from error
        if self._error is not None and self._queue.qsize() <= 1:
            raise self._error

    def __aiter__(self) -> Feed:
        return self

    async def __anext__(self) -> bytes:
        if self._paused():
            return OPUS_SILENCE
        try:
            packet = self._queue.get_nowait()
        except asyncio.QueueEmpty:
            self._stalled += 1
            if self._stalled > self._stall_frames:
                raise SourceCut("music.cut") from None
            return OPUS_SILENCE
        if packet is None:
            if self._error is not None:
                raise self._error
            self.finished = True
            raise StopAsyncIteration
        self._stalled = 0
        self.delivered += 1
        self._on_packet()
        return packet

    async def close(self) -> None:
        task = self._task
        if task is not None and not task.done():
            task.cancel()
        if task is not None:
            await asyncio.gather(task, return_exceptions=True)
        closer = getattr(self._packets, "aclose", None)
        if closer is not None:
            with contextlib.suppress(RuntimeError, SourceError, InvalidArgument, OSError):
                await closer()
