from __future__ import annotations

import math
from collections.abc import Callable, Sequence
from dataclasses import dataclass, field
from typing import Final, Literal, Protocol

from rcord_bot import ActionRowBuilder, ButtonBuilder, EmbedBuilder, ModalBuilder, SelectMenuBuilder, TextInputBuilder
from rcord_bot.builders import EntitySelectBuilder
from rcord_bot.models import ChannelKind

from .palette import Tone, tone_color

TITLE_MAX: Final = 256
FIELD_NAME_MAX: Final = 256
FIELD_VALUE_MAX: Final = 1024
DESCRIPTION_MAX: Final = 4096
FOOTER_MAX: Final = 2048
LABEL_MAX: Final = 80
OPTION_MAX: Final = 100
PLACEHOLDER_MAX: Final = 150
MODAL_TITLE_MAX: Final = 45
INPUT_LABEL_MAX: Final = 45
INPUT_PLACEHOLDER_MAX: Final = 100
MENU_OPTIONS_MAX: Final = 25
ROW_BUTTONS_MAX: Final = 5
ROWS_MAX: Final = 5


class Translate(Protocol):
    def __call__(self, key: str, /, **values: object) -> str: ...


def clip(text: str, limit: int) -> str:
    if len(text) <= limit:
        return text
    return text[: max(0, limit - 1)].rstrip() + chr(0x2026)


@dataclass(frozen=True)
class Field:
    name: str
    value: str
    inline: bool = False


@dataclass(frozen=True)
class Choice:
    label: str
    value: str
    description: str | None = None
    emoji: str | None = None
    default: bool = False


@dataclass
class Panel:
    embeds: list[EmbedBuilder] = field(default_factory=lambda: [])
    rows: list[ActionRowBuilder] = field(default_factory=lambda: [])
    content: str = ""

    def with_rows(self, *rows: ActionRowBuilder | None) -> Panel:
        kept = [row for row in rows if row is not None]
        if len(self.rows) + len(kept) > ROWS_MAX:
            raise ValueError(f"a panel holds at most {ROWS_MAX} rows")
        return Panel(list(self.embeds), [*self.rows, *kept], self.content)


def card(
    title: str | None,
    *,
    color: int,
    description: str | None = None,
    fields: Sequence[Field] = (),
    footer: str | None = None,
    timestamp_ms: int | None = None,
) -> EmbedBuilder:
    embed = EmbedBuilder(None if title is None else clip(title, TITLE_MAX), None if not description else clip(description, DESCRIPTION_MAX), color)
    for entry in fields:
        if entry.value.strip():
            embed.add_field(clip(entry.name, FIELD_NAME_MAX), clip(entry.value, FIELD_VALUE_MAX), entry.inline)
    if footer:
        embed.set_footer(clip(footer, FOOTER_MAX))
    if timestamp_ms is not None:
        embed.set_timestamp(timestamp_ms)
    return embed


def notice(tone: Tone, title: str, body: str | None = None, *, fields: Sequence[Field] = (), footer: str | None = None) -> EmbedBuilder:
    return card(title, color=tone_color(tone), description=body, fields=fields, footer=footer)


def success(title: str, body: str | None = None, *, fields: Sequence[Field] = (), footer: str | None = None) -> Panel:
    return Panel([notice("success", title, body, fields=fields, footer=footer)])


def warning(title: str, body: str | None = None, *, fields: Sequence[Field] = ()) -> Panel:
    return Panel([notice("warning", title, body, fields=fields)])


def failure(t: Translate, title: str, cause: str, remedy: str | None = None) -> Panel:
    fields = [] if remedy is None else [Field(t("kit.what_to_do"), remedy)]
    return Panel([notice("error", title, cause, fields=fields)])


def refusal(t: Translate, cause: str, *, permissions: str | None = None, remedy: str | None = None) -> Panel:
    fields: list[Field] = []
    if permissions:
        fields.append(Field(t("kit.permission_needed"), permissions))
    if remedy:
        fields.append(Field(t("kit.what_to_do"), remedy))
    return Panel([notice("error", t("kit.refused"), cause, fields=fields)])


@dataclass(frozen=True)
class Page:
    number: int
    count: int
    offset: int
    size: int
    total: int

    @property
    def first(self) -> bool:
        return self.number <= 1

    @property
    def last(self) -> bool:
        return self.number >= self.count


def paginate(total: int, wanted: int, size: int) -> Page:
    if size < 1:
        raise ValueError("a page holds at least one item")
    count = max(1, math.ceil(max(0, total) / size))
    number = min(max(1, wanted), count)
    return Page(number, count, (number - 1) * size, size, max(0, total))


def pager(
    t: Translate,
    page: Page,
    *,
    target: Callable[[int], str],
    indicator: str,
    back: str | None = None,
    always: bool = False,
) -> ActionRowBuilder | None:
    if page.count <= 1 and back is None and not always:
        return None
    buttons: list[ButtonBuilder] = []
    if page.count > 1 or always:
        buttons.append(ButtonBuilder("secondary", custom_id=target(page.number - 1), label=t("kit.previous"), disabled=page.first))
        buttons.append(ButtonBuilder("secondary", custom_id=indicator, label=t("kit.page", page=page.number, pages=page.count), disabled=True))
        buttons.append(ButtonBuilder("secondary", custom_id=target(page.number + 1), label=t("kit.next"), disabled=page.last))
    if back is not None:
        buttons.append(back_button(t, back))
    return ActionRowBuilder(*buttons)


def back_button(t: Translate, custom_id: str, label: str | None = None) -> ButtonBuilder:
    return ButtonBuilder("secondary", custom_id=custom_id, label=clip(label or t("kit.back"), LABEL_MAX))


def close_button(t: Translate, custom_id: str) -> ButtonBuilder:
    return ButtonBuilder("secondary", custom_id=custom_id, label=t("kit.close"))


def button(style: Literal["primary", "secondary", "success", "danger"], custom_id: str, label: str, *, emoji: str | None = None, disabled: bool = False) -> ButtonBuilder:
    return ButtonBuilder(style, custom_id=custom_id, label=clip(label, LABEL_MAX), emoji=emoji, disabled=disabled)


def buttons(*items: ButtonBuilder | None) -> ActionRowBuilder | None:
    kept = [item for item in items if item is not None]
    if not kept:
        return None
    if len(kept) > ROW_BUTTONS_MAX:
        raise ValueError(f"a row holds at most {ROW_BUTTONS_MAX} buttons")
    return ActionRowBuilder(*kept)


def menu(custom_id: str, placeholder: str, choices: Sequence[Choice], *, min_values: int = 1, max_values: int = 1, disabled: bool = False) -> ActionRowBuilder:
    if not choices or len(choices) > MENU_OPTIONS_MAX:
        raise ValueError(f"a menu holds 1 to {MENU_OPTIONS_MAX} choices")
    built = SelectMenuBuilder(custom_id, placeholder=clip(placeholder, PLACEHOLDER_MAX), min_values=min_values, max_values=min(max_values, len(choices)), disabled=disabled)
    picked = 0
    for choice in choices:
        chosen = choice.default and picked < max_values
        picked += 1 if chosen else 0
        built.add_option(
            clip(choice.label, OPTION_MAX),
            choice.value,
            description=None if not choice.description else clip(choice.description, OPTION_MAX),
            emoji=choice.emoji,
            default=chosen,
        )
    return ActionRowBuilder(built)


def channel_menu(custom_id: str, placeholder: str, *, kinds: Sequence[ChannelKind] = ("text",), current: Sequence[str] = (), min_values: int = 1, max_values: int = 1) -> ActionRowBuilder:
    built = EntitySelectBuilder.channels(custom_id, placeholder=clip(placeholder, PLACEHOLDER_MAX), min_values=min_values, max_values=max_values, channel_types=kinds, default_values=list(current)[:max_values])
    return ActionRowBuilder(built)


def role_menu(custom_id: str, placeholder: str, *, current: Sequence[str] = (), min_values: int = 1, max_values: int = 1) -> ActionRowBuilder:
    built = EntitySelectBuilder.roles(custom_id, placeholder=clip(placeholder, PLACEHOLDER_MAX), min_values=min_values, max_values=max_values, default_values=list(current)[:max_values])
    return ActionRowBuilder(built)


def user_menu(custom_id: str, placeholder: str, *, current: Sequence[str] = (), min_values: int = 1, max_values: int = 1) -> ActionRowBuilder:
    built = EntitySelectBuilder.users(custom_id, placeholder=clip(placeholder, PLACEHOLDER_MAX), min_values=min_values, max_values=max_values, default_values=list(current)[:max_values])
    return ActionRowBuilder(built)


def confirm(
    t: Translate,
    title: str,
    consequence: str,
    *,
    confirm_id: str,
    cancel_id: str,
    confirm_label: str,
    tone: Tone = "error",
    fields: Sequence[Field] = (),
) -> Panel:
    row = ActionRowBuilder(
        ButtonBuilder("danger" if tone == "error" else "primary", custom_id=confirm_id, label=clip(confirm_label, LABEL_MAX)),
        ButtonBuilder("secondary", custom_id=cancel_id, label=t("kit.cancel")),
    )
    return Panel([notice(tone, title, consequence, fields=fields)], [row])


def text_field(
    custom_id: str,
    label: str,
    *,
    placeholder: str | None = None,
    max_length: int,
    min_length: int | None = None,
    paragraph: bool = False,
    required: bool = True,
    value: str | None = None,
) -> TextInputBuilder:
    current = None if not value else value[:max_length]
    return TextInputBuilder(
        custom_id,
        clip(label, INPUT_LABEL_MAX),
        paragraph=paragraph,
        placeholder=None if not placeholder else clip(placeholder, INPUT_PLACEHOLDER_MAX),
        value=current,
        required=required,
        min_length=min_length,
        max_length=max_length,
    )


def modal(custom_id: str, title: str, *inputs: TextInputBuilder) -> ModalBuilder:
    return ModalBuilder(custom_id, clip(title, MODAL_TITLE_MAX), *inputs)


def lines(*items: str | None) -> str:
    return "\n".join(item for item in items if item)


def bullet(items: Sequence[str]) -> str:
    return "\n".join(f"• {item}" for item in items)
