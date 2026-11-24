import asyncio
import inspect
import logging
from collections.abc import Callable
from typing import Any

from .builders import message_body
from .constants import DEFAULT_INTENTS, gateway_url_of, is_cleartext_remote
from .gateway import Connector, GatewayConnection
from .interaction import Interaction
from .rest import RestClient

Listener = Callable[[Any], Any]


class RcordBot:
    def __init__(
        self,
        token: str,
        base_url: str,
        *,
        intents: int = DEFAULT_INTENTS,
        gateway_url: str | None = None,
        connect: Connector | None = None,
        logger: logging.Logger | None = None,
    ):
        if not token.strip():
            raise ValueError("a bot token is required")
        self.log = logger or logging.getLogger("rcord_bot")
        self.rest = RestClient(base_url, token)
        if is_cleartext_remote(self.rest.base_url):
            self.log.warning("%s is not loopback: rcord only accepts https:// and wss:// from another machine", self.rest.base_url)
        self.user: dict[str, Any] | None = None
        self.application_id: str | None = None
        self._listeners: dict[str, list[Listener]] = {}
        self._tasks: set[asyncio.Task[Any]] = set()
        self._gateway = GatewayConnection(
            gateway_url or gateway_url_of(base_url),
            token.strip(),
            intents,
            self._dispatch,
            connect=connect,
            logger=self.log,
        )

    def on(self, event: str) -> Callable[[Listener], Listener]:
        def register(listener: Listener) -> Listener:
            self._listeners.setdefault(event, []).append(listener)
            return listener

        return register

    def on_ready(self, listener: Listener) -> Listener:
        return self.on("READY")(listener)

    def on_message(self, listener: Listener) -> Listener:
        return self.on("MESSAGE_CREATE")(listener)

    def on_interaction(self, listener: Listener) -> Listener:
        return self.on("INTERACTION_CREATE")(listener)

    async def register_commands(self, commands: list[dict[str, Any]], guild_id: str | None = None) -> list[dict[str, Any]]:
        if self.application_id is None:
            raise RuntimeError("register_commands needs the application id: call it from on_ready")
        return await self.rest.put(f"/applications/{self.application_id}/commands", commands, query={"guild_id": guild_id})

    async def send_message(self, channel_id: str, content: str = "", *, embeds: list[Any] | None = None, components: list[Any] | None = None, reply_to: str | None = None) -> dict[str, Any]:
        body = message_body(content, embeds, components)
        payload: dict[str, Any] = {"content": body["content"]}
        if body["embeds"]:
            payload["embeds"] = body["embeds"]
        if body["components"]:
            payload["components"] = body["components"]
        if reply_to is not None:
            payload["reply_to"] = reply_to
        return await self.rest.post(f"/channels/{channel_id}/messages", payload)

    def _spawn(self, listener: Listener, value: Any, event: str) -> None:
        async def guarded() -> None:
            try:
                outcome = listener(value)
                if inspect.isawaitable(outcome):
                    await outcome
            except Exception:
                self.log.exception("listener for %s failed", event)

        task = asyncio.get_running_loop().create_task(guarded())
        self._tasks.add(task)
        task.add_done_callback(self._tasks.discard)

    def _dispatch(self, event: str, data: Any) -> None:
        value = data
        if event == "READY":
            self.user = data.get("user")
            self.application_id = (data.get("application") or {}).get("id")
            self.log.info("connected as %s", (self.user or {}).get("username"))
        elif event == "INTERACTION_CREATE":
            value = Interaction(data, self.rest)
        for listener in self._listeners.get(event, []):
            self._spawn(listener, value, event)

    async def start(self) -> None:
        await self._gateway.run()

    def stop(self) -> None:
        self._gateway.stop()

    def run(self) -> None:
        try:
            asyncio.run(self.start())
        except KeyboardInterrupt:
            self.stop()
