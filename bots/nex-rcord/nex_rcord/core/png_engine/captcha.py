from __future__ import annotations

import math
import random

from . import font
from .backend import Backend, encode
from .canvas import Canvas, Color, Gradient, mix

CAPTCHA_WIDTH = 420
CAPTCHA_HEIGHT = 140
GLYPH_SCALE = 6
INKS: tuple[Color, ...] = ((32, 46, 120), (120, 28, 64), (22, 96, 70), (96, 52, 12), (70, 30, 120))
PAPER_TOP: Color = (236, 233, 222)
PAPER_BOTTOM: Color = (214, 224, 236)


def _mask(char: str) -> tuple[int, int, list[list[int]]]:
    glyph = font.glyph(char, GLYPH_SCALE, True)
    grid = [[0] * glyph.width for _ in range(glyph.height)]
    for row, column, length, level in glyph.runs:
        line = grid[row]
        for offset in range(length):
            line[column + offset] = level
    return glyph.width, glyph.height, grid


def draw_rotated(canvas: Canvas, char: str, cx: float, cy: float, angle: float, color: Color) -> None:
    width, height, grid = _mask(char)
    cos = math.cos(angle)
    sin = math.sin(angle)
    half_w = width / 2
    half_h = height / 2
    reach = math.ceil(math.hypot(half_w, half_h)) + 1
    for ty in range(int(cy) - reach, int(cy) + reach + 1):
        if not 0 <= ty < canvas.height:
            continue
        dy = ty + 0.5 - cy
        for tx in range(int(cx) - reach, int(cx) + reach + 1):
            if not 0 <= tx < canvas.width:
                continue
            dx = tx + 0.5 - cx
            sx = cos * dx + sin * dy + half_w
            sy = -sin * dx + cos * dy + half_h
            column = int(sx)
            line = int(sy)
            if 0 <= column < width and 0 <= line < height:
                level = grid[line][column]
                if level:
                    canvas.blend_pixel(tx, ty, color, level)


def draw_captcha(code: str, rng: random.Random) -> Canvas:
    canvas = Canvas(CAPTCHA_WIDTH, CAPTCHA_HEIGHT, PAPER_TOP)
    canvas.rect(0, 0, CAPTCHA_WIDTH, CAPTCHA_HEIGHT, Gradient(PAPER_TOP, PAPER_BOTTOM, (0, 0, CAPTCHA_WIDTH, CAPTCHA_HEIGHT), "diagonal"))
    canvas.noise(0, 0, CAPTCHA_WIDTH, CAPTCHA_HEIGHT, 0.06, [mix(ink, PAPER_TOP, 0.55) for ink in INKS], rng)
    for _ in range(3):
        points = [(rng.uniform(-20, 40), rng.uniform(10, CAPTCHA_HEIGHT - 10)), (rng.uniform(100, 200), rng.uniform(0, CAPTCHA_HEIGHT)), (rng.uniform(220, 320), rng.uniform(0, CAPTCHA_HEIGHT)), (rng.uniform(380, 440), rng.uniform(10, CAPTCHA_HEIGHT - 10))]
        canvas.curve(points, rng.uniform(1.5, 3.0), mix(rng.choice(INKS), PAPER_TOP, 0.35), alpha=170)
    step = (CAPTCHA_WIDTH - 60) / max(1, len(code))
    for index, char in enumerate(code):
        cx = 30 + step * (index + 0.5) + rng.uniform(-6, 6)
        cy = CAPTCHA_HEIGHT / 2 + rng.uniform(-14, 14)
        angle = math.radians(rng.uniform(-28, 28))
        draw_rotated(canvas, char, cx, cy, angle, rng.choice(INKS))
    for _ in range(2):
        points = [(rng.uniform(0, 30), rng.uniform(30, CAPTCHA_HEIGHT - 30)), (rng.uniform(120, 300), rng.uniform(0, CAPTCHA_HEIGHT)), (rng.uniform(400, 420), rng.uniform(30, CAPTCHA_HEIGHT - 30))]
        canvas.curve(points, rng.uniform(1.0, 2.0), rng.choice(INKS), alpha=150)
    canvas.noise(0, 0, CAPTCHA_WIDTH, CAPTCHA_HEIGHT, 0.025, INKS, rng, alpha=200)
    return canvas


def render_captcha(code: str, rng: random.Random, backend: Backend = "auto") -> bytes:
    return encode(draw_captcha(code, rng), backend)
