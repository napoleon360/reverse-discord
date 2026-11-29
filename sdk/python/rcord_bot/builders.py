from typing import Any

EMBED_TITLE_MAX = 256
EMBED_DESCRIPTION_MAX = 4_096
EMBED_FIELDS_MAX = 25
EMBED_FIELD_NAME_MAX = 256
EMBED_FIELD_VALUE_MAX = 1_024
EMBED_FOOTER_MAX = 2_048
EMBED_TOTAL_MAX = 6_000
ROW_COMPONENTS_MAX = 5
MESSAGE_ROWS_MAX = 5
CUSTOM_ID_MAX = 100
BUTTON_LABEL_MAX = 80
SELECT_OPTIONS_MAX = 25
BUTTON_STYLES = ("primary", "secondary", "success", "danger", "link")


def _bounded(label: str, text: str, limit: int) -> str:
    if not text.strip() or len(text) > limit:
        raise ValueError(f"{label} must hold 1 to {limit} characters")
    return text


def parse_color(color: int | str) -> int:
    value = int(color.lstrip("#"), 16) if isinstance(color, str) else color
    if not 0 <= value <= 0xFFFFFF:
        raise ValueError(f"color must be an RGB value between 0 and 0xFFFFFF, got {color}")
    return value


def embed_length(embed: dict[str, Any]) -> int:
    parts = [embed.get("title"), embed.get("description"), (embed.get("footer") or {}).get("text")]
    for field in embed.get("fields", []):
        parts.extend([field["name"], field["value"]])
    return sum(len(part) for part in parts if part)


class Embed:
    def __init__(self, title: str | None = None, description: str | None = None, color: int | str | None = None):
        self._data: dict[str, Any] = {}
        if title is not None:
            self.set_title(title)
        if description is not None:
            self.set_description(description)
        if color is not None:
            self.set_color(color)

    def set_title(self, title: str) -> "Embed":
        self._data["title"] = _bounded("title", title, EMBED_TITLE_MAX)
        return self

    def set_description(self, description: str) -> "Embed":
        self._data["description"] = _bounded("description", description, EMBED_DESCRIPTION_MAX)
        return self

    def set_url(self, url: str) -> "Embed":
        if not url.startswith("https://"):
            raise ValueError("embed links must use https://")
        self._data["url"] = url
        return self

    def set_color(self, color: int | str) -> "Embed":
        self._data["color"] = parse_color(color)
        return self

    def add_field(self, name: str, value: str, inline: bool = False) -> "Embed":
        fields = self._data.setdefault("fields", [])
        if len(fields) >= EMBED_FIELDS_MAX:
            raise ValueError(f"an embed holds at most {EMBED_FIELDS_MAX} fields")
        fields.append(
            {
                "name": _bounded("field name", name, EMBED_FIELD_NAME_MAX),
                "value": _bounded("field value", value, EMBED_FIELD_VALUE_MAX),
                "inline": inline,
            }
        )
        return self

    def set_author(self, name: str, *, url: str | None = None, icon_url: str | None = None) -> "Embed":
        if "\n" in name or "\r" in name:
            raise ValueError("an embed author fits on one line")
        if url is not None and not url.startswith("https://"):
            raise ValueError("embed links must use https://")
        author: dict[str, Any] = {"name": _bounded("author", name, 256)}
        if url is not None:
            author["url"] = url
        if icon_url is not None:
            author["icon_url"] = icon_url
        self._data["author"] = author
        return self

    def set_image(self, url: str) -> "Embed":
        self._data["image"] = {"url": url}
        return self

    def set_timestamp(self, at_ms: int) -> "Embed":
        if not isinstance(at_ms, int) or at_ms < 0:
            raise ValueError("an embed timestamp is a positive number of Unix milliseconds")
        self._data["timestamp"] = at_ms
        return self

    def set_footer_icon(self, icon_url: str) -> "Embed":
        footer = self._data.get("footer")
        if footer is None:
            raise ValueError("set the footer text before its icon")
        footer["icon_url"] = icon_url
        return self

    def set_footer(self, text: str) -> "Embed":
        self._data["footer"] = {"text": _bounded("footer", text, EMBED_FOOTER_MAX)}
        return self

    def set_thumbnail(self, url: str) -> "Embed":
        self._data["thumbnail"] = {"url": url}
        return self

    def to_dict(self) -> dict[str, Any]:
        if embed_length(self._data) > EMBED_TOTAL_MAX:
            raise ValueError(f"an embed holds at most {EMBED_TOTAL_MAX} characters in total")
        copied = dict(self._data)
        if "fields" in copied:
            copied["fields"] = [dict(field) for field in copied["fields"]]
        return copied


class Button:
    def __init__(
        self,
        style: str = "secondary",
        *,
        label: str | None = None,
        custom_id: str | None = None,
        url: str | None = None,
        emoji: str | None = None,
        disabled: bool = False,
    ):
        if style not in BUTTON_STYLES:
            raise ValueError(f"style must be one of {', '.join(BUTTON_STYLES)}")
        if label is not None:
            _bounded("label", label, BUTTON_LABEL_MAX)
        if custom_id is not None:
            _bounded("custom_id", custom_id, CUSTOM_ID_MAX)
        if url is not None and not url.startswith("https://"):
            raise ValueError("link buttons must use https://")
        self.style = style
        self.label = label
        self.custom_id = custom_id
        self.url = url
        self.emoji = emoji
        self.disabled = disabled

    @classmethod
    def primary(cls, custom_id: str, label: str) -> "Button":
        return cls("primary", custom_id=custom_id, label=label)

    @classmethod
    def secondary(cls, custom_id: str, label: str) -> "Button":
        return cls("secondary", custom_id=custom_id, label=label)

    @classmethod
    def success(cls, custom_id: str, label: str) -> "Button":
        return cls("success", custom_id=custom_id, label=label)

    @classmethod
    def danger(cls, custom_id: str, label: str) -> "Button":
        return cls("danger", custom_id=custom_id, label=label)

    @classmethod
    def link(cls, url: str, label: str) -> "Button":
        return cls("link", url=url, label=label)

    def to_dict(self) -> dict[str, Any]:
        linked = self.style == "link"
        if linked and (self.url is None or self.custom_id is not None):
            raise ValueError("a link button needs a url and no custom_id")
        if not linked and self.custom_id is None:
            raise ValueError("a button needs a custom_id")
        if self.label is None and self.emoji is None:
            raise ValueError("a button needs a label or an emoji")
        data: dict[str, Any] = {"type": "button", "style": self.style}
        for key in ("label", "emoji", "custom_id", "url"):
            value = getattr(self, key)
            if value is not None:
                data[key] = value
        if self.disabled:
            data["disabled"] = True
        return data


class SelectMenu:
    def __init__(self, custom_id: str, *, placeholder: str | None = None, min_values: int = 1, max_values: int = 1):
        self.custom_id = _bounded("custom_id", custom_id, CUSTOM_ID_MAX)
        self.placeholder = placeholder
        self.min_values = min_values
        self.max_values = max_values
        self.options: list[dict[str, Any]] = []

    def add_option(self, label: str, value: str, *, description: str | None = None, default: bool = False) -> "SelectMenu":
        if len(self.options) >= SELECT_OPTIONS_MAX:
            raise ValueError(f"a menu holds at most {SELECT_OPTIONS_MAX} options")
        option: dict[str, Any] = {"label": label, "value": value}
        if description is not None:
            option["description"] = description
        if default:
            option["default"] = True
        self.options.append(option)
        return self

    def to_dict(self) -> dict[str, Any]:
        if not self.options:
            raise ValueError("a menu needs at least one option")
        data: dict[str, Any] = {
            "type": "select",
            "custom_id": self.custom_id,
            "options": [dict(option) for option in self.options],
            "min_values": self.min_values,
            "max_values": self.max_values,
        }
        if self.placeholder is not None:
            data["placeholder"] = self.placeholder
        return data


def _component(part: Any) -> dict[str, Any]:
    return part.to_dict() if hasattr(part, "to_dict") else dict(part)


class ActionRow:
    def __init__(self, *components: Any):
        self.components: list[Any] = list(components)

    def add(self, *components: Any) -> "ActionRow":
        self.components.extend(components)
        return self

    def to_dict(self) -> dict[str, Any]:
        built = [_component(component) for component in self.components]
        if not 1 <= len(built) <= ROW_COMPONENTS_MAX:
            raise ValueError(f"a row holds 1 to {ROW_COMPONENTS_MAX} components")
        if any(component["type"] != "button" for component in built) and len(built) > 1:
            raise ValueError("a menu sits alone in its row")
        return {"components": built}


def message_body(content: str = "", embeds: list[Any] | None = None, components: list[Any] | None = None) -> dict[str, Any]:
    rows = [row.to_dict() if hasattr(row, "to_dict") else dict(row) for row in components or []]
    if len(rows) > MESSAGE_ROWS_MAX:
        raise ValueError(f"a message holds at most {MESSAGE_ROWS_MAX} rows")
    return {
        "content": content,
        "embeds": [embed.to_dict() if hasattr(embed, "to_dict") else dict(embed) for embed in embeds or []],
        "components": rows,
    }


class EntitySelect:
    def __init__(self, kind: str, custom_id: str, *, placeholder: str | None = None, min_values: int = 1, max_values: int = 1):
        if kind not in ("user_select", "role_select", "channel_select"):
            raise ValueError("an entity menu is user_select, role_select or channel_select")
        if not 0 <= min_values <= max_values <= 25 or max_values < 1:
            raise ValueError("a menu picks between 0 and 25 values, min <= max")
        self._data: dict[str, Any] = {"type": kind, "custom_id": _bounded("custom_id", custom_id, 100), "min_values": min_values, "max_values": max_values}
        if placeholder is not None:
            self._data["placeholder"] = _bounded("placeholder", placeholder, 150)

    @classmethod
    def users(cls, custom_id: str, **options: Any) -> "EntitySelect":
        return cls("user_select", custom_id, **options)

    @classmethod
    def roles(cls, custom_id: str, **options: Any) -> "EntitySelect":
        return cls("role_select", custom_id, **options)

    @classmethod
    def channels(cls, custom_id: str, **options: Any) -> "EntitySelect":
        return cls("channel_select", custom_id, **options)

    def to_dict(self) -> dict[str, Any]:
        return dict(self._data)


class TextInput:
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
    ):
        self._data: dict[str, Any] = {
            "custom_id": _bounded("custom_id", custom_id, 100),
            "label": _bounded("label", label, 45),
            "style": "paragraph" if paragraph else "short",
            "required": required,
        }
        if placeholder is not None:
            self._data["placeholder"] = _bounded("placeholder", placeholder, 100)
        if value is not None:
            if len(value) > 4000:
                raise ValueError("a prefilled value holds at most 4000 characters")
            self._data["value"] = value
        if min_length is not None or max_length is not None:
            low = min_length or 0
            high = max_length if max_length is not None else 4000
            if not 0 <= low <= high <= 4000 or high < 1:
                raise ValueError("text input lengths need 0 <= min <= max <= 4000")
            self._data["min_length"] = low
            self._data["max_length"] = high

    def to_dict(self) -> dict[str, Any]:
        return dict(self._data)


class Modal:
    def __init__(self, custom_id: str, title: str, *inputs: Any):
        self.custom_id = _bounded("custom_id", custom_id, 100)
        self.title = _bounded("title", title, 45)
        self.inputs: list[Any] = list(inputs)

    def add(self, *inputs: Any) -> "Modal":
        self.inputs.extend(inputs)
        return self

    def to_dict(self) -> dict[str, Any]:
        built = [_component(entry) for entry in self.inputs]
        if not 1 <= len(built) <= 5:
            raise ValueError("a modal holds 1 to 5 text inputs")
        names = [entry["custom_id"] for entry in built]
        if len(set(names)) != len(names):
            raise ValueError("text inputs need distinct custom_id values")
        return {"custom_id": self.custom_id, "title": self.title, "components": built}
