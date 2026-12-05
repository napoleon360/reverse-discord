from __future__ import annotations

import asyncio
import contextlib
import json
import logging
from collections.abc import Callable
from dataclasses import dataclass

READ_TIMEOUT = 5.0
HEAD_MAX = 8 * 1024
CLOSE_TIMEOUT = 2.0
CRLF = "\r\n"
HEAD_END = (CRLF + CRLF).encode("ascii")
REASONS = {200: "OK", 400: "Bad Request", 404: "Not Found", 405: "Method Not Allowed", 503: "Service Unavailable"}


@dataclass(frozen=True)
class Health:
    ready: bool
    latency_ms: int | None
    guilds: int
    version: str

    @property
    def status(self) -> int:
        return 200 if self.ready else 503

    def payload(self) -> dict[str, object]:
        return {"status": "ok" if self.ready else "unavailable", "latency_ms": self.latency_ms, "guilds": self.guilds, "version": self.version}


Probe = Callable[[], Health]


def response(status: int, body: bytes, *, head_only: bool = False) -> bytes:
    lines = [
        f"HTTP/1.1 {status} {REASONS.get(status, 'Error')}",
        "Content-Type: application/json; charset=utf-8",
        f"Content-Length: {len(body)}",
        "Cache-Control: no-store",
        "Connection: close",
        "",
        "",
    ]
    return CRLF.join(lines).encode("ascii") + (b"" if head_only else body)


def answer(probe: Probe, head: bytes) -> bytes:
    request = head.split(CRLF.encode("ascii"), 1)[0].decode("latin-1").split(" ")
    if len(request) != 3 or not request[2].startswith("HTTP/"):
        return response(400, json.dumps({"error": "bad request"}).encode())
    method, target = request[0], request[1].split("?", 1)[0]
    if target != "/health":
        return response(404, json.dumps({"error": "not found"}).encode())
    if method not in ("GET", "HEAD"):
        return response(405, json.dumps({"error": "method not allowed"}).encode())
    health = probe()
    return response(health.status, json.dumps(health.payload()).encode(), head_only=method == "HEAD")


class HealthServer:
    def __init__(self, probe: Probe, host: str, port: int, logger: logging.Logger | None = None) -> None:
        self._probe = probe
        self.host = host
        self.requested_port = port
        self._log = logger or logging.getLogger("nex.health")
        self._server: asyncio.Server | None = None
        self._writers: set[asyncio.StreamWriter] = set()

    @property
    def port(self) -> int:
        if self._server is None or not self._server.sockets:
            return self.requested_port
        return int(self._server.sockets[0].getsockname()[1])

    @property
    def serving(self) -> bool:
        return self._server is not None and self._server.is_serving()

    async def start(self) -> None:
        self._server = await asyncio.start_server(self._handle, self.host, self.requested_port, limit=HEAD_MAX)
        self._log.info("health check listening on http://%s:%d/health", self.host, self.port)

    async def close(self) -> None:
        server = self._server
        if server is None:
            return
        self._server = None
        server.close()
        for writer in list(self._writers):
            writer.close()
        try:
            await asyncio.wait_for(server.wait_closed(), CLOSE_TIMEOUT)
        except asyncio.TimeoutError:
            self._log.info("health check connections did not close in time")

    async def _handle(self, reader: asyncio.StreamReader, writer: asyncio.StreamWriter) -> None:
        self._writers.add(writer)
        try:
            try:
                head = await asyncio.wait_for(reader.readuntil(HEAD_END), READ_TIMEOUT)
            except (asyncio.TimeoutError, asyncio.IncompleteReadError, asyncio.LimitOverrunError):
                return
            try:
                payload = answer(self._probe, head)
            except Exception:
                self._log.exception("the health probe failed")
                payload = response(503, json.dumps({"status": "unavailable"}).encode())
            writer.write(payload)
            await writer.drain()
        except ConnectionError:
            return
        finally:
            self._writers.discard(writer)
            writer.close()
            with contextlib.suppress(asyncio.TimeoutError, ConnectionError):
                await asyncio.wait_for(writer.wait_closed(), CLOSE_TIMEOUT)
