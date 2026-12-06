from __future__ import annotations

import io
from typing import Any, Final

from PIL import Image, ImageDraw, UnidentifiedImageError

from .codec import RgbaImage
from .colors import Color
from .fonts import Face, ellipsized, fit, wrap

AVATAR_BYTES_MAX: Final = 2 * 1024 * 1024
PIXELS_MAX: Final = 4096 * 4096
SIDE_MAX: Final = 4096
SCALE: Final = 2
FORMATS: Final = ("PNG", "JPEG", "WEBP", "GIF")


class Stage:
    def __init__(self, width: int, height: int, top: Color, bottom: Color | None = None) -> None:
        if not (0 < width <= SIDE_MAX and 0 < height <= SIDE_MAX):
            raise ValueError("image size out of bounds")
        self.width = width
        self.height = height
        self.image = Image.new("RGB", (width * SCALE, height * SCALE), top)
        if bottom is not None and bottom != top:
            vertical = Image.linear_gradient("L")
            ramp = resized(Image.blend(vertical, vertical.transpose(Image.Transpose.ROTATE_90), 0.5), self.image.size, Image.Resampling.BILINEAR)
            self.image.paste(Image.new("RGB", self.image.size, bottom), (0, 0), ramp)
        self.pen = ImageDraw.Draw(self.image, "RGBA")

    def box(self, x: float, y: float, width: float, height: float) -> tuple[float, float, float, float]:
        return (x * SCALE, y * SCALE, (x + width) * SCALE - 1, (y + height) * SCALE - 1)

    def rect(self, x: float, y: float, width: float, height: float, color: Color, alpha: int = 255, radius: float = 0) -> None:
        if width <= 0 or height <= 0:
            return
        fill = (color[0], color[1], color[2], alpha)
        if radius > 0:
            self.pen.rounded_rectangle(self.box(x, y, width, height), radius=min(radius, width / 2, height / 2) * SCALE, fill=fill)
        else:
            self.pen.rectangle(self.box(x, y, width, height), fill=fill)

    def circle(self, cx: float, cy: float, radius: float, color: Color, alpha: int = 255) -> None:
        self.pen.ellipse(self.box(cx - radius, cy - radius, radius * 2, radius * 2), fill=(color[0], color[1], color[2], alpha))

    def line(self, points: list[tuple[float, float]], width: float, color: Color, alpha: int = 255) -> None:
        if len(points) < 2:
            return
        scaled = [(x * SCALE, y * SCALE) for x, y in points]
        self.pen.line(scaled, fill=(color[0], color[1], color[2], alpha), width=max(1, round(width * SCALE)), joint="curve")

    def polygon(self, points: list[tuple[float, float]], color: Color, alpha: int = 255) -> None:
        if len(points) < 3:
            return
        self.pen.polygon([(x * SCALE, y * SCALE) for x, y in points], fill=(color[0], color[1], color[2], alpha))

    def cover(self, picture: RgbaImage, veil: Color, veil_alpha: int) -> None:
        layer = to_pillow(picture).convert("RGB")
        self.image.paste(fitted(layer, self.image.size[0], self.image.size[1]), (0, 0))
        self.rect(0, 0, self.width, self.height, veil, veil_alpha)

    def portrait(self, picture: RgbaImage, cx: float, cy: float, radius: float, backdrop: Color) -> None:
        side = round(radius * 2 * SCALE)
        flat = Image.new("RGBA", (side, side), (backdrop[0], backdrop[1], backdrop[2], 255))
        flat.alpha_composite(fitted(to_pillow(picture), side, side))
        mask = Image.new("L", (side, side), 0)
        ImageDraw.Draw(mask).ellipse((0, 0, side - 1, side - 1), fill=255)
        self.image.paste(flat.convert("RGB"), (round((cx - radius) * SCALE), round((cy - radius) * SCALE)), mask)

    def stamp(self, tile: Image.Image, cx: float, cy: float) -> None:
        self.image.paste(tile, (round(cx * SCALE - tile.size[0] / 2), round(cy * SCALE - tile.size[1] / 2)), tile)

    def face(self, size: float, bold: bool = False) -> Face:
        return Face(round(size * SCALE), bold)

    def fit(self, text: str, max_width: float, size: float, min_size: float, bold: bool = False) -> tuple[Face, str]:
        return fit(text, max_width * SCALE, round(size * SCALE), round(min_size * SCALE), bold)

    def clipped(self, text: str, face: Face, max_width: float) -> str:
        return ellipsized(text, face, max_width * SCALE)

    def wrapped(self, text: str, face: Face, max_width: float, max_lines: int) -> list[str]:
        return wrap(text, face, max_width * SCALE, max_lines)

    def line_height(self, face: Face) -> float:
        return face.height / SCALE

    def write(self, face: Face, x: float, top: float, text: str, color: Color, *, anchor: str = "left", alpha: int = 255) -> float:
        return face.draw(self.pen, x * SCALE, top * SCALE, text, color, anchor=anchor, alpha=alpha) / SCALE

    def finish(self) -> Image.Image:
        return resized(self.image, (self.width, self.height), Image.Resampling.LANCZOS)


def resized(picture: Image.Image, size: tuple[int, int], resample: Image.Resampling) -> Image.Image:
    loose: Any = picture
    result: Image.Image = loose.resize(size, resample)
    return result


def fitted(picture: Image.Image, width: int, height: int) -> Image.Image:
    source_width, source_height = picture.size
    ratio = max(width / source_width, height / source_height)
    grown = resized(picture, (max(width, round(source_width * ratio)), max(height, round(source_height * ratio))), Image.Resampling.LANCZOS)
    left = (grown.size[0] - width) // 2
    top = (grown.size[1] - height) // 2
    return grown.crop((left, top, left + width, top + height))


def to_pillow(picture: RgbaImage) -> Image.Image:
    return Image.frombytes("RGBA", (picture.width, picture.height), picture.pixels)


def to_png(picture: Image.Image) -> bytes:
    buffer = io.BytesIO()
    picture.convert("RGB").save(buffer, format="PNG", compress_level=6)
    return buffer.getvalue()


def load_image(data: bytes, width: int, height: int, max_bytes: int = AVATAR_BYTES_MAX) -> RgbaImage | None:
    if not data or len(data) > max_bytes or width <= 0 or height <= 0:
        return None
    try:
        with Image.open(io.BytesIO(data), formats=FORMATS) as opened:
            if opened.size[0] <= 0 or opened.size[1] <= 0 or opened.size[0] * opened.size[1] > PIXELS_MAX:
                return None
            opened.draft("RGB", (width * 2, height * 2))
            converted = opened.convert("RGBA")
        return RgbaImage(width, height, fitted(converted, width, height).tobytes())
    except (OSError, ValueError, SyntaxError, EOFError, UnidentifiedImageError, Image.DecompressionBombError):
        return None


def load_avatar(data: bytes, size: int) -> RgbaImage | None:
    return load_image(data, size, size)
