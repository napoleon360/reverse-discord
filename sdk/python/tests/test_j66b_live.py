from __future__ import annotations

import asyncio
import unittest
from typing import Any, ClassVar, cast
from urllib.parse import parse_qsl, urlsplit

from documented import NODE, documented_examples, run_example
from test_live import LIVE, REASON, Account, Server, quiet_logger, running, stopped

from rcord_bot import OAuthClient, OAuthError, Permissions, RcordBot

Json = dict[str, Any]
REDIRECT = "http://127.0.0.1:8/retour"


@unittest.skipUnless(LIVE and NODE is not None, REASON)
class LiveSdk04Test(unittest.IsolatedAsyncioTestCase):
    server: ClassVar[Server]

    @classmethod
    def setUpClass(cls) -> None:
        cls.server = Server("j66b", False)
        try:
            cls.server.start()
        except BaseException:
            cls.server.stop()
            raise

    @classmethod
    def tearDownClass(cls) -> None:
        cls.server.stop()

    async def consent(self, person: Account, url: str) -> str:
        asked = dict(parse_qsl(urlsplit(url).query))
        shown = await self.server.ok("POST", "/oauth2/authorize/preview", person.auth, asked)
        decision = {**asked, "account_id": person.id, "accepted": True, "shown": {key: shown[key] for key in ("name", "icon_url", "verified")}}
        return str((await self.server.ok("POST", "/oauth2/authorize", person.auth, decision))["location"])

    async def launch(self, person: Account, application_id: str, route: str, channel_id: str, event: str) -> Json:
        listed = cast("list[Json]", await self.server.ok("GET", route, person.auth))
        command = next(entry for entry in listed if entry["application_id"] == application_id)
        accepted = await self.server.interact(person, {"type": "command", "channel_id": channel_id, "command_id": command["id"], "options": [{"name": "note", "value": "pain"}]})
        self.assertTrue(accepted["personal"])
        seen = await person.watcher.seek(event, lambda data: data.get("message", data).get("app", {}).get("interaction", {}).get("id") == accepted["id"])
        return cast("Json", seen.get("message", seen))

    async def test_the_new_examples_run_as_documented(self) -> None:
        server = self.server
        examples = documented_examples()
        owner = await server.register("py4chef")
        bob = await server.register("py4bob")
        alice = await server.register("py4alice")
        home = await server.guild(owner, "SDK Python 0.4")
        away = await server.guild(bob, "Chez Bob")
        app = await server.application(owner, str(home["id"]), "Bloc-notes", Permissions.VIEW_CHANNEL | Permissions.SEND_MESSAGES)
        application_id = str(app["id"])
        await server.ok("PATCH", f"/applications/{application_id}", owner.auth, {"integration_types": ["guild_install", "user_install"]})
        bot = RcordBot(str(app["token"]), server.base, logger=quiet_logger("j66b"))
        await run_example(examples["personal-app"], {"bot": bot})
        task = await running(bot)
        try:
            await bot.sync_commands()
            shown = await server.ok("GET", f"/applications/{application_id}/install", bob.auth)
            identity = {"name": shown["name"], "icon_url": shown["icon_url"], "verified": shown["personal"].get("verified") is True}
            await server.ok("POST", "/users/@me/applications", bob.auth, {"application_id": application_id, "account_id": bob.id, "shown": identity})

            with self.subTest("a server where the robot never was"):
                answer = await self.launch(bob, application_id, f"/guilds/{away['id']}/commands", str(away["text"]), "MESSAGE_CREATE")
                self.assertEqual(answer["content"], "Mémo de ce salon : pain")
                self.assertTrue(answer["app"]["interaction"]["personal"])
                status, _ = await asyncio.to_thread(server.call, "GET", f"/channels/{away['text']}/messages", f"Bot {app['token']}")
                self.assertIn(status, (403, 404))

            with self.subTest("a private conversation"):
                await server.ok("POST", "/friends", bob.auth, {"user_id": alice.id})
                await server.ok("PUT", f"/friends/{bob.id}", alice.auth, {})
                direct = str((await server.ok("POST", "/dms", bob.auth, {"recipient_ids": [alice.id]}))["id"])
                answer = await self.launch(bob, application_id, f"/dms/{direct}/commands", direct, "DM_MESSAGE_CREATE")
                self.assertEqual(answer["content"], "Mémo de cette conversation : pain")
                seen = await alice.watcher.seek("DM_MESSAGE_CREATE", lambda data: data.get("message", {}).get("id") == answer["id"])
                self.assertEqual(seen["message"]["content"], answer["content"])

            with self.subTest("signing in to a site"):
                path = f"/applications/{application_id}/oauth2"
                saved = await server.ok("PUT", path, owner.auth, {"redirect_uris": [REDIRECT], "public_client": False, "version": 0})
                secret = str((await server.ok("POST", f"{path}/reset-secret", owner.auth, {"version": saved["version"]}))["client_secret"])

                async def wait_for_return(url: str) -> str:
                    return await self.consent(bob, url)

                context: dict[str, object] = {"base_url": server.base, "client_id": application_id, "client_secret": secret, "redirect_uri": REDIRECT, "wait_for_return": wait_for_return}
                self.assertEqual(await run_example(examples["sign-in"], context), [f"Bienvenue {bob.name}"])
                client = OAuthClient(server.base, application_id, client_secret=secret, redirect_uri=REDIRECT)
                started = client.start(["identify"])
                code = client.read_callback(await wait_for_return(started.url), started.state)
                with self.assertRaises(OAuthError) as caught:
                    await client.exchange_code(code, "v" * 43)
                self.assertEqual(caught.exception.error, "invalid_grant")
        finally:
            await stopped(bot, task)


if __name__ == "__main__":
    unittest.main()
