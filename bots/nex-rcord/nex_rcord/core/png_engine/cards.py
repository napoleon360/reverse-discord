from __future__ import annotations

from dataclasses import dataclass

from . import font
from .backend import Backend, encode
from .canvas import Canvas, Color, Gradient, ImagePaint, mix
from .codec import RgbaImage

CARD_WIDTH = 900
CARD_HEIGHT = 280
BACKGROUND_TOP: Color = (24, 25, 43)
BACKGROUND_BOTTOM: Color = (52, 31, 72)
TEXT: Color = (245, 246, 250)
MUTED: Color = (176, 180, 200)
TRACK: Color = (58, 60, 86)
DEFAULT_ACCENT: Color = (88, 101, 242)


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


def draw_card(data: CardData) -> Canvas:
    top, bottom = (BACKGROUND_TOP, BACKGROUND_BOTTOM) if data.tint is None else (mix(data.tint, (0, 0, 0), 0.55), mix(data.tint, (0, 0, 0), 0.8))
    canvas = Canvas(CARD_WIDTH, CARD_HEIGHT, top)
    canvas.rect(0, 0, CARD_WIDTH, CARD_HEIGHT, Gradient(top, bottom, (0, 0, CARD_WIDTH, CARD_HEIGHT), "diagonal"))
    if data.background is not None and (data.background.width, data.background.height) == (CARD_WIDTH, CARD_HEIGHT):
        canvas.rect(0, 0, CARD_WIDTH, CARD_HEIGHT, ImagePaint(data.background, 0, 0, BACKGROUND_TOP))
        canvas.rect(0, 0, CARD_WIDTH, CARD_HEIGHT, BACKGROUND_TOP, alpha=150)
    canvas.circle(CARD_WIDTH - 60, -10, 140, data.accent, alpha=40)
    canvas.circle(CARD_WIDTH - 150, CARD_HEIGHT + 40, 110, data.accent, alpha=28)
    canvas.rounded_rect(20, 20, CARD_WIDTH - 40, CARD_HEIGHT - 40, 26, (255, 255, 255), alpha=18)
    center_x = 140
    center_y = CARD_HEIGHT // 2
    radius = 86
    canvas.circle(center_x, center_y, radius + 6, data.accent)
    if data.avatar is not None:
        canvas.image_circle(data.avatar, center_x, center_y, radius, backdrop=BACKGROUND_TOP)
    else:
        badge = Gradient(mix(data.accent, (255, 255, 255), 0.25), mix(data.accent, (0, 0, 0), 0.35), (center_x - radius, center_y - radius, radius * 2, radius * 2), "diagonal")
        canvas.circle(center_x, center_y, radius, badge)
        letters = data.initials or initials_of(data.title)
        canvas.text(center_x, center_y - font.line_height(8) // 2 - 4, letters[:3], TEXT, scale=8, bold=True, anchor="center", max_width=radius * 2 - 24)
    left = 262
    usable = CARD_WIDTH - left - 50
    canvas.text(left, 38, data.title, TEXT, scale=4, bold=True, max_width=usable)
    if data.subtitle:
        canvas.text(left, 94, data.subtitle, MUTED, scale=2, max_width=usable)
    line_top = 128
    for entry in data.lines[:2]:
        canvas.text(left, line_top, entry, TEXT, scale=2, max_width=usable)
        line_top += font.line_height(2) + 4
    if data.progress is not None:
        bar_top = 212
        if data.progress_label:
            canvas.text(left + usable, bar_top - font.line_height(2) - 2, data.progress_label, MUTED, scale=2, anchor="right", max_width=usable)
        canvas.progress(left, bar_top, usable, 24, data.progress, TRACK, Gradient(data.accent, mix(data.accent, (255, 255, 255), 0.45), (left, bar_top, usable, 24)))
    return canvas


def render_card(data: CardData, backend: Backend = "auto") -> bytes:
    return encode(draw_card(data), backend)


def image_png(image: RgbaImage, backend: Backend = "auto") -> bytes:
    canvas = Canvas(image.width, image.height, BACKGROUND_TOP)
    canvas.rect(0, 0, image.width, image.height, ImagePaint(image, 0, 0, BACKGROUND_TOP))
    return encode(canvas, backend)
