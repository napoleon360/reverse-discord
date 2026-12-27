from __future__ import annotations

import asyncio
import math
import os
import struct
from collections.abc import AsyncIterable, AsyncIterator, Iterable, Iterator, Sequence
from dataclasses import dataclass
from pathlib import Path

from .constants import OPUS_SILENCE, VoiceLimits, is_bot_opus_packet
from .errors import VoiceError

OGG_MAGIC = b"OggS"
HEADER_BYTES = 27
CONTINUED = 0x01
FIRST_PAGE = 0x02
LAST_PAGE = 0x04
SAMPLES_PER_FRAME = 960
SAMPLE_RATE = 48_000
READ_CHUNK = 64 * 1024
WEB_PROTOCOLS = ("http", "https", "tcp", "tls", "crypto", "httpproxy", "data")
FILE_PROTOCOLS = ("file", "pipe", "crypto", "data")


def _crc_table() -> list[int]:
    table: list[int] = []
    for index in range(256):
        value = index << 24
        for _ in range(8):
            value = ((value << 1) ^ 0x04C11DB7) if value & 0x80000000 else value << 1
        table.append(value & 0xFFFFFFFF)
    return table


CRC_TABLE = _crc_table()


def ogg_crc(data: bytes) -> int:
    crc = 0
    for byte in data:
        crc = ((crc << 8) & 0xFFFFFFFF) ^ CRC_TABLE[((crc >> 24) ^ byte) & 0xFF]
    return crc


@dataclass(frozen=True)
class OpusHead:
    version: int
    channels: int
    pre_skip: int
    sample_rate: int
    output_gain: int
    mapping_family: int


def parse_opus_head(packet: bytes) -> OpusHead:
    if len(packet) < 19 or packet[:8] != b"OpusHead":
        raise VoiceError("the Ogg stream does not start with an OpusHead packet")
    pre_skip, sample_rate, gain = struct.unpack_from("<HIh", packet, 10)
    return OpusHead(packet[8], packet[9], pre_skip, sample_rate, gain, packet[18])


class OggOpusDemuxer:
    def __init__(self, *, verify_crc: bool = True) -> None:
        self._pending = b""
        self._partial: list[bytes] = []
        self._headers = 0
        self.head: OpusHead | None = None
        self._verify_crc = verify_crc

    def push(self, chunk: bytes) -> list[bytes]:
        self._pending += bytes(chunk)
        packets: list[bytes] = []
        offset = 0
        while True:
            page = self._page(offset)
            if page is None:
                break
            offset, found = page
            for packet in found:
                self._emit(packet, packets)
        self._pending = self._pending[offset:]
        return packets

    def end(self) -> None:
        if self._pending or self._partial:
            raise VoiceError("the Ogg stream ends in the middle of a page or a packet")
        if self._headers < 2:
            raise VoiceError("the Ogg stream holds no Opus header")

    def _emit(self, packet: bytes, out: list[bytes]) -> None:
        if self._headers == 0:
            self.head = parse_opus_head(packet)
            self._headers = 1
            return
        if self._headers == 1:
            if packet[:8] != b"OpusTags":
                raise VoiceError("the second Ogg packet must be OpusTags")
            self._headers = 2
            return
        out.append(packet)

    def _page(self, offset: int) -> tuple[int, list[bytes]] | None:
        data = self._pending
        available = data[offset : offset + 4]
        if available != OGG_MAGIC[: len(available)]:
            raise VoiceError("the stream is not an Ogg container (missing OggS)")
        if len(data) - offset < HEADER_BYTES:
            return None
        segments = data[offset + 26]
        if len(data) - offset < HEADER_BYTES + segments:
            return None
        lacing = data[offset + HEADER_BYTES : offset + HEADER_BYTES + segments]
        end = offset + HEADER_BYTES + segments + sum(lacing)
        if len(data) < end:
            return None
        if self._verify_crc:
            page = bytearray(data[offset:end])
            announced = struct.unpack_from("<I", page, 22)[0]
            page[22:26] = b"\x00\x00\x00\x00"
            if ogg_crc(bytes(page)) != announced:
                raise VoiceError("an Ogg page failed its CRC check")
        flags = data[offset + 5]
        if not flags & CONTINUED and self._partial:
            raise VoiceError("an Ogg packet was cut without a continuation page")
        packets: list[bytes] = []
        cursor = offset + HEADER_BYTES + segments
        for size in lacing:
            self._partial.append(data[cursor : cursor + size])
            cursor += size
            if size < 255:
                packets.append(b"".join(self._partial))
                self._partial = []
        return end, packets


ByteSource = bytes | bytearray | str | os.PathLike[str] | Iterable[bytes] | AsyncIterable[bytes]


async def _chunks(source: ByteSource) -> AsyncIterator[bytes]:
    if isinstance(source, (bytes, bytearray)):
        yield bytes(source)
        return
    if isinstance(source, (str, os.PathLike)):
        with Path(source).open("rb") as handle:
            while True:
                chunk = await asyncio.to_thread(handle.read, READ_CHUNK)
                if not chunk:
                    return
                yield chunk
    if isinstance(source, AsyncIterable):
        async for chunk in source:
            yield chunk
        return
    for chunk in source:
        yield chunk


async def ogg_opus_packets(source: ByteSource, *, verify_crc: bool = True) -> AsyncIterator[bytes]:
    demuxer = OggOpusDemuxer(verify_crc=verify_crc)
    async for chunk in _chunks(source):
        for packet in demuxer.push(chunk):
            yield packet
    demuxer.end()


@dataclass(frozen=True)
class OggOpus:
    head: OpusHead
    packets: list[bytes]


def read_ogg_opus(data: bytes) -> OggOpus:
    demuxer = OggOpusDemuxer()
    packets = demuxer.push(data)
    demuxer.end()
    if demuxer.head is None:
        raise VoiceError("the Ogg stream holds no OpusHead")
    return OggOpus(demuxer.head, packets)


def _opus_head(channels: int, pre_skip: int, sample_rate: int) -> bytes:
    return b"OpusHead" + struct.pack("<BBHIhB", 1, channels, pre_skip, sample_rate, 0, 0)


def _opus_tags(vendor: str) -> bytes:
    encoded = vendor.encode("utf-8")
    return b"OpusTags" + struct.pack("<I", len(encoded)) + encoded + struct.pack("<I", 0)


def _page(packets: list[bytes], flags: int, granule: int, serial: int, sequence: int) -> bytes:
    lacing: list[int] = []
    for packet in packets:
        remaining = len(packet)
        while remaining >= 255:
            lacing.append(255)
            remaining -= 255
        lacing.append(remaining)
    if len(lacing) > 255:
        raise VoiceError("an Ogg page holds at most 255 segments")
    header = OGG_MAGIC + struct.pack("<BBqIIIB", 0, flags, granule, serial, sequence, 0, len(lacing)) + bytes(lacing)
    page = bytearray(header + b"".join(packets))
    struct.pack_into("<I", page, 22, ogg_crc(bytes(page)))
    return bytes(page)


def encode_ogg_opus(
    packets: Iterable[bytes],
    *,
    channels: int = 2,
    pre_skip: int = 312,
    sample_rate: int = SAMPLE_RATE,
    serial: int = 0x72636F72,
    vendor: str = "rcord-bot",
    packets_per_page: int = 50,
) -> bytes:
    listed = list(packets)
    per_page = max(1, min(packets_per_page, 50))
    pages = [
        _page([_opus_head(channels, pre_skip, sample_rate)], FIRST_PAGE, 0, serial, 0),
        _page([_opus_tags(vendor)], 0, 0, serial, 1),
    ]
    granule = 0
    sequence = 2
    for start in range(0, len(listed), per_page):
        group = listed[start : start + per_page]
        granule += len(group) * SAMPLES_PER_FRAME
        last = start + per_page >= len(listed)
        pages.append(_page(group, LAST_PAGE if last else 0, granule, serial, sequence))
        sequence += 1
    if not listed:
        pages.append(_page([], LAST_PAGE, 0, serial, sequence))
    return b"".join(pages)


def silence(frames: int) -> Iterator[bytes]:
    for _ in range(frames):
        yield OPUS_SILENCE


def assert_bot_packet(packet: bytes, index: int) -> bytes:
    if not is_bot_opus_packet(packet):
        raise VoiceError(
            f"packet {index} is not a single 20 ms Opus packet of at most {VoiceLimits.PACKET_MAX_BYTES} bytes: encode with frame_duration 20"
        )
    return packet


def sine_wave(
    *,
    frequency: float = 440.0,
    seconds: float = 1.0,
    sample_rate: int = SAMPLE_RATE,
    channels: int = 2,
    volume: float = 0.3,
    chunk_ms: int = 20,
) -> Iterator[bytes]:
    level = max(0.0, min(volume, 1.0))
    total = round(seconds * sample_rate)
    chunk = max(1, round(chunk_ms * sample_rate / 1000))
    for start in range(0, total, chunk):
        count = min(chunk, total - start)
        samples: list[int] = []
        for index in range(count):
            sample = round(math.sin(2 * math.pi * frequency * (start + index) / sample_rate) * level * 32_767)
            samples.extend([sample] * channels)
        yield struct.pack(f"<{len(samples)}h", *samples)


def _ffmpeg_protocols(target: str) -> tuple[str, ...]:
    return WEB_PROTOCOLS if target.lower().startswith(("http://", "https://")) else FILE_PROTOCOLS


async def ffmpeg_opus(
    source: str | os.PathLike[str] | Iterable[bytes] | AsyncIterable[bytes],
    *,
    ffmpeg: str = "ffmpeg",
    bitrate: str = "96k",
    channels: int = 2,
    pcm_sample_rate: int = SAMPLE_RATE,
    pcm_channels: int = 2,
    protocols: Sequence[str] | None = None,
) -> AsyncIterator[bytes]:
    piped = not isinstance(source, (str, os.PathLike))
    if piped:
        inputs = ["-f", "s16le", "-ar", str(pcm_sample_rate), "-ac", str(pcm_channels), "-i", "pipe:0"]
    else:
        target = os.fspath(source)
        allowed = _ffmpeg_protocols(target) if protocols is None else protocols
        inputs = ["-protocol_whitelist", ",".join(allowed), "-i", target]
    args = [
        "-hide_banner",
        "-loglevel",
        "error",
        *inputs,
        "-vn",
        "-ac",
        str(channels),
        "-ar",
        str(SAMPLE_RATE),
        "-c:a",
        "libopus",
        "-b:a",
        bitrate,
        "-frame_duration",
        "20",
        "-application",
        "audio",
        "-f",
        "ogg",
        "pipe:1",
    ]
    process = await asyncio.create_subprocess_exec(
        ffmpeg,
        *args,
        stdin=asyncio.subprocess.PIPE if piped else asyncio.subprocess.DEVNULL,
        stdout=asyncio.subprocess.PIPE,
        stderr=asyncio.subprocess.DEVNULL,
    )
    stdout = process.stdout
    if stdout is None:
        process.kill()
        raise VoiceError("ffmpeg did not expose its standard output")

    async def feed() -> None:
        stdin = process.stdin
        if stdin is None or isinstance(source, (str, os.PathLike)):
            return
        try:
            async for chunk in _chunks(source):
                stdin.write(chunk)
                await stdin.drain()
        except (BrokenPipeError, ConnectionResetError):
            return
        finally:
            stdin.close()

    async def output() -> AsyncIterator[bytes]:
        while True:
            chunk = await stdout.read(READ_CHUNK)
            if not chunk:
                return
            yield chunk

    feeder = asyncio.create_task(feed())
    try:
        async for packet in ogg_opus_packets(output()):
            yield packet
    finally:
        feeder.cancel()
        if process.returncode is None:
            process.kill()
        await process.wait()
