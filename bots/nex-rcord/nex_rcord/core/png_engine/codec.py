from __future__ import annotations

import struct
import zlib
from dataclasses import dataclass

SIGNATURE = b"\x89PNG\r\n\x1a\n"
MAX_SIDE = 4096
MAX_PIXELS = 4096 * 2048
MAX_DECODED_PIXELS = 512 * 512
_CHANNELS = {0: 1, 2: 3, 4: 2, 6: 4}


class PngError(ValueError):
    pass


@dataclass(frozen=True)
class RgbaImage:
    width: int
    height: int
    pixels: bytes

    def __post_init__(self) -> None:
        if len(self.pixels) != self.width * self.height * 4:
            raise PngError("RGBA pixels do not match the image size")


def check_size(width: int, height: int) -> None:
    if not (0 < width <= MAX_SIDE and 0 < height <= MAX_SIDE) or width * height > MAX_PIXELS:
        raise PngError(f"image size {width}x{height} is outside the allowed bounds")


def _chunk(kind: bytes, payload: bytes) -> bytes:
    return struct.pack(">I", len(payload)) + kind + payload + struct.pack(">I", zlib.crc32(kind + payload) & 0xFFFFFFFF)


def encode_rgb(width: int, height: int, rgb: bytes | bytearray, *, level: int = 6) -> bytes:
    check_size(width, height)
    stride = width * 3
    if len(rgb) != stride * height:
        raise PngError("RGB pixels do not match the image size")
    view = memoryview(rgb)
    raw = bytearray()
    for row in range(height):
        raw.append(0)
        raw += view[row * stride : (row + 1) * stride]
    header = struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)
    return SIGNATURE + _chunk(b"IHDR", header) + _chunk(b"IDAT", zlib.compress(bytes(raw), level)) + _chunk(b"IEND", b"")


@dataclass(frozen=True)
class PngInfo:
    width: int
    height: int
    bit_depth: int
    color_type: int
    chunks: tuple[str, ...]


def _chunks(data: bytes) -> list[tuple[bytes, bytes]]:
    if not data.startswith(SIGNATURE):
        raise PngError("not a PNG file: bad signature")
    found: list[tuple[bytes, bytes]] = []
    position = len(SIGNATURE)
    while position < len(data):
        if position + 8 > len(data):
            raise PngError("truncated chunk header")
        (length,) = struct.unpack(">I", data[position : position + 4])
        kind = data[position + 4 : position + 8]
        end = position + 8 + length
        if end + 4 > len(data):
            raise PngError("truncated chunk")
        payload = data[position + 8 : end]
        (crc,) = struct.unpack(">I", data[end : end + 4])
        if zlib.crc32(kind + payload) & 0xFFFFFFFF != crc:
            raise PngError(f"bad CRC on chunk {kind!r}")
        found.append((kind, payload))
        position = end + 4
        if kind == b"IEND":
            break
    if not found or found[0][0] != b"IHDR" or found[-1][0] != b"IEND":
        raise PngError("a PNG starts with IHDR and ends with IEND")
    return found


def inspect(data: bytes) -> PngInfo:
    chunks = _chunks(data)
    width, height, depth, color, _compression, _filter, _interlace = struct.unpack(">IIBBBBB", chunks[0][1])
    return PngInfo(width, height, depth, color, tuple(kind.decode("latin-1") for kind, _ in chunks))


def _paeth(left: int, up: int, corner: int) -> int:
    estimate = left + up - corner
    to_left = abs(estimate - left)
    to_up = abs(estimate - up)
    to_corner = abs(estimate - corner)
    if to_left <= to_up and to_left <= to_corner:
        return left
    return up if to_up <= to_corner else corner


def _unfilter(raw: bytes, stride: int, height: int, step: int) -> bytearray:
    out = bytearray(stride * height)
    previous = bytearray(stride)
    position = 0
    for row in range(height):
        kind = raw[position]
        line = bytearray(raw[position + 1 : position + 1 + stride])
        position += 1 + stride
        if kind == 1:
            for index in range(step, stride):
                line[index] = (line[index] + line[index - step]) & 255
        elif kind == 2:
            line = bytearray((value + above) & 255 for value, above in zip(line, previous, strict=True))
        elif kind == 3:
            for index in range(stride):
                left = line[index - step] if index >= step else 0
                line[index] = (line[index] + ((left + previous[index]) >> 1)) & 255
        elif kind == 4:
            for index in range(stride):
                left = line[index - step] if index >= step else 0
                corner = previous[index - step] if index >= step else 0
                line[index] = (line[index] + _paeth(left, previous[index], corner)) & 255
        elif kind != 0:
            raise PngError(f"unknown PNG filter {kind}")
        out[row * stride : (row + 1) * stride] = line
        previous = line
    return out


def decode(data: bytes) -> RgbaImage:
    chunks = _chunks(data)
    width, height, depth, color, compression, filtering, interlace = struct.unpack(">IIBBBBB", chunks[0][1])
    if depth != 8 or compression != 0 or filtering != 0 or interlace != 0:
        raise PngError("only 8-bit, non-interlaced PNG images are decoded without Pillow")
    if width <= 0 or height <= 0 or width * height > MAX_DECODED_PIXELS:
        raise PngError(f"image size {width}x{height} is too large to decode without Pillow")
    palette = b""
    transparency = b""
    compressed = bytearray()
    for kind, payload in chunks:
        if kind == b"PLTE":
            palette = payload
        elif kind == b"tRNS":
            transparency = payload
        elif kind == b"IDAT":
            compressed += payload
    step = 1 if color == 3 else _CHANNELS.get(color, 0)
    if step == 0:
        raise PngError(f"unsupported PNG color type {color}")
    stride = width * step
    decompressor = zlib.decompressobj()
    raw = decompressor.decompress(bytes(compressed), (stride + 1) * height + 1)
    if len(raw) != (stride + 1) * height:
        raise PngError("decompressed PNG data has the wrong size")
    pixels = _unfilter(raw, stride, height, step)
    if color == 6:
        return RgbaImage(width, height, bytes(pixels))
    rgba = bytearray(width * height * 4)
    if color == 2:
        for channel in range(3):
            rgba[channel::4] = pixels[channel::3]
        rgba[3::4] = b"\xff" * (width * height)
    elif color == 0:
        for channel in range(3):
            rgba[channel::4] = pixels
        rgba[3::4] = b"\xff" * (width * height)
    elif color == 4:
        for channel in range(3):
            rgba[channel::4] = pixels[0::2]
        rgba[3::4] = pixels[1::2]
    else:
        if not palette:
            raise PngError("a palette image needs a PLTE chunk")
        table = bytearray()
        for index in range(256):
            red, green, blue = palette[index * 3 : index * 3 + 3] if index * 3 + 3 <= len(palette) else b"\x00\x00\x00"
            alpha = transparency[index] if index < len(transparency) else 255
            table += bytes((red, green, blue, alpha))
        for index, value in enumerate(pixels):
            rgba[index * 4 : index * 4 + 4] = table[value * 4 : value * 4 + 4]
    return RgbaImage(width, height, bytes(rgba))


def decode_rgb(data: bytes) -> tuple[int, int, bytes]:
    image = decode(data)
    if any(alpha != 255 for alpha in image.pixels[3::4]):
        raise PngError("the image has transparency")
    rgb = bytearray(image.width * image.height * 3)
    for channel in range(3):
        rgb[channel::3] = image.pixels[channel::4]
    return image.width, image.height, bytes(rgb)
