import asyncio
import inspect
import logging
from collections.abc import Callable
from typing import Any
from urllib.parse import quote

from .builders import message_body
from .constants import DEFAULT_INTENTS, Opcode, gateway_url_of, is_cleartext_remote
from .errors import RcordApiError
from .gateway import Connector, GatewayConnection
from .interaction import Interaction
from .rest import RestClient
from .voice import VoiceSession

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
        self._token = token.strip()
        self._voice_waiters: list[tuple[str, asyncio.Future[Any]]] = []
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

    async def edit_message(self, channel_id: str, message_id: str, content: str | None = None, *, embeds: list[Any] | None = None, components: list[Any] | None = None) -> dict[str, Any]:
        body = message_body(content or "", embeds, components)
        payload: dict[str, Any] = {}
        if content is not None:
            payload["content"] = content
        if embeds is not None:
            payload["embeds"] = body["embeds"]
        if components is not None:
            payload["components"] = body["components"]
        return await self.rest.patch(f"/channels/{channel_id}/messages/{message_id}", payload)

    async def create_thread(self, channel_id: str, message_id: str, name: str) -> dict[str, Any]:
        return await self.rest.post(f"/channels/{channel_id}/messages/{message_id}/threads", {"name": name})

    async def bulk_delete(self, channel_id: str, message_ids: list[str]) -> Any:
        return await self.rest.post(f"/channels/{channel_id}/messages/bulk-delete", {"messages": list(message_ids)})

    async def member(self, guild_id: str, user_id: str) -> dict[str, Any]:
        return await self.rest.get(f"/guilds/{guild_id}/members/{user_id}")

    async def add_role(self, guild_id: str, user_id: str, role_id: str) -> Any:
        return await self.rest.put(f"/guilds/{guild_id}/members/{user_id}/roles/{role_id}", {})

    async def remove_role(self, guild_id: str, user_id: str, role_id: str) -> Any:
        return await self.rest.delete(f"/guilds/{guild_id}/members/{user_id}/roles/{role_id}")

    async def kick(self, guild_id: str, user_id: str, reason: str | None = None) -> Any:
        return await self.rest.request("DELETE", f"/guilds/{guild_id}/members/{user_id}", None if reason is None else {"reason": reason})

    async def ban(self, guild_id: str, user_id: str, *, reason: str | None = None, delete_message_seconds: int | None = None) -> Any:
        body: dict[str, Any] = {}
        if reason is not None:
            body["reason"] = reason
        if delete_message_seconds is not None:
            body["delete_message_seconds"] = delete_message_seconds
        return await self.rest.put(f"/guilds/{guild_id}/bans/{user_id}", body)

    async def unban(self, guild_id: str, user_id: str) -> Any:
        return await self.rest.delete(f"/guilds/{guild_id}/bans/{user_id}")

    async def timeout(self, guild_id: str, user_id: str, duration_secs: int | None, reason: str | None = None) -> Any:
        body: dict[str, Any] = {"duration_secs": duration_secs}
        if reason is not None:
            body["reason"] = reason
        return await self.rest.patch(f"/guilds/{guild_id}/members/{user_id}/timeout", body)

    async def create_channel(self, guild_id: str, name: str, kind: str = "text", parent_id: str | None = None) -> dict[str, Any]:
        body: dict[str, Any] = {"name": name, "kind": kind}
        if parent_id is not None:
            body["parent_id"] = parent_id
        return await self.rest.post(f"/guilds/{guild_id}/channels", body)

    async def delete_channel(self, channel_id: str) -> Any:
        return await self.rest.delete(f"/channels/{channel_id}")

    async def set_permission(self, channel_id: str, target_id: str, target_kind: str, allow: int, deny: int = 0) -> Any:
        return await self.rest.put(f"/channels/{channel_id}/overwrites/{target_id}", {"target_kind": target_kind, "allow": allow, "deny": deny})

    async def react(self, channel_id: str, message_id: str, emoji: str) -> Any:
        return await self.rest.put(f"/channels/{channel_id}/messages/{message_id}/reactions/{quote(emoji, safe='')}", {})

    async def join_voice(self, guild_id: str, channel_id: str, *, self_mute: bool = False, self_deaf: bool = False, timeout: float = 10.0) -> VoiceSession:
        waiter: asyncio.Future[Any] = asyncio.get_running_loop().create_future()
        entry = (channel_id, waiter)
        self._voice_waiters.append(entry)
        sent = await self._gateway.send(
            Opcode.VOICE_STATE_UPDATE,
            {"guild_id": guild_id, "channel_id": channel_id, "self_mute": self_mute, "self_deaf": self_deaf},
        )
        if not sent:
            self._voice_waiters.remove(entry)
            raise ConnectionError("the gateway is not connected")
        try:
            update = await asyncio.wait_for(waiter, timeout)
        finally:
            if entry in self._voice_waiters:
                self._voice_waiters.remove(entry)
        return await VoiceSession.open(self.rest.base_url, self._token, update, logger=self.log)

    async def leave_voice(self, guild_id: str) -> bool:
        return await self._gateway.send(Opcode.VOICE_STATE_UPDATE, {"guild_id": guild_id, "channel_id": None})

    def _settle_voice(self, event: str, data: dict[str, Any]) -> None:
        match = next((entry for entry in self._voice_waiters if entry[0] == data.get("channel_id")), None)
        entry = match or (self._voice_waiters[0] if self._voice_waiters else None)
        if entry is None:
            return
        self._voice_waiters.remove(entry)
        if entry[1].done():
            return
        if event == "VOICE_SERVER_UPDATE":
            entry[1].set_result(data)
        else:
            entry[1].set_exception(RcordApiError(400, data.get("code"), data.get("message", "voice join refused"), None))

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
        elif event in ("VOICE_SERVER_UPDATE", "VOICE_STATE_REFUSED"):
            self._settle_voice(event, data)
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
