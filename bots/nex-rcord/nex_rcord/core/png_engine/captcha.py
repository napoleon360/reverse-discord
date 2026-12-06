from __future__ import annotations

import random

from PIL import Image, ImageDraw

from .backend import SCALE, Stage, to_png
from .colors import Color, mix
from .fonts import Face

CAPTCHA_WIDTH = 420
CAPTCHA_HEIGHT = 140
GLYPH_SIZE = 62
CURVE_STEPS = 24
SPECKLES_BACK = 520
SPECKLES_FRONT = 220
INKS: tuple[Color, ...] = ((32, 46, 120), (120, 28, 64), (22, 96, 70), (96, 52, 12), (70, 30, 120))
PAPER_TOP: Color = (236, 233, 222)
PAPER_BOTTOM: Color = (214, 224, 236)


def bezier(points: list[tuple[float, float]], steps: int = CURVE_STEPS) -> list[tuple[float, float]]:
    traced: list[tuple[float, float]] = []
    for step in range(steps + 1):
        amount = step / steps
        level: list[tuple[float, float]] = list(points)
        while len(level) > 1:
            level = [(first[0] + (second[0] - first[0]) * amount, first[1] + (second[1] - first[1]) * amount) for first, second in zip(level, level[1:])]
        traced.append(level[0])
    return traced


def glyph_tile(char: str, angle: float, color: Color) -> Image.Image:
    face = Face(GLYPH_SIZE * SCALE, True)
    side = round(face.height * 1.5)
    tile = Image.new("RGBA", (side, side), (0, 0, 0, 0))
    face.draw(ImageDraw.Draw(tile), side / 2, (side - face.height) / 2, char, color, anchor="center")
    return tile.rotate(angle, resample=Image.Resampling.BICUBIC, expand=True)


def speckle(stage: Stage, count: int, colors: list[Color], rng: random.Random, alpha: int) -> None:
    for _ in range(count):
        stage.circle(rng.uniform(0, CAPTCHA_WIDTH), rng.uniform(0, CAPTCHA_HEIGHT), rng.uniform(0.6, 1.4), rng.choice(colors), alpha)


def draw_captcha(code: str, rng: random.Random) -> Image.Image:
    stage = Stage(CAPTCHA_WIDTH, CAPTCHA_HEIGHT, PAPER_TOP, PAPER_BOTTOM)
    speckle(stage, SPECKLES_BACK, [mix(ink, PAPER_TOP, 0.55) for ink in INKS], rng, 255)
    for _ in range(3):
        points = [(rng.uniform(-20, 40), rng.uniform(10, CAPTCHA_HEIGHT - 10)), (rng.uniform(100, 200), rng.uniform(0, CAPTCHA_HEIGHT)), (rng.uniform(220, 320), rng.uniform(0, CAPTCHA_HEIGHT)), (rng.uniform(380, 440), rng.uniform(10, CAPTCHA_HEIGHT - 10))]
        stage.line(bezier(points), rng.uniform(1.5, 3.0), mix(rng.choice(INKS), PAPER_TOP, 0.35), 170)
    step = (CAPTCHA_WIDTH - 60) / max(1, len(code))
    for index, char in enumerate(code):
        cx = 30 + step * (index + 0.5) + rng.uniform(-6, 6)
        cy = CAPTCHA_HEIGHT / 2 + rng.uniform(-14, 14)
        stage.stamp(glyph_tile(char, rng.uniform(-28, 28), rng.choice(INKS)), cx, cy)
    for _ in range(2):
        points = [(rng.uniform(0, 30), rng.uniform(30, CAPTCHA_HEIGHT - 30)), (rng.uniform(120, 300), rng.uniform(0, CAPTCHA_HEIGHT)), (rng.uniform(400, 420), rng.uniform(30, CAPTCHA_HEIGHT - 30))]
        stage.line(bezier(points), rng.uniform(1.0, 2.0), rng.choice(INKS), 150)
    speckle(stage, SPECKLES_FRONT, list(INKS), rng, 200)
    return stage.finish()


def render_captcha(code: str, rng: random.Random) -> bytes:
    return to_png(draw_captcha(code, rng))
