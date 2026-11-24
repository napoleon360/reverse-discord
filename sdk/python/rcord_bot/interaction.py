from typing import Any
from urllib.parse import quote

from .builders import message_body
from .rest import RestClient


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
        self._rest = rest
        self.answered = False

    @property
    def is_command(self) -> bool:
        return self.data.get("type") == "command"

    @property
    def is_component(self) -> bool:
        return self.data.get("type") == "component"

    @property
    def command_name(self) -> str | None:
        return self.data.get("name") if self.is_command else None

    @property
    def custom_id(self) -> str | None:
        return self.data.get("custom_id") if self.is_component else None

    @property
    def values(self) -> list[str]:
        return list(self.data.get("values", [])) if self.is_component else []

    @property
    def user_name(self) -> str:
        return self.user.get("display_name") or self.user["username"]

    def option(self, name: str) -> Any:
        for option in self.data.get("options", []) if self.is_command else []:
            if option["name"] == name:
                return option["value"]
        return None

    async def _respond(self, kind: str, data: dict[str, Any]) -> dict[str, Any]:
        if self.answered:
            raise RuntimeError(f"interaction {self.id} has already been answered")
        self.answered = True
        return await self._rest.post(
            f"/interactions/{self.id}/{quote(self.token, safe='')}/callback",
            {"type": kind, "data": data},
            auth=False,
        )

    async def reply(self, content: str = "", *, embeds: list[Any] | None = None, components: list[Any] | None = None) -> dict[str, Any]:
        return await self._respond("channel_message", message_body(content, embeds, components))

    async def reply_ephemeral(self, content: str = "", *, embeds: list[Any] | None = None, components: list[Any] | None = None) -> dict[str, Any]:
        return await self._respond("channel_message", {**message_body(content, embeds, components), "ephemeral": True})

    async def update(self, content: str = "", *, embeds: list[Any] | None = None, components: list[Any] | None = None) -> dict[str, Any]:
        if not self.is_component:
            raise RuntimeError("only a component interaction can update its message")
        return await self._respond("update_message", message_body(content, embeds, components))
