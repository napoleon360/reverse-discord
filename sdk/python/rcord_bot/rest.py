import asyncio
import json
import re
import urllib.error
import urllib.request
from collections.abc import Callable
from typing import Any
from urllib.parse import urlencode

from .constants import API_PREFIX, normalize_base_url
from .errors import RcordApiError

RETRY_FLOOR = 0.5
RETRY_CEILING = 30.0


def retry_delay(attempt: int, body: Any, header: str | None) -> float:
    from_body = body.get("retry_after") if isinstance(body, dict) else None
    from_header = float(header) if header is not None and re.fullmatch(r"\d+(\.\d+)?", header.strip()) else None
    chosen = from_body if isinstance(from_body, (int, float)) else from_header
    if chosen is None:
        chosen = RETRY_FLOOR * 2**attempt
    return min(RETRY_CEILING, max(RETRY_FLOOR, float(chosen)))


Transport = Callable[[str, str, bytes | None, dict[str, str], float], tuple[int, dict[str, str], str]]


def _urllib_transport(method: str, url: str, data: bytes | None, headers: dict[str, str], timeout: float) -> tuple[int, dict[str, str], str]:
    request = urllib.request.Request(url, data=data, headers=headers, method=method)
    try:
        with urllib.request.urlopen(request, timeout=timeout) as response:
            return response.status, {key.lower(): value for key, value in response.headers.items()}, response.read().decode("utf-8")
    except urllib.error.HTTPError as error:
        return error.code, {key.lower(): value for key, value in error.headers.items()}, error.read().decode("utf-8")


class RestClient:
    def __init__(self, base_url: str, token: str, *, max_retries: int = 3, timeout: float = 15.0, transport: Transport | None = None, user_agent: str = "rcord-bot-python/0.1"):
        self.base_url = normalize_base_url(base_url)
        self.api_base = f"{self.base_url}{API_PREFIX}"
        self._token = token.strip()
        self._max_retries = max_retries
        self._timeout = timeout
        self._transport = transport or _urllib_transport
        self._user_agent = user_agent

    def url(self, path: str, query: dict[str, str | None] | None = None) -> str:
        target = f"{self.api_base}{path if path.startswith('/') else '/' + path}"
        kept = {key: value for key, value in (query or {}).items() if value is not None}
        return f"{target}?{urlencode(kept)}" if kept else target

    async def request(self, method: str, path: str, body: Any = None, *, auth: bool = True, query: dict[str, str | None] | None = None) -> Any:
        headers = {"User-Agent": self._user_agent, "Accept": "application/json"}
        if auth:
            headers["Authorization"] = f"Bot {self._token}"
        data = None
        if body is not None:
            headers["Content-Type"] = "application/json"
            data = json.dumps(body).encode("utf-8")
        target = self.url(path, query)
        attempt = 0
        while True:
            status, response_headers, text = await asyncio.to_thread(self._transport, method, target, data, headers, self._timeout)
            parsed: Any = text
            if text and "json" in response_headers.get("content-type", ""):
                parsed = json.loads(text)
            if status == 429 and attempt < self._max_retries:
                await asyncio.sleep(retry_delay(attempt, parsed, response_headers.get("retry-after")))
                attempt += 1
                continue
            if status >= 400:
                detail = parsed if isinstance(parsed, dict) else {}
                code = detail.get("code") if isinstance(detail.get("code"), int) else None
                message = detail.get("message") if isinstance(detail.get("message"), str) else f"HTTP {status}"
                wait = retry_delay(attempt, parsed, response_headers.get("retry-after")) if status == 429 else None
                raise RcordApiError(status, code, message, wait)
            return parsed

    async def get(self, path: str, **options: Any) -> Any:
        return await self.request("GET", path, **options)

    async def post(self, path: str, body: Any = None, **options: Any) -> Any:
        return await self.request("POST", path, {} if body is None else body, **options)

    async def put(self, path: str, body: Any = None, **options: Any) -> Any:
        return await self.request("PUT", path, {} if body is None else body, **options)

    async def patch(self, path: str, body: Any = None, **options: Any) -> Any:
        return await self.request("PATCH", path, {} if body is None else body, **options)

    async def delete(self, path: str, **options: Any) -> Any:
        return await self.request("DELETE", path, **options)
