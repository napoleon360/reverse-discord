from __future__ import annotations

import functools
import os
import sys
from pathlib import Path
from typing import Final

from PIL import Image, ImageDraw, ImageFont

from .colors import Color

FONT_DIR: Final = Path(__file__).resolve().parent.parent.parent / "assets" / "fonts"
REGULAR: Final = FONT_DIR / "DejaVuSans.ttf"
BOLD: Final = FONT_DIR / "DejaVuSans-Bold.ttf"
ELLIPSIS: Final = chr(0x2026)
MISSING: Final = chr(0x25A1)
INVISIBLE: Final = frozenset({chr(0x200B), chr(0x200C), chr(0x200D), chr(0x2060), chr(0xFE0E), chr(0xFE0F), chr(0xFEFF)})
SPACES: Final = {chr(0x00A0): " ", chr(0x202F): " ", chr(0x2009): " ", chr(0x2007): " ", "\t": " ", "\n": " ", "\r": " "}
PROBE: Final = chr(0x10FFFE)
SIZE_STEP: Final = 2
SYSTEM_FONTS: Final[tuple[str, ...]] = (
    "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/truetype/noto/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/truetype/wqy/wqy-zenhei.ttc",
    "/usr/share/fonts/truetype/droid/DroidSansFallbackFull.ttf",
    "/usr/share/fonts/truetype/noto/NotoEmoji-Regular.ttf",
    "/usr/share/fonts/truetype/ancient-scripts/Symbola_hint.ttf",
    "/usr/share/fonts/truetype/noto/NotoSansArabic-Regular.ttf",
    "/usr/share/fonts/truetype/noto/NotoSansHebrew-Regular.ttf",
    "/usr/share/fonts/truetype/noto/NotoSansThai-Regular.ttf",
    "/System/Library/Fonts/PingFang.ttc",
    "/System/Library/Fonts/Apple Symbols.ttf",
)
WINDOWS_FONTS: Final[tuple[str, ...]] = ("msyh.ttc", "meiryo.ttc", "malgun.ttf", "seguiemj.ttf", "seguisym.ttf", "segoeui.ttf", "leelawui.ttf")


def fallback_paths() -> tuple[Path, ...]:
    found: list[Path] = [Path(entry) for entry in SYSTEM_FONTS]
    if sys.platform == "win32":
        root = Path(os.environ.get("WINDIR", "C:/Windows")) / "Fonts"
        found.extend(root / name for name in WINDOWS_FONTS)
    return tuple(entry for entry in found if entry.is_file())


@functools.lru_cache(maxsize=96)
def chain(size: int, bold: bool) -> tuple[ImageFont.FreeTypeFont, ...]:
    loaded = [ImageFont.truetype(str(BOLD if bold else REGULAR), size)]
    for path in fallback_paths():
        try:
            loaded.append(ImageFont.truetype(str(path), size))
        except OSError:
            continue
    return tuple(loaded)


def imprint(font: ImageFont.FreeTypeFont, char: str, size: int) -> bytes:
    tile = Image.new("L", (size * 3, size * 3), 0)
    ImageDraw.Draw(tile).text((size, size * 2), char, font=font, fill=255, anchor="ls")
    return tile.tobytes()


@functools.lru_cache(maxsize=96)
def blank(size: int, bold: bool, index: int) -> bytes:
    return imprint(chain(size, bold)[index], PROBE, size)


@functools.lru_cache(maxsize=8192)
def font_index(char: str, size: int, bold: bool) -> int:
    for index, font in enumerate(chain(size, bold)):
        if imprint(font, char, size) != blank(size, bold, index):
            return index
    return -1


def clean(text: str) -> str:
    kept: list[str] = []
    for char in text:
        if char in INVISIBLE:
            continue
        char = SPACES.get(char, char)
        if char != " " and (ord(char) < 32 or 0x7F <= ord(char) < 0xA0):
            continue
        kept.append(char)
    return "".join(kept)


def supported(char: str) -> bool:
    return char == " " or font_index(char, 24, False) >= 0


class Face:
    def __init__(self, size: int, bold: bool = False) -> None:
        self.size = max(6, size)
        self.bold = bold
        self.fonts = chain(self.size, bold)
        ascent, descent = self.fonts[0].getmetrics()
        self.ascent = int(ascent)
        self.descent = int(descent)

    @property
    def height(self) -> int:
        return self.ascent + self.descent

    def runs(self, text: str) -> list[tuple[ImageFont.FreeTypeFont, str]]:
        found: list[tuple[int, str]] = []
        for char in clean(text):
            index = 0 if char == " " else font_index(char, self.size, self.bold)
            if index < 0:
                index, char = 0, MISSING
            if found and found[-1][0] == index:
                found[-1] = (index, found[-1][1] + char)
            else:
                found.append((index, char))
        return [(self.fonts[index], part) for index, part in found]

    def width(self, text: str) -> float:
        return sum(float(font.getlength(part)) for font, part in self.runs(text))

    def draw(self, pen: ImageDraw.ImageDraw, x: float, top: float, text: str, color: Color, *, anchor: str = "left", alpha: int = 255) -> float:
        total = self.width(text)
        cursor = x - total if anchor == "right" else x - total / 2 if anchor == "center" else x
        baseline = top + self.ascent
        fill = (color[0], color[1], color[2], alpha)
        for font, part in self.runs(text):
            pen.text((cursor, baseline), part, font=font, fill=fill, anchor="ls")
            cursor += float(font.getlength(part))
        return total


def ellipsized(text: str, face: Face, max_width: float) -> str:
    cleaned = clean(text).strip()
    if face.width(cleaned) <= max_width:
        return cleaned
    low, high = 0, len(cleaned)
    while low < high:
        middle = (low + high + 1) // 2
        if face.width(cleaned[:middle].rstrip() + ELLIPSIS) <= max_width:
            low = middle
        else:
            high = middle - 1
    return cleaned[:low].rstrip() + ELLIPSIS


def fit(text: str, max_width: float, size: int, min_size: int, bold: bool = False) -> tuple[Face, str]:
    cleaned = clean(text).strip()
    current = size
    while current > min_size:
        face = Face(current, bold)
        if face.width(cleaned) <= max_width:
            return face, cleaned
        current -= SIZE_STEP
    face = Face(min_size, bold)
    return face, ellipsized(cleaned, face, max_width)


def wrap(text: str, face: Face, max_width: float, max_lines: int) -> list[str]:
    words = clean(text).split()
    lines: list[str] = []
    current = ""
    for position, word in enumerate(words):
        candidate = word if not current else f"{current} {word}"
        if face.width(candidate) <= max_width:
            current = candidate
            continue
        if len(lines) == max_lines - 1:
            rest = " ".join(([current] if current else []) + words[position:])
            lines.append(ellipsized(rest, face, max_width))
            return lines
        if current:
            lines.append(current)
            current = word
        if face.width(current) > max_width:
            if len(lines) == max_lines - 1:
                lines.append(ellipsized(" ".join(words[position:]), face, max_width))
                return lines
            current = ellipsized(current, face, max_width)
    if current:
        lines.append(current)
    return lines
