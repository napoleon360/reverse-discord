from __future__ import annotations

from collections.abc import Callable, Sequence
from dataclasses import dataclass

from . import font
from .backend import Backend, encode
from .canvas import Canvas, Color, Gradient, mix

CHART_WIDTH = 900
CHART_HEIGHT = 440
AVERAGE_WINDOW = 8
GRID_LINES = 5
BACKGROUND_TOP: Color = (20, 22, 36)
BACKGROUND_BOTTOM: Color = (34, 26, 52)
TEXT: Color = (245, 246, 250)
MUTED: Color = (170, 176, 198)
GRID: Color = (70, 74, 102)
RISING: Color = (46, 204, 113)
FALLING: Color = (240, 82, 82)
AVERAGE: Color = (247, 196, 72)
PLOT_LEFT = 150
PLOT_RIGHT = CHART_WIDTH - 36
PLOT_TOP = 140
PLOT_BOTTOM = CHART_HEIGHT - 70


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


def moving_average(points: Sequence[int], window: int = AVERAGE_WINDOW) -> list[float]:
    averaged: list[float] = []
    total = 0
    for index, value in enumerate(points):
        total += value
        if index >= window:
            total -= points[index - window]
        averaged.append(total / min(index + 1, window))
    return averaged


def _height_at(curve: Sequence[tuple[float, float]], x: float) -> float:
    if len(curve) == 1:
        return curve[0][1]
    for index in range(1, len(curve)):
        left_x, left_y = curve[index - 1]
        right_x, right_y = curve[index]
        if x <= right_x or index == len(curve) - 1:
            ratio = 0.0 if right_x == left_x else max(0.0, min(1.0, (x - left_x) / (right_x - left_x)))
            return left_y + (right_y - left_y) * ratio
    return curve[-1][1]


def _plain(text: str) -> str:
    return text.replace(chr(0x202F), " ").replace(chr(0xA0), " ")


def draw_chart(data: ChartData) -> Canvas:
    canvas = Canvas(CHART_WIDTH, CHART_HEIGHT, BACKGROUND_TOP)
    canvas.rect(0, 0, CHART_WIDTH, CHART_HEIGHT, Gradient(BACKGROUND_TOP, BACKGROUND_BOTTOM, (0, 0, CHART_WIDTH, CHART_HEIGHT), "diagonal"))
    trend = RISING if data.rising else FALLING
    canvas.rounded_rect(16, 16, CHART_WIDTH - 32, CHART_HEIGHT - 32, 22, (255, 255, 255), alpha=14)
    canvas.text(40, 32, _plain(data.title), TEXT, scale=4, bold=True, max_width=420)
    canvas.text(40, 80, _plain(data.subtitle), MUTED, scale=2, max_width=420)
    canvas.text(CHART_WIDTH - 40, 32, _plain(data.price_label), TEXT, scale=4, bold=True, anchor="right", max_width=380)
    canvas.text(CHART_WIDTH - 40, 80, _plain(data.change_label), trend, scale=2, bold=True, anchor="right", max_width=380)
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

    line_height = font.line_height(2)
    for step in range(GRID_LINES):
        value = bottom_value + extent * step // (GRID_LINES - 1)
        y = y_of(value)
        canvas.line(PLOT_LEFT, y, PLOT_RIGHT, y, 1, GRID, alpha=160)
        canvas.text(PLOT_LEFT - 12, int(y) - line_height // 2, _plain(data.axis(value)), MUTED, scale=2, anchor="right", max_width=PLOT_LEFT - 24)
    curve = [(x_of(index), y_of(value)) for index, value in enumerate(points)]
    for column in range(PLOT_LEFT, PLOT_RIGHT + 1):
        top = int(_height_at(curve, column))
        canvas.rect(column, top, 1, max(0, PLOT_BOTTOM - top), trend, alpha=40)
    if len(points) >= AVERAGE_WINDOW:
        average = moving_average(points)
        canvas.stroke([(x_of(index), y_of(value)) for index, value in enumerate(average)], 2, AVERAGE, alpha=210)
    canvas.stroke(curve, 3.5, trend)
    high_index = points.index(high)
    low_index = points.index(low)
    for index, color in ((high_index, mix(trend, TEXT, 0.4)), (low_index, mix(trend, (0, 0, 0), 0.1))):
        x, y = curve[index]
        canvas.circle(x, y, 7, TEXT)
        canvas.circle(x, y, 4, color)
    footer = CHART_HEIGHT - 52
    canvas.text(40, footer, _plain(data.max_label), TEXT, scale=2, max_width=270)
    canvas.text(CHART_WIDTH // 2, footer, _plain(data.min_label), TEXT, scale=2, anchor="center", max_width=270)
    canvas.rect(CHART_WIDTH - 300, footer + line_height // 2 - 2, 22, 4, AVERAGE)
    canvas.text(CHART_WIDTH - 40, footer, _plain(data.average_label), AVERAGE, scale=2, anchor="right", max_width=250)
    return canvas


def render_chart(data: ChartData, backend: Backend = "auto") -> bytes:
    return encode(draw_chart(data), backend)
