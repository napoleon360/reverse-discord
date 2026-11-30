from __future__ import annotations

import copy
import time
from collections.abc import Iterable, Mapping, Sequence
from typing import Any, Literal, cast
from urllib.parse import quote

from .builders import EmbedInput, ModalBuilder, RowInput, message_body
from .constants import RateLimits
from .models import CommandChoice, InteractionKind, InteractionPayload, JsonObject, Message, ModalSpec, ResolvedOption, User
from .rest import RestClient

InteractionState = Literal["pending", "replied", "deferred", "updated", "modal", "autocompleted"]


def _branching(option: ResolvedOption) -> bool:
    return option.get("type") in ("subcommand", "subcommand_group")


class Interaction:
    def __init__(self, payload: InteractionPayload, rest: RestClient) -> None:
        self.id: str = payload["id"]
        self.token: str = payload["token"]
        self.application_id: str = payload["application_id"]
        self.guild_id: str = payload["guild_id"]
        self.channel_id: str = payload["channel_id"]
        self.user: User = payload["user"]
        self.data: JsonObject = payload["data"]
        self.message: Message | None = payload.get("message")
        self.app_permissions: int = int(payload.get("app_permissions", 0))
        self.received_at = time.monotonic()
        self._rest = rest
        self._state: InteractionState = "pending"
        self._original_edited = False

    @property
    def kind(self) -> InteractionKind:
        return cast("InteractionKind", self.data.get("type"))

    @property
    def is_command(self) -> bool:
        return self.kind == "command"

    @property
    def is_component(self) -> bool:
        return self.kind == "component"

    @property
    def is_button(self) -> bool:
        return self.kind == "component" and self.data.get("component_type") == "button"

    @property
    def is_select_menu(self) -> bool:
        return self.kind == "component" and self.data.get("component_type") != "button"

    @property
    def is_modal_submit(self) -> bool:
        return self.kind == "modal_submit"

    @property
    def is_autocomplete(self) -> bool:
        return self.kind == "autocomplete"

    @property
    def state(self) -> InteractionState:
        return self._state

    @property
    def answered(self) -> bool:
        return self._state != "pending"

    @property
    def deferred(self) -> bool:
        return self._state == "deferred"

    @property
    def command_name(self) -> str | None:
        name: object = self.data.get("name")
        return name if (self.is_command or self.is_autocomplete) and isinstance(name, str) else None

    @property
    def custom_id(self) -> str | None:
        custom_id: object = self.data.get("custom_id")
        return custom_id if (self.is_component or self.is_modal_submit) and isinstance(custom_id, str) else None

    @property
    def custom_id_parts(self) -> list[str]:
        return (self.custom_id or "").split(":")

    @property
    def values(self) -> list[str]:
        values: object = self.data.get("values", [])
        return [str(entry) for entry in cast("list[object]", values)] if self.is_component and isinstance(values, list) else []

    @property
    def user_name(self) -> str:
        return self.user.get("display_name") or self.user["username"]

    @property
    def expires_in(self) -> float:
        window = RateLimits.INTERACTION_TOKEN_TTL if self.answered else RateLimits.INTERACTION_DEADLINE
        return max(0.0, self.received_at + window - time.monotonic())

    def _options(self) -> list[ResolvedOption]:
        if not (self.is_command or self.is_autocomplete):
            return []
        return cast("list[ResolvedOption]", self.data.get("options", []))

    def _leaves(self) -> list[ResolvedOption]:
        options = self._options()
        while len(options) == 1 and _branching(options[0]):
            options = options[0].get("options", [])
        return options

    @property
    def subcommand(self) -> list[str]:
        path: list[str] = []
        options = self._options()
        while len(options) == 1 and _branching(options[0]):
            path.append(options[0]["name"])
            options = options[0].get("options", [])
        return path

    @property
    def options(self) -> list[ResolvedOption]:
        return copy.deepcopy(self._leaves())

    def option(self, name: str) -> str | int | float | bool | None:
        for option in self._leaves():
            if option["name"] == name:
                return option.get("value")
        return None

    def get_string(self, name: str) -> str | None:
        value = self.option(name)
        return value if isinstance(value, str) else None

    def get_integer(self, name: str) -> int | None:
        value = self.option(name)
        return value if isinstance(value, int) and not isinstance(value, bool) else None

    def get_number(self, name: str) -> float | None:
        value = self.option(name)
        return float(value) if isinstance(value, (int, float)) and not isinstance(value, bool) else None

    def get_boolean(self, name: str) -> bool | None:
        value = self.option(name)
        return value if isinstance(value, bool) else None

    def get_user_id(self, name: str) -> str | None:
        return self.get_string(name)

    def get_channel_id(self, name: str) -> str | None:
        return self.get_string(name)

    def get_role_id(self, name: str) -> str | None:
        return self.get_string(name)

    def require_string(self, name: str) -> str:
        value = self.get_string(name)
        if value is None:
            raise KeyError(f"the option {name} is missing")
        return value

    @property
    def focused(self) -> tuple[str, str] | None:
        for option in self._leaves():
            if option.get("focused"):
                value = option.get("value")
                return option["name"], "" if value is None else str(value)
        return None

    def _fields(self) -> list[Mapping[str, str]]:
        if not self.is_modal_submit:
            return []
        return cast("list[Mapping[str, str]]", self.data.get("fields", []))

    def field(self, custom_id: str) -> str | None:
        for entry in self._fields():
            if entry["custom_id"] == custom_id:
                return entry["value"]
        return None

    def require_field(self, custom_id: str) -> str:
        value = self.field(custom_id)
        if value is None:
            raise KeyError(f"the modal field {custom_id} is missing")
        return value

    @property
    def fields(self) -> dict[str, str]:
        return {entry["custom_id"]: entry["value"] for entry in self._fields()}

    def _path(self, rest: str) -> str:
        return f"/interactions/{self.id}/{quote(self.token, safe='')}/{rest}"

    async def _callback(self, body: JsonObject, next_state: InteractionState) -> Any:
        if self._state != "pending":
            raise RuntimeError(f"interaction {self.id} has already been answered")
        self._state = next_state
        try:
            return await self._rest.post(self._path("callback"), body, auth=False, priority=True, retries=1)
        except Exception:
            self._state = "pending"
            raise

    async def reply(self, content: str = "", *, embeds: Iterable[EmbedInput] | None = None, components: Iterable[RowInput] | None = None) -> Message:
        return await self._callback({"type": "channel_message", "data": message_body(content, embeds, components)}, "replied")

    async def reply_ephemeral(self, content: str = "", *, embeds: Iterable[EmbedInput] | None = None, components: Iterable[RowInput] | None = None) -> Message:
        data = {**message_body(content, embeds, components), "ephemeral": True}
        return await self._callback({"type": "channel_message", "data": data}, "replied")

    async def update(self, content: str = "", *, embeds: Iterable[EmbedInput] | None = None, components: Iterable[RowInput] | None = None) -> Message:
        if self.message is None and not self.is_modal_submit:
            raise RuntimeError("only a component or a modal opened from a message can update it")
        return await self._callback({"type": "update_message", "data": message_body(content, embeds, components)}, "updated")

    async def defer(self, *, ephemeral: bool = False) -> Message:
        data: JsonObject = {"ephemeral": True} if ephemeral else {}
        return await self._callback({"type": "deferred_channel_message", "data": data}, "deferred")

    async def defer_update(self) -> Any:
        return await self._callback({"type": "deferred_update_message"}, "updated")

    async def show_modal(self, modal: ModalBuilder | ModalSpec) -> Any:
        if self.is_modal_submit:
            raise RuntimeError("a modal submission cannot open another modal")
        if self.is_autocomplete:
            raise RuntimeError("an autocomplete interaction answers with choices only")
        data = modal.to_dict() if isinstance(modal, ModalBuilder) else modal
        return await self._callback({"type": "modal", "data": data}, "modal")

    async def autocomplete(self, choices: Sequence[CommandChoice]) -> Any:
        if not self.is_autocomplete:
            raise RuntimeError("only an autocomplete interaction answers with choices")
        return await self._callback({"type": "autocomplete_result", "data": {"choices": list(choices)[:25]}}, "autocompleted")

    async def respond(
        self,
        content: str = "",
        *,
        embeds: Iterable[EmbedInput] | None = None,
        components: Iterable[RowInput] | None = None,
        ephemeral: bool = False,
    ) -> Message:
        if self._state == "pending":
            if ephemeral:
                return await self.reply_ephemeral(content, embeds=embeds, components=components)
            return await self.reply(content, embeds=embeds, components=components)
        if self._state == "deferred" and not self._original_edited:
            return await self.edit_reply(content, embeds=embeds, components=components)
        return await self.follow_up(content, embeds=embeds, components=components, ephemeral=ephemeral)

    async def edit_reply(self, content: str = "", *, embeds: Iterable[EmbedInput] | None = None, components: Iterable[RowInput] | None = None) -> Message:
        edited: Message = await self._rest.patch(self._path("messages/@original"), message_body(content, embeds, components), auth=False)
        self._original_edited = True
        return edited

    async def delete_reply(self) -> Any:
        return await self._rest.delete(self._path("messages/@original"), auth=False)

    async def follow_up(
        self,
        content: str = "",
        *,
        embeds: Iterable[EmbedInput] | None = None,
        components: Iterable[RowInput] | None = None,
        ephemeral: bool = False,
    ) -> Message:
        body = message_body(content, embeds, components)
        if ephemeral:
            body["ephemeral"] = True
        return await self._rest.post(self._path("followups"), body, auth=False)

    async def edit_follow_up(self, message_id: str, content: str = "", *, embeds: Iterable[EmbedInput] | None = None, components: Iterable[RowInput] | None = None) -> Message:
        return await self._rest.patch(self._path(f"messages/{message_id}"), message_body(content, embeds, components), auth=False)

    async def delete_follow_up(self, message_id: str) -> Any:
        return await self._rest.delete(self._path(f"messages/{message_id}"), auth=False)
