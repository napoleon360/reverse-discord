from __future__ import annotations

from collections.abc import Callable, Sequence
from dataclasses import dataclass

from PIL import Image

from .backend import Stage, to_png
from .colors import Color, mix

CHART_WIDTH = 900
CHART_HEIGHT = 440
AVERAGE_WINDOW = 8
GRID_LINES = 5
TIME_LABELS_MAX = 6
BACKGROUND_TOP: Color = (20, 22, 36)
BACKGROUND_BOTTOM: Color = (34, 26, 52)
TEXT: Color = (245, 246, 250)
MUTED: Color = (178, 184, 206)
GRID: Color = (70, 74, 102)
RISING: Color = (46, 204, 113)
FALLING: Color = (240, 82, 82)
AVERAGE: Color = (247, 196, 72)
WHITE: Color = (255, 255, 255)
BLACK: Color = (0, 0, 0)
PLOT_LEFT = 150
PLOT_RIGHT = CHART_WIDTH - 40
PLOT_TOP = 132
PLOT_BOTTOM = CHART_HEIGHT - 96
HEADER_SIDE = 400


@dataclass(frozen=True)
class ChartData:
    title: str
    subtitle: str
    points: tuple[int, ...]
    price_label: str
    change_label: str
    rising: bool
    min_label: str
    max_label: str
    average_label: str
    axis: Callable[[int], str]
    times: tuple[str, ...] = ()


def moving_average(points: Sequence[int], window: int = AVERAGE_WINDOW) -> list[float]:
    averaged: list[float] = []
    total = 0
    for index, value in enumerate(points):
        total += value
        if index >= window:
            total -= points[index - window]
        averaged.append(total / min(index + 1, window))
    return averaged


def draw_chart(data: ChartData) -> Image.Image:
    stage = Stage(CHART_WIDTH, CHART_HEIGHT, BACKGROUND_TOP, BACKGROUND_BOTTOM)
    trend = RISING if data.rising else FALLING
    stage.rect(16, 16, CHART_WIDTH - 32, CHART_HEIGHT - 32, WHITE, 14, 22)
    title_face, title = stage.fit(data.title, HEADER_SIDE, 38, 22, True)
    stage.write(title_face, 40, 74 - stage.line_height(title_face), title, TEXT)
    small = stage.face(19)
    stage.write(small, 40, 82, stage.clipped(data.subtitle, small, HEADER_SIDE), MUTED)
    price_face, price = stage.fit(data.price_label, HEADER_SIDE - 20, 38, 22, True)
    stage.write(price_face, CHART_WIDTH - 40, 74 - stage.line_height(price_face), price, TEXT, anchor="right")
    strong = stage.face(19, True)
    stage.write(strong, CHART_WIDTH - 40, 82, stage.clipped(data.change_label, strong, HEADER_SIDE - 20), trend, anchor="right")
    points = data.points if data.points else (0,)
    low, high = min(points), max(points)
    span = max(1, high - low)
    bottom_value = low - span // 10
    top_value = high + span // 10
    extent = max(1, top_value - bottom_value)
    height = PLOT_BOTTOM - PLOT_TOP

    def y_of(value: float) -> float:
        return PLOT_BOTTOM - (value - bottom_value) * height / extent

    def x_of(index: int) -> float:
        return PLOT_LEFT + index * (PLOT_RIGHT - PLOT_LEFT) / max(1, len(points) - 1)

    axis_face = stage.face(16)
    half = stage.line_height(axis_face) / 2
    for step in range(GRID_LINES):
        value = bottom_value + extent * step // (GRID_LINES - 1)
        y = y_of(value)
        stage.line([(PLOT_LEFT, y), (PLOT_RIGHT, y)], 1, GRID, 170)
        stage.write(axis_face, PLOT_LEFT - 12, y - half, stage.clipped(data.axis(value), axis_face, PLOT_LEFT - 30), MUTED, anchor="right")
    times = data.times[:TIME_LABELS_MAX]
    for position, label in enumerate(times):
        ratio = 0.5 if len(times) == 1 else position / (len(times) - 1)
        x = PLOT_LEFT + ratio * (PLOT_RIGHT - PLOT_LEFT)
        stage.line([(x, PLOT_BOTTOM), (x, PLOT_BOTTOM + 6)], 1, GRID, 220)
        anchor = "left" if position == 0 and len(times) > 1 else "right" if position == len(times) - 1 and len(times) > 1 else "center"
        stage.write(axis_face, x, PLOT_BOTTOM + 10, stage.clipped(label, axis_face, 150), MUTED, anchor=anchor)
    curve: list[tuple[float, float]] = [(x_of(index), y_of(value)) for index, value in enumerate(points)]
    if len(curve) == 1:
        curve = [(float(PLOT_LEFT), curve[0][1]), (float(PLOT_RIGHT), curve[0][1])]
    stage.polygon([(curve[0][0], PLOT_BOTTOM), *curve, (curve[-1][0], PLOT_BOTTOM)], trend, 44)
    if len(points) >= AVERAGE_WINDOW:
        average = moving_average(points)
        stage.line([(x_of(index), y_of(value)) for index, value in enumerate(average)], 2, AVERAGE, 215)
    stage.line(curve, 3.5, trend)
    marks = ((points.index(high), mix(trend, TEXT, 0.4)), (points.index(low), mix(trend, BLACK, 0.1))) if len(points) > 1 else ()
    for index, color in marks:
        x, y = x_of(index), y_of(points[index])
        stage.circle(x, y, 7, TEXT)
        stage.circle(x, y, 4, color)
    footer = CHART_HEIGHT - 52
    foot = stage.face(18)
    stage.write(foot, 40, footer, stage.clipped(data.max_label, foot, 270), TEXT)
    stage.write(foot, CHART_WIDTH // 2, footer, stage.clipped(data.min_label, foot, 270), TEXT, anchor="center")
    legend = stage.clipped(data.average_label, foot, 230)
    width = stage.write(foot, CHART_WIDTH - 40, footer, legend, AVERAGE, anchor="right")
    stage.rect(CHART_WIDTH - 40 - width - 32, footer + stage.line_height(foot) / 2 - 2, 22, 4, AVERAGE, 255, 2)
    return stage.finish()


def render_chart(data: ChartData) -> bytes:
    return to_png(draw_chart(data))
