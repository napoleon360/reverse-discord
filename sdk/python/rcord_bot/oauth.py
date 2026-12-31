from __future__ import annotations

import asyncio
import base64
import hashlib
import hmac
import http.client
import json
import re
import secrets
import time
from collections.abc import Sequence
from dataclasses import dataclass, field
from typing import Literal, NotRequired, TypedDict, cast
from urllib.parse import parse_qs, urlencode, urlsplit

from .constants import API_PREFIX, normalize_base_url, require_secure_transport
from .errors import BuilderError
from .models import Snowflake
from .rest import Transport, urllib_transport

OAuthScope = Literal["identify", "email", "guilds", "guilds.members.read", "bot", "applications.commands"]

OAUTH_SCOPES: tuple[OAuthScope, ...] = ("identify", "email", "guilds", "guilds.members.read", "bot", "applications.commands")

_VERIFIER = re.compile(r"[A-Za-z0-9\-._~]{43,128}")
_CHALLENGE = re.compile(r"[A-Za-z0-9\-_]{43}")
_DIGITS = re.compile(r"[0-9]{1,20}")


@dataclass(frozen=True)
class PkcePair:
    verifier: str = field(repr=False)
    challenge: str
    method: Literal["S256"] = "S256"


@dataclass(frozen=True)
class SignInStart:
    url: str
    state: str = field(repr=False)
    code_verifier: str = field(repr=False)


@dataclass(frozen=True)
class OAuthTokens:
    access_token: str = field(repr=False)
    refresh_token: str = field(repr=False)
    expires_at: float
    scopes: tuple[str, ...]


class OAuthUser(TypedDict):
    id: Snowflake
    username: str
    display_name: str | None
    avatar_url: str | None
    banner_url: str | None
    email: NotRequired[str]
    verified: NotRequired[bool]


class OAuthGuild(TypedDict):
    id: Snowflake
    name: str
    icon_url: str | None
    banner_url: str | None
    owner: bool
    permissions: int


class OAuthMember(TypedDict):
    guild_id: Snowflake
    user_id: Snowflake
    nick: str | None
    role_ids: list[Snowflake]
    joined_at: int


class OAuthError(Exception):
    def __init__(self, status: int, error: str, description: str, retry_after: float | None = None) -> None:
        super().__init__(f"rcord refused the OAuth request: {error}" + (f" ({description})" if description else ""))
        self.status = status
        self.error = error
        self.retry_after = retry_after


def random_token(size: int = 32) -> str:
    return secrets.token_urlsafe(size)


def pkce_pair(verifier: str | None = None) -> PkcePair:
    chosen = secrets.token_urlsafe(48) if verifier is None else verifier
    if _VERIFIER.fullmatch(chosen) is None:
        raise BuilderError("a PKCE code verifier holds 43 to 128 letters, digits, '-', '.', '_' or '~'")
    digest = hashlib.sha256(chosen.encode("ascii")).digest()
    return PkcePair(chosen, base64.urlsafe_b64encode(digest).decode("ascii").rstrip("="))


def _text(value: object) -> str:
    return value if isinstance(value, str) else ""


def _mapping(raw: str) -> dict[str, object]:
    try:
        parsed: object = json.loads(raw) if raw else None
    except ValueError:
        return {}
    return cast("dict[str, object]", parsed) if isinstance(parsed, dict) else {}


def _seconds(value: str | None) -> float | None:
    try:
        wait = float(value) if value is not None else 0.0
    except ValueError:
        return None
    return wait if wait > 0 else None


class OAuthClient:
    def __init__(
        self,
        base_url: str,
        client_id: Snowflake,
        *,
        client_secret: str | None = None,
        redirect_uri: str | None = None,
        transport: Transport | None = None,
        timeout: float = 10.0,
        allow_insecure: bool = False,
    ) -> None:
        self.base_url = normalize_base_url(base_url)
        require_secure_transport(self.base_url, allow_insecure)
        if _DIGITS.fullmatch(client_id) is None:
            raise BuilderError("client_id is the identifier of the application, digits only")
        self.client_id = client_id
        self.redirect_uri = redirect_uri
        self.__secret = client_secret or None
        self._transport: Transport = transport or urllib_transport
        self._timeout = timeout

    def __repr__(self) -> str:
        return f"OAuthClient(base_url={self.base_url!r}, client_id={self.client_id!r}, redirect_uri={self.redirect_uri!r})"

    def __getstate__(self) -> dict[str, object]:
        raise TypeError("an OAuthClient holds a secret and is never serialized")

    @property
    def is_public(self) -> bool:
        return self.__secret is None

    def authorize_url(
        self,
        scopes: Sequence[OAuthScope],
        *,
        state: str | None = None,
        code_challenge: str | None = None,
        code_challenge_method: Literal["S256"] = "S256",
        guild_id: Snowflake | None = None,
        lock_guild: bool = False,
        permissions: int | None = None,
    ) -> str:
        wanted = list(dict.fromkeys(scopes))
        if not wanted:
            raise BuilderError("an authorization asks for at least one scope")
        unknown = [scope for scope in wanted if scope not in OAUTH_SCOPES]
        if unknown:
            raise BuilderError(f"rcord knows no scope {unknown[0]!r}")
        if str(code_challenge_method) != "S256":
            raise BuilderError("rcord only accepts the S256 PKCE method, never plain")
        query: dict[str, str] = {"client_id": self.client_id, "scope": " ".join(wanted)}
        if any(scope not in ("bot", "applications.commands") for scope in wanted):
            if self.redirect_uri is None:
                raise BuilderError("signing in needs the redirect_uri registered for the application")
            if not state:
                raise BuilderError("signing in needs a state: use start(), or an unpredictable value of your own")
            if self.is_public and code_challenge is None:
                raise BuilderError("a public application signs in with PKCE: use start(), or give code_challenge")
            query["response_type"] = "code"
            query["redirect_uri"] = self.redirect_uri
        if state is not None:
            query["state"] = state
        if code_challenge is not None:
            if _CHALLENGE.fullmatch(code_challenge) is None:
                raise BuilderError("code_challenge is the base64url SHA-256 of the verifier, 43 characters")
            query["code_challenge"] = code_challenge
            query["code_challenge_method"] = "S256"
        if guild_id is not None:
            query["guild_id"] = guild_id
            if lock_guild:
                query["disable_guild_select"] = "true"
        if permissions is not None:
            query["permissions"] = str(permissions)
        return f"{self.base_url}/oauth2/authorize?{urlencode(query)}"

    def start(
        self,
        scopes: Sequence[OAuthScope],
        *,
        guild_id: Snowflake | None = None,
        lock_guild: bool = False,
        permissions: int | None = None,
    ) -> SignInStart:
        if all(scope in ("bot", "applications.commands") for scope in scopes):
            raise BuilderError("start() is for signing in: an installation alone is a plain authorize_url()")
        state = random_token()
        pair = pkce_pair()
        url = self.authorize_url(
            scopes,
            state=state,
            code_challenge=pair.challenge,
            guild_id=guild_id,
            lock_guild=lock_guild,
            permissions=permissions,
        )
        return SignInStart(url, state, pair.verifier)

    def read_callback(self, url: str, expected_state: str) -> str:
        query = parse_qs(urlsplit(url).query, keep_blank_values=True)
        state = query.get("state", [""])[0]
        if not expected_state or not hmac.compare_digest(state.encode("utf-8"), expected_state.encode("utf-8")):
            raise OAuthError(400, "invalid_state", "this answer does not belong to the request that was started here")
        if "error" in query:
            raise OAuthError(400, query["error"][0], query.get("error_description", [""])[0])
        code = query.get("code", [""])[0]
        if not code:
            raise OAuthError(400, "invalid_request", "the answer carries no code")
        return code

    async def exchange_code(self, code: str, code_verifier: str | None = None) -> OAuthTokens:
        if self.redirect_uri is None:
            raise BuilderError("exchanging a code needs the redirect_uri of the request")
        fields = {"grant_type": "authorization_code", "code": code, "redirect_uri": self.redirect_uri}
        if code_verifier is not None:
            fields["code_verifier"] = code_verifier
        return await self._tokens(fields)

    async def refresh(self, refresh_token: str, scopes: Sequence[OAuthScope] | None = None) -> OAuthTokens:
        fields = {"grant_type": "refresh_token", "refresh_token": refresh_token}
        if scopes is not None:
            fields["scope"] = " ".join(scopes)
        return await self._tokens(fields)

    async def revoke(self, token: str) -> None:
        await self._form("/oauth2/token/revoke", {"token": token})

    async def user(self, access_token: str) -> OAuthUser:
        return cast("OAuthUser", json.loads(await self._read("/oauth2/users/@me", access_token)))

    async def guilds(self, access_token: str) -> list[OAuthGuild]:
        return cast("list[OAuthGuild]", json.loads(await self._read("/oauth2/users/@me/guilds", access_token)))

    async def member(self, access_token: str, guild_id: Snowflake) -> OAuthMember:
        if _DIGITS.fullmatch(guild_id) is None:
            raise BuilderError("guild_id holds digits only")
        return cast("OAuthMember", json.loads(await self._read(f"/oauth2/users/@me/guilds/{guild_id}/member", access_token)))

    async def _tokens(self, fields: dict[str, str]) -> OAuthTokens:
        asked = time.time()
        answer = _mapping(await self._form("/oauth2/token", fields))
        access = _text(answer.get("access_token"))
        renewal = _text(answer.get("refresh_token"))
        lasts = answer.get("expires_in")
        if not access or not renewal or not isinstance(lasts, (int, float)):
            raise OAuthError(502, "invalid_response", "rcord did not answer with tokens")
        return OAuthTokens(access, renewal, asked + float(lasts), tuple(_text(answer.get("scope")).split()))

    async def _form(self, path: str, fields: dict[str, str]) -> str:
        headers = {"Content-Type": "application/x-www-form-urlencoded", "Accept": "application/json"}
        secret = self.__secret
        body = dict(fields)
        if secret is None:
            body["client_id"] = self.client_id
        else:
            pair = base64.b64encode(f"{self.client_id}:{secret}".encode()).decode("ascii")
            headers["Authorization"] = f"Basic {pair}"
        return await self._send("POST", path, urlencode(body).encode("ascii"), headers, [secret, *fields.values()])

    async def _read(self, path: str, access_token: str) -> str:
        headers = {"Authorization": f"Bearer {access_token}", "Accept": "application/json"}
        return await self._send("GET", path, None, headers, [access_token])

    async def _send(self, method: str, path: str, data: bytes | None, headers: dict[str, str], hidden: Sequence[str | None]) -> str:
        try:
            status, received, raw = await asyncio.to_thread(self._transport, method, f"{self.base_url}{API_PREFIX}{path}", data, headers, self._timeout)
        except (OSError, http.client.HTTPException, UnicodeDecodeError) as error:
            raise OAuthError(0, "unreachable", _cleaned(str(error), hidden)) from None
        if 200 <= status < 300:
            return raw
        refused = _mapping(raw)
        description = _text(refused.get("error_description")) or _text(refused.get("message"))
        raise OAuthError(status, _text(refused.get("error")) or "server_error", _cleaned(description, hidden), _seconds(received.get("retry-after")))


def _cleaned(message: str, hidden: Sequence[str | None]) -> str:
    for secret in hidden:
        if secret is not None and len(secret) >= 8:
            message = message.replace(secret, "***")
    return message
