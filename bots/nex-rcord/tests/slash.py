from __future__ import annotations

import logging
import random
from collections.abc import Iterator
from typing import Any, cast

from rcord_bot import Interaction, RcordBot

from nex_rcord.app import REQUESTED_INTENTS
from nex_rcord.cogs import load_cogs
from nex_rcord.core.commands import CommandRegistry, Services
from nex_rcord.core.events import EventHub
from nex_rcord.core.host import Host
from nex_rcord.core.pipeline import MessagePipeline
from nex_rcord.core.translate import TranslationHub

from .support import GUILD, World

CHANNEL = "5000"
DM_CHANNEL = "6000"
PANEL_MESSAGE = "9001"


def quiet() -> logging.Logger:
    logger = logging.getLogger("nex.test.slash")
    logger.disabled = True
    logger.propagate = False
    if not logger.handlers:
        logger.addHandler(logging.NullHandler())
    return logger


class RecordingRest:
    def __init__(self) -> None:
        self.calls: list[tuple[str, str, Any]] = []
        self.uploads: list[Any] = []

    def _message(self) -> Any:
        return {"id": PANEL_MESSAGE, "channel_id": CHANNEL, "author_id": "1", "content": ""}

    async def post(self, path: str, body: Any, **options: Any) -> Any:
        self.calls.append(("POST", path, body))
        self.uploads.extend(options.get("files") or ())
        return self._message()

    async def patch(self, path: str, body: Any, **options: Any) -> Any:
        self.calls.append(("PATCH", path, body))
        self.uploads.extend(options.get("files") or ())
        return self._message()

    async def delete(self, path: str, **_options: Any) -> Any:
        self.calls.append(("DELETE", path, None))
        return None


def walk(node: Any) -> Iterator[dict[str, Any]]:
    if isinstance(node, dict):
        entries = cast("dict[str, Any]", node)
        yield entries
        for value in entries.values():
            yield from walk(value)
    elif isinstance(node, list):
        for value in cast("list[Any]", node):
            yield from walk(value)


class Reply:
    def __init__(self, calls: list[tuple[str, str, Any]], uploads: list[Any] | None = None) -> None:
        self.calls = calls
        self.uploads: list[Any] = uploads or []

    @property
    def kind(self) -> str:
        for method, path, body in reversed(self.calls):
            if method == "POST" and path.endswith("/callback"):
                return str(cast("dict[str, Any]", body).get("type"))
        return ""

    @property
    def body(self) -> dict[str, Any]:
        for method, path, body in reversed(self.calls):
            if method == "DELETE":
                continue
            if path.endswith("/callback"):
                data = cast("dict[str, Any]", body).get("data")
                if isinstance(data, dict) and cast("dict[str, Any]", body).get("type") != "deferred_channel_message":
                    return cast("dict[str, Any]", data)
                continue
            return cast("dict[str, Any]", body)
        return {}

    @property
    def deleted(self) -> bool:
        return any(method == "DELETE" for method, _path, _body in self.calls)

    @property
    def ephemeral(self) -> bool:
        return self.body.get("ephemeral") is True

    @property
    def embeds(self) -> list[dict[str, Any]]:
        return cast("list[dict[str, Any]]", self.body.get("embeds", []))

    @property
    def text(self) -> str:
        parts: list[str] = [str(self.body.get("content", ""))]
        for embed in self.embeds:
            parts.append(str(embed.get("title", "")))
            parts.append(str(embed.get("description", "")))
            for field in embed.get("fields", []):
                parts.append(str(field.get("name", "")))
                parts.append(str(field.get("value", "")))
            footer = embed.get("footer")
            if isinstance(footer, dict):
                parts.append(str(cast("dict[str, Any]", footer).get("text", "")))
        return "\n".join(part for part in parts if part)

    @property
    def components(self) -> list[dict[str, Any]]:
        return [entry for entry in walk(self.body.get("components", [])) if "custom_id" in entry]

    @property
    def custom_ids(self) -> list[str]:
        return [str(entry["custom_id"]) for entry in self.components]

    @property
    def labels(self) -> list[str]:
        return [str(entry.get("label", "")) for entry in self.components if entry.get("type") == "button"]

    def button(self, label: str) -> dict[str, Any]:
        for entry in self.components:
            if entry.get("type") == "button" and entry.get("label") == label:
                return entry
        raise AssertionError(f"no button {label!r} in {self.labels}")

    def control(self, action: str) -> dict[str, Any]:
        for entry in self.components:
            parts = str(entry["custom_id"]).split(":")
            if len(parts) >= 3 and f"{parts[1]}:{parts[2]}" == action:
                return entry
        raise AssertionError(f"no control {action!r} in {self.custom_ids}")

    def option_values(self, action: str) -> list[str]:
        return [str(option["value"]) for option in self.control(action).get("options", [])]


class Panels:
    def __init__(self, world: World | None = None, randomness: random.Random | None = None, *, official: bool = False) -> None:
        self.world = world or World()
        self.services = Services(self.world.store, self.world.catalog, self.world.access, self.world.outbox, self.world.sanctions, TranslationHub(), quiet(), self.world.clock)
        self.registry = CommandRegistry(self.services)
        self.registry.ready = True
        self.registry.official = official
        self.bot = RcordBot("nex-test-token", "http://127.0.0.1:9", intents=REQUESTED_INTENTS, logger=quiet(), allow_insecure=True)
        self.pipeline = MessagePipeline(quiet())
        self.events = EventHub(self.world.clock, quiet())
        self.host = Host(self.services, self.registry, self.pipeline, self.bot, lambda: REQUESTED_INTENTS, events=self.events, randomness=randomness or random.Random(51))
        load_cogs(self.host)
        self.counter = 0

    def close(self) -> None:
        self.world.close()

    async def _run(self, author: str, data: dict[str, Any], message: dict[str, Any] | None = None, *, dm: bool = False) -> Reply:
        self.counter += 1
        rest = RecordingRest()
        payload: Any = {
            "id": str(60_000 + self.counter),
            "token": f"jeton-{self.counter}",
            "application_id": "1",
            "channel_id": DM_CHANNEL if dm else CHANNEL,
            "user": {"id": author, "username": f"membre-{author}"},
            "data": data,
        }
        if dm:
            payload["context"] = "bot_dm"
            payload["dm_id"] = DM_CHANNEL
        else:
            payload["guild_id"] = GUILD
        if message is not None:
            payload["message"] = message
        interaction = Interaction(payload, cast("Any", rest), clock=self.world.clock)
        await self.registry.handle_interaction(interaction)
        return Reply(rest.calls, rest.uploads)

    def _command_data(self, path: str, options: dict[str, object]) -> dict[str, Any]:
        names = path.split(" ")
        leaves: list[dict[str, Any]] = [{"name": name, "type": "string", "value": value} for name, value in options.items() if value is not None]
        nested: list[dict[str, Any]] = leaves
        for depth, name in reversed(list(enumerate(names[1:], start=1))):
            kind = "subcommand" if depth == len(names) - 1 else "subcommand_group"
            nested = [{"name": name, "type": kind, "options": nested}]
        return {"type": "command", "name": names[0], "options": nested}

    async def slash(self, author: str, path: str, **options: object) -> Reply:
        return await self._run(author, self._command_data(path, options))

    async def dm_slash(self, author: str, path: str, **options: object) -> Reply:
        return await self._run(author, self._command_data(path, options), dm=True)

    async def autocomplete(self, author: str, path: str, focused: str, typed: str) -> list[dict[str, Any]]:
        names = path.split(" ")
        nested: list[dict[str, Any]] = [{"name": focused, "type": "string", "value": typed, "focused": True}]
        for depth, name in reversed(list(enumerate(names[1:], start=1))):
            kind = "subcommand" if depth == len(names) - 1 else "subcommand_group"
            nested = [{"name": name, "type": kind, "options": nested}]
        reply = await self._run(author, {"type": "autocomplete", "name": names[0], "options": nested})
        return cast("list[dict[str, Any]]", reply.body.get("choices", []))

    async def message_menu(self, author: str, name: str, message: dict[str, Any]) -> Reply:
        target = str(message["id"])
        data: dict[str, Any] = {"type": "message_command", "name": name, "command_id": "77", "target_id": target, "resolved": {"messages": {target: message}}}
        return await self._run(author, data)

    async def click(self, author: str, custom_id: str, values: list[str] | None = None, *, message_id: str = PANEL_MESSAGE, dm: bool = False) -> Reply:
        data: dict[str, Any] = {"type": "component", "custom_id": custom_id, "component_type": "button" if values is None else "select"}
        if values is not None:
            data["values"] = values
        return await self._run(author, data, {"id": message_id, "channel_id": DM_CHANNEL if dm else CHANNEL, "author_id": "1", "content": ""}, dm=dm)

    async def submit(self, author: str, custom_id: str, fields: dict[str, str], *, dm: bool = False) -> Reply:
        data = {"type": "modal_submit", "custom_id": custom_id, "fields": [{"custom_id": key, "value": value} for key, value in fields.items()]}
        return await self._run(author, data, {"id": PANEL_MESSAGE, "channel_id": DM_CHANNEL if dm else CHANNEL, "author_id": "1", "content": ""}, dm=dm)
