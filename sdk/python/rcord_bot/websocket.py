import asyncio
import base64
import hashlib
import os
import ssl
from urllib.parse import urlsplit

from .errors import HandshakeRefused, WebSocketClosed

GUID = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11"
OP_CONTINUATION = 0x0
OP_TEXT = 0x1
OP_BINARY = 0x2
OP_CLOSE = 0x8
OP_PING = 0x9
OP_PONG = 0xA
ABNORMAL_CLOSURE = 1006
DEFAULT_MAX_SIZE = 1 << 20


def accept_key(key: str) -> str:
    digest = hashlib.sha1((key + GUID).encode("ascii")).digest()
    return base64.b64encode(digest).decode("ascii")


def apply_mask(payload: bytes, mask: bytes) -> bytes:
    if not payload:
        return b""
    repeated = (mask * (len(payload) // 4 + 1))[: len(payload)]
    return (int.from_bytes(payload, "big") ^ int.from_bytes(repeated, "big")).to_bytes(len(payload), "big")


def encode_frame(opcode: int, payload: bytes, mask: bytes | None = None, fin: bool = True) -> bytes:
    first = (0x80 if fin else 0) | opcode
    mask_bit = 0x80 if mask is not None else 0
    length = len(payload)
    if length < 126:
        header = bytes([first, mask_bit | length])
    elif length < 1 << 16:
        header = bytes([first, mask_bit | 126]) + length.to_bytes(2, "big")
    else:
        header = bytes([first, mask_bit | 127]) + length.to_bytes(8, "big")
    if mask is None:
        return header + payload
    return header + mask + apply_mask(payload, mask)


async def read_frame(reader: asyncio.StreamReader, max_size: int = DEFAULT_MAX_SIZE) -> tuple[bool, int, bytes]:
    first, second = await reader.readexactly(2)
    fin = bool(first & 0x80)
    opcode = first & 0x0F
    masked = bool(second & 0x80)
    length = second & 0x7F
    if length == 126:
        length = int.from_bytes(await reader.readexactly(2), "big")
    elif length == 127:
        length = int.from_bytes(await reader.readexactly(8), "big")
    if length > max_size:
        raise WebSocketClosed(1009, "frame too large")
    mask = await reader.readexactly(4) if masked else None
    payload = await reader.readexactly(length) if length else b""
    if mask is not None:
        payload = apply_mask(payload, mask)
    return fin, opcode, payload


def close_payload(code: int, reason: str = "") -> bytes:
    return code.to_bytes(2, "big") + reason.encode("utf-8")[:123]


def parse_close(payload: bytes) -> tuple[int, str]:
    if len(payload) < 2:
        return 1005, ""
    return int.from_bytes(payload[:2], "big"), payload[2:].decode("utf-8", errors="replace")


class WebSocket:
    def __init__(self, reader: asyncio.StreamReader, writer: asyncio.StreamWriter, max_size: int = DEFAULT_MAX_SIZE):
        self._reader = reader
        self._writer = writer
        self._max_size = max_size
        self._send_lock = asyncio.Lock()
        self._close_sent = False
        self.closed: WebSocketClosed | None = None

    @classmethod
    async def connect(cls, url: str, *, timeout: float = 10.0, max_size: int = DEFAULT_MAX_SIZE, user_agent: str = "rcord-bot-python/0.2") -> "WebSocket":
        parts = urlsplit(url)
        if parts.scheme not in ("ws", "wss") or not parts.hostname:
            raise ValueError(f"a gateway address starts with ws:// or wss://, got {url}")
        secure = parts.scheme == "wss"
        port = parts.port or (443 if secure else 80)
        context = ssl.create_default_context() if secure else None
        reader, writer = await asyncio.wait_for(
            asyncio.open_connection(parts.hostname, port, ssl=context, server_hostname=parts.hostname if secure else None),
            timeout,
        )
        key = base64.b64encode(os.urandom(16)).decode("ascii")
        target = (parts.path or "/") + (f"?{parts.query}" if parts.query else "")
        host = parts.netloc.rsplit("@", 1)[-1]
        request = (
            f"GET {target} HTTP/1.1\r\n"
            f"Host: {host}\r\n"
            "Upgrade: websocket\r\n"
            "Connection: Upgrade\r\n"
            f"Sec-WebSocket-Key: {key}\r\n"
            "Sec-WebSocket-Version: 13\r\n"
            f"User-Agent: {user_agent}\r\n\r\n"
        )
        writer.write(request.encode("ascii"))
        await writer.drain()
        try:
            head = await asyncio.wait_for(reader.readuntil(b"\r\n\r\n"), timeout)
        except (asyncio.IncompleteReadError, asyncio.LimitOverrunError) as error:
            writer.close()
            raise ConnectionError("the gateway closed during the handshake") from error
        lines = head.decode("latin-1").split("\r\n")
        status = lines[0].split(" ", 2)
        headers: dict[str, str] = {}
        for line in lines[1:]:
            if ":" in line:
                name, value = line.split(":", 1)
                headers[name.strip().lower()] = value.strip()
        if len(status) < 2 or status[1] != "101":
            writer.close()
            code = int(status[1]) if len(status) > 1 and status[1].isdigit() else 0
            raise HandshakeRefused(code, lines[0])
        if headers.get("sec-websocket-accept") != accept_key(key):
            writer.close()
            raise ConnectionError("the gateway answered with a wrong Sec-WebSocket-Accept")
        return cls(reader, writer, max_size)

    async def _write(self, opcode: int, payload: bytes) -> None:
        async with self._send_lock:
            self._writer.write(encode_frame(opcode, payload, os.urandom(4)))
            await self._writer.drain()

    async def send_bytes(self, data: bytes) -> None:
        if self.closed is not None or self._close_sent:
            raise WebSocketClosed(self.closed.code if self.closed else ABNORMAL_CLOSURE, "socket closing")
        await self._write(OP_BINARY, bytes(data))

    async def send_text(self, text: str) -> None:
        if self.closed is not None or self._close_sent:
            raise WebSocketClosed(self.closed.code if self.closed else ABNORMAL_CLOSURE, "socket closing")
        await self._write(OP_TEXT, text.encode("utf-8"))

    async def recv(self) -> str:
        message = await self.receive()
        return message if isinstance(message, str) else message.decode("utf-8", errors="replace")

    async def receive(self) -> str | bytes:
        fragments: list[bytes] = []
        kind = OP_TEXT
        while True:
            try:
                fin, opcode, payload = await read_frame(self._reader, self._max_size)
            except (asyncio.IncompleteReadError, ConnectionError, OSError) as error:
                self.closed = WebSocketClosed(ABNORMAL_CLOSURE, "connection lost")
                self._writer.close()
                raise self.closed from error
            if opcode == OP_PING:
                await self._write(OP_PONG, payload)
                continue
            if opcode == OP_PONG:
                continue
            if opcode == OP_CLOSE:
                code, reason = parse_close(payload)
                self.closed = WebSocketClosed(code, reason)
                if not self._close_sent:
                    self._close_sent = True
                    try:
                        await self._write(OP_CLOSE, payload[:2])
                    except (ConnectionError, OSError):
                        pass
                self._writer.close()
                raise self.closed
            if opcode in (OP_TEXT, OP_BINARY):
                kind = opcode
            fragments.append(payload)
            if sum(len(fragment) for fragment in fragments) > self._max_size:
                raise WebSocketClosed(1009, "message too large")
            if fin:
                joined = b"".join(fragments)
                return joined if kind == OP_BINARY else joined.decode("utf-8")

    async def close(self, code: int = 1000, reason: str = "") -> None:
        if not self._close_sent and self.closed is None:
            self._close_sent = True
            try:
                await self._write(OP_CLOSE, close_payload(code, reason))
            except (ConnectionError, OSError):
                pass
        self.abort()

    def abort(self) -> None:
        if not self._writer.is_closing():
            self._writer.close()
