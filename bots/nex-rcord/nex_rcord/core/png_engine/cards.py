from __future__ import annotations

from dataclasses import dataclass

from PIL import Image

from .backend import Stage, to_pillow, to_png
from .codec import RgbaImage
from .colors import Color, mix
from .fonts import Face

CARD_WIDTH = 900
CARD_HEIGHT = 280
BACKGROUND_TOP: Color = (24, 25, 43)
BACKGROUND_BOTTOM: Color = (52, 31, 72)
TEXT: Color = (245, 246, 250)
MUTED: Color = (188, 192, 212)
TRACK: Color = (58, 60, 86)
DEFAULT_ACCENT: Color = (88, 101, 242)
WHITE: Color = (255, 255, 255)
BLACK: Color = (0, 0, 0)
VEIL_ALPHA = 150
TEXT_LEFT = 262
TEXT_RIGHT = 50
TITLE_SIZE = 42
TITLE_MIN = 24
TITLE_BOTTOM = 84
INITIALS_SIZE = 72
INITIALS_MIN = 36
LABEL_SIZE = 17
SUBTITLE_SIZE = 22
LINE_SIZE = 21
LINE_GAP = 7
LINES_WITH_BAR = 2
LINES_WITHOUT_BAR = 4
BAR_TOP = 214
BAR_HEIGHT = 24


@dataclass(frozen=True)
class CardData:
    title: str
    subtitle: str = ""
    lines: tuple[str, ...] = ()
    initials: str = ""
    avatar: RgbaImage | None = None
    progress: float | None = None
    progress_label: str = ""
    accent: Color = DEFAULT_ACCENT
    background: RgbaImage | None = None
    tint: Color | None = None


def initials_of(name: str) -> str:
    words = [word for word in name.replace("_", " ").replace("-", " ").split() if word[:1].isalnum()]
    if not words:
        return "?"
    if len(words) == 1:
        return words[0][:2].upper()
    return (words[0][0] + words[1][0]).upper()


def body_lines(data: CardData, stage: Stage, face: Face, usable: float) -> list[str]:
    budget = LINES_WITH_BAR if data.progress is not None else LINES_WITHOUT_BAR
    entries = [entry for entry in data.lines if entry.strip()]
    shown: list[str] = []
    for position, entry in enumerate(entries):
        left = budget - len(shown)
        if left <= 0:
            break
        reserved = len(entries) - position - 1
        shown.extend(stage.wrapped(entry, face, usable, max(1, left - reserved)))
    return shown[:budget]


def draw_card(data: CardData) -> Image.Image:
    top, bottom = (BACKGROUND_TOP, BACKGROUND_BOTTOM) if data.tint is None else (mix(data.tint, BLACK, 0.55), mix(data.tint, BLACK, 0.8))
    stage = Stage(CARD_WIDTH, CARD_HEIGHT, top, bottom)
    if data.background is not None:
        stage.cover(data.background, BACKGROUND_TOP, VEIL_ALPHA)
    stage.circle(CARD_WIDTH - 60, -10, 140, data.accent, 40)
    stage.circle(CARD_WIDTH - 150, CARD_HEIGHT + 40, 110, data.accent, 28)
    stage.rect(20, 20, CARD_WIDTH - 40, CARD_HEIGHT - 40, WHITE, 18, 26)
    center_x = 140
    center_y = CARD_HEIGHT // 2
    radius = 86
    stage.circle(center_x, center_y, radius + 6, data.accent)
    if data.avatar is not None:
        stage.portrait(data.avatar, center_x, center_y, radius, BACKGROUND_TOP)
    else:
        stage.circle(center_x, center_y, radius, mix(data.accent, BLACK, 0.25))
        stage.circle(center_x - 14, center_y - 14, radius - 22, mix(data.accent, WHITE, 0.12), 90)
        face, letters = stage.fit((data.initials or initials_of(data.title))[:3], radius * 2 - 36, INITIALS_SIZE, INITIALS_MIN, True)
        stage.write(face, center_x, center_y - stage.line_height(face) / 2, letters, TEXT, anchor="center")
    usable = CARD_WIDTH - TEXT_LEFT - TEXT_RIGHT
    title_face, title = stage.fit(data.title, usable, TITLE_SIZE, TITLE_MIN, True)
    stage.write(title_face, TEXT_LEFT, TITLE_BOTTOM - stage.line_height(title_face), title, TEXT)
    cursor = float(TITLE_BOTTOM + 4)
    if data.subtitle.strip():
        subtitle_face = stage.face(SUBTITLE_SIZE)
        stage.write(subtitle_face, TEXT_LEFT, cursor, stage.clipped(data.subtitle, subtitle_face, usable), MUTED)
        cursor += stage.line_height(subtitle_face) + LINE_GAP + 2
    line_face = stage.face(LINE_SIZE)
    for entry in body_lines(data, stage, line_face, usable):
        stage.write(line_face, TEXT_LEFT, cursor, entry, TEXT)
        cursor += stage.line_height(line_face) + LINE_GAP
    if data.progress is not None:
        ratio = min(1.0, max(0.0, data.progress))
        if data.progress_label.strip():
            label_face = stage.face(LABEL_SIZE)
            label = stage.clipped(data.progress_label, label_face, usable)
            stage.write(label_face, TEXT_LEFT + usable, BAR_TOP - 4 - stage.line_height(label_face), label, MUTED, anchor="right")
        stage.rect(TEXT_LEFT, BAR_TOP, usable, BAR_HEIGHT, TRACK, 255, BAR_HEIGHT / 2)
        if ratio > 0:
            stage.rect(TEXT_LEFT, BAR_TOP, max(BAR_HEIGHT, usable * ratio), BAR_HEIGHT, mix(data.accent, WHITE, 0.2), 255, BAR_HEIGHT / 2)
    return stage.finish()


def render_card(data: CardData) -> bytes:
    return to_png(draw_card(data))


def image_png(image: RgbaImage) -> bytes:
    flat = Image.new("RGBA", (image.width, image.height), (BACKGROUND_TOP[0], BACKGROUND_TOP[1], BACKGROUND_TOP[2], 255))
    flat.alpha_composite(to_pillow(image))
    return to_png(flat)
