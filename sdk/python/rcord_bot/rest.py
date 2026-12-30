from __future__ import annotations

import asyncio
import http.client
import json
import re
import time
import urllib.error
import urllib.request
from collections import deque
from collections.abc import Callable, Mapping, Sequence
from dataclasses import dataclass
from typing import Any, cast
from urllib.parse import quote, urlencode

from .constants import (
    API_PREFIX,
    AUDIT_REASON_MAX,
    ErrorCodes,
    RateLimits,
    has_dot_segment,
    normalize_base_url,
    redact_path,
    require_secure_transport,
    webhook_secret_of,
)
from .errors import BuilderError, RcordApiError, RcordNetworkError, api_error
from .files import PreparedFile, multipart_body

RETRY_FLOOR = 0.5
RETRY_CEILING = 30.0
IDEMPOTENT = frozenset({"GET", "PUT", "PATCH", "DELETE", "HEAD"})
TRANSIENT = frozenset({502, 503, 504})

QueryValue = str | int | float | bool | None
Transport = Callable[[str, str, bytes | None, dict[str, str], float], tuple[int, dict[str, str], str]]


def _seconds(value: object) -> float | None:
    if isinstance(value, bool):
        return None
    if isinstance(value, (int, float)) and value >= 0:
        return float(value)
    if isinstance(value, str) and re.fullmatch(r"\d+(\.\d+)?", value.strip()):
        return float(value.strip())
    return None


def announced_wait(body: object, header: str | None) -> float | None:
    from_body = _seconds(cast("dict[str, object]", body).get("retry_after")) if isinstance(body, dict) else None
    return from_body if from_body is not None else _seconds(header)


def audit_reason_header(reason: str | None) -> str | None:
    if reason is None:
        return None
    trimmed = reason.strip()
    if not trimmed:
        return None
    if len(trimmed) > AUDIT_REASON_MAX:
        raise BuilderError(f"an audit log reason holds at most {AUDIT_REASON_MAX} characters")
    return quote(trimmed, safe="")


def retry_delay(attempt: int, body: object, header: str | None) -> float:
    announced = announced_wait(body, header)
    chosen = announced if announced is not None else RETRY_FLOOR * 2**attempt
    return min(RETRY_CEILING, max(RETRY_FLOOR, chosen))


@dataclass(frozen=True)
class RateLimit:
    requests: int = RateLimits.BOT_REST_REQUESTS
    window: float = RateLimits.BOT_REST_WINDOW
    margin: float = 0.25
    reserved: int | None = None


@dataclass(frozen=True)
class RateLimitEvent:
    method: str
    path: str
    wait: float
    global_pause: bool
    code: int | None


class SlidingWindow:
    def __init__(self, limit: int, window: float) -> None:
        if limit < 1 or window <= 0:
            raise ValueError("a rate limit needs at least one request per positive window")
        self.limit = limit
        self.window = window
        self._stamps: deque[float] = deque()

    def _prune(self, now: float) -> None:
        while self._stamps and self._stamps[0] <= now - self.window:
            self._stamps.popleft()

    def delay_for(self, now: float, limit: int | None = None) -> float:
        self._prune(now)
        allowed = max(1, min(self.limit if limit is None else limit, self.limit))
        if len(self._stamps) < allowed:
            return 0.0
        oldest = self._stamps[len(self._stamps) - allowed]
        return max(0.0, oldest + self.window - now)

    def record(self, now: float) -> None:
        self._prune(now)
        self._stamps.append(now)

    @property
    def used(self) -> int:
        return len(self._stamps)


class _RefuseRedirects(urllib.request.HTTPRedirectHandler):
    def redirect_request(
        self,
        req: urllib.request.Request,
        fp: Any,
        code: int,
        msg: str,
        headers: Any,
        newurl: str,
    ) -> urllib.request.Request | None:
        return None


_OPENER = urllib.request.build_opener(_RefuseRedirects)


def _urllib_transport(method: str, url: str, data: bytes | None, headers: dict[str, str], timeout: float) -> tuple[int, dict[str, str], str]:
    request = urllib.request.Request(url, data=data, headers=headers, method=method)
    try:
        with _OPENER.open(request, timeout=timeout) as response:
            status: int = response.status
            received = {key.lower(): value for key, value in response.headers.items()}
            return status, received, response.read().decode("utf-8")
    except urllib.error.HTTPError as error:
        refused = {key.lower(): value for key, value in error.headers.items()}
        return error.code, refused, error.read().decode("utf-8")


def _timed_out(error: BaseException) -> bool:
    if isinstance(error, TimeoutError):
        return True
    if isinstance(error, urllib.error.URLError):
        reason: object = error.reason
        return isinstance(reason, TimeoutError)
    return False


def _detail(parsed: object) -> tuple[int | None, str | None]:
    if not isinstance(parsed, dict):
        return None, None
    mapping = cast("dict[str, object]", parsed)
    code = mapping.get("code")
    message = mapping.get("message")
    return (code if isinstance(code, int) else None), (message if isinstance(message, str) else None)


class RestClient:
    def __init__(
        self,
        base_url: str,
        token: str,
        *,
        max_retries: int = 3,
        timeout: float = 15.0,
        transport: Transport | None = None,
        user_agent: str = "rcord-bot-python/0.3",
        rate_limit: RateLimit | bool = True,
        max_retry_wait: float = 60.0,
        on_rate_limit: Callable[[RateLimitEvent], None] | None = None,
        allow_insecure: bool = False,
    ) -> None:
        self.base_url = normalize_base_url(base_url)
        require_secure_transport(self.base_url, allow_insecure)
        self.api_base = f"{self.base_url}{API_PREFIX}"
        self._token = token.strip()
        self._max_retries = max_retries
        self._timeout = timeout
        self._transport: Transport = transport or _urllib_transport
        self._user_agent = user_agent
        self._max_retry_wait = max_retry_wait
        self._on_rate_limit = on_rate_limit
        limit = RateLimit() if rate_limit is True else rate_limit
        self._window: SlidingWindow | None = None if limit is False else SlidingWindow(limit.requests, limit.window + limit.margin)
        wanted = 0 if limit is False else (limit.requests // 5 if limit.reserved is None else limit.reserved)
        self._reserved = 0 if limit is False else max(0, min(wanted, limit.requests - 1))
        self._blocked_until = 0.0
        self._lock: asyncio.Lock | None = None

    @property
    def blocked_for(self) -> float:
        return max(0.0, self._blocked_until - time.monotonic())

    @property
    def used(self) -> int:
        return 0 if self._window is None else self._window.used

    def url(self, path: str, query: Mapping[str, QueryValue] | None = None) -> str:
        if has_dot_segment(path):
            raise ValueError(f"{redact_path(path)} holds a '.' or '..' segment and would reach another route")
        target = f"{self.api_base}{path if path.startswith('/') else '/' + path}"
        kept: dict[str, str] = {}
        for key, value in (query or {}).items():
            if value is None:
                continue
            kept[key] = ("true" if value else "false") if isinstance(value, bool) else str(value)
        return f"{target}?{urlencode(kept)}" if kept else target

    async def _wait_turn(self, priority: bool) -> None:
        while True:
            now = time.monotonic()
            blocked = self._blocked_until - now
            windowed = 0.0 if self._window is None else self._window.delay_for(now, self._window.limit if priority else self._window.limit - self._reserved)
            wait = max(blocked, windowed)
            if wait <= 0:
                if self._window is not None:
                    self._window.record(now)
                return
            await asyncio.sleep(wait)

    async def _admit(self, priority: bool) -> None:
        if priority:
            await self._wait_turn(True)
            return
        if self._lock is None:
            self._lock = asyncio.Lock()
        async with self._lock:
            await self._wait_turn(False)

    def _block(self, wait: float) -> None:
        self._blocked_until = max(self._blocked_until, time.monotonic() + wait)

    async def request(
        self,
        method: str,
        path: str,
        body: object = None,
        *,
        auth: bool = True,
        query: Mapping[str, QueryValue] | None = None,
        priority: bool = False,
        retries: int | None = None,
        reason: str | None = None,
        files: Sequence[PreparedFile] | None = None,
    ) -> Any:
        headers = {"User-Agent": self._user_agent, "Accept": "application/json"}
        if auth:
            headers["Authorization"] = f"Bot {self._token}"
        data = None
        if files:
            data, content_type = multipart_body({} if body is None else body, files)
            headers["Content-Type"] = content_type
        elif body is not None:
            headers["Content-Type"] = "application/json"
            data = json.dumps(body).encode("utf-8")
        encoded_reason = audit_reason_header(reason)
        if encoded_reason is not None:
            headers["X-Audit-Log-Reason"] = encoded_reason
        target = self.url(path, query)
        shown = redact_path(path)
        secret = webhook_secret_of(path)
        allowed = self._max_retries if retries is None else retries
        idempotent = method in IDEMPOTENT
        attempt = 0
        while True:
            await self._admit(priority)
            try:
                status, response_headers, text = await asyncio.to_thread(self._transport, method, target, data, headers, self._timeout)
            except (urllib.error.URLError, OSError, http.client.HTTPException) as error:
                if idempotent and attempt < allowed:
                    await asyncio.sleep(retry_delay(attempt, None, None))
                    attempt += 1
                    continue
                raise RcordNetworkError(method, shown, _timed_out(error), error, secret) from error
            parsed: Any = text
            if text and "json" in response_headers.get("content-type", ""):
                try:
                    parsed = json.loads(text)
                except json.JSONDecodeError:
                    parsed = text
            if status == 429:
                code, message = _detail(parsed)
                announced = announced_wait(parsed, response_headers.get("retry-after"))
                windowed = 0.0 if self._window is None else self._window.delay_for(time.monotonic())
                wait = max(RETRY_FLOOR, announced if announced is not None else max(windowed, RETRY_FLOOR * 2**attempt))
                global_pause = code not in (ErrorCodes.SLOWMODE, ErrorCodes.DELETIONS_PACED)
                if global_pause:
                    self._block(wait)
                if self._on_rate_limit is not None:
                    self._on_rate_limit(RateLimitEvent(method, shown, wait, global_pause, code))
                if attempt < allowed and wait <= self._max_retry_wait:
                    if not global_pause:
                        await asyncio.sleep(wait)
                    attempt += 1
                    continue
                raise api_error(429, code, message or "rate limited", wait, method=method, path=shown, body=parsed)
            if status in TRANSIENT and idempotent and attempt < allowed:
                await asyncio.sleep(retry_delay(attempt, parsed, response_headers.get("retry-after")))
                attempt += 1
                continue
            if 300 <= status < 400:
                raise RcordApiError(status, None, "the server answered with a redirect, which is never followed with a bot token", None, method=method, path=shown, body=parsed)
            if status >= 400:
                code, message = _detail(parsed)
                raise api_error(status, code, message or f"HTTP {status}", None, method=method, path=shown, body=parsed)
            return parsed

    async def get(self, path: str, *, query: Mapping[str, QueryValue] | None = None, auth: bool = True) -> Any:
        return await self.request("GET", path, auth=auth, query=query)

    async def post(
        self,
        path: str,
        body: object = None,
        *,
        query: Mapping[str, QueryValue] | None = None,
        auth: bool = True,
        priority: bool = False,
        retries: int | None = None,
        reason: str | None = None,
        files: Sequence[PreparedFile] | None = None,
    ) -> Any:
        return await self.request("POST", path, {} if body is None else body, auth=auth, query=query, priority=priority, retries=retries, reason=reason, files=files)

    async def put(self, path: str, body: object = None, *, query: Mapping[str, QueryValue] | None = None, auth: bool = True, reason: str | None = None) -> Any:
        return await self.request("PUT", path, {} if body is None else body, auth=auth, query=query, reason=reason)

    async def patch(
        self,
        path: str,
        body: object = None,
        *,
        query: Mapping[str, QueryValue] | None = None,
        auth: bool = True,
        reason: str | None = None,
        files: Sequence[PreparedFile] | None = None,
    ) -> Any:
        return await self.request("PATCH", path, {} if body is None else body, auth=auth, query=query, reason=reason, files=files)

    async def delete(self, path: str, *, query: Mapping[str, QueryValue] | None = None, auth: bool = True, reason: str | None = None) -> Any:
        return await self.request("DELETE", path, auth=auth, query=query, reason=reason)
