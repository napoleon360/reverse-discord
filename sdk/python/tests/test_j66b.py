from __future__ import annotations

import base64
import copy
import hashlib
import pickle
import shutil
import unittest
from collections.abc import Callable
from typing import cast
from urllib.parse import parse_qs, urlsplit

from documented import documented_examples, run_example

from rcord_bot import (
    CHANNEL_SCOPED_PERMISSIONS,
    BuilderError,
    ContextMenuCommandBuilder,
    Interaction,
    OAuthClient,
    OAuthError,
    OAuthScope,
    Permissions,
    RcordBot,
    SlashCommandBuilder,
    command_problem,
    pkce_pair,
    validate_commands,
)
from rcord_bot.models import CommandSpec, InteractionPayload
from rcord_bot.rest import Transport

BASE = "http://127.0.0.1:9"
REDIRECT = "http://127.0.0.1:8/retour"
SECRET = "secret-client-de-test-0123456789"
Answer = tuple[int, dict[str, str], str]
Call = tuple[str, str, dict[str, str], dict[str, str]]
NODE = shutil.which("node")


def fields_of(data: bytes | None) -> dict[str, str]:
    return {key: values[0] for key, values in parse_qs((data or b"").decode("ascii")).items()}


def client(transport: Transport | None = None, secret: str | None = SECRET) -> OAuthClient:
    return OAuthClient(BASE, "20", client_secret=secret, redirect_uri=REDIRECT, transport=transport)


def always(status: int, body: str, headers: dict[str, str] | None = None) -> Transport:
    def transport(method: str, url: str, data: bytes | None, sent: dict[str, str], timeout: float) -> Answer:
        return status, headers or {}, body

    return transport


class Instance:
    def __init__(self) -> None:
        self.calls: list[Call] = []
        self.alive: set[str] = set()
        self._challenge = ""
        self._round = 0

    async def accept(self, url: str) -> str:
        asked = parse_qs(urlsplit(url).query)
        self._challenge = asked["code_challenge"][0]
        if asked["code_challenge_method"] != ["S256"]:
            raise AssertionError(url)
        return f"{asked['redirect_uri'][0]}?code=code-unique&state={asked['state'][0]}"

    def transport(self, method: str, url: str, data: bytes | None, headers: dict[str, str], timeout: float) -> Answer:
        path = url.replace(f"{BASE}/api/v1", "")
        fields = fields_of(data)
        self.calls.append((method, path, fields, headers))
        if path == "/oauth2/users/@me":
            return 200, {}, '{"id": "50", "username": "alice", "display_name": null, "avatar_url": null, "banner_url": null}'
        if headers.get("Authorization") != "Basic " + base64.b64encode(f"20:{SECRET}".encode()).decode():
            return 401, {}, '{"error": "invalid_client"}'
        if path == "/oauth2/token/revoke":
            self.alive.discard(fields["token"])
            return 200, {}, "{}"
        if not self._proved(fields):
            return 400, {}, '{"error": "invalid_grant", "error_description": "refused"}'
        self._round += 1
        self.alive.add(f"renouvellement-{self._round}")
        return 200, {}, f'{{"access_token": "acces-{self._round}", "refresh_token": "renouvellement-{self._round}", "expires_in": 604800, "scope": "identify"}}'

    def _proved(self, fields: dict[str, str]) -> bool:
        if fields["grant_type"] == "refresh_token":
            known = fields["refresh_token"] in self.alive
            self.alive.discard(fields["refresh_token"])
            return known
        proof = base64.urlsafe_b64encode(hashlib.sha256(fields["code_verifier"].encode()).digest()).decode().rstrip("=")
        return fields["code"] == "code-unique" and proof == self._challenge


class OAuthHelperTest(unittest.IsolatedAsyncioTestCase):
    def test_a_pkce_pair_follows_rfc_7636_and_only_uses_s256(self) -> None:
        known = pkce_pair("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk")
        self.assertEqual((known.challenge, known.method), ("E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM", "S256"))
        self.assertNotEqual(pkce_pair().verifier, pkce_pair().verifier)
        self.assertNotIn(known.verifier, repr(known))
        with self.assertRaises(BuilderError):
            pkce_pair("trop-court")
        plain = cast("Callable[..., str]", client().authorize_url)
        with self.assertRaisesRegex(BuilderError, "never plain"):
            plain(["identify"], state="s", code_challenge=known.challenge, code_challenge_method="plain")

    def test_the_authorize_address_asks_for_what_is_needed(self) -> None:
        started = client().start(["identify", "guilds", "identify"], guild_id="30", lock_guild=True)
        asked = {key: values[0] for key, values in parse_qs(urlsplit(started.url).query).items()}
        self.assertTrue(started.url.startswith(f"{BASE}/oauth2/authorize?"))
        self.assertEqual((asked["scope"], asked["response_type"], asked["redirect_uri"], asked["state"]), ("identify guilds", "code", REDIRECT, started.state))
        self.assertEqual(asked["code_challenge"], pkce_pair(started.code_verifier).challenge)
        self.assertEqual(asked["disable_guild_select"], "true")
        self.assertNotIn(started.code_verifier, started.url + repr(started))
        self.assertNotIn(SECRET, started.url)
        install = parse_qs(urlsplit(client().authorize_url(["applications.commands"])).query)
        self.assertEqual(sorted(install), ["client_id", "scope"])
        for scopes, state in (([], "s"), (["messages.read"], "s"), (["identify"], None)):
            with self.assertRaises(BuilderError):
                client().authorize_url(cast("list[OAuthScope]", scopes), state=state)
        public = client(secret=None)
        self.assertTrue(public.is_public)
        with self.assertRaisesRegex(BuilderError, "PKCE"):
            public.authorize_url(["identify"], state="s")
        with self.assertRaises(BuilderError):
            client().start(["applications.commands"])
        with self.assertRaises(ValueError):
            OAuthClient("http://rcord.example.org", "20")
        with self.assertRaises(BuilderError):
            OAuthClient(BASE, "20&scope=bot")

    def test_the_answer_is_read_only_when_it_belongs_to_the_request(self) -> None:
        site = client()
        self.assertEqual(site.read_callback(f"{REDIRECT}?code=abc&state=xyz", "xyz"), "abc")
        for address, expected, error in (
            (f"{REDIRECT}?code=abc&state=autre", "xyz", "invalid_state"),
            (f"{REDIRECT}?code=abc", "xyz", "invalid_state"),
            (f"{REDIRECT}?code=abc&state=", "", "invalid_state"),
            (f"{REDIRECT}?error=access_denied&state=xyz", "xyz", "access_denied"),
            (f"{REDIRECT}?state=xyz", "xyz", "invalid_request"),
        ):
            with self.assertRaises(OAuthError) as caught:
                site.read_callback(address, expected)
            self.assertEqual(caught.exception.error, error, address)

    @unittest.skipUnless(NODE is not None, "node reads the examples of devDocs.ts")
    async def test_the_documented_sign_in_runs_as_written(self) -> None:
        instance = Instance()

        def connected(base_url: str, client_id: str, *, client_secret: str | None = None, redirect_uri: str | None = None) -> OAuthClient:
            return OAuthClient(base_url, client_id, client_secret=client_secret, redirect_uri=redirect_uri, transport=instance.transport)

        logged = await run_example(
            documented_examples()["sign-in"],
            {"OAuthClient": connected, "base_url": BASE, "client_id": "20", "client_secret": SECRET, "redirect_uri": REDIRECT, "wait_for_return": instance.accept},
        )
        self.assertEqual(logged, ["Bienvenue alice"])
        self.assertEqual([f"{method} {path}" for method, path, _, _ in instance.calls], ["POST /oauth2/token", "GET /oauth2/users/@me", "POST /oauth2/token", "POST /oauth2/token/revoke"])
        self.assertEqual(instance.alive, set())
        self.assertTrue(all(SECRET not in str(fields) for _, _, fields, _ in instance.calls))
        self.assertEqual(instance.calls[1][3]["Authorization"], "Bearer acces-1")

    async def test_the_secret_and_the_tokens_never_reach_an_error_or_a_copy(self) -> None:
        token = "renouvellement-tres-secret"
        repeated = client(always(400, f'{{"error": "invalid_grant", "error_description": "le secret {SECRET} et le jeton {token}"}}'))
        self.assertNotIn(SECRET, repr(repeated) + str(repeated))
        for copied in (pickle.dumps, copy.deepcopy):
            with self.assertRaises(TypeError):
                copied(repeated)
        with self.assertRaises(OAuthError) as caught:
            await repeated.refresh(token)
        self.assertEqual((caught.exception.status, caught.exception.error), (400, "invalid_grant"))
        self.assertNotIn(SECRET, str(caught.exception) + repr(caught.exception))
        self.assertNotIn(token, str(caught.exception))

        def cut(method: str, url: str, data: bytes | None, headers: dict[str, str], timeout: float) -> Answer:
            raise ConnectionResetError(f"cut while sending {SECRET}")

        with self.assertRaises(OAuthError) as lost:
            await client(cut).revoke("jeton-de-test")
        self.assertEqual(lost.exception.error, "unreachable")
        self.assertNotIn(SECRET, str(lost.exception))
        self.assertTrue(lost.exception.__suppress_context__)
        with self.assertRaises(OAuthError) as slowed:
            await client(always(429, '{"error": "temporarily_unavailable"}', {"retry-after": "7"})).exchange_code("code")
        self.assertEqual((slowed.exception.status, slowed.exception.retry_after), (429, 7.0))
        with self.assertRaises(OAuthError) as strange:
            await client(always(200, "<html>")).exchange_code("code")
        self.assertEqual(strange.exception.error, "invalid_response")

    async def test_a_public_application_proves_itself_with_the_verifier_only(self) -> None:
        calls: list[Call] = []

        def transport(method: str, url: str, data: bytes | None, headers: dict[str, str], timeout: float) -> Answer:
            calls.append((method, url, fields_of(data), headers))
            return 200, {}, '{"access_token": "acces-prive", "refresh_token": "retour-prive", "expires_in": 60, "scope": "identify email"}'

        tokens = await client(transport, None).exchange_code("abc", "v" * 43)
        self.assertEqual(tokens.scopes, ("identify", "email"))
        self.assertNotIn("prive", repr(tokens))
        _, _, fields, headers = calls[0]
        self.assertNotIn("Authorization", headers)
        self.assertEqual(fields, {"client_id": "20", "grant_type": "authorization_code", "code": "abc", "redirect_uri": REDIRECT, "code_verifier": "v" * 43})


class PersonalCommandTest(unittest.IsolatedAsyncioTestCase):
    def test_a_command_says_who_installs_it_and_where_it_runs(self) -> None:
        slash = SlashCommandBuilder("memo", "Note").set_integration_types(["user_install"]).set_contexts(["guild", "private_channel"]).to_dict()
        self.assertEqual((slash.get("integration_types"), slash.get("contexts")), (["user_install"], ["guild", "private_channel"]))
        menu = ContextMenuCommandBuilder.message("Traduire").set_integration_types(["guild_install", "user_install"]).set_contexts(["private_channel"]).to_dict()
        self.assertEqual((menu.get("type"), menu.get("integration_types"), menu.get("contexts")), (3, ["guild_install", "user_install"], ["private_channel"]))
        plain = SlashCommandBuilder("simple", "Sans réglage").to_dict()
        self.assertFalse("contexts" in plain or "integration_types" in plain)
        validate_commands([slash, menu, plain])
        wrong: tuple[dict[str, object], ...] = (
            {"contexts": []},
            {"integration_types": []},
            {"contexts": ["guild", "guild"]},
            {"contexts": ["everywhere"]},
            {"integration_types": ["user"]},
            {"integration_types": ["guild_install"], "contexts": ["private_channel"]},
            {"type": 2, "description": "", "contexts": ["bot_dm"]},
        )
        for changes in wrong:
            spec = cast("CommandSpec", {"name": "memo", "description": "Note", **changes})
            self.assertIsNotNone(command_problem(spec), changes)
        with self.assertRaises(BuilderError):
            ContextMenuCommandBuilder.user("Fiche").set_contexts(["bot_dm"]).to_dict()
        self.assertEqual(Permissions.USE_EXTERNAL_APPS, 1 << 24)
        self.assertTrue(CHANNEL_SCOPED_PERMISSIONS & Permissions.USE_EXTERNAL_APPS)

    @unittest.skipUnless(NODE is not None, "node reads the examples of devDocs.ts")
    async def test_the_documented_personal_command_runs_as_written(self) -> None:
        bodies: list[str] = []

        def transport(method: str, url: str, data: bytes | None, headers: dict[str, str], timeout: float) -> Answer:
            bodies.append((data or b"").decode("utf-8"))
            return 200, {}, '{"id": "1", "channel_id": "40", "author_id": "20", "content": ""}'

        bot = RcordBot("secret", BASE, transport=transport)
        await run_example(documented_examples()["personal-app"], {"bot": bot})
        spec = bot.commands.specs()[None][0]
        self.assertEqual((spec["name"], spec.get("integration_types"), spec.get("contexts")), ("memo", ["guild_install", "user_install"], ["guild", "private_channel"]))
        base: InteractionPayload = {
            "id": "10",
            "token": "jeton",
            "application_id": "20",
            "channel_id": "40",
            "integration_type": "user_install",
            "locale": "fr",
            "app_permissions": 0,
            "user": {"id": "50", "username": "alice"},
            "data": {"type": "command", "command_id": "9", "name": "memo", "options": [{"name": "note", "type": "string", "value": "pain"}]},
        }
        in_server = Interaction({**base, "guild_id": "30", "context": "guild"}, bot.rest)
        in_private = Interaction({**base, "dm_id": "40", "context": "private_channel"}, bot.rest)
        for interaction, content in ((in_server, "Mémo de ce salon : pain"), (in_private, "Mémo de cette conversation : pain")):
            with self.assertNoLogs("rcord_bot"):
                self.assertTrue(await bot.commands.dispatch(interaction, bot.log))
            self.assertIn(content, bodies[-1].encode("ascii").decode("unicode_escape"))
        self.assertEqual((in_server.is_personal, in_server.in_private_channel, in_server.guild_id, in_server.dm_id, in_server.locale), (True, False, "30", None, "fr"))
        self.assertEqual((in_private.is_personal, in_private.in_private_channel, in_private.guild_id, in_private.dm_id, in_private.in_dm), (True, True, "", "40", False))


if __name__ == "__main__":
    unittest.main()
