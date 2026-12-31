from __future__ import annotations

import copy
import json
import re
from collections.abc import Iterable, Mapping, Sequence
from datetime import datetime
from typing import Any, Literal, Self, cast

from .constants import MessageFlags
from .errors import BuilderError
from .models import (
    ButtonStyle,
    ChannelKind,
    CommandChoice,
    CommandOption,
    CommandOptionType,
    CommandSpec,
    ContainerChild,
    ContainerComponent,
    EmbedField,
    EntitySelectType,
    FileComponent,
    IntegrationType,
    InteractionContext,
    JsonObject,
    LayoutComponent,
    MediaGalleryComponent,
    MediaItem,
    ModalSpec,
    RichEmbed,
    SectionComponent,
    SelectOption,
    SeparatorComponent,
    SeparatorSpacing,
    TextDisplayComponent,
    TextInputSpec,
    ThumbnailComponent,
)


class Limits:
    EMBED_TITLE = 256
    EMBED_DESCRIPTION = 4_096
    EMBED_FIELDS = 25
    EMBED_FIELD_NAME = 256
    EMBED_FIELD_VALUE = 1_024
    EMBED_FOOTER = 2_048
    EMBED_TOTAL = 6_000
    EMBEDS_PER_MESSAGE = 10
    EMBED_URL = 2_000
    EMBED_TIMESTAMP_MAX = 253_402_300_799_999
    EMBED_AUTHOR = 256
    ROW_COMPONENTS = 5
    MESSAGE_ROWS = 5
    CUSTOM_ID = 100
    BUTTON_LABEL = 80
    BUTTON_EMOJI = 32
    SELECT_OPTIONS = 25
    SELECT_OPTION_TEXT = 100
    SELECT_PLACEHOLDER = 150
    MODAL_TITLE = 45
    MODAL_FIELDS = 5
    TEXT_INPUT_LABEL = 45
    TEXT_INPUT_PLACEHOLDER = 100
    TEXT_INPUT_VALUE = 4_000
    COMMAND_NAME = 32
    COMMAND_DESCRIPTION = 100
    COMMAND_OPTIONS = 10
    COMMAND_SUBCOMMANDS = 25
    COMMAND_CHOICES = 25
    COMMAND_CHOICE_TEXT = 100
    COMMAND_OPTION_LENGTH = 1_000
    COMMAND_OPTIONS_JSON_BYTES = 16_384
    COMMANDS_PER_APPLICATION = 50
    CONTEXT_MENUS_PER_TYPE = 5
    LAYOUT_COMPONENTS = 40
    LAYOUT_DEPTH = 3
    LAYOUT_TEXT = 4_000
    LAYOUT_JSON_BYTES = 65_536
    SECTION_TEXTS = 3
    GALLERY_ITEMS = 10
    MEDIA_DESCRIPTION = 1_024


EMBED_TITLE_MAX = Limits.EMBED_TITLE
EMBED_DESCRIPTION_MAX = Limits.EMBED_DESCRIPTION
EMBED_FIELDS_MAX = Limits.EMBED_FIELDS
EMBED_FIELD_NAME_MAX = Limits.EMBED_FIELD_NAME
EMBED_FIELD_VALUE_MAX = Limits.EMBED_FIELD_VALUE
EMBED_FOOTER_MAX = Limits.EMBED_FOOTER
EMBED_TOTAL_MAX = Limits.EMBED_TOTAL
ROW_COMPONENTS_MAX = Limits.ROW_COMPONENTS
MESSAGE_ROWS_MAX = Limits.MESSAGE_ROWS
CUSTOM_ID_MAX = Limits.CUSTOM_ID
BUTTON_LABEL_MAX = Limits.BUTTON_LABEL
SELECT_OPTIONS_MAX = Limits.SELECT_OPTIONS
BUTTON_STYLES: tuple[ButtonStyle, ...] = ("primary", "secondary", "success", "danger", "link")


class Colors:
    BLURPLE = 0x5865F2
    GREEN = 0x57F287
    YELLOW = 0xFEE75C
    RED = 0xED4245
    FUCHSIA = 0xEB459E
    WHITE = 0xFFFFFF
    GREY = 0x95A5A6
    DARK_BUT_NOT_BLACK = 0x2C2F33


def _control_free(text: str, allow_newline: bool) -> bool:
    for char in text:
        code = ord(char)
        control = code < 0x20 or 0x7F <= code < 0xA0
        if control and not (allow_newline and char == "\n"):
            return False
    return True


def _bounded(label: str, text: str, limit: int) -> str:
    if not text.strip() or len(text) > limit or not _control_free(text, True):
        raise BuilderError(f"{label} must hold 1 to {limit} characters")
    return text


def _single_line(label: str, text: str, limit: int) -> str:
    if "\n" in text or "\r" in text:
        raise BuilderError(f"{label} fits on one line")
    return _bounded(label, text, limit)


def is_https_link(url: str) -> bool:
    if len(url) > Limits.EMBED_URL or not url.startswith("https://"):
        return False
    rest = url[len("https://") :]
    host = re.split(r"[/?#]", rest, maxsplit=1)[0]
    return bool(host) and "@" not in host and not re.search(r"\s", rest)


def _link(label: str, url: str) -> str:
    if not is_https_link(url):
        raise BuilderError(f"{label} must be an https:// link of at most {Limits.EMBED_URL} characters")
    return url


ATTACHMENT_SCHEME = "attachment://"


def is_attachment_reference(url: str) -> bool:
    if not url.startswith(ATTACHMENT_SCHEME):
        return False
    name = url[len(ATTACHMENT_SCHEME) :]
    return bool(name) and name.strip() == name and "/" not in name and "\\" not in name and _control_free(name, False) and len(url) <= Limits.EMBED_URL


def _media(label: str, url: str) -> str:
    if url.startswith("/api/v1/") and not re.search(r"\s", url) and len(url) <= Limits.EMBED_URL:
        return url
    if url.startswith(ATTACHMENT_SCHEME):
        if not is_attachment_reference(url):
            raise BuilderError(f"{label} attachment:// reference needs the name of a file sent with the message")
        return url
    return _link(label, url)


def parse_color(color: int | str) -> int:
    try:
        value = int(color.lstrip("#"), 16) if isinstance(color, str) else color
    except ValueError as error:
        raise BuilderError(f"color must be an RGB value between 0 and 0xFFFFFF, got {color}") from error
    if not 0 <= value <= 0xFFFFFF:
        raise BuilderError(f"color must be an RGB value between 0 and 0xFFFFFF, got {color}")
    return value


def embed_length(embed: Mapping[str, Any]) -> int:
    parts: list[object] = [embed.get("title"), embed.get("description")]
    footer = embed.get("footer")
    if isinstance(footer, Mapping):
        parts.append(cast("Mapping[str, object]", footer).get("text"))
    author = embed.get("author")
    if isinstance(author, Mapping):
        parts.append(cast("Mapping[str, object]", author).get("name"))
    fields = embed.get("fields")
    if isinstance(fields, list):
        for field in cast("list[Mapping[str, object]]", fields):
            parts.extend([field.get("name"), field.get("value")])
    return sum(len(part) for part in parts if isinstance(part, str))


FieldInput = EmbedField | tuple[str, str] | tuple[str, str, bool]


class EmbedBuilder:
    def __init__(self, title: str | None = None, description: str | None = None, color: int | str | None = None, *, url: str | None = None) -> None:
        self._data: RichEmbed = {}
        if title is not None:
            self.set_title(title)
        if description is not None:
            self.set_description(description)
        if color is not None:
            self.set_color(color)
        if url is not None:
            self.set_url(url)

    @classmethod
    def from_dict(cls, embed: RichEmbed) -> EmbedBuilder:
        built = cls()
        built._data = copy.deepcopy(embed)
        return built

    @property
    def length(self) -> int:
        return embed_length(self._data)

    @property
    def fields(self) -> list[EmbedField]:
        return copy.deepcopy(self._data.get("fields", []))

    def set_title(self, title: str) -> EmbedBuilder:
        self._data["title"] = _bounded("title", title, Limits.EMBED_TITLE)
        return self

    def set_description(self, description: str) -> EmbedBuilder:
        self._data["description"] = _bounded("description", description, Limits.EMBED_DESCRIPTION)
        return self

    def set_url(self, url: str) -> EmbedBuilder:
        self._data["url"] = _link("embed url", url)
        return self

    def set_color(self, color: int | str) -> EmbedBuilder:
        self._data["color"] = parse_color(color)
        return self

    def add_field(self, name: str, value: str, inline: bool = False) -> EmbedBuilder:
        return self.add_fields((name, value, inline))

    def add_fields(self, *fields: FieldInput) -> EmbedBuilder:
        current = self._data.get("fields", [])
        if len(current) + len(fields) > Limits.EMBED_FIELDS:
            raise BuilderError(f"an embed holds at most {Limits.EMBED_FIELDS} fields")
        for field in fields:
            if isinstance(field, tuple):
                name, value = field[0], field[1]
                inline = field[2] if len(field) == 3 else False
            else:
                name, value, inline = field["name"], field["value"], field.get("inline", False)
            current.append(
                {
                    "name": _bounded("field name", name, Limits.EMBED_FIELD_NAME),
                    "value": _bounded("field value", value, Limits.EMBED_FIELD_VALUE),
                    "inline": bool(inline),
                }
            )
        self._data["fields"] = current
        return self

    def set_fields(self, *fields: FieldInput) -> EmbedBuilder:
        self._data["fields"] = []
        return self.add_fields(*fields)

    def splice_fields(self, index: int, delete_count: int, *fields: FieldInput) -> EmbedBuilder:
        current = list(self._data.get("fields", []))
        current[index : index + delete_count] = EmbedBuilder().add_fields(*fields).fields
        if len(current) > Limits.EMBED_FIELDS:
            raise BuilderError(f"an embed holds at most {Limits.EMBED_FIELDS} fields")
        self._data["fields"] = current
        return self

    def set_footer(self, text: str, icon_url: str | None = None) -> EmbedBuilder:
        footer: dict[str, str] = {"text": _bounded("footer", text, Limits.EMBED_FOOTER)}
        if icon_url is not None:
            footer["icon_url"] = _media("footer icon", icon_url)
        self._data["footer"] = cast("Any", footer)
        return self

    def set_footer_icon(self, icon_url: str) -> EmbedBuilder:
        footer = self._data.get("footer")
        if footer is None:
            raise BuilderError("set the footer text before its icon")
        footer["icon_url"] = _media("footer icon", icon_url)
        return self

    def set_author(self, name: str, *, url: str | None = None, icon_url: str | None = None) -> EmbedBuilder:
        author: dict[str, str] = {"name": _single_line("an embed author", name, Limits.EMBED_AUTHOR)}
        if url is not None:
            author["url"] = _link("author url", url)
        if icon_url is not None:
            author["icon_url"] = _media("author icon", icon_url)
        self._data["author"] = cast("Any", author)
        return self

    def set_image(self, url: str) -> EmbedBuilder:
        self._data["image"] = {"url": _media("image", url)}
        return self

    def set_thumbnail(self, url: str) -> EmbedBuilder:
        self._data["thumbnail"] = {"url": _media("thumbnail", url)}
        return self

    def set_timestamp(self, at: int | datetime | None = None) -> EmbedBuilder:
        if at is None:
            at = datetime.now()
        milliseconds = int(at.timestamp() * 1000) if isinstance(at, datetime) else at
        if isinstance(milliseconds, bool) or not 0 <= milliseconds <= Limits.EMBED_TIMESTAMP_MAX:
            raise BuilderError("an embed timestamp is a positive number of Unix milliseconds")
        self._data["timestamp"] = milliseconds
        return self

    def to_dict(self) -> RichEmbed:
        length = embed_length(self._data)
        if length > Limits.EMBED_TOTAL:
            raise BuilderError(f"an embed holds at most {Limits.EMBED_TOTAL} characters in total")
        if length == 0 and "image" not in self._data and "thumbnail" not in self._data:
            raise BuilderError("an embed needs a title, a description, a field, a footer, an author or an image")
        return copy.deepcopy(self._data)


class ButtonBuilder:
    def __init__(
        self,
        style: ButtonStyle = "secondary",
        *,
        label: str | None = None,
        custom_id: str | None = None,
        url: str | None = None,
        emoji: str | None = None,
        disabled: bool = False,
    ) -> None:
        if style not in BUTTON_STYLES:
            raise BuilderError(f"style must be one of {', '.join(BUTTON_STYLES)}")
        self.style: ButtonStyle = style
        self.label: str | None = None
        self.custom_id: str | None = None
        self.url: str | None = None
        self.emoji: str | None = None
        self.disabled = disabled
        if label is not None:
            self.set_label(label)
        if custom_id is not None:
            self.set_custom_id(custom_id)
        if url is not None:
            self.set_url(url)
        if emoji is not None:
            self.set_emoji(emoji)

    @classmethod
    def primary(cls, custom_id: str, label: str) -> ButtonBuilder:
        return cls("primary", custom_id=custom_id, label=label)

    @classmethod
    def secondary(cls, custom_id: str, label: str) -> ButtonBuilder:
        return cls("secondary", custom_id=custom_id, label=label)

    @classmethod
    def success(cls, custom_id: str, label: str) -> ButtonBuilder:
        return cls("success", custom_id=custom_id, label=label)

    @classmethod
    def danger(cls, custom_id: str, label: str) -> ButtonBuilder:
        return cls("danger", custom_id=custom_id, label=label)

    @classmethod
    def link(cls, url: str, label: str) -> ButtonBuilder:
        return cls("link", url=url, label=label)

    def set_style(self, style: ButtonStyle) -> ButtonBuilder:
        if style not in BUTTON_STYLES:
            raise BuilderError(f"style must be one of {', '.join(BUTTON_STYLES)}")
        self.style = style
        return self

    def set_label(self, label: str) -> ButtonBuilder:
        self.label = _bounded("label", label, Limits.BUTTON_LABEL)
        return self

    def set_emoji(self, emoji: str) -> ButtonBuilder:
        self.emoji = _bounded("emoji", emoji, Limits.BUTTON_EMOJI)
        return self

    def set_custom_id(self, custom_id: str) -> ButtonBuilder:
        self.custom_id = _bounded("custom_id", custom_id, Limits.CUSTOM_ID)
        return self

    def set_url(self, url: str) -> ButtonBuilder:
        if not is_https_link(url):
            raise BuilderError("link buttons must use https://")
        self.url = url
        return self

    def set_disabled(self, disabled: bool = True) -> ButtonBuilder:
        self.disabled = disabled
        return self

    def to_dict(self) -> JsonObject:
        linked = self.style == "link"
        if linked and (self.url is None or self.custom_id is not None):
            raise BuilderError("a link button needs a url and no custom_id")
        if not linked and (self.custom_id is None or self.url is not None):
            raise BuilderError("a button needs a custom_id and no url")
        if self.label is None and self.emoji is None:
            raise BuilderError("a button needs a label or an emoji")
        data: JsonObject = {"type": "button", "style": self.style}
        for key, value in (("label", self.label), ("emoji", self.emoji), ("custom_id", self.custom_id), ("url", self.url)):
            if value is not None:
                data[key] = value
        if self.disabled:
            data["disabled"] = True
        return data


def _range(min_values: int, max_values: int) -> None:
    if not 0 <= min_values <= max_values <= Limits.SELECT_OPTIONS or max_values < 1:
        raise BuilderError(f"a menu picks between 0 and {Limits.SELECT_OPTIONS} values, min <= max")


class SelectMenuBuilder:
    def __init__(self, custom_id: str, *, placeholder: str | None = None, min_values: int = 1, max_values: int = 1, disabled: bool = False) -> None:
        self.custom_id = _bounded("custom_id", custom_id, Limits.CUSTOM_ID)
        self.placeholder: str | None = None
        _range(min_values, max_values)
        self.min_values = min_values
        self.max_values = max_values
        self.disabled = disabled
        self.options: list[SelectOption] = []
        if placeholder is not None:
            self.set_placeholder(placeholder)

    def set_placeholder(self, placeholder: str) -> SelectMenuBuilder:
        self.placeholder = _bounded("placeholder", placeholder, Limits.SELECT_PLACEHOLDER)
        return self

    def add_option(self, label: str, value: str, *, description: str | None = None, emoji: str | None = None, default: bool = False) -> SelectMenuBuilder:
        if len(self.options) >= Limits.SELECT_OPTIONS:
            raise BuilderError(f"a menu holds at most {Limits.SELECT_OPTIONS} options")
        if any(known["value"] == value for known in self.options):
            raise BuilderError(f"the menu value {value} appears twice")
        option: SelectOption = {
            "label": _bounded("option label", label, Limits.SELECT_OPTION_TEXT),
            "value": _bounded("option value", value, Limits.SELECT_OPTION_TEXT),
        }
        if description is not None:
            option["description"] = _bounded("option description", description, Limits.SELECT_OPTION_TEXT)
        if emoji is not None:
            option["emoji"] = _bounded("option emoji", emoji, Limits.BUTTON_EMOJI)
        if default:
            option["default"] = True
        self.options.append(option)
        return self

    def add_options(self, *options: SelectOption) -> SelectMenuBuilder:
        for option in options:
            self.add_option(option["label"], option["value"], description=option.get("description"), emoji=option.get("emoji"), default=option.get("default", False))
        return self

    def set_range(self, min_values: int, max_values: int) -> SelectMenuBuilder:
        _range(min_values, max_values)
        self.min_values = min_values
        self.max_values = max_values
        return self

    def set_disabled(self, disabled: bool = True) -> SelectMenuBuilder:
        self.disabled = disabled
        return self

    def to_dict(self) -> JsonObject:
        if not self.options:
            raise BuilderError("a menu needs at least one option")
        if self.max_values > len(self.options):
            raise BuilderError("max_values cannot exceed the number of options")
        if sum(1 for option in self.options if option.get("default")) > self.max_values:
            raise BuilderError("a menu preselects at most max_values options")
        data: JsonObject = {
            "type": "select",
            "custom_id": self.custom_id,
            "options": copy.deepcopy(self.options),
            "min_values": self.min_values,
            "max_values": self.max_values,
        }
        if self.placeholder is not None:
            data["placeholder"] = self.placeholder
        if self.disabled:
            data["disabled"] = True
        return data


class EntitySelectBuilder:
    def __init__(
        self,
        kind: EntitySelectType,
        custom_id: str,
        *,
        placeholder: str | None = None,
        min_values: int = 1,
        max_values: int = 1,
        disabled: bool = False,
        channel_types: Sequence[ChannelKind] = (),
        default_values: Sequence[str] = (),
    ) -> None:
        if kind not in ("user_select", "role_select", "mentionable_select", "channel_select"):
            raise BuilderError("an entity menu is user_select, role_select, mentionable_select or channel_select")
        _range(min_values, max_values)
        self.kind: EntitySelectType = kind
        self.custom_id = _bounded("custom_id", custom_id, Limits.CUSTOM_ID)
        self.placeholder = None if placeholder is None else _bounded("placeholder", placeholder, Limits.SELECT_PLACEHOLDER)
        self.min_values = min_values
        self.max_values = max_values
        self.disabled = disabled
        self.channel_types: list[ChannelKind] = []
        self.default_values: list[str] = []
        if channel_types:
            self.set_channel_types(*channel_types)
        if default_values:
            self.set_default_values(*default_values)

    @classmethod
    def users(cls, custom_id: str, *, placeholder: str | None = None, min_values: int = 1, max_values: int = 1, default_values: Sequence[str] = ()) -> EntitySelectBuilder:
        return cls("user_select", custom_id, placeholder=placeholder, min_values=min_values, max_values=max_values, default_values=default_values)

    @classmethod
    def roles(cls, custom_id: str, *, placeholder: str | None = None, min_values: int = 1, max_values: int = 1, default_values: Sequence[str] = ()) -> EntitySelectBuilder:
        return cls("role_select", custom_id, placeholder=placeholder, min_values=min_values, max_values=max_values, default_values=default_values)

    @classmethod
    def mentionables(cls, custom_id: str, *, placeholder: str | None = None, min_values: int = 1, max_values: int = 1, default_values: Sequence[str] = ()) -> EntitySelectBuilder:
        return cls("mentionable_select", custom_id, placeholder=placeholder, min_values=min_values, max_values=max_values, default_values=default_values)

    @classmethod
    def channels(
        cls,
        custom_id: str,
        *,
        placeholder: str | None = None,
        min_values: int = 1,
        max_values: int = 1,
        channel_types: Sequence[ChannelKind] = (),
        default_values: Sequence[str] = (),
    ) -> EntitySelectBuilder:
        return cls("channel_select", custom_id, placeholder=placeholder, min_values=min_values, max_values=max_values, channel_types=channel_types, default_values=default_values)

    def set_channel_types(self, *kinds: ChannelKind) -> EntitySelectBuilder:
        if self.kind != "channel_select":
            raise BuilderError("channel_types only applies to a channel menu")
        if len(set(kinds)) != len(kinds) or any(kind not in ("text", "voice", "category", "forum", "stage", "media") for kind in kinds):
            raise BuilderError("channel_types lists known channel types once each")
        self.channel_types = list(kinds)
        return self

    def set_default_values(self, *values: str) -> EntitySelectBuilder:
        if len(values) > self.max_values or len(set(values)) != len(values) or not all(value.isdigit() for value in values):
            raise BuilderError("default_values holds at most max_values distinct identifiers")
        self.default_values = list(values)
        return self

    def set_placeholder(self, placeholder: str) -> EntitySelectBuilder:
        self.placeholder = _bounded("placeholder", placeholder, Limits.SELECT_PLACEHOLDER)
        return self

    def set_range(self, min_values: int, max_values: int) -> EntitySelectBuilder:
        _range(min_values, max_values)
        self.min_values = min_values
        self.max_values = max_values
        return self

    def set_disabled(self, disabled: bool = True) -> EntitySelectBuilder:
        self.disabled = disabled
        return self

    def to_dict(self) -> JsonObject:
        if len(self.default_values) > self.max_values:
            raise BuilderError("default_values holds at most max_values distinct identifiers")
        data: JsonObject = {"type": self.kind, "custom_id": self.custom_id, "min_values": self.min_values, "max_values": self.max_values}
        if self.placeholder is not None:
            data["placeholder"] = self.placeholder
        if self.disabled:
            data["disabled"] = True
        if self.channel_types:
            data["channel_types"] = list(self.channel_types)
        if self.default_values:
            data["default_values"] = list(self.default_values)
        return data


ComponentInput = ButtonBuilder | SelectMenuBuilder | EntitySelectBuilder | Mapping[str, Any]


def _component(part: ComponentInput) -> JsonObject:
    if isinstance(part, (ButtonBuilder, SelectMenuBuilder, EntitySelectBuilder)):
        return part.to_dict()
    return copy.deepcopy(dict(part))


class ActionRowBuilder:
    def __init__(self, *components: ComponentInput) -> None:
        self.components: list[ComponentInput] = list(components)

    def add(self, *components: ComponentInput) -> ActionRowBuilder:
        self.components.extend(components)
        return self

    def add_components(self, *components: ComponentInput) -> ActionRowBuilder:
        return self.add(*components)

    def to_dict(self) -> JsonObject:
        built = [_component(component) for component in self.components]
        if not 1 <= len(built) <= Limits.ROW_COMPONENTS:
            raise BuilderError(f"a row holds 1 to {Limits.ROW_COMPONENTS} components")
        if any(component.get("type") != "button" for component in built) and len(built) > 1:
            raise BuilderError("a menu sits alone in its row")
        return {"components": built}


def _layout_media(url: str) -> str:
    relayed = url.startswith("/api/v1/") and not re.search(r"\s", url) and len(url) <= Limits.EMBED_URL
    if not relayed and not is_attachment_reference(url):
        raise BuilderError("a component media must be attachment://name of a file sent with the message, or a media address given by the server")
    return url


def _media_item(url: str, description: str | None, spoiler: bool) -> MediaItem:
    item: MediaItem = {"media": {"url": _layout_media(url)}}
    if description is not None:
        item["description"] = _bounded("a media description", description, Limits.MEDIA_DESCRIPTION)
    if spoiler:
        item["spoiler"] = True
    return item


class TextDisplayBuilder:
    def __init__(self, content: str) -> None:
        self.set_content(content)

    def set_content(self, content: str) -> TextDisplayBuilder:
        _bounded("a text_display", content.replace("\t", " "), Limits.LAYOUT_TEXT)
        self.content = content
        return self

    def to_dict(self) -> TextDisplayComponent:
        return {"type": "text_display", "content": self.content}


class SectionBuilder:
    def __init__(self, *texts: str | TextDisplayBuilder) -> None:
        self._texts: list[TextDisplayComponent] = []
        self._accessory: ThumbnailComponent | JsonObject | None = None
        self.add_text(*texts)

    def add_text(self, *texts: str | TextDisplayBuilder) -> SectionBuilder:
        for text in texts:
            if len(self._texts) >= Limits.SECTION_TEXTS:
                raise BuilderError(f"a section holds 1 to {Limits.SECTION_TEXTS} texts")
            self._texts.append((TextDisplayBuilder(text) if isinstance(text, str) else text).to_dict())
        return self

    def set_thumbnail(self, url: str, *, description: str | None = None, spoiler: bool = False) -> SectionBuilder:
        self._accessory = {"type": "thumbnail", **_media_item(url, description, spoiler)}
        return self

    def set_button(self, button: ButtonBuilder | Mapping[str, Any]) -> SectionBuilder:
        self._accessory = button.to_dict() if isinstance(button, ButtonBuilder) else copy.deepcopy(dict(button))
        return self

    def to_dict(self) -> SectionComponent:
        if not self._texts:
            raise BuilderError(f"a section holds 1 to {Limits.SECTION_TEXTS} texts")
        if self._accessory is None:
            raise BuilderError("a section needs a thumbnail or a button")
        return {"type": "section", "components": copy.deepcopy(self._texts), "accessory": copy.deepcopy(self._accessory)}


class MediaGalleryBuilder:
    def __init__(self) -> None:
        self._items: list[MediaItem] = []

    def add_item(self, url: str, *, description: str | None = None, spoiler: bool = False) -> MediaGalleryBuilder:
        if len(self._items) >= Limits.GALLERY_ITEMS:
            raise BuilderError(f"a gallery holds 1 to {Limits.GALLERY_ITEMS} media")
        self._items.append(_media_item(url, description, spoiler))
        return self

    def to_dict(self) -> MediaGalleryComponent:
        if not self._items:
            raise BuilderError(f"a gallery holds 1 to {Limits.GALLERY_ITEMS} media")
        return {"type": "media_gallery", "items": copy.deepcopy(self._items)}


class FileBuilder:
    def __init__(self, url: str, *, spoiler: bool = False) -> None:
        if not is_attachment_reference(url):
            raise BuilderError("a file component shows a file sent with the message: attachment://name")
        self.url = url
        self.spoiler = spoiler

    def set_spoiler(self, spoiler: bool = True) -> FileBuilder:
        self.spoiler = spoiler
        return self

    def to_dict(self) -> FileComponent:
        data: FileComponent = {"type": "file", "file": {"url": self.url}}
        if self.spoiler:
            data["spoiler"] = True
        return data


class SeparatorBuilder:
    def __init__(self, *, divider: bool = True, spacing: SeparatorSpacing = "small") -> None:
        self.divider = divider
        self.set_spacing(spacing)

    def set_divider(self, divider: bool = True) -> SeparatorBuilder:
        self.divider = divider
        return self

    def set_spacing(self, spacing: SeparatorSpacing) -> SeparatorBuilder:
        if spacing not in ("small", "large"):
            raise BuilderError("a separator spacing is small or large")
        self.spacing: SeparatorSpacing = spacing
        return self

    def to_dict(self) -> SeparatorComponent:
        return {"type": "separator", "divider": self.divider, "spacing": self.spacing}


BlockBuilder = ActionRowBuilder | TextDisplayBuilder | SectionBuilder | MediaGalleryBuilder | FileBuilder | SeparatorBuilder
_BLOCK_BUILDERS = (ActionRowBuilder, TextDisplayBuilder, SectionBuilder, MediaGalleryBuilder, FileBuilder, SeparatorBuilder)


def _plain(part: BlockBuilder | ContainerBuilder | Mapping[str, Any]) -> JsonObject:
    built = part.to_dict() if isinstance(part, (*_BLOCK_BUILDERS, ContainerBuilder)) else copy.deepcopy(dict(part))
    return {"type": "action_row", **built}


class ContainerBuilder:
    def __init__(self, *components: BlockBuilder | Mapping[str, Any], accent_color: int | str | None = None, spoiler: bool = False) -> None:
        self._components: list[JsonObject] = []
        self.accent_color = None if accent_color is None else parse_color(accent_color)
        self.spoiler = spoiler
        self.add_components(*components)

    def set_accent_color(self, color: int | str) -> ContainerBuilder:
        self.accent_color = parse_color(color)
        return self

    def set_spoiler(self, spoiler: bool = True) -> ContainerBuilder:
        self.spoiler = spoiler
        return self

    def add_components(self, *components: BlockBuilder | Mapping[str, Any]) -> ContainerBuilder:
        self._components.extend(_plain(part) for part in components)
        return self

    def add_text(self, content: str) -> ContainerBuilder:
        return self.add_components(TextDisplayBuilder(content))

    def to_dict(self) -> ContainerComponent:
        if not self._components:
            raise BuilderError("a container needs at least one component")
        data: ContainerComponent = {"type": "container", "components": cast("list[ContainerChild]", copy.deepcopy(self._components))}
        if self.accent_color is not None:
            data["accent_color"] = self.accent_color
        if self.spoiler:
            data["spoiler"] = True
        return data


LayoutInput = BlockBuilder | ContainerBuilder | LayoutComponent | Mapping[str, Any]


def _nested(node: Mapping[str, Any]) -> list[JsonObject]:
    children = cast("list[JsonObject]", node.get("components", []))
    accessory = cast("JsonObject | None", node.get("accessory"))
    return children if accessory is None else [*children, accessory]


def layout_of(components: Iterable[LayoutInput]) -> list[JsonObject]:
    shaped = [_plain(cast("Mapping[str, Any]", part)) for part in components]
    if not shaped:
        raise BuilderError("a message with IS_COMPONENTS_V2 needs at least one component")
    seen: set[str] = set()
    count = 0
    text = 0
    waiting = [(node, 1) for node in shaped]
    while waiting:
        node, depth = waiting.pop()
        count += 1
        if depth > Limits.LAYOUT_DEPTH or (depth > 1 and node.get("type") == "container"):
            raise BuilderError(f"components nest at most {Limits.LAYOUT_DEPTH} levels, and a container never holds another one")
        if node.get("type") == "text_display":
            text += len(str(node.get("content", "")))
        custom_id = node.get("custom_id")
        if isinstance(custom_id, str):
            if custom_id in seen:
                raise BuilderError(f"custom_id {custom_id} appears twice in the message")
            seen.add(custom_id)
        waiting.extend((child, depth + 1) for child in _nested(node))
    if count > Limits.LAYOUT_COMPONENTS:
        raise BuilderError(f"a message holds at most {Limits.LAYOUT_COMPONENTS} components, nested ones included")
    if text > Limits.LAYOUT_TEXT:
        raise BuilderError(f"the texts of a message hold at most {Limits.LAYOUT_TEXT} characters in all")
    if len(json.dumps(shaped, ensure_ascii=False, separators=(",", ":")).encode()) > Limits.LAYOUT_JSON_BYTES:
        raise BuilderError("the components of a message hold at most 64 KiB of JSON")
    return shaped


def _laid_out(part: LayoutInput) -> bool:
    if isinstance(part, ActionRowBuilder):
        return False
    return not isinstance(part, Mapping) or part.get("type", "action_row") != "action_row"


RowInput = ActionRowBuilder | Mapping[str, Any]
EmbedInput = EmbedBuilder | RichEmbed | Mapping[str, Any]


def rows_of(components: Iterable[RowInput] | None) -> list[JsonObject]:
    shaped = [row.to_dict() if isinstance(row, ActionRowBuilder) else copy.deepcopy(dict(row)) for row in components or []]
    if len(shaped) > Limits.MESSAGE_ROWS:
        raise BuilderError(f"a message holds at most {Limits.MESSAGE_ROWS} rows")
    seen: set[str] = set()
    for row in shaped:
        for component in cast("list[JsonObject]", row.get("components", [])):
            custom_id = component.get("custom_id")
            if isinstance(custom_id, str):
                if custom_id in seen:
                    raise BuilderError(f"custom_id {custom_id} appears twice in the message")
                seen.add(custom_id)
    return shaped


def embeds_of(parts: Iterable[EmbedInput] | None) -> list[JsonObject]:
    shaped: list[JsonObject] = [
        cast("JsonObject", part.to_dict()) if isinstance(part, EmbedBuilder) else copy.deepcopy(dict(cast("Mapping[str, Any]", part)))
        for part in parts or []
    ]
    if len(shaped) > Limits.EMBEDS_PER_MESSAGE:
        raise BuilderError(f"a message holds at most {Limits.EMBEDS_PER_MESSAGE} embeds")
    if sum(embed_length(embed) for embed in shaped) > Limits.EMBED_TOTAL:
        raise BuilderError(f"the embeds of a message hold at most {Limits.EMBED_TOTAL} characters")
    return shaped


def message_body(content: str = "", embeds: Iterable[EmbedInput] | None = None, components: Iterable[LayoutInput] | None = None) -> JsonObject:
    parts = list(components or [])
    body: JsonObject = {"content": content, "embeds": embeds_of(embeds)}
    if not any(_laid_out(part) for part in parts):
        return {**body, "components": rows_of(cast("list[RowInput]", parts))}
    if content or body["embeds"]:
        raise BuilderError("content and embeds stay empty with IS_COMPONENTS_V2: write the text in a TextDisplayBuilder")
    return {**body, "components": layout_of(parts), "flags": MessageFlags.IS_COMPONENTS_V2}


class TextInputBuilder:
    def __init__(
        self,
        custom_id: str,
        label: str,
        *,
        paragraph: bool = False,
        placeholder: str | None = None,
        value: str | None = None,
        required: bool = True,
        min_length: int | None = None,
        max_length: int | None = None,
    ) -> None:
        self._data: TextInputSpec = {
            "custom_id": _bounded("custom_id", custom_id, Limits.CUSTOM_ID),
            "label": _single_line("a text input label", label, Limits.TEXT_INPUT_LABEL),
            "style": "paragraph" if paragraph else "short",
            "required": required,
        }
        if placeholder is not None:
            self.set_placeholder(placeholder)
        if value is not None:
            self.set_value(value)
        if min_length is not None or max_length is not None:
            self.set_length(min_length or 0, max_length if max_length is not None else Limits.TEXT_INPUT_VALUE)

    @classmethod
    def short(cls, custom_id: str, label: str) -> TextInputBuilder:
        return cls(custom_id, label)

    @classmethod
    def paragraph(cls, custom_id: str, label: str) -> TextInputBuilder:
        return cls(custom_id, label, paragraph=True)

    def set_placeholder(self, placeholder: str) -> TextInputBuilder:
        self._data["placeholder"] = _bounded("placeholder", placeholder, Limits.TEXT_INPUT_PLACEHOLDER)
        return self

    def set_value(self, value: str) -> TextInputBuilder:
        if len(value) > Limits.TEXT_INPUT_VALUE:
            raise BuilderError(f"a prefilled value holds at most {Limits.TEXT_INPUT_VALUE} characters")
        self._data["value"] = value
        return self

    def set_required(self, required: bool = True) -> TextInputBuilder:
        self._data["required"] = required
        return self

    def set_length(self, min_length: int, max_length: int) -> TextInputBuilder:
        if not 0 <= min_length <= max_length <= Limits.TEXT_INPUT_VALUE or max_length < 1:
            raise BuilderError("text input lengths need 0 <= min <= max <= 4000")
        self._data["min_length"] = min_length
        self._data["max_length"] = max_length
        return self

    def to_dict(self) -> TextInputSpec:
        value = self._data.get("value")
        if value is not None:
            limit = self._data.get("max_length", Limits.TEXT_INPUT_VALUE)
            paragraph = self._data.get("style") == "paragraph"
            if len(value) > limit or (not paragraph and "\n" in value) or not _control_free(value, True):
                raise BuilderError("a prefilled value must fit its text input")
        return copy.deepcopy(self._data)


class ModalBuilder:
    def __init__(self, custom_id: str, title: str, *inputs: TextInputBuilder | TextInputSpec) -> None:
        self.custom_id = _bounded("custom_id", custom_id, Limits.CUSTOM_ID)
        self.title = _single_line("a modal title", title, Limits.MODAL_TITLE)
        self.inputs: list[TextInputBuilder | TextInputSpec] = list(inputs)

    def add(self, *inputs: TextInputBuilder | TextInputSpec) -> ModalBuilder:
        self.inputs.extend(inputs)
        return self

    def add_inputs(self, *inputs: TextInputBuilder | TextInputSpec) -> ModalBuilder:
        return self.add(*inputs)

    def to_dict(self) -> ModalSpec:
        built: list[TextInputSpec] = [entry.to_dict() if isinstance(entry, TextInputBuilder) else copy.deepcopy(entry) for entry in self.inputs]
        if not 1 <= len(built) <= Limits.MODAL_FIELDS:
            raise BuilderError(f"a modal holds 1 to {Limits.MODAL_FIELDS} text inputs")
        names = [entry["custom_id"] for entry in built]
        if len(set(names)) != len(names):
            raise BuilderError("text inputs need distinct custom_id values")
        return {"custom_id": self.custom_id, "title": self.title, "components": built}


NAME_PATTERN = re.compile(r"[a-z0-9_-]{1,32}")
CHOICE_TYPES: frozenset[str] = frozenset({"string", "integer", "number"})


def _command_name(name: str) -> str:
    if not NAME_PATTERN.fullmatch(name):
        raise BuilderError(f"command and option names hold 1 to 32 lowercase letters, digits, '-' or '_', got {name!r}")
    return name


def _described(description: str) -> bool:
    trimmed = description.strip()
    return bool(trimmed) and len(trimmed) <= Limits.COMMAND_DESCRIPTION and _control_free(trimmed, False)


def _command_description(description: str) -> str:
    if not _described(description):
        raise BuilderError(f"a description holds 1 to {Limits.COMMAND_DESCRIPTION} characters")
    return description


def _choice_problem(kind: str, choice: CommandChoice) -> str | None:
    name = choice["name"]
    if not name.strip() or len(name) > Limits.COMMAND_CHOICE_TEXT or not _control_free(name, False):
        return "a choice needs a name of 1 to 100 characters"
    value = choice["value"]
    if isinstance(value, str):
        if not value or len(value) > Limits.COMMAND_CHOICE_TEXT:
            return "a choice value is a text of 1 to 100 characters or a number"
        return None if kind == "string" else "a choice must match the option type"
    if isinstance(value, bool) or (isinstance(value, float) and value != value) or value in (float("inf"), float("-inf")):
        return "a choice value is a text of 1 to 100 characters or a number"
    if kind == "integer" and isinstance(value, int):
        return None
    return None if kind == "number" else "a choice must match the option type"


def _leaf_problem(command: str, option: CommandOption) -> str | None:
    kind = option["type"]
    if option.get("options"):
        return f"option {option['name']} of {command} cannot hold options"
    choices = option.get("choices", [])
    if choices:
        if kind not in CHOICE_TYPES:
            return f"option {option['name']} of {command} cannot offer choices"
        if option.get("autocomplete", False):
            return f"option {option['name']} of {command} cannot offer both choices and autocomplete"
        if len(choices) > Limits.COMMAND_CHOICES:
            return f"option {option['name']} of {command} offers at most {Limits.COMMAND_CHOICES} choices"
        for index, choice in enumerate(choices):
            problem = _choice_problem(kind, choice)
            if problem is not None:
                return f"option {option['name']} of {command}: {problem}"
            if any(earlier["name"] == choice["name"] or earlier["value"] == choice["value"] for earlier in choices[:index]):
                return f"option {option['name']} repeats a choice"
    if option.get("autocomplete", False) and kind not in CHOICE_TYPES:
        return f"option {option['name']} of {command} cannot use autocomplete"
    minimum = option.get("min_value")
    maximum = option.get("max_value")
    if minimum is not None or maximum is not None:
        if kind not in ("integer", "number"):
            return f"only numbers take min_value and max_value ({option['name']})"
        integral = all(value is None or kind != "integer" or isinstance(value, int) for value in (minimum, maximum))
        ordered = minimum is None or maximum is None or minimum <= maximum
        if not integral or not ordered:
            return f"option {option['name']} needs min_value <= max_value of its type"
    if "min_length" in option or "max_length" in option:
        if kind != "string":
            return f"only texts take min_length and max_length ({option['name']})"
        top = option.get("max_length", Limits.COMMAND_OPTION_LENGTH)
        bottom = option.get("min_length", 0)
        if top == 0 or top > Limits.COMMAND_OPTION_LENGTH or bottom > top or bottom < 0:
            return f"option {option['name']} needs 0 <= min_length <= max_length <= 1000"
    return None


def _named_problem(command: str, options: Sequence[CommandOption]) -> str | None:
    for index, option in enumerate(options):
        if not NAME_PATTERN.fullmatch(option["name"]) or not _described(option["description"]):
            return f"option {option['name']!r} of {command} needs a valid name and a description"
        if any(earlier["name"] == option["name"] for earlier in options[:index]):
            return f"option {option['name']} appears twice in {command}"
    return None


def _branching(kind: str) -> bool:
    return kind in ("subcommand", "subcommand_group")


def _leaves_problem(command: str, options: Sequence[CommandOption]) -> str | None:
    if len(options) > Limits.COMMAND_OPTIONS:
        return f"{command} cannot have more than {Limits.COMMAND_OPTIONS} options"
    named = _named_problem(command, options)
    if named is not None:
        return named
    optional_seen = False
    for option in options:
        if _branching(option["type"]):
            return f"{option['name']} cannot be nested at this depth in {command}"
        problem = _leaf_problem(command, option)
        if problem is not None:
            return problem
        required = option.get("required", False)
        if required and optional_seen:
            return f"required options of {command} must come before optional ones"
        optional_seen = optional_seen or not required
    return None


def _branches_problem(command: str, options: Sequence[CommandOption], depth: int) -> str | None:
    if len(options) > Limits.COMMAND_SUBCOMMANDS:
        return f"{command} cannot have more than {Limits.COMMAND_SUBCOMMANDS} subcommands"
    named = _named_problem(command, options)
    if named is not None:
        return named
    for option in options:
        decorated = any(key in option for key in ("min_value", "max_value", "min_length", "max_length"))
        if option.get("required", False) or option.get("choices") or option.get("autocomplete", False) or decorated:
            return f"subcommand {option['name']} of {command} takes only a name, a description and options"
        path = f"{command} {option['name']}"
        inner = option.get("options", [])
        if option["type"] == "subcommand":
            problem = _leaves_problem(path, inner)
        elif option["type"] == "subcommand_group" and depth == 0:
            if not inner or any(entry["type"] != "subcommand" for entry in inner):
                problem = f"group {path} holds subcommands only"
            else:
                problem = _branches_problem(path, inner, depth + 1)
        else:
            problem = f"{path} mixes subcommands with ordinary options"
        if problem is not None:
            return problem
    return None


def is_context_menu_name(name: str) -> bool:
    return 1 <= len(name) <= Limits.COMMAND_NAME and name.strip() == name and _control_free(name, False)


def _permissions_problem(spec: CommandSpec) -> str | None:
    bits = spec.get("default_member_permissions")
    if bits is None:
        return None
    if isinstance(bits, bool) or bits < 0:
        return f"default_member_permissions of {spec['name']} must be a non-negative integer"
    return None


def _context_problem(spec: CommandSpec) -> str | None:
    if not is_context_menu_name(spec["name"]):
        return f"context menu name {spec['name']!r} must be 1 to 32 characters without surrounding spaces"
    if spec.get("description", "") or spec.get("options", []):
        return f"context menu {spec['name']} takes neither a description nor options"
    return _permissions_problem(spec)


INTERACTION_CONTEXTS: tuple[InteractionContext, ...] = ("guild", "bot_dm", "private_channel")

INTEGRATION_TYPES: tuple[IntegrationType, ...] = ("guild_install", "user_install")


def _integration_problem(spec: CommandSpec) -> str | None:
    types = spec.get("integration_types")
    if types is None:
        return None
    if not types:
        return f"{spec['name']} lists no installation: give guild_install, user_install or both"
    if len(set(types)) != len(types):
        return f"{spec['name']} lists an installation twice"
    unknown = [kind for kind in types if kind not in INTEGRATION_TYPES]
    if unknown:
        return f"{spec['name']} lists an unknown installation {unknown[0]!r}: use guild_install or user_install"
    if "private_channel" in spec.get("contexts", []) and "user_install" not in types:
        return f"{spec['name']} runs in private conversations only when a person can install it"
    return None


def _contexts_problem(spec: CommandSpec) -> str | None:
    contexts = spec.get("contexts")
    if contexts is None:
        return None
    if not contexts:
        return f"{spec['name']} lists no context: give guild, private_channel or both"
    if len(set(contexts)) != len(contexts):
        return f"{spec['name']} lists a context twice"
    unknown = [context for context in contexts if context not in INTERACTION_CONTEXTS]
    if unknown:
        return f"{spec['name']} lists an unknown context {unknown[0]!r}: use guild, private_channel or bot_dm"
    if spec.get("type", 1) != 1 and "bot_dm" in contexts:
        return f"the context menu {spec['name']} cannot run in direct messages"
    return None


def command_problem(spec: CommandSpec) -> str | None:
    kind = spec.get("type", 1)
    if kind not in (1, 2, 3):
        return f"command type of {spec['name']} must be 1 (slash), 2 (user menu) or 3 (message menu)"
    contexts = _contexts_problem(spec) or _integration_problem(spec)
    if contexts is not None:
        return contexts
    if kind != 1:
        return _context_problem(spec)
    permissions = _permissions_problem(spec)
    if permissions is not None:
        return permissions
    if not NAME_PATTERN.fullmatch(spec["name"]):
        return f"command name {spec['name']!r} must be 1 to 32 lowercase letters, digits, '-' or '_'"
    if not _described(spec["description"]):
        return f"command {spec['name']} needs a description of 1 to 100 characters"
    options = spec.get("options", [])
    if len(json.dumps(options, ensure_ascii=False).encode("utf-8")) > Limits.COMMAND_OPTIONS_JSON_BYTES:
        return f"the options of {spec['name']} exceed {Limits.COMMAND_OPTIONS_JSON_BYTES} bytes"
    if any(_branching(option["type"]) for option in options):
        return _branches_problem(spec["name"], options, 0)
    return _leaves_problem(spec["name"], options)


_TYPE_LABELS = {1: "slash command", 2: "user context menu", 3: "message context menu"}


def validate_commands(specs: Sequence[CommandSpec]) -> list[CommandSpec]:
    counts: dict[int, int] = {}
    names: set[tuple[int, str]] = set()
    for spec in specs:
        problem = command_problem(spec)
        if problem is not None:
            raise BuilderError(problem)
        kind = spec.get("type", 1)
        key = (kind, spec["name"])
        if key in names:
            raise BuilderError(f"the {_TYPE_LABELS.get(kind, 'command')} {spec['name']} is declared twice")
        names.add(key)
        counts[kind] = counts.get(kind, 0) + 1
    if counts.get(1, 0) > Limits.COMMANDS_PER_APPLICATION:
        raise BuilderError(f"an application registers at most {Limits.COMMANDS_PER_APPLICATION} slash commands")
    for kind in (2, 3):
        if counts.get(kind, 0) > Limits.CONTEXT_MENUS_PER_TYPE:
            raise BuilderError(f"an application registers at most {Limits.CONTEXT_MENUS_PER_TYPE} {_TYPE_LABELS[kind]}s per scope")
    return copy.deepcopy(list(specs))


ContextMenuType = Literal["user", "message"]


def _menu_type(kind: ContextMenuType | int) -> Literal[2, 3]:
    if kind in ("user", 2):
        return 2
    if kind in ("message", 3):
        return 3
    raise BuilderError(f"a context menu is of type user (2) or message (3), got {kind!r}")


def _member_permissions(bits: int | None) -> int | None:
    if bits is None:
        return None
    if isinstance(bits, bool) or bits < 0:
        raise BuilderError("default member permissions are a non-negative integer of permission bits, or None for everyone")
    return bits


class ContextMenuCommandBuilder:
    def __init__(
        self,
        name: str,
        kind: ContextMenuType | int = "user",
        *,
        default_member_permissions: int | None = None,
        contexts: Sequence[InteractionContext] | None = None,
        integration_types: Sequence[IntegrationType] | None = None,
    ) -> None:
        self.kind: Literal[2, 3] = _menu_type(kind)
        self.name = ""
        self.set_name(name)
        self.default_member_permissions = _member_permissions(default_member_permissions)
        self.contexts: list[InteractionContext] | None = None if contexts is None else list(contexts)
        self.integration_types: list[IntegrationType] | None = None if integration_types is None else list(integration_types)

    @classmethod
    def user(cls, name: str, *, default_member_permissions: int | None = None) -> ContextMenuCommandBuilder:
        return cls(name, "user", default_member_permissions=default_member_permissions)

    @classmethod
    def message(cls, name: str, *, default_member_permissions: int | None = None) -> ContextMenuCommandBuilder:
        return cls(name, "message", default_member_permissions=default_member_permissions)

    def set_name(self, name: str) -> Self:
        if not is_context_menu_name(name):
            raise BuilderError(f"a context menu name holds 1 to {Limits.COMMAND_NAME} characters without surrounding spaces, got {name!r}")
        self.name = name
        return self

    def set_type(self, kind: ContextMenuType | int) -> Self:
        self.kind = _menu_type(kind)
        return self

    def set_default_member_permissions(self, bits: int | None) -> Self:
        self.default_member_permissions = _member_permissions(bits)
        return self

    def set_contexts(self, contexts: Sequence[InteractionContext] | None) -> Self:
        self.contexts = None if contexts is None else list(contexts)
        return self

    def set_integration_types(self, types: Sequence[IntegrationType] | None) -> Self:
        self.integration_types = None if types is None else list(types)
        return self

    def to_dict(self) -> CommandSpec:
        spec: CommandSpec = {"name": self.name, "description": "", "type": self.kind}
        if self.default_member_permissions is not None:
            spec["default_member_permissions"] = self.default_member_permissions
        if self.contexts is not None:
            spec["contexts"] = list(self.contexts)
        if self.integration_types is not None:
            spec["integration_types"] = list(self.integration_types)
        problem = command_problem(spec)
        if problem is not None:
            raise BuilderError(problem)
        return spec


ChoiceInput = CommandChoice | tuple[str, str | int | float]


class _OptionHolder:
    def __init__(self, name: str, description: str) -> None:
        self.name = _command_name(name)
        self.description = _command_description(description)
        self.options: list[CommandOption] = []

    def _add(
        self,
        kind: CommandOptionType,
        name: str,
        description: str,
        *,
        required: bool = False,
        choices: Iterable[ChoiceInput] | None = None,
        autocomplete: bool = False,
        min_value: int | float | None = None,
        max_value: int | float | None = None,
        min_length: int | None = None,
        max_length: int | None = None,
    ) -> None:
        option: CommandOption = {"name": _command_name(name), "description": _command_description(description), "type": kind}
        if required:
            option["required"] = True
        listed: list[CommandChoice] = [
            {"name": entry[0], "value": entry[1]} if isinstance(entry, tuple) else {"name": entry["name"], "value": entry["value"]} for entry in choices or []
        ]
        if listed:
            option["choices"] = listed
        if autocomplete:
            option["autocomplete"] = True
        if min_value is not None:
            option["min_value"] = min_value
        if max_value is not None:
            option["max_value"] = max_value
        if min_length is not None:
            option["min_length"] = min_length
        if max_length is not None:
            option["max_length"] = max_length
        problem = _leaf_problem(option["name"], option)
        if problem is not None:
            raise BuilderError(problem)
        self.options.append(option)

    def add_string_option(
        self,
        name: str,
        description: str,
        *,
        required: bool = False,
        choices: Iterable[ChoiceInput] | None = None,
        autocomplete: bool = False,
        min_length: int | None = None,
        max_length: int | None = None,
    ) -> Self:
        self._add("string", name, description, required=required, choices=choices, autocomplete=autocomplete, min_length=min_length, max_length=max_length)
        return self

    def add_integer_option(
        self,
        name: str,
        description: str,
        *,
        required: bool = False,
        choices: Iterable[ChoiceInput] | None = None,
        autocomplete: bool = False,
        min_value: int | None = None,
        max_value: int | None = None,
    ) -> Self:
        self._add("integer", name, description, required=required, choices=choices, autocomplete=autocomplete, min_value=min_value, max_value=max_value)
        return self

    def add_number_option(
        self,
        name: str,
        description: str,
        *,
        required: bool = False,
        choices: Iterable[ChoiceInput] | None = None,
        autocomplete: bool = False,
        min_value: float | None = None,
        max_value: float | None = None,
    ) -> Self:
        self._add("number", name, description, required=required, choices=choices, autocomplete=autocomplete, min_value=min_value, max_value=max_value)
        return self

    def add_boolean_option(self, name: str, description: str, *, required: bool = False) -> Self:
        self._add("boolean", name, description, required=required)
        return self

    def add_user_option(self, name: str, description: str, *, required: bool = False) -> Self:
        self._add("user", name, description, required=required)
        return self

    def add_channel_option(self, name: str, description: str, *, required: bool = False) -> Self:
        self._add("channel", name, description, required=required)
        return self

    def add_role_option(self, name: str, description: str, *, required: bool = False) -> Self:
        self._add("role", name, description, required=required)
        return self

    def add_mentionable_option(self, name: str, description: str, *, required: bool = False) -> Self:
        self._add("mentionable", name, description, required=required)
        return self


class SubcommandBuilder(_OptionHolder):
    def to_dict(self) -> CommandOption:
        problem = _leaves_problem(self.name, self.options)
        if problem is not None:
            raise BuilderError(problem)
        option: CommandOption = {"name": self.name, "description": self.description, "type": "subcommand"}
        if self.options:
            option["options"] = copy.deepcopy(self.options)
        return option


class SubcommandGroupBuilder:
    def __init__(self, name: str, description: str, *subcommands: SubcommandBuilder) -> None:
        self.name = _command_name(name)
        self.description = _command_description(description)
        self.subcommands: list[SubcommandBuilder] = list(subcommands)

    def add_subcommand(self, subcommand: SubcommandBuilder) -> SubcommandGroupBuilder:
        self.subcommands.append(subcommand)
        return self

    def to_dict(self) -> CommandOption:
        if not self.subcommands:
            raise BuilderError(f"group {self.name} holds subcommands only")
        return {"name": self.name, "description": self.description, "type": "subcommand_group", "options": [entry.to_dict() for entry in self.subcommands]}


class SlashCommandBuilder(_OptionHolder):
    def __init__(
        self,
        name: str,
        description: str,
        *,
        default_member_permissions: int | None = None,
        contexts: Sequence[InteractionContext] | None = None,
        integration_types: Sequence[IntegrationType] | None = None,
    ) -> None:
        super().__init__(name, description)
        self.integration_types: list[IntegrationType] | None = None if integration_types is None else list(integration_types)
        self.branches: list[SubcommandBuilder | SubcommandGroupBuilder] = []
        self.default_member_permissions = _member_permissions(default_member_permissions)
        self.contexts: list[InteractionContext] | None = None if contexts is None else list(contexts)

    def set_default_member_permissions(self, bits: int | None) -> SlashCommandBuilder:
        self.default_member_permissions = _member_permissions(bits)
        return self

    def set_contexts(self, contexts: Sequence[InteractionContext] | None) -> SlashCommandBuilder:
        self.contexts = None if contexts is None else list(contexts)
        return self

    def set_integration_types(self, types: Sequence[IntegrationType] | None) -> SlashCommandBuilder:
        self.integration_types = None if types is None else list(types)
        return self

    def add_subcommand(self, subcommand: SubcommandBuilder) -> SlashCommandBuilder:
        self.branches.append(subcommand)
        return self

    def add_subcommand_group(self, group: SubcommandGroupBuilder) -> SlashCommandBuilder:
        self.branches.append(group)
        return self

    def to_dict(self) -> CommandSpec:
        if self.branches and self.options:
            raise BuilderError(f"{self.name} mixes subcommands with ordinary options")
        options = [branch.to_dict() for branch in self.branches] if self.branches else copy.deepcopy(self.options)
        spec: CommandSpec = {"name": self.name, "description": self.description}
        if options:
            spec["options"] = options
        if self.default_member_permissions is not None:
            spec["default_member_permissions"] = self.default_member_permissions
        if self.contexts is not None:
            spec["contexts"] = list(self.contexts)
        if self.integration_types is not None:
            spec["integration_types"] = list(self.integration_types)
        problem = command_problem(spec)
        if problem is not None:
            raise BuilderError(problem)
        return spec


Embed = EmbedBuilder
Button = ButtonBuilder
SelectMenu = SelectMenuBuilder
EntitySelect = EntitySelectBuilder
ActionRow = ActionRowBuilder
TextInput = TextInputBuilder
Modal = ModalBuilder
