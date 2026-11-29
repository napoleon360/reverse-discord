from typing import Any
from urllib.parse import quote

from .builders import message_body
from .rest import RestClient


def _branching(option: dict[str, Any]) -> bool:
    return option.get("type") in ("subcommand", "subcommand_group")


class Interaction:
    def __init__(self, payload: dict[str, Any], rest: RestClient):
        self.id: str = payload["id"]
        self.token: str = payload["token"]
        self.application_id: str = payload["application_id"]
        self.guild_id: str = payload["guild_id"]
        self.channel_id: str = payload["channel_id"]
        self.user: dict[str, Any] = payload["user"]
        self.data: dict[str, Any] = payload["data"]
        self.message: dict[str, Any] | None = payload.get("message")
        self.app_permissions: int = int(payload.get("app_permissions", 0))
        self._rest = rest
        self.answered = False

    @property
    def is_command(self) -> bool:
        return self.data.get("type") == "command"

    @property
    def is_component(self) -> bool:
        return self.data.get("type") == "component"

    @property
    def is_modal_submit(self) -> bool:
        return self.data.get("type") == "modal_submit"

    @property
    def is_autocomplete(self) -> bool:
        return self.data.get("type") == "autocomplete"

    @property
    def command_name(self) -> str | None:
        return self.data.get("name") if self.is_command or self.is_autocomplete else None

    @property
    def custom_id(self) -> str | None:
        return self.data.get("custom_id") if self.is_component or self.is_modal_submit else None

    @property
    def values(self) -> list[str]:
        return list(self.data.get("values", [])) if self.is_component else []

    @property
    def user_name(self) -> str:
        return self.user.get("display_name") or self.user["username"]

    def _leaves(self) -> list[dict[str, Any]]:
        if not (self.is_command or self.is_autocomplete):
            return []
        options = self.data.get("options", [])
        while len(options) == 1 and _branching(options[0]):
            options = options[0].get("options", [])
        return options

    @property
    def subcommand(self) -> list[str]:
        if not (self.is_command or self.is_autocomplete):
            return []
        path: list[str] = []
        options = self.data.get("options", [])
        while len(options) == 1 and _branching(options[0]):
            path.append(options[0]["name"])
            options = options[0].get("options", [])
        return path

    def option(self, name: str) -> Any:
        for option in self._leaves():
            if option["name"] == name:
                return option.get("value")
        return None

    @property
    def focused(self) -> tuple[str, str] | None:
        for option in self._leaves():
            if option.get("focused"):
                return option["name"], str(option.get("value") or "")
        return None

    def field(self, custom_id: str) -> str | None:
        for entry in self.data.get("fields", []) if self.is_modal_submit else []:
            if entry["custom_id"] == custom_id:
                return entry["value"]
        return None

    @property
    def fields(self) -> dict[str, str]:
        return {entry["custom_id"]: entry["value"] for entry in self.data.get("fields", [])} if self.is_modal_submit else {}

    def _path(self, rest: str) -> str:
        return f"/interactions/{self.id}/{quote(self.token, safe='')}/{rest}"

    async def _callback(self, body: dict[str, Any]) -> Any:
        if self.answered:
            raise RuntimeError(f"interaction {self.id} has already been answered")
        self.answered = True
        return await self._rest.post(self._path("callback"), body, auth=False)

    async def _respond(self, kind: str, data: dict[str, Any]) -> dict[str, Any]:
        return await self._callback({"type": kind, "data": data})

    async def reply(self, content: str = "", *, embeds: list[Any] | None = None, components: list[Any] | None = None) -> dict[str, Any]:
        return await self._respond("channel_message", message_body(content, embeds, components))

    async def reply_ephemeral(self, content: str = "", *, embeds: list[Any] | None = None, components: list[Any] | None = None) -> dict[str, Any]:
        return await self._respond("channel_message", {**message_body(content, embeds, components), "ephemeral": True})

    async def update(self, content: str = "", *, embeds: list[Any] | None = None, components: list[Any] | None = None) -> dict[str, Any]:
        if self.message is None and not self.is_modal_submit:
            raise RuntimeError("only a component or a modal opened from a message can update it")
        return await self._respond("update_message", message_body(content, embeds, components))

    async def defer(self, *, ephemeral: bool = False) -> dict[str, Any]:
        return await self._callback({"type": "deferred_channel_message", "data": {"ephemeral": True} if ephemeral else {}})

    async def defer_update(self) -> Any:
        return await self._callback({"type": "deferred_update_message"})

    async def show_modal(self, modal: Any) -> Any:
        if self.is_modal_submit:
            raise RuntimeError("a modal submission cannot open another modal")
        data = modal.to_dict() if hasattr(modal, "to_dict") else dict(modal)
        return await self._callback({"type": "modal", "data": data})

    async def autocomplete(self, choices: list[dict[str, Any]]) -> Any:
        if not self.is_autocomplete:
            raise RuntimeError("only an autocomplete interaction answers with choices")
        return await self._callback({"type": "autocomplete_result", "data": {"choices": list(choices)[:25]}})

    async def edit_reply(self, content: str = "", *, embeds: list[Any] | None = None, components: list[Any] | None = None) -> dict[str, Any]:
        return await self._rest.patch(self._path("messages/@original"), message_body(content, embeds, components), auth=False)

    async def delete_reply(self) -> Any:
        return await self._rest.delete(self._path("messages/@original"), auth=False)

    async def follow_up(self, content: str = "", *, embeds: list[Any] | None = None, components: list[Any] | None = None, ephemeral: bool = False) -> dict[str, Any]:
        body = message_body(content, embeds, components)
        if ephemeral:
            body["ephemeral"] = True
        return await self._rest.post(self._path("followups"), body, auth=False)

    async def edit_follow_up(self, message_id: str, content: str = "", *, embeds: list[Any] | None = None, components: list[Any] | None = None) -> dict[str, Any]:
        return await self._rest.patch(self._path(f"messages/{message_id}"), message_body(content, embeds, components), auth=False)

    async def delete_follow_up(self, message_id: str) -> Any:
        return await self._rest.delete(self._path(f"messages/{message_id}"), auth=False)
