from __future__ import annotations

import unicodedata
from dataclasses import dataclass
from functools import lru_cache

GRID_TOP = -3
GRID_ROWS = 12
SPACING = 1
SUPERSAMPLE = 4

_GLYPHS: dict[str, str] = {
    " ": "... ... ... ... ... ... ...",
    "A": ".###. #...# #...# ##### #...# #...# #...#",
    "B": "####. #...# #...# ####. #...# #...# ####.",
    "C": ".###. #...# #.... #.... #.... #...# .###.",
    "D": "####. #...# #...# #...# #...# #...# ####.",
    "E": "##### #.... #.... ####. #.... #.... #####",
    "F": "##### #.... #.... ####. #.... #.... #....",
    "G": ".###. #...# #.... #.### #...# #...# .####",
    "H": "#...# #...# #...# ##### #...# #...# #...#",
    "I": "### .#. .#. .#. .#. .#. ###",
    "J": "..### ...#. ...#. ...#. #..#. #..#. .##..",
    "K": "#...# #..#. #.#.. ##... #.#.. #..#. #...#",
    "L": "#.... #.... #.... #.... #.... #.... #####",
    "M": "#...# ##.## #.#.# #.#.# #...# #...# #...#",
    "N": "#...# #...# ##..# #.#.# #..## #...# #...#",
    "O": ".###. #...# #...# #...# #...# #...# .###.",
    "P": "####. #...# #...# ####. #.... #.... #....",
    "Q": ".###. #...# #...# #...# #.#.# #..#. .##.#",
    "R": "####. #...# #...# ####. #.#.. #..#. #...#",
    "S": ".#### #.... #.... .###. ....# ....# ####.",
    "T": "##### ..#.. ..#.. ..#.. ..#.. ..#.. ..#..",
    "U": "#...# #...# #...# #...# #...# #...# .###.",
    "V": "#...# #...# #...# #...# #...# .#.#. ..#..",
    "W": "#...# #...# #...# #.#.# #.#.# #.#.# .#.#.",
    "X": "#...# #...# .#.#. ..#.. .#.#. #...# #...#",
    "Y": "#...# #...# .#.#. ..#.. ..#.. ..#.. ..#..",
    "Z": "##### ....# ...#. ..#.. .#... #.... #####",
    "a": "..... ..... .###. ....# .#### #...# .####",
    "b": "#.... #.... ####. #...# #...# #...# ####.",
    "c": "..... ..... .#### #.... #.... #.... .####",
    "d": "....# ....# .#### #...# #...# #...# .####",
    "e": "..... ..... .###. #...# ##### #.... .####",
    "f": "..##. .#..# .#... ###.. .#... .#... .#...",
    "g": "..... ..... .#### #...# #...# #...# .#### ....# .###.",
    "h": "#.... #.... ####. #...# #...# #...# #...#",
    "i": ".#. ... ##. .#. .#. .#. ###",
    "j": "..# ... .## ..# ..# ..# ..# #.# .#.",
    "k": "#.... #.... #..#. #.#.. ##... #.#.. #..#.",
    "l": "##. .#. .#. .#. .#. .#. ###",
    "m": "..... ..... ##.#. #.#.# #.#.# #.#.# #.#.#",
    "n": "..... ..... ####. #...# #...# #...# #...#",
    "o": "..... ..... .###. #...# #...# #...# .###.",
    "p": "..... ..... ####. #...# #...# #...# ####. #.... #....",
    "q": "..... ..... .#### #...# #...# #...# .#### ....# ....#",
    "r": "..... ..... #.##. ##..# #.... #.... #....",
    "s": "..... ..... .#### #.... .###. ....# ####.",
    "t": ".#... .#... ####. .#... .#... .#..# ..##.",
    "u": "..... ..... #...# #...# #...# #..## .##.#",
    "v": "..... ..... #...# #...# #...# .#.#. ..#..",
    "w": "..... ..... #...# #...# #.#.# #.#.# .#.#.",
    "x": "..... ..... #...# .#.#. ..#.. .#.#. #...#",
    "y": "..... ..... #...# #...# #...# #...# .#### ....# .###.",
    "z": "..... ..... ##### ...#. ..#.. .#... #####",
    "ı": "... ... ##. .#. .#. .#. ###",
    "ȷ": "... ... .## ..# ..# ..# ..# #.# .#.",
    "0": ".###. #...# #..## #.#.# ##..# #...# .###.",
    "1": "..#.. .##.. ..#.. ..#.. ..#.. ..#.. .###.",
    "2": ".###. #...# ....# ...#. ..#.. .#... #####",
    "3": "####. ....# ....# .###. ....# ....# ####.",
    "4": "...#. ..##. .#.#. #..#. ##### ...#. ...#.",
    "5": "##### #.... ####. ....# ....# #...# .###.",
    "6": "..##. .#... #.... ####. #...# #...# .###.",
    "7": "##### ....# ...#. ..#.. .#... .#... .#...",
    "8": ".###. #...# #...# .###. #...# #...# .###.",
    "9": ".###. #...# #...# .#### ....# ...#. .##..",
    "!": "# # # # # . #",
    '"': "#.# #.# ... ... ... ... ...",
    "#": ".#.#. .#.#. ##### .#.#. ##### .#.#. .#.#.",
    "$": "..#.. .#### #.#.. .###. ..#.# ####. ..#..",
    "%": "##... ##..# ...#. ..#.. .#... #..## ...##",
    "&": ".##.. #..#. #.#.. .#... #.#.# #..#. .##.#",
    "'": "# # . . . . .",
    "(": "..# .#. #.. #.. #.. .#. ..#",
    ")": "#.. .#. ..# ..# ..# .#. #..",
    "*": "..... ..#.. #.#.# .###. #.#.# ..#.. .....",
    "+": "..... ..#.. ..#.. ##### ..#.. ..#.. .....",
    ",": ".. .. .. .. .. .# .# #.",
    "-": ".... .... .... #### .... .... ....",
    ".": "# # # # # # #",
    "/": "....# ....# ...#. ..#.. .#... #.... #....",
    ":": ". . # . . # .",
    ";": ".. .. .# .. .. .# .# #.",
    "<": "...# ..#. .#.. #... .#.. ..#. ...#",
    "=": "..... ..... ##### ..... ##### ..... .....",
    ">": "#... .#.. ..#. ...# ..#. .#.. #...",
    "?": ".###. #...# ....# ...#. ..#.. ..... ..#..",
    "@": ".###. #...# #.### #.#.# #.### #.... .####",
    "[": "### #.. #.. #.. #.. #.. ###",
    "\\": "#.... #.... .#... ..#.. ...#. ....# ....#",
    "]": "### ..# ..# ..# ..# ..# ###",
    "^": "..#.. .#.#. #...# ..... ..... ..... .....",
    "_": "..... ..... ..... ..... ..... ..... #####",
    "`": "#.. .#. ... ... ... ... ...",
    "{": "..# .#. .#. #.. .#. .#. ..#",
    "|": "# # # # # # #",
    "}": "#.. .#. .#. ..# .#. .#. #..",
    "~": "..... ..... .#... #.#.# ...#. ..... .....",
    "«": "..... ..#.# .#.#. #.#.. .#.#. ..#.# .....",
    "»": "..... #.#.. .#.#. ..#.# .#.#. #.#.. .....",
    "’": ".# .# #. .. .. .. ..",
    "‘": ".# #. ## .. .. .. ..",
    "“": ".#.# #.#. ##.# .... .... .... ....",
    "”": "#.## .#.# #.#. .... .... .... ....",
    "…": "..... ..... ..... ..... ..... ..... #.#.#",
    "–": "..... ..... ..... ##### ..... ..... .....",
    "—": "....... ....... ....... ####### ....... ....... .......",
    "·": ". . . # . . .",
    "°": ".#. #.# .#. ... ... ... ...",
    "€": "..### .#... ####. .#... ####. .#... ..###",
    "œ": "..... ..... .#.#. #.#.# #.### #.#.. .#.##",
    "Œ": ".#### #.#.. #.#.. #.### #.#.. #.#.. .####",
    "æ": "..... ..... ##.#. ..#.# .#### #.#.. .#.##",
    "Æ": ".#### #.#.. #.#.. ##### #.#.. #.#.. #.###",
    "ß": ".##.. #..#. #..#. #.##. #...# #...# #.##.",
    "×": "..... #...# .#.#. ..#.. .#.#. #...# .....",
    "÷": "..... ..#.. ..... ##### ..... ..#.. .....",
    "�": "##### #...# #...# #...# #...# #...# #####",
}

_ACCENTS: dict[str, tuple[str, ...]] = {
    chr(0x0300): ("#..", ".#."),
    chr(0x0301): ("..#", ".#."),
    chr(0x0302): (".#.", "#.#"),
    chr(0x0303): (".#.#", "#.#."),
    chr(0x0308): ("#.#",),
}
_CEDILLA = (".#.", "##.")
_COMBINING_CEDILLA = chr(0x0327)
_DOTLESS = {"i": "ı", "j": "ȷ"}
FALLBACK = chr(0xFFFD)
_SPACES = frozenset({chr(0x00A0), chr(0x2009), chr(0x202F), chr(0x2007)})


@dataclass(frozen=True)
class GlyphMask:
    width: int
    height: int
    advance: int
    runs: tuple[tuple[int, int, int, int], ...]


def _rows(pattern: str) -> list[str]:
    return pattern.split(" ")


def _empty(width: int) -> list[list[int]]:
    return [[0] * width for _ in range(GRID_ROWS)]


def _place(grid: list[list[int]], rows: list[str] | tuple[str, ...], top: int, left: int) -> None:
    for offset, row in enumerate(rows):
        target = top + offset - GRID_TOP
        if not 0 <= target < GRID_ROWS:
            continue
        for column, cell in enumerate(row):
            if cell == "#" and 0 <= left + column < len(grid[target]):
                grid[target][left + column] = 1


def _decompose(char: str) -> tuple[str, list[str]]:
    if char in _GLYPHS:
        return char, []
    if char in _SPACES:
        return " ", []
    parts = unicodedata.normalize("NFD", char)
    base = parts[0]
    marks = [mark for mark in parts[1:] if mark in _ACCENTS or mark == _COMBINING_CEDILLA]
    if base not in _GLYPHS or len(marks) != len(parts) - 1 or not marks:
        return FALLBACK, []
    return base, marks


def supported(char: str) -> bool:
    return _decompose(char)[0] != FALLBACK or char == FALLBACK


def bitmap(char: str, bold: bool = False) -> list[list[int]]:
    base, marks = _decompose(char)
    if marks and base in _DOTLESS and any(mark in _ACCENTS for mark in marks):
        base = _DOTLESS[base]
    rows = _rows(_GLYPHS[base])
    width = max(len(row) for row in rows) + (1 if bold else 0)
    grid = _empty(width)
    _place(grid, rows, 0, 0)
    if bold:
        grid = [[cell | (row[index - 1] if index > 0 else 0) for index, cell in enumerate(row)] for row in grid]
    upper = base.isupper()
    for mark in marks:
        if mark == _COMBINING_CEDILLA:
            _place(grid, _CEDILLA, 7, max(0, (width - len(_CEDILLA[0])) // 2))
            continue
        accent = _ACCENTS[mark]
        bottom = -2 if upper else 0
        _place(grid, accent, bottom - len(accent) + 1, max(0, (width - len(accent[0])) // 2))
    return grid


def _scale2x(grid: list[list[int]]) -> list[list[int]]:
    height = len(grid)
    width = len(grid[0]) if grid else 0
    out = [[0] * (width * 2) for _ in range(height * 2)]
    for y in range(height):
        row = grid[y]
        above = grid[y - 1] if y > 0 else None
        below = grid[y + 1] if y + 1 < height else None
        top = out[2 * y]
        bottom = out[2 * y + 1]
        for x in range(width):
            pixel = row[x]
            a = above[x] if above is not None else 0
            b = row[x + 1] if x + 1 < width else 0
            c = row[x - 1] if x > 0 else 0
            d = below[x] if below is not None else 0
            top[2 * x] = a if c == a and c != d and a != b else pixel
            top[2 * x + 1] = b if a == b and a != c and b != d else pixel
            bottom[2 * x] = c if d == c and d != b and c != a else pixel
            bottom[2 * x + 1] = d if b == d and b != a and d != c else pixel
    return out


@lru_cache(maxsize=4096)
def glyph(char: str, scale: int, bold: bool = False) -> GlyphMask:
    if not 1 <= scale <= 16:
        raise ValueError("text scale goes from 1 to 16")
    grid = bitmap(char, bold)
    width = len(grid[0])
    smooth = _scale2x(_scale2x(grid))
    out_width = width * scale
    out_height = GRID_ROWS * scale
    columns = [[(SUPERSAMPLE * column + step) // scale for step in range(SUPERSAMPLE)] for column in range(out_width)]
    lines = [[(SUPERSAMPLE * line + step) // scale for step in range(SUPERSAMPLE)] for line in range(out_height)]
    full = SUPERSAMPLE * SUPERSAMPLE
    runs: list[tuple[int, int, int, int]] = []
    for oy, sources in enumerate(lines):
        source_rows = [smooth[index] for index in sources]
        start = -1
        current = 0
        for ox, picks in enumerate(columns):
            covered = 0
            for source in source_rows:
                for pick in picks:
                    covered += source[pick]
            alpha = (covered * 255 + full // 2) // full
            if alpha != current:
                if current:
                    runs.append((oy, start, ox - start, current))
                start = ox
                current = alpha
        if current:
            runs.append((oy, start, out_width - start, current))
    return GlyphMask(out_width, out_height, (width + SPACING) * scale, tuple(runs))


def measure(text: str, scale: int, bold: bool = False) -> int:
    if not text:
        return 0
    total = sum(glyph(char, scale, bold).advance for char in text)
    return total - SPACING * scale


def line_height(scale: int) -> int:
    return GRID_ROWS * scale


def fit(text: str, scale: int, max_width: int, bold: bool = False) -> str:
    if measure(text, scale, bold) <= max_width:
        return text
    ellipsis = "…"
    kept = text
    while kept and measure(kept.rstrip() + ellipsis, scale, bold) > max_width:
        kept = kept[:-1]
    return kept.rstrip() + ellipsis if kept else ""
