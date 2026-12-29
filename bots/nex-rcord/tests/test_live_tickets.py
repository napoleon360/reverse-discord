from __future__ import annotations

import asyncio
import logging
import random
import re
import signal
import tempfile
import unittest
from collections.abc import Awaitable, Callable
from pathlib import Path
from typing import cast

from rcord_bot import Intents, Permissions

from nex_rcord.app import Nex
from nex_rcord.core.config import Settings
from nex_rcord.core.i18n import Catalog

from .live_support import LIVE, REASON, Account, Json, Server, custom_ids, embeds_of, section, until

BOT_PERMISSIONS = Permissions.VIEW_CHANNEL | Permissions.SEND_MESSAGES | Permissions.ATTACH_FILES | Permissions.MANAGE_CHANNELS | Permissions.MANAGE_ROLES
INTENTS = Intents.GUILDS | Intents.GUILD_MEMBERS | Intents.GUILD_MESSAGES | Intents.MESSAGE_CONTENT
DECOY = "<script>alert(1)</script> J'ai perdu l'accès"


def text_of(message: Json) -> str:
    return f"{message.get('content', '')}\n{embeds_of(message)}"


def control(message: Json, action: str) -> str:
    for custom_id in custom_ids(message):
        parts = custom_id.split(":")
        if len(parts) >= 3 and f"{parts[1]}:{parts[2]}" == action:
            return custom_id
    raise AssertionError(f"no {action} control in {custom_ids(message)}")


@unittest.skipUnless(LIVE, REASON)
class TicketsAgainstRealServer(unittest.IsolatedAsyncioTestCase):
    server: Server

    @classmethod
    def setUpClass(cls) -> None:
        cls.server = Server("tickets")
        cls.server.start()

    @classmethod
    def tearDownClass(cls) -> None:
        cls.server.stop()

    async def slash(self, account: Account, channel: str, command_id: str, options: list[Json]) -> Json:
        accepted = await self.server.interact(account, {"type": "command", "channel_id": channel, "command_id": command_id, "options": options})
        return await account.watcher.answer(str(accepted["id"]), 45.0)

    async def modal_for(self, account: Account, body: Json) -> Json:
        accepted = await self.server.interact(account, body)
        return await account.watcher.seek("INTERACTION_MODAL_CREATE", lambda data: data.get("interaction_id") == accepted["id"])

    async def updated(self, account: Account, message: Json, send: Callable[[], Awaitable[object]]) -> Json:
        def same(data: Json) -> bool:
            return str(data.get("id")) == str(message["id"])

        before = len(account.watcher.matching("MESSAGE_UPDATE", same))
        await send()

        async def newer() -> Json | None:
            found = account.watcher.matching("MESSAGE_UPDATE", same)
            return found[-1] if len(found) > before else None

        return cast("Json", await until("panel update", newer, 45.0))

    async def click(self, account: Account, channel: str, message: Json, custom_id: str, values: list[str] | None = None) -> Json:
        body: Json = {"type": "component", "channel_id": channel, "message_id": message["id"], "custom_id": custom_id}
        if values is not None:
            body["values"] = values
        return await self.updated(account, message, lambda: self.server.interact(account, body))

    async def submit_update(self, account: Account, message: Json, form: Json, values: dict[str, str]) -> Json:
        body: Json = {"type": "modal_submit", "modal_id": form["id"], "values": [{"custom_id": key, "value": value} for key, value in values.items()]}
        return await self.updated(account, message, lambda: self.server.interact(account, body))

    async def submit_answer(self, account: Account, form: Json, values: dict[str, str]) -> Json:
        body: Json = {"type": "modal_submit", "modal_id": form["id"], "values": [{"custom_id": key, "value": value} for key, value in values.items()]}
        accepted = await self.server.interact(account, body)
        return await account.watcher.answer(str(accepted["id"]), 45.0)

    async def known_commands(self, owner: Account, guild_id: str, application_id: str) -> dict[str, str] | None:
        known = await self.server.commands(owner, guild_id, application_id)
        return known if "ticket" in known else None

    async def bot_message(self, account: Account, channel: str, fragment: str) -> Json:
        def check(message: Json) -> bool:
            return str(message.get("channel_id")) == channel and any(fragment in entry for entry in custom_ids(message))

        return await account.watcher.seek("MESSAGE_CREATE", check, 30.0)

    async def test_a_ticket_from_the_panel_to_its_html_transcript(self) -> None:
        server = self.server
        catalog = Catalog.load()

        def t(key: str, **values: object) -> str:
            return catalog.text("fr", key, **values)

        owner = await server.register("tk_patronne")
        camille = await server.register("tk_camille")
        sam = await server.register("tk_sam")
        intrus = await server.register("tk_intrus")
        await server.open_private_messages(owner, camille, sam, intrus)
        accounts = (owner, camille, sam, intrus)
        folder = tempfile.TemporaryDirectory()
        previous = {signum: signal.getsignal(signum) for signum in (signal.SIGINT, signal.SIGTERM)}
        nex: Nex | None = None
        task: asyncio.Task[int] | None = None
        try:
            guild = await server.guild(owner, "Assistance du café")
            gid, general = guild["id"], guild["text"]
            for member in (camille, sam, intrus):
                await server.join(owner, gid, member)
            logs = str((await server.ok("POST", f"/guilds/{gid}/channels", owner.auth, {"name": "journaux-tickets", "kind": "text"}))["id"])
            app = await server.application(owner, gid, "Nex", BOT_PERMISSIONS, INTENTS)
            await server.ok("PATCH", f"/guilds/{gid}/roles/{app['role_id']}", owner.auth, {"position": 10})
            support = str((await server.ok("POST", f"/guilds/{gid}/roles", owner.auth, {"name": "Support", "permissions": 0}))["id"])
            await server.ok("PUT", f"/guilds/{gid}/members/{sam.id}/roles/{support}", owner.auth)
            root = Path(folder.name) / "nex"
            settings = Settings.from_env(
                {"NEX_TOKEN": str(app["token"]), "NEX_INSTANCE_URL": server.base, "NEX_ALLOW_INSECURE": "1", "NEX_DATA_DIR": str(root / "data"), "NEX_LOG_DIR": str(root / "logs"), "NEX_LOG_LEVEL": "INFO"},
                root,
            )
            nex = Nex(settings, console_logs=False, randomness=random.Random(51))
            task = asyncio.get_running_loop().create_task(nex.run())
            known = cast("dict[str, str]", await until("Nex commands", lambda: self.known_commands(owner, gid, str(app["id"])), 60.0))

            home = await self.slash(owner, general, known["ticket"], [{"name": "setup", "options": cast("list[Json]", [])}])
            self.assertTrue(section(home, "app").get("ephemeral"))
            form = await self.modal_for(owner, {"type": "component", "channel_id": general, "message_id": home["id"], "custom_id": control(home, "tka:add")})
            page = await self.submit_update(owner, home, form, {"nom": "Assistance", "emoji": "🛠️", "description": "Un souci avec votre compte"})
            self.assertIn("Assistance", text_of(page))
            asked = await self.modal_for(owner, {"type": "component", "channel_id": general, "message_id": home["id"], "custom_id": control(page, "tka:questions")})
            page = await self.submit_update(owner, home, asked, {"q0": "Votre pseudo ?", "q1": "Décrivez le souci", "q2": "", "q3": "", "q4": ""})
            self.assertIn("2 question", text_of(page))
            page = await self.click(owner, general, home, control(page, "tka:staff"), [support])
            self.assertIn(f"<@&{support}>", text_of(page))
            page = await self.click(owner, general, home, control(page, "tka:home"))
            page = await self.click(owner, general, home, control(page, "tka:logs"), [logs])
            self.assertIn(f"<#{logs}>", text_of(page))
            page = await self.click(owner, general, home, control(page, "tka:publish"), [general])
            self.assertIn(t("tickets.panel_posted", channel=f"<#{general}>"), text_of(page))

            panel = await self.bot_message(camille, general, "nexp:tk:open:")
            opening = await self.modal_for(camille, {"type": "component", "channel_id": general, "message_id": panel["id"], "custom_id": control(panel, "tk:open")})
            opened = await self.submit_answer(camille, opening, {"r0": "Camille", "r1": DECOY})
            self.assertTrue(section(opened, "app").get("ephemeral"))
            found = re.search(r"<#(\d+)>", text_of(opened))
            assert found is not None
            room = found.group(1)
            self.assertIn("#0001", text_of(opened))

            status, _listed = await asyncio.to_thread(server.call, "GET", f"/channels/{room}/messages", intrus.auth)
            self.assertIn(status, (403, 404))
            status, _posted = await asyncio.to_thread(server.call, "POST", f"/channels/{room}/messages", intrus.auth, {"content": "Je regarde"})
            self.assertIn(status, (403, 404))
            await server.ok("POST", f"/channels/{room}/messages", camille.auth, {"content": "Merci de votre aide"})
            welcome = await self.bot_message(camille, room, "nexp:tk:claim:")
            self.assertIn("Camille", text_of(welcome))
            ticket_id = control(welcome, "tk:claim").rsplit(":", 1)[-1]

            await server.ok("POST", f"/channels/{room}/messages", sam.auth, {"content": "Bonjour, je regarde votre compte."})
            claimed = await self.click(sam, room, welcome, control(welcome, "tk:claim"))
            self.assertIn(t("tickets.claimed_by", user=f"<@{sam.id}>"), text_of(claimed))
            self.assertIn("Camille", text_of(claimed))
            stats = await self.slash(owner, general, known["ticket"], [{"name": "stats", "options": [{"name": "periode", "value": "tout"}]}])
            self.assertIn(f"<@{sam.id}> · 1 réponse", text_of(stats))

            closing = await self.modal_for(camille, {"type": "component", "channel_id": room, "message_id": welcome["id"], "custom_id": f"nexp:tk:close:{ticket_id}"})
            closed = await self.submit_answer(camille, closing, {"raison": "Réglé, merci"})
            self.assertIn(t("tickets.closed_ok", label="#0001"), text_of(closed))

            def logged(message: Json) -> bool:
                return str(message.get("channel_id")) == logs and "#0001" in text_of(message)

            entry = await owner.watcher.seek("MESSAGE_CREATE", logged, 45.0)
            stored = cast("Json", await server.ok("GET", f"/channels/{logs}/messages/{entry['id']}", owner.auth))
            attachments = cast("list[Json]", stored.get("attachments") or [])
            self.assertEqual(len(attachments), 1)
            self.assertEqual(attachments[0].get("filename"), "transcript-ticket-0001.html")
            document = (await asyncio.to_thread(server.download, str(attachments[0]["url"]), owner.auth)).decode("utf-8")
            self.assertTrue(document.startswith("<!DOCTYPE html>"))
            self.assertIn("Content-Security-Policy", document)
            self.assertIn("Merci de votre aide", document)
            self.assertIn("Bonjour, je regarde votre compte.", document)
            self.assertIn("&lt;script&gt;alert(1)&lt;/script&gt;", document)
            self.assertNotIn("<script", document)

            dm = await camille.watcher.seek("DM_MESSAGE_CREATE", lambda event: "#0001" in str(section(event, "message").get("content", "")), 30.0)
            message = section(dm, "message")
            self.assertEqual(str(message.get("author_id")), str(app["bot_id"]))
            self.assertIn("Réglé, merci", str(message.get("content")))
            self.assertFalse(message.get("attachments"))
            self.assertFalse(message.get("embeds"))

            status, _late = await asyncio.to_thread(server.call, "POST", f"/channels/{room}/messages", camille.auth, {"content": "Encore une chose"})
            self.assertEqual(status, 403)
            notice = await self.bot_message(camille, room, "nexp:tk:reopen:")
            body: Json = {"type": "component", "channel_id": room, "message_id": notice["id"], "custom_id": control(notice, "tk:reopen")}
            status, _refused = await asyncio.to_thread(server.call, "POST", "/interactions", camille.auth, body)
            self.assertEqual(status, 403)
            reopened = await self.click(sam, room, notice, control(notice, "tk:reopen"))
            self.assertIn(t("tickets.reopened_title", label="#0001"), text_of(reopened))
            await server.ok("POST", f"/channels/{room}/messages", camille.auth, {"content": "Encore une chose"})
        except Exception as error:
            log_file = Path(folder.name) / "nex" / "logs" / "nex.log"
            tail = log_file.read_text(encoding="utf-8", errors="replace")[-5000:] if log_file.exists() else ""
            raise AssertionError(f"{error}\n--- nex ---\n{tail}\n--- server ---\n{''.join(server.output[-40:])}") from error
        finally:
            if nex is not None:
                nex.request_stop()
            if task is not None:
                try:
                    await asyncio.wait_for(task, 30)
                except asyncio.TimeoutError:
                    task.cancel()
            for name in ("nex", "rcord_bot"):
                logger = logging.getLogger(name)
                for handler in list(logger.handlers):
                    logger.removeHandler(handler)
                    handler.close()
            for signum, handler in previous.items():
                signal.signal(signum, handler)
            for account in accounts:
                await account.watcher.close()
            folder.cleanup()


if __name__ == "__main__":
    unittest.main()
