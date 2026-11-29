import asyncio
import json
import logging
import time
from collections.abc import AsyncIterable, Callable, Iterable
from typing import Any

from .constants import VoiceLimits, is_bot_opus_packet, voice_url_of
from .websocket import WebSocket

Connector = Callable[[str], Any]


class VoiceSession:
    def __init__(self, socket: Any, update: dict[str, Any], logger: logging.Logger):
        self._socket = socket
        self.guild_id: str = update["guild_id"]
        self.channel_id: str = update["channel_id"]
        self.mode: str = update.get("mode", "p2p")
        self.listeners = 0
        self.closed = False
        self._log = logger
        self._reader: asyncio.Task[Any] | None = None

    @classmethod
    async def open(cls, base_url: str, token: str, update: dict[str, Any], *, logger: logging.Logger, connect: Connector | None = None, timeout: float = 10.0) -> "VoiceSession":
        url = voice_url_of(base_url, update["endpoint"])
        socket = await (connect(url) if connect is not None else WebSocket.connect(url, max_size=4096))
        await socket.send_text(json.dumps({"op": "hello", "token": f"Bot {token}", "ticket": update["ticket"]}))
        session = cls(socket, update, logger)
        while True:
            message = json.loads(await asyncio.wait_for(socket.recv(), timeout))
            if message.get("op") == "ready":
                break
            if message.get("op") == "error":
                await socket.close()
                raise ConnectionError(message.get("message") or "voice endpoint refused the session")
        session._reader = asyncio.get_running_loop().create_task(session._listen())
        return session

    async def _listen(self) -> None:
        try:
            while True:
                message = json.loads(await self._socket.recv())
                if message.get("op") == "listeners":
                    self.listeners = int(message.get("count", 0))
                elif message.get("op") == "error":
                    self._log.warning("voice endpoint refused: %s", message.get("message"))
        except Exception:
            self.closed = True

    async def send(self, packet: bytes) -> bool:
        if self.closed or not is_bot_opus_packet(packet):
            return False
        try:
            await self._socket.send_bytes(packet)
        except Exception:
            self.closed = True
            return False
        return True

    async def play(self, packets: Iterable[bytes] | AsyncIterable[bytes]) -> int:
        sent = 0
        index = 0
        started = time.monotonic()

        async def frames() -> Any:
            if hasattr(packets, "__aiter__"):
                async for packet in packets:
                    yield packet
            else:
                for packet in packets:
                    yield packet

        async for packet in frames():
            if self.closed:
                break
            if await self.send(packet):
                sent += 1
            index += 1
            due = started + index * VoiceLimits.FRAME_MS / 1000 - time.monotonic()
            if due > 0:
                await asyncio.sleep(due)
        return sent

    async def close(self) -> None:
        self.closed = True
        if self._reader is not None:
            self._reader.cancel()
        await self._socket.close()
