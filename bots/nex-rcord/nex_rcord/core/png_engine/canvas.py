from __future__ import annotations

import math
import random
from collections.abc import Callable, Sequence
from functools import lru_cache
from typing import Literal

from . import font
from .codec import RgbaImage, check_size

Color = tuple[int, int, int]
Point = tuple[float, float]
Direction = Literal["horizontal", "vertical", "diagonal"]
Anchor = Literal["left", "center", "right"]
SUBROWS = 4
MAX_STROKE_POINTS = 4096


def hex_color(value: str) -> Color:
    cleaned = value.strip().lstrip("#")
    if len(cleaned) == 3:
        cleaned = "".join(char * 2 for char in cleaned)
    if len(cleaned) != 6 or any(char not in "0123456789abcdefABCDEF" for char in cleaned):
        raise ValueError(f"not a hex color: {value!r}")
    return int(cleaned[0:2], 16), int(cleaned[2:4], 16), int(cleaned[4:6], 16)


def mix(first: Color, second: Color, amount: float) -> Color:
    clamped = min(1.0, max(0.0, amount))
    return (
        round(first[0] + (second[0] - first[0]) * clamped),
        round(first[1] + (second[1] - first[1]) * clamped),
        round(first[2] + (second[2] - first[2]) * clamped),
    )


@lru_cache(maxsize=1024)
def _blend_table(value: int, alpha: int) -> bytes:
    inverse = 255 - alpha
    return bytes((value * alpha + base * inverse + 127) // 255 for base in range(256))


class Solid:
    def __init__(self, color: Color) -> None:
        self.color = color
        self._pixel = bytes(color)

    def row(self, y: int, x0: int, x1: int) -> bytes:
        return self._pixel * (x1 - x0)

    def at(self, x: int, y: int) -> Color:
        return self.color


class Gradient:
    def __init__(self, start: Color, end: Color, box: tuple[int, int, int, int], direction: Direction = "horizontal") -> None:
        left, top, width, height = box
        if width <= 0 or height <= 0:
            raise ValueError("a gradient needs a box with a size")
        self.start = start
        self.end = end
        self.left = left
        self.top = top
        self.width = width
        self.height = height
        self.direction: Direction = direction
        length = 2 * width if direction == "diagonal" else width
        span = max(1, length - 1)
        self._ramp = b"".join(bytes(mix(start, end, index / span)) for index in range(length))
        self._length = length

    def _shift(self, y: int) -> int:
        return round((y - self.top) * self.width / self.height) if self.direction == "diagonal" else 0

    def _index(self, x: int, y: int) -> int:
        return min(self._length - 1, max(0, x - self.left + self._shift(y)))

    def at(self, x: int, y: int) -> Color:
        if self.direction == "vertical":
            return mix(self.start, self.end, (y - self.top) / max(1, self.height - 1))
        index = self._index(x, y) * 3
        ramp = self._ramp
        return ramp[index], ramp[index + 1], ramp[index + 2]

    def row(self, y: int, x0: int, x1: int) -> bytes:
        if self.direction == "vertical":
            return bytes(self.at(x0, y)) * (x1 - x0)
        shift = self._shift(y)
        start = x0 - self.left + shift
        end = x1 - self.left + shift
        if start >= 0 and end <= self._length:
            return self._ramp[start * 3 : end * 3]
        return b"".join(bytes(self.at(x, y)) for x in range(x0, x1))


class ImagePaint:
    def __init__(self, image: RgbaImage, left: int, top: int, backdrop: Color) -> None:
        self.left = left
        self.top = top
        self.width = image.width
        self.height = image.height
        rgb = bytearray(image.width * image.height * 3)
        pixels = image.pixels
        for index in range(image.width * image.height):
            alpha = pixels[index * 4 + 3]
            for channel in range(3):
                value = pixels[index * 4 + channel]
                rgb[index * 3 + channel] = value if alpha == 255 else (value * alpha + backdrop[channel] * (255 - alpha) + 127) // 255
        self._rgb = bytes(rgb)

    def at(self, x: int, y: int) -> Color:
        column = min(self.width - 1, max(0, x - self.left))
        line = min(self.height - 1, max(0, y - self.top))
        index = (line * self.width + column) * 3
        return self._rgb[index], self._rgb[index + 1], self._rgb[index + 2]

    def row(self, y: int, x0: int, x1: int) -> bytes:
        line = min(self.height - 1, max(0, y - self.top))
        start = x0 - self.left
        end = x1 - self.left
        if 0 <= start and end <= self.width:
            base = line * self.width * 3
            return self._rgb[base + start * 3 : base + end * 3]
        return b"".join(bytes(self.at(x, y)) for x in range(x0, x1))


Paint = Solid | Gradient | ImagePaint
PaintInput = Paint | Color
Extent = Callable[[float], tuple[float, float] | None]


def as_paint(paint: PaintInput) -> Paint:
    return Solid(paint) if isinstance(paint, tuple) else paint


def resize(image: RgbaImage, width: int, height: int) -> RgbaImage:
    if width <= 0 or height <= 0:
        raise ValueError("a resized image needs a size")
    if (width, height) == (image.width, image.height):
        return image
    source = image.pixels
    out = bytearray(width * height * 4)
    scale_x = image.width / width
    scale_y = image.height / height
    for y in range(height):
        sy = min(image.height - 1.0, max(0.0, (y + 0.5) * scale_y - 0.5))
        y0 = int(sy)
        y1 = min(image.height - 1, y0 + 1)
        fy = sy - y0
        for x in range(width):
            sx = min(image.width - 1.0, max(0.0, (x + 0.5) * scale_x - 0.5))
            x0 = int(sx)
            x1 = min(image.width - 1, x0 + 1)
            fx = sx - x0
            a = (y0 * image.width + x0) * 4
            b = (y0 * image.width + x1) * 4
            c = (y1 * image.width + x0) * 4
            d = (y1 * image.width + x1) * 4
            target = (y * width + x) * 4
            for channel in range(4):
                top = source[a + channel] + (source[b + channel] - source[a + channel]) * fx
                bottom = source[c + channel] + (source[d + channel] - source[c + channel]) * fx
                out[target + channel] = round(top + (bottom - top) * fy)
    return RgbaImage(width, height, bytes(out))


class Canvas:
    def __init__(self, width: int, height: int, background: Color = (0, 0, 0)) -> None:
        check_size(width, height)
        self.width = width
        self.height = height
        self.data = bytearray(bytes(background) * (width * height))

    def pixel(self, x: int, y: int) -> Color:
        offset = (y * self.width + x) * 3
        return self.data[offset], self.data[offset + 1], self.data[offset + 2]

    def blend_pixel(self, x: int, y: int, color: Color, alpha: int) -> None:
        if alpha <= 0 or not (0 <= x < self.width and 0 <= y < self.height):
            return
        offset = (y * self.width + x) * 3
        data = self.data
        if alpha >= 255:
            data[offset] = color[0]
            data[offset + 1] = color[1]
            data[offset + 2] = color[2]
            return
        inverse = 255 - alpha
        data[offset] = (color[0] * alpha + data[offset] * inverse + 127) // 255
        data[offset + 1] = (color[1] * alpha + data[offset + 1] * inverse + 127) // 255
        data[offset + 2] = (color[2] * alpha + data[offset + 2] * inverse + 127) // 255

    def _span(self, y: int, x0: int, x1: int, paint: Paint, alpha: int) -> None:
        left = max(0, x0)
        right = min(self.width, x1)
        if right <= left or not 0 <= y < self.height or alpha <= 0:
            return
        start = (y * self.width + left) * 3
        end = (y * self.width + right) * 3
        if alpha >= 255:
            self.data[start:end] = paint.row(y, left, right)
            return
        if isinstance(paint, Solid):
            for channel in range(3):
                self.data[start + channel : end : 3] = self.data[start + channel : end : 3].translate(_blend_table(paint.color[channel], alpha))
            return
        row = paint.row(y, left, right)
        inverse = 255 - alpha
        data = self.data
        for index in range(end - start):
            data[start + index] = (row[index] * alpha + data[start + index] * inverse + 127) // 255

    def fill(self, paint: PaintInput) -> None:
        self.rect(0, 0, self.width, self.height, paint)

    def rect(self, x: int, y: int, width: int, height: int, paint: PaintInput, alpha: int = 255) -> None:
        resolved = as_paint(paint)
        for line in range(max(0, y), min(self.height, y + height)):
            self._span(line, x, x + width, resolved, alpha)

    def shape(self, top: float, bottom: float, extent: Extent, paint: PaintInput, alpha: int = 255) -> None:
        resolved = as_paint(paint)
        first = max(0, math.floor(top))
        last = min(self.height, math.ceil(bottom))
        for y in range(first, last):
            spans: list[tuple[float, float]] = []
            for step in range(SUBROWS):
                sample = y + (step + 0.5) / SUBROWS
                if sample < top or sample > bottom:
                    continue
                found = extent(sample)
                if found is not None and found[1] > found[0]:
                    spans.append(found)
            if not spans:
                continue
            outer_left = math.floor(min(left for left, _ in spans))
            outer_right = math.ceil(max(right for _, right in spans))
            inner_left = outer_right
            inner_right = outer_right
            if len(spans) == SUBROWS:
                inner_left = math.ceil(max(left for left, _ in spans))
                inner_right = math.floor(min(right for _, right in spans))
            if inner_right > inner_left:
                self._span(y, inner_left, inner_right, resolved, alpha)
                edges = [*range(outer_left, inner_left), *range(inner_right, outer_right)]
            else:
                edges = list(range(outer_left, outer_right))
            for x in edges:
                if not 0 <= x < self.width:
                    continue
                covered = 0.0
                for left, right in spans:
                    covered += max(0.0, min(right, x + 1.0) - max(left, float(x)))
                level = round(alpha * covered / SUBROWS)
                if level > 0:
                    self.blend_pixel(x, y, resolved.at(x, y), level)

    def rounded_rect(self, x: float, y: float, width: float, height: float, radius: float, paint: PaintInput, alpha: int = 255) -> None:
        corner = max(0.0, min(radius, width / 2, height / 2))

        def extent(sample: float) -> tuple[float, float] | None:
            if sample < y or sample > y + height:
                return None
            inset = 0.0
            if corner > 0 and sample < y + corner:
                distance = y + corner - sample
                inset = corner - math.sqrt(max(0.0, corner * corner - distance * distance))
            elif corner > 0 and sample > y + height - corner:
                distance = sample - (y + height - corner)
                inset = corner - math.sqrt(max(0.0, corner * corner - distance * distance))
            return x + inset, x + width - inset

        self.shape(y, y + height, extent, paint, alpha)

    def circle(self, cx: float, cy: float, radius: float, paint: PaintInput, alpha: int = 255) -> None:
        def extent(sample: float) -> tuple[float, float] | None:
            distance = sample - cy
            if abs(distance) >= radius:
                return None
            half = math.sqrt(radius * radius - distance * distance)
            return cx - half, cx + half

        self.shape(cy - radius, cy + radius, extent, paint, alpha)

    def image_circle(self, image: RgbaImage, cx: float, cy: float, radius: float, backdrop: Color = (0, 0, 0)) -> None:
        size = max(1, round(radius * 2))
        fitted = resize(image, size, size)
        self.circle(cx, cy, radius, ImagePaint(fitted, round(cx - radius), round(cy - radius), backdrop))

    def progress(
        self,
        x: float,
        y: float,
        width: float,
        height: float,
        fraction: float,
        track: PaintInput,
        bar: PaintInput,
        radius: float | None = None,
    ) -> None:
        corner = height / 2 if radius is None else radius
        self.rounded_rect(x, y, width, height, corner, track)
        amount = min(1.0, max(0.0, fraction))
        if amount > 0:
            self.rounded_rect(x, y, max(min(width, height), width * amount), height, corner, bar)

    def stroke(self, points: Sequence[Point], width: float, color: Color, alpha: int = 255) -> None:
        if len(points) < 2 or width <= 0:
            return
        if len(points) > MAX_STROKE_POINTS:
            raise ValueError(f"a stroke takes at most {MAX_STROKE_POINTS} points")
        half = width / 2
        coverage: dict[tuple[int, int], float] = {}
        for (ax, ay), (bx, by) in zip(points, points[1:], strict=False):
            dx = bx - ax
            dy = by - ay
            length_squared = dx * dx + dy * dy
            left = max(0, math.floor(min(ax, bx) - half - 1))
            right = min(self.width - 1, math.ceil(max(ax, bx) + half + 1))
            top = max(0, math.floor(min(ay, by) - half - 1))
            bottom = min(self.height - 1, math.ceil(max(ay, by) + half + 1))
            for py in range(top, bottom + 1):
                cy = py + 0.5
                for px in range(left, right + 1):
                    cx = px + 0.5
                    along = 0.0 if length_squared == 0 else max(0.0, min(1.0, ((cx - ax) * dx + (cy - ay) * dy) / length_squared))
                    distance = math.hypot(cx - (ax + along * dx), cy - (ay + along * dy))
                    amount = min(1.0, max(0.0, half + 0.5 - distance))
                    if amount > coverage.get((px, py), 0.0):
                        coverage[(px, py)] = amount
        for (px, py), amount in coverage.items():
            self.blend_pixel(px, py, color, round(alpha * amount))

    def line(self, x0: float, y0: float, x1: float, y1: float, width: float, color: Color, alpha: int = 255) -> None:
        self.stroke([(x0, y0), (x1, y1)], width, color, alpha)

    def curve(self, control: Sequence[Point], width: float, color: Color, alpha: int = 255, steps: int = 48) -> None:
        self.stroke(bezier(control, steps), width, color, alpha)

    def noise(self, x: int, y: int, width: int, height: int, density: float, colors: Sequence[Color], rng: random.Random, alpha: int = 255) -> int:
        if not colors or width <= 0 or height <= 0:
            return 0
        count = min(width * height, max(0, round(width * height * min(1.0, max(0.0, density)))))
        for _ in range(count):
            self.blend_pixel(x + rng.randrange(width), y + rng.randrange(height), rng.choice(list(colors)), alpha)
        return count

    def text(
        self,
        x: int,
        y: int,
        content: str,
        color: Color,
        *,
        scale: int = 2,
        bold: bool = False,
        alpha: int = 255,
        max_width: int | None = None,
        anchor: Anchor = "left",
    ) -> int:
        shown = content if max_width is None else font.fit(content, scale, max_width, bold)
        width = font.measure(shown, scale, bold)
        pen = x - width // 2 if anchor == "center" else x - width if anchor == "right" else x
        pixel = bytes(color)
        data = self.data
        for char in shown:
            glyph = font.glyph(char, scale, bold)
            for row, column, length, level in glyph.runs:
                py = y + row
                if not 0 <= py < self.height:
                    continue
                left = max(0, pen + column)
                right = min(self.width, pen + column + length)
                if right <= left:
                    continue
                strength = level * alpha // 255
                if strength >= 255:
                    start = (py * self.width + left) * 3
                    data[start : start + (right - left) * 3] = pixel * (right - left)
                else:
                    for px in range(left, right):
                        self.blend_pixel(px, py, color, strength)
            pen += glyph.advance
        return width


def bezier(control: Sequence[Point], steps: int = 48) -> list[Point]:
    if len(control) not in (3, 4):
        raise ValueError("a curve takes 3 or 4 control points")
    count = max(2, min(MAX_STROKE_POINTS, steps))
    points: list[Point] = []
    for index in range(count + 1):
        t = index / count
        u = 1 - t
        if len(control) == 3:
            (ax, ay), (bx, by), (cx, cy) = control
            points.append((u * u * ax + 2 * u * t * bx + t * t * cx, u * u * ay + 2 * u * t * by + t * t * cy))
        else:
            (ax, ay), (bx, by), (cx, cy), (dx, dy) = control
            points.append(
                (
                    u * u * u * ax + 3 * u * u * t * bx + 3 * u * t * t * cx + t * t * t * dx,
                    u * u * u * ay + 3 * u * u * t * by + 3 * u * t * t * cy + t * t * t * dy,
                )
            )
    return points
