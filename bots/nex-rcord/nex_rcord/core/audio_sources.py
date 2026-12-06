from __future__ import annotations

import asyncio
import contextlib
import ipaddress
import shutil
import ssl
import struct
import time
from collections.abc import AsyncGenerator, AsyncIterator, Awaitable, Callable, Sequence
from dataclasses import dataclass, field
from pathlib import Path, PurePosixPath
from urllib.parse import unquote, urljoin, urlsplit

from rcord_bot import OPUS_SILENCE, OggOpusDemuxer, VoiceError, is_bot_opus_packet

from .errors import InvalidArgument, NexError
from .music import FRAME_MS, VOLUME_DEFAULT, Track, gain_of, needs_encoder
from .safe_fetch import URL_MAX, Resolver, Target, parse_target, public_addresses, system_resolver
from .waiting import SETTLE_STEP, settle, within
from .ytdlp import STREAM_URL_MAX, WebMusic, WebStream, child_environment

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
REDIRECTS_MAX = 3
REDIRECT_STATUSES = (301, 302, 303, 307, 308)
RANGE_BYTES = 1024 * 1024
SNIFF_BYTES = 64
PLAYLIST_BYTES_MAX = 1024 * 1024
HLS_START_BACK = 3
HLS_IDLE_REFRESHES = 12
HLS_REFRESH_MIN = 1.0
HLS_REFRESH_MAX = 10.0
REAP_GRACE = 2.0
RETRYABLE_WEB_KEYS = ("music.web_timeout", "music.web_failed", "music.url_unreachable")
Header = tuple[str, str]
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
    web: WebMusic | None = None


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


def check_stream_url(url: str, resolver: Resolver, max_length: int = URL_MAX) -> tuple[Target, list[str]]:
    try:
        target = parse_target(url, ("https",), max_length)
    except InvalidArgument as error:
        raise InvalidArgument("music.url_invalid") from error
    try:
        addresses = public_addresses(target, resolver)
    except InvalidArgument as error:
        raise InvalidArgument("music.url_private" if error.key == "welcome.url_private" else "music.url_unreachable") from error
    return target, addresses


def ipv4_first(addresses: Sequence[str]) -> list[str]:
    def family(address: str) -> int:
        try:
            return 0 if ipaddress.ip_address(address.split("%", 1)[0]).version == 4 else 1
        except ValueError:
            return 2

    return sorted(addresses, key=family)


def header_lines(headers: Sequence[Header]) -> str:
    lines: list[str] = []
    for name, value in headers:
        if not name.replace("-", "").isalnum() or any(char in value for char in "\r\n\x00") or not value.isascii():
            raise InvalidArgument("music.url_invalid")
        lines.append(f"{name}: {value}\r\n")
    return "".join(lines)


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
    status: int = 200
    total: int | None = None
    url: str = ""

    async def chunks(self) -> AsyncGenerator[bytes, None]:
        try:
            if self.chunked:
                async for data in self._chunked():
                    yield data
            elif self.length is not None:
                remaining = self.length
                while remaining > 0:
                    data = await within(self.reader.read(min(READ_CHUNK, remaining)), READ_TIMEOUT)
                    if not data:
                        raise SourceCut("music.cut")
                    remaining -= len(data)
                    yield data
            else:
                while True:
                    data = await within(self.reader.read(READ_CHUNK), READ_TIMEOUT)
                    if not data:
                        raise SourceCut("music.cut")
                    yield data
        except (OSError, asyncio.IncompleteReadError, asyncio.TimeoutError, ssl.SSLError, ValueError) as error:
            raise SourceCut("music.cut") from error
        finally:
            self.writer.close()

    async def _chunked(self) -> AsyncGenerator[bytes, None]:
        while True:
            line = await within(self.reader.readline(), READ_TIMEOUT)
            if not line:
                raise SourceCut("music.cut")
            size = int(line.split(b";", 1)[0].strip() or b"0", 16)
            if size == 0:
                return
            data = await within(self.reader.readexactly(size), READ_TIMEOUT)
            await within(self.reader.readexactly(2), READ_TIMEOUT)
            yield data

    async def close(self) -> None:
        self.writer.close()
        with contextlib.suppress(OSError, ssl.SSLError, asyncio.TimeoutError):
            await within(self.writer.wait_closed(), 2.0)


async def _request(
    url: str,
    resolver: Resolver,
    connect: Connector,
    headers: Sequence[Header],
    byte_range: tuple[int, int] | None,
    url_max: int,
) -> tuple[int, dict[str, str], asyncio.StreamReader, asyncio.StreamWriter]:
    extra = header_lines(headers)
    target, addresses = await asyncio.to_thread(check_stream_url, url, resolver, url_max)
    opened: tuple[asyncio.StreamReader, asyncio.StreamWriter] | None = None
    failure: BaseException | None = None
    for address in ipv4_first(addresses)[:3]:
        try:
            opened = await within(connect(address, target.port, target.host), CONNECT_TIMEOUT)
            break
        except (OSError, ssl.SSLError, asyncio.TimeoutError) as error:
            failure = error
    if opened is None:
        raise InvalidArgument("music.url_unreachable") from failure
    reader, writer = opened
    host_header = target.host if target.port == 443 else f"{target.host}:{target.port}"
    sent = {name.lower() for name, _ in headers}
    if "user-agent" not in sent:
        extra += "User-Agent: nex-rcord\r\n"
    if "accept" not in sent:
        extra += "Accept: audio/ogg, audio/*;q=0.9, */*;q=0.1\r\n"
    if byte_range is not None:
        extra += f"Range: bytes={byte_range[0]}-{byte_range[1]}\r\n"
    request = f"GET {target.path} HTTP/1.1\r\nHost: {host_header}\r\n{extra}Icy-MetaData: 0\r\nConnection: close\r\n\r\n"
    try:
        writer.write(request.encode("ascii"))
        await writer.drain()
        raw = await within(reader.readuntil(b"\r\n\r\n"), READ_TIMEOUT)
    except (OSError, ssl.SSLError, asyncio.TimeoutError, asyncio.IncompleteReadError, asyncio.LimitOverrunError, UnicodeError) as error:
        writer.close()
        raise InvalidArgument("music.url_unreachable") from error
    if len(raw) > HEADER_MAX:
        writer.close()
        raise InvalidArgument("music.url_unreachable")
    lines = raw.decode("latin-1").split("\r\n")
    status_parts = lines[0].split(" ", 2)
    status = int(status_parts[1]) if len(status_parts) >= 2 and status_parts[1].isdigit() else 0
    found: dict[str, str] = {}
    for line in lines[1:]:
        name, separator, value = line.partition(":")
        if separator:
            found[name.strip().lower()] = value.strip()
    return status, found, reader, writer


def _total(headers: dict[str, str]) -> int | None:
    declared = headers.get("content-range", "").rpartition("/")[2]
    return int(declared) if declared.isdigit() else None


async def open_stream(
    url: str,
    resolver: Resolver,
    connect: Connector = tls_connect,
    *,
    headers: Sequence[Header] = (),
    byte_range: tuple[int, int] | None = None,
    url_max: int = URL_MAX,
) -> HttpStream:
    current = url
    for _ in range(REDIRECTS_MAX + 1):
        status, found, reader, writer = await _request(current, resolver, connect, headers, byte_range, url_max)
        if status in REDIRECT_STATUSES:
            writer.close()
            location = found.get("location", "")
            if not location:
                raise InvalidArgument("music.url_redirect")
            current = urljoin(current, location)
            continue
        if status not in (200, 206):
            writer.close()
            raise InvalidArgument("music.url_status", status=status)
        chunked = "chunked" in found.get("transfer-encoding", "").lower()
        declared = found.get("content-length", "")
        length = int(declared) if declared.isdigit() and not chunked else None
        live = length is None or any(name.startswith("icy-") for name in found)
        return HttpStream(reader, writer, length, chunked, live, status, _total(found), current)
    raise InvalidArgument("music.url_redirect")


async def ranged_chunks(
    url: str,
    resolver: Resolver,
    connect: Connector,
    headers: Sequence[Header],
    size: int | None,
    span: int = RANGE_BYTES,
) -> AsyncGenerator[bytes, None]:
    offset = 0
    known = size
    while known is None or offset < known:
        last = offset + span - 1 if known is None else min(known, offset + span) - 1
        try:
            stream = await open_stream(url, resolver, connect, headers=headers, byte_range=(offset, last), url_max=STREAM_URL_MAX)
        except InvalidArgument as error:
            if error.key == "music.url_status" and error.values.get("status") == 416 and offset > 0:
                return
            raise SourceCut("music.cut") from error
        received = 0
        try:
            async with contextlib.aclosing(stream.chunks()) as body:
                async for data in body:
                    received += len(data)
                    yield data
        finally:
            await stream.close()
        if stream.status == 200 or received == 0:
            return
        offset += received
        if stream.total is not None:
            known = stream.total
        elif received < span:
            return


@dataclass(frozen=True)
class HlsPart:
    url: str
    byte_range: tuple[int, int] | None


@dataclass(frozen=True)
class HlsPlaylist:
    variants: tuple[tuple[int, str], ...]
    sequence: int
    target: float
    ended: bool
    encrypted: bool
    init: HlsPart | None
    parts: tuple[HlsPart, ...]


def _attribute(line: str, name: str) -> str | None:
    marker = f"{name}="
    index = line.find(marker)
    if index < 0:
        return None
    rest = line[index + len(marker) :]
    if rest.startswith('"'):
        return rest[1:].partition('"')[0]
    return rest.partition(",")[0].strip()


def _byte_range(text: str | None, previous_end: int) -> tuple[tuple[int, int] | None, int]:
    if not text:
        return None, previous_end
    length, _, offset = text.partition("@")
    if not length.isdigit() or (offset and not offset.isdigit()):
        return None, previous_end
    first = int(offset) if offset else previous_end
    return (first, first + int(length) - 1), first + int(length)


def parse_hls(text: str, base: str) -> HlsPlaylist:
    if not text.lstrip().startswith("#EXTM3U"):
        raise SourceInvalid("music.web_no_audio")
    variants: list[tuple[int, str]] = []
    parts: list[HlsPart] = []
    init: HlsPart | None = None
    sequence = 0
    target = 5.0
    ended = False
    encrypted = False
    bandwidth: int | None = None
    pending: tuple[int, int] | None = None
    cursor = 0
    for raw in text.splitlines():
        line = raw.strip()
        if not line:
            continue
        if line.startswith("#EXT-X-STREAM-INF"):
            declared = _attribute(line, "BANDWIDTH") or ""
            bandwidth = int(declared) if declared.isdigit() else 0
        elif line.startswith("#EXT-X-MEDIA-SEQUENCE:"):
            value = line.partition(":")[2].strip()
            sequence = int(value) if value.isdigit() else 0
        elif line.startswith("#EXT-X-TARGETDURATION:"):
            value = line.partition(":")[2].strip()
            target = float(value) if value.isdigit() else target
        elif line.startswith("#EXT-X-ENDLIST"):
            ended = True
        elif line.startswith("#EXT-X-KEY"):
            method = _attribute(line, "METHOD") or "NONE"
            encrypted = encrypted or method != "NONE"
        elif line.startswith("#EXT-X-MAP"):
            uri = _attribute(line, "URI")
            if uri:
                span, _ = _byte_range(_attribute(line, "BYTERANGE"), 0)
                init = HlsPart(urljoin(base, uri), span)
        elif line.startswith("#EXT-X-BYTERANGE:"):
            pending, cursor = _byte_range(line.partition(":")[2].strip(), cursor)
        elif not line.startswith("#"):
            if bandwidth is not None:
                variants.append((bandwidth, urljoin(base, line)))
                bandwidth = None
            else:
                parts.append(HlsPart(urljoin(base, line), pending))
                pending = None
    return HlsPlaylist(tuple(variants), sequence, target, ended, encrypted, init, tuple(parts))


async def _read_text(url: str, resolver: Resolver, connect: Connector, headers: Sequence[Header]) -> tuple[str, str]:
    try:
        stream = await open_stream(url, resolver, connect, headers=headers, url_max=STREAM_URL_MAX)
    except InvalidArgument as error:
        raise SourceCut("music.cut") from error
    data = bytearray()
    try:
        async with contextlib.aclosing(stream.chunks()) as body:
            async for chunk in body:
                data += chunk
                if len(data) > PLAYLIST_BYTES_MAX:
                    raise SourceInvalid("music.web_no_audio")
    finally:
        await stream.close()
    return data.decode("utf-8", "replace"), stream.url or url


async def _read_part(part: HlsPart, resolver: Resolver, connect: Connector, headers: Sequence[Header]) -> AsyncGenerator[bytes, None]:
    try:
        stream = await open_stream(part.url, resolver, connect, headers=headers, byte_range=part.byte_range, url_max=STREAM_URL_MAX)
    except InvalidArgument as error:
        raise SourceCut("music.cut") from error
    try:
        async with contextlib.aclosing(stream.chunks()) as body:
            async for chunk in body:
                yield chunk
    finally:
        await stream.close()


async def hls_chunks(
    url: str,
    resolver: Resolver,
    connect: Connector,
    headers: Sequence[Header],
    live: bool,
    sleep: Callable[[float], Awaitable[None]] = asyncio.sleep,
) -> AsyncGenerator[bytes, None]:
    text, base = await _read_text(url, resolver, connect, headers)
    playlist = parse_hls(text, base)
    if playlist.variants:
        url = min(playlist.variants)[1]
        text, base = await _read_text(url, resolver, connect, headers)
        playlist = parse_hls(text, base)
    sent_init: list[HlsPart] = []
    following: int | None = None
    idle = 0
    while True:
        if playlist.encrypted or playlist.variants:
            raise SourceInvalid("music.web_no_audio")
        if following is None:
            back = HLS_START_BACK if live and not playlist.ended else len(playlist.parts)
            following = playlist.sequence + max(0, len(playlist.parts) - back)
        following = max(following, playlist.sequence)
        fresh = playlist.parts[following - playlist.sequence :]
        if playlist.init is not None and playlist.init not in sent_init and fresh:
            async with contextlib.aclosing(_read_part(playlist.init, resolver, connect, headers)) as body:
                async for chunk in body:
                    yield chunk
            sent_init = [playlist.init]
        for part in fresh:
            async with contextlib.aclosing(_read_part(part, resolver, connect, headers)) as body:
                async for chunk in body:
                    yield chunk
            following += 1
        if playlist.ended:
            return
        idle = 0 if fresh else idle + 1
        if idle > HLS_IDLE_REFRESHES:
            raise SourceCut("music.cut")
        await sleep(min(HLS_REFRESH_MAX, max(HLS_REFRESH_MIN, playlist.target / 2)))
        text, base = await _read_text(url, resolver, connect, headers)
        playlist = parse_hls(text, base)


async def shut(chunks: AsyncIterator[bytes] | None) -> None:
    closer = getattr(chunks, "aclose", None)
    if closer is not None:
        with contextlib.suppress(SourceError, InvalidArgument, OSError, ValueError, VoiceError):
            await closer()


def is_ogg_opus(head: bytes) -> bool:
    return head.startswith(b"OggS") and b"OpusHead" in head


async def sniffed(chunks: AsyncGenerator[bytes, None], wanted: int = SNIFF_BYTES) -> tuple[bytes, AsyncGenerator[bytes, None]]:
    head = bytearray()
    exhausted = False
    while len(head) < wanted:
        try:
            head += await anext(chunks)
        except StopAsyncIteration:
            exhausted = True
            break

    async def replay() -> AsyncGenerator[bytes, None]:
        try:
            if head:
                yield bytes(head)
            if not exhausted:
                async for chunk in chunks:
                    yield chunk
        finally:
            await chunks.aclose()

    return bytes(head), replay()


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


def web_args(copy: bool, start_ms: int, volume: int, filter_name: str) -> list[str]:
    args = ["-hide_banner", "-loglevel", "error", "-protocol_whitelist", "pipe", "-i", "pipe:0"]
    if start_ms > 0:
        args += ["-ss", f"{start_ms / 1000:.3f}"]
    args += ["-map", "0:a:0", "-vn", "-sn", "-dn"]
    if copy:
        args += ["-c:a", "copy"]
    else:
        args += ["-af", filter_chain(volume, filter_name), "-ac", "2", "-ar", "48000", "-c:a", "libopus", "-b:a", ENCODER_BITRATE, "-frame_duration", "20", "-application", "audio"]
    args += ["-page_duration", "100000", "-flush_packets", "1", "-f", "ogg", "pipe:1"]
    return args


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
            env=child_environment(),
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
            await shut(feed)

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
        if not finished:
            halt(process)
        try:
            await settle(pumping)
        finally:
            await reap(process)
    if failure:
        raise failure[0]
    if finished and process.returncode not in (0, None):
        raise SourceInvalid("music.ffmpeg_failed")


def halt(process: asyncio.subprocess.Process) -> None:
    if process.returncode is None:
        with contextlib.suppress(ProcessLookupError):
            process.kill()
    stdin = process.stdin
    if stdin is not None:
        with contextlib.suppress(OSError, RuntimeError):
            stdin.close()


async def drained(process: asyncio.subprocess.Process) -> None:
    stdout = process.stdout
    if stdout is not None:
        await stdout.read()
    await process.wait()


async def reap(process: asyncio.subprocess.Process, grace: float = REAP_GRACE) -> None:
    try:
        await within(drained(process), grace)
    except (OSError, asyncio.TimeoutError):
        halt(process)
        with contextlib.suppress(OSError, asyncio.TimeoutError):
            await within(drained(process), grace)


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
    web: WebMusic = field(init=False)

    def __post_init__(self) -> None:
        self.library = Library(self.config.music_dir, self.config.ffmpeg is not None)
        self.web = self.config.web or WebMusic(enabled=False)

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
        if track.kind == "web":
            return self._web(track.ref, start_ms, volume, filter_name, encode, silent)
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
        ffmpeg = self.config.ffmpeg
        raw = stream.chunks()
        body: AsyncGenerator[bytes, None] | None = None
        try:
            head, body = await sniffed(raw)
            opus = is_ogg_opus(head)
            if not opus and ffmpeg is None:
                raise SourceInvalid("music.needs_ffmpeg")
            if (encode or not opus) and ffmpeg is not None:
                source = encoded(ffmpeg, encoder_args(None, start_ms, volume if volume > 0 else VOLUME_DEFAULT, filter_name), body)
            else:
                source = demux(body, start_ms // FRAME_MS, silent)
            async with contextlib.aclosing(source) as packets:
                async for packet in packets:
                    yield OPUS_SILENCE if silent else packet
        finally:
            await shut(body)
            await shut(raw)
            await stream.close()

    def _web_chunks(self, stream: WebStream) -> AsyncGenerator[bytes, None]:
        if stream.protocol == "m3u8_native":
            return hls_chunks(stream.url, self.config.resolver, self.connect, stream.headers, stream.live)
        return ranged_chunks(stream.url, self.config.resolver, self.connect, stream.headers, stream.size)

    async def _web(self, url: str, start_ms: int, volume: int, filter_name: str, encode: bool, silent: bool) -> AsyncGenerator[bytes, None]:
        ffmpeg = self.config.ffmpeg
        if ffmpeg is None:
            raise SourceInvalid("music.needs_ffmpeg")
        try:
            stream = await self.web.resolve(url)
        except InvalidArgument as error:
            if error.key in RETRYABLE_WEB_KEYS:
                raise SourceCut(error.key) from error
            raise SourceInvalid(error.key, **error.values) from error
        offset = 0 if stream.live else start_ms
        modes = (True, False) if stream.codec == "opus" and not encode else (False,)
        for copy in modes:
            produced = 0
            chunks = self._web_chunks(stream)
            source = encoded(ffmpeg, web_args(copy, offset, volume if volume > 0 else VOLUME_DEFAULT, filter_name), chunks)
            try:
                async with contextlib.aclosing(source) as packets:
                    async for packet in packets:
                        produced += 1
                        yield OPUS_SILENCE if silent else packet
                return
            except SourceInvalid as error:
                if not copy or produced or error.key != "music.not_opus":
                    raise
            finally:
                await shut(chunks)


class Feed:
    def __init__(
        self,
        packets: AsyncIterator[bytes],
        *,
        paused: Callable[[], bool],
        on_packet: Callable[[], None],
        buffer: int = BUFFER_PACKETS,
        stall_frames: int = STALL_FRAMES,
        settle_step: float = SETTLE_STEP,
    ) -> None:
        self._packets = packets
        self._paused = paused
        self._on_packet = on_packet
        self._queue: asyncio.Queue[bytes | None] = asyncio.Queue(buffer)
        self._stall_frames = stall_frames
        self._settle_step = settle_step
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
            await shut(self._packets)
        await self._queue.put(None)

    async def start(self, timeout: float = FIRST_PACKET_TIMEOUT) -> None:
        self._task = asyncio.get_running_loop().create_task(self._produce())
        try:
            await within(self._first.wait(), timeout)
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
        if self._task is None:
            await shut(self._packets)
            return
        await settle(self._task, self._settle_step)
