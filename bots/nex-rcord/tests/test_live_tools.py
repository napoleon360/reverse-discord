from __future__ import annotations

import asyncio
import json
import logging
import random
import re
import signal
import tempfile
import unittest
import urllib.request
from collections.abc import Awaitable, Callable
from pathlib import Path
from typing import Any, cast

from rcord_bot import Intents, Permissions

from nex_rcord.app import Nex
from nex_rcord.core.config import Settings
from nex_rcord.core.i18n import Catalog
from nex_rcord.core.themes import THEMES

from .live_support import LIVE, REASON, Account, Json, Server, custom_ids, embeds_of, free_port, section, until

BOT_PERMISSIONS = Permissions.VIEW_CHANNEL | Permissions.SEND_MESSAGES | Permissions.MANAGE_CHANNELS | Permissions.MANAGE_ROLES | Permissions.MANAGE_GUILD | Permissions.CONNECT
INTENTS = Intents.GUILDS | Intents.GUILD_MEMBERS | Intents.GUILD_MESSAGES | Intents.MESSAGE_CONTENT | Intents.GUILD_VOICE_STATES


def text_of(message: Json) -> str:
    return f"{message.get('content', '')}\n{embeds_of(message)}"


def control(message: Json, action: str) -> str:
    for custom_id in custom_ids(message):
        parts = custom_id.split(":")
        if len(parts) >= 3 and f"{parts[1]}:{parts[2]}" == action:
            return custom_id
    raise AssertionError(f"no {action} control in {custom_ids(message)}")


def fetch_health(port: int) -> tuple[int, Json]:
    with urllib.request.urlopen(f"http://127.0.0.1:{port}/health", timeout=5) as response:
        return int(response.status), cast("Json", json.loads(response.read()))


@unittest.skipUnless(LIVE, REASON)
class ToolsAgainstRealServer(unittest.IsolatedAsyncioTestCase):
    server: Server

    @classmethod
    def setUpClass(cls) -> None:
        cls.server = Server("tools")
        cls.server.start()

    @classmethod
    def tearDownClass(cls) -> None:
        cls.server.stop()

    async def slash(self, account: Account, channel: str, command_id: str, options: list[Json]) -> Json:
        accepted = await self.server.interact(account, {"type": "command", "channel_id": channel, "command_id": command_id, "options": options})
        return await account.watcher.answer(str(accepted["id"]), 45.0)

    async def reply(self, account: Account, channel: str, message: Json, custom_id: str) -> Json:
        accepted = await self.server.interact(account, {"type": "component", "channel_id": channel, "message_id": message["id"], "custom_id": custom_id})
        return await account.watcher.answer(str(accepted["id"]), 45.0)

    async def modal_for(self, account: Account, body: Json) -> Json:
        accepted = await self.server.interact(account, body)
        return await account.watcher.seek("INTERACTION_MODAL_CREATE", lambda data: data.get("interaction_id") == accepted["id"])

    async def updated(self, account: Account, message: Json, send: Callable[[], Awaitable[object]], fragment: str | None = None) -> Json:
        def same(data: Json) -> bool:
            return str(data.get("id")) == str(message["id"])

        before = len(account.watcher.matching("MESSAGE_UPDATE", same))
        await send()

        async def newer() -> Json | None:
            found = account.watcher.matching("MESSAGE_UPDATE", same)[before:]
            for candidate in reversed(found):
                if fragment is None or fragment in text_of(candidate):
                    return candidate
            return None

        return cast("Json", await until("panel update", newer, 60.0))

    async def click(self, account: Account, channel: str, message: Json, custom_id: str, values: list[str] | None = None, fragment: str | None = None) -> Json:
        body: Json = {"type": "component", "channel_id": channel, "message_id": message["id"], "custom_id": custom_id}
        if values is not None:
            body["values"] = values
        return await self.updated(account, message, lambda: self.server.interact(account, body), fragment)

    async def submit_update(self, account: Account, message: Json, form: Json, values: dict[str, str]) -> Json:
        body: Json = {"type": "modal_submit", "modal_id": form["id"], "values": [{"custom_id": key, "value": value} for key, value in values.items()]}
        return await self.updated(account, message, lambda: self.server.interact(account, body))

    async def say(self, account: Account, channel: str, content: str) -> Json:
        return cast("Json", await self.server.ok("POST", f"/channels/{channel}/messages", account.auth, {"content": content}))

    async def known_commands(self, owner: Account, guild_id: str, application_id: str) -> dict[str, str] | None:
        known = await self.server.commands(owner, guild_id, application_id)
        return known if {"fun", "perso", "owner", "help", "ping", "profil", "info", "config"} <= set(known) else None

    async def bot_post(self, account: Account, check: Callable[[Json], bool]) -> Json:
        return await account.watcher.seek("MESSAGE_CREATE", check, 45.0)

    async def halt(self, nex: Nex, task: asyncio.Task[int]) -> None:
        nex.request_stop()
        try:
            await asyncio.wait_for(task, 30)
        except asyncio.TimeoutError:
            task.cancel()
        for name in ("nex", "rcord_bot"):
            logger = logging.getLogger(name)
            for handler in list(logger.handlers):
                logger.removeHandler(handler)
                handler.close()

    async def channels(self, owner: Account, guild_id: str) -> list[Json]:
        return cast("list[Json]", await self.server.ok("GET", f"/guilds/{guild_id}/channels", owner.auth))

    async def test_fun_custom_commands_help_owner_stats_themes_and_health(self) -> None:
        server = self.server
        catalog = Catalog.load()

        def t(key: str, **values: object) -> str:
            return catalog.text("fr", key, **values)

        owner = await server.register("tl_patronne")
        camille = await server.register("tl_camille")
        sam = await server.register("tl_sam")
        accounts = (owner, camille, sam)
        folder = tempfile.TemporaryDirectory()
        previous = {signum: signal.getsignal(signum) for signum in (signal.SIGINT, signal.SIGTERM)}
        nex: Nex | None = None
        task: asyncio.Task[int] | None = None
        port = free_port()
        try:
            guild = await server.guild(owner, "Atelier des outils")
            gid, general = guild["id"], guild["text"]
            for member in (camille, sam):
                await server.join(owner, gid, member)
            app = await server.application(owner, gid, "Nex", BOT_PERMISSIONS, INTENTS)
            await server.ok("PATCH", f"/guilds/{gid}/roles/{app['role_id']}", owner.auth, {"position": 10})
            root = Path(folder.name) / "nex"
            settings = Settings.from_env(
                {
                    "NEX_TOKEN": str(app["token"]),
                    "NEX_INSTANCE_URL": server.base,
                    "NEX_ALLOW_INSECURE": "1",
                    "NEX_DATA_DIR": str(root / "data"),
                    "NEX_LOG_DIR": str(root / "logs"),
                    "NEX_OWNER_IDS": owner.id,
                    "HEALTHCHECK_PORT": str(port),
                },
                root,
            )
            nex = Nex(settings, console_logs=False, randomness=random.Random(51))
            task = asyncio.get_running_loop().create_task(nex.run())
            known = cast("dict[str, str]", await until("Nex commands", lambda: self.known_commands(owner, gid, str(app["id"])), 60.0))

            async def healthy() -> Json | None:
                try:
                    status, body = await asyncio.to_thread(fetch_health, port)
                except OSError:
                    return None
                return body if status == 200 else None

            health = cast("Json", await until("health 200", healthy, 30.0))
            self.assertEqual((health["status"], health["guilds"]), ("ok", 1))

            ack = await self.slash(camille, general, known["fun"], [{"name": "sondage", "options": [{"name": "question", "value": "Pizza ce soir ?"}, {"name": "reponses", "value": "Oui;Non"}]}])
            self.assertTrue(section(ack, "app").get("ephemeral"))
            poll = await self.bot_post(sam, lambda message: str(message.get("channel_id")) == general and any(":poll:vote:" in entry for entry in custom_ids(message)))
            vote = next(entry for entry in custom_ids(poll) if entry.endswith(":0"))
            voted = await self.reply(sam, general, poll, vote)
            self.assertTrue(section(voted, "app").get("ephemeral"))
            self.assertIn(t("fun.vote_added"), text_of(voted))

            async def counted() -> Json | None:
                for message in reversed(sam.watcher.matching("MESSAGE_UPDATE", lambda data: str(data.get("id")) == str(poll["id"]))):
                    if t("fun.poll_share", percent=100, count=1) in text_of(message):
                        return message
                return None

            await until("poll counters", counted, 30.0)

            await self.slash(sam, general, known["fun"], [{"name": "sondage", "options": [{"name": "question", "value": "Quels soirs ?"}, {"name": "reponses", "value": "Lundi;Mardi;Jeudi"}, {"name": "multiple", "value": True}]}])
            several = await self.bot_post(camille, lambda message: str(message.get("id")) != str(poll["id"]) and any(":poll:vote:" in entry for entry in custom_ids(message)))
            self.assertIn(t("fun.poll_footer_multiple"), text_of(several))
            held = several
            for index in (0, 2):
                await asyncio.sleep(3.2)
                held = await self.reply(camille, general, several, next(entry for entry in custom_ids(several) if ":poll:vote:" in entry and entry.endswith(f":{index}")))
                self.assertTrue(section(held, "app").get("ephemeral"))
            self.assertIn(t("fun.vote_multiple_text", answers="**Lundi**, **Jeudi**"), text_of(held))

            async def tallied() -> Json | None:
                for message in reversed(camille.watcher.matching("MESSAGE_UPDATE", lambda data: str(data.get("id")) == str(several["id"]))):
                    if t("fun.poll_meta_multiple", author=f"<@{sam.id}>", voters=1, total=2) in text_of(message):
                        return message
                return None

            await until("multiple choice counters", tallied, 30.0)

            home = await self.slash(owner, general, known["config"], [{"name": "voir", "options": cast("list[Json]", [])}])
            page = await self.click(owner, general, home, control(home, "cfg:config"), ["perso"])
            self.assertIn(t("custom.intent_on"), text_of(page))
            form = await self.modal_for(owner, {"type": "component", "channel_id": general, "message_id": home["id"], "custom_id": control(page, "ccmd:new")})
            page = await self.submit_update(owner, home, form, {"nom": "regles", "declencheur": "!regles", "contenu": "Bienvenue {args} ! Lisez le règlement.", "couleur": ""})
            self.assertIn(t("custom.saved", name="regles"), text_of(page))
            await self.say(camille, general, "!regles Sam")
            triggered = await self.bot_post(camille, lambda message: str(message.get("channel_id")) == general and "Bienvenue Sam !" in str(message.get("content", "")))
            self.assertEqual(str(triggered.get("author_id")), str(app["bot_id"]))
            perso = await self.slash(sam, general, known["perso"], [{"name": "nom", "value": "regles"}, {"name": "arguments", "value": "tout le monde"}])
            self.assertIn("Bienvenue tout le monde !", text_of(perso))
            self.assertFalse(section(perso, "app").get("ephemeral"))

            found = await self.slash(sam, general, known["help"], [{"name": "recherche", "value": "bj"}])
            self.assertIn("/casino blackjack", text_of(found))
            ping = await self.slash(sam, general, known["ping"], [])
            self.assertTrue(section(ping, "app").get("ephemeral"))
            self.assertIn(t("info.ping_title"), text_of(ping))
            profile = await self.slash(sam, general, known["profil"], [])
            self.assertIn(t("profile.title", name="tl_sam"), text_of(profile))
            stats = await self.slash(owner, general, known["owner"], [{"name": "botstats", "options": cast("list[Json]", [])}])
            self.assertTrue(section(stats, "app").get("ephemeral"))
            self.assertIn(t("owner.stats_title"), text_of(stats))
            self.assertIn("schéma v10", text_of(stats))

            home = await self.slash(owner, general, known["config"], [{"name": "voir", "options": cast("list[Json]", [])}])
            page = await self.click(owner, general, home, control(home, "cfg:config"), ["stats"])
            self.assertIn(t("stats.online_note"), text_of(page))
            page = await self.click(owner, general, home, control(page, "stats:add"), ["members"])
            self.assertIn(t("stats.created", channel="")[:10], text_of(page))
            page = await self.click(owner, general, home, control(page, "stats:add"), ["online"])
            self.assertIn(t("stats.created", channel="")[:10], text_of(page))
            names = [str(channel["name"]) for channel in await self.channels(owner, gid)]
            self.assertIn("👥 • Membres : 4", names)
            self.assertTrue(any(re.fullmatch(r"🟢 • En ligne : [0-4]", name) for name in names), names)
            self.assertIn(t("stats.category"), names)

            page = await self.click(owner, general, home, control(page, "cfg:home"))
            page = await self.click(owner, general, home, control(page, "cfg:config"), ["themes"])
            page = await self.click(owner, general, home, control(page, "theme:preview"), ["etudes"])
            self.assertIn(t("themes.to_create", count=THEMES["etudes"].size), text_of(page))
            page = await self.click(owner, general, home, control(page, "theme:confirm"))
            report = await self.click(owner, general, home, control(page, "theme:run"), fragment=t("themes.report_title"))
            self.assertIn(t("themes.report_created", count=THEMES["etudes"].size), text_of(report))
            names = [str(channel["name"]) for channel in await self.channels(owner, gid)]
            for key in ("questions", "relecture_code", "salle_etude"):
                self.assertIn(t(f"themes.channels.{key}"), names)
            roles = [str(entry["name"]) for entry in cast("list[Json]", await server.ok("GET", f"/guilds/{gid}/roles", owner.auth))]
            self.assertIn(t("themes.roles.mentor"), roles)
            listed = cast("list[Json]", await server.ok("GET", f"/guilds/{gid}/roles", owner.auth))
            mentor = next(entry for entry in listed if str(entry["name"]) == t("themes.roles.mentor"))
            self.assertEqual(int(mentor["permissions"]), 0)
            rooms = {str(channel["name"]): str(channel["id"]) for channel in await self.channels(owner, gid)}
            rules = cast("list[Json]", await server.ok("GET", f"/channels/{rooms[t('themes.channels.reglement')]}/overwrites", owner.auth))
            held = {str(entry["target_id"]): entry for entry in rules}
            self.assertTrue(int(held[gid]["deny"]) & Permissions.SEND_MESSAGES)
            self.assertTrue(int(held[str(mentor["id"])]["allow"]) & Permissions.SEND_MESSAGES)
            self.assertTrue(int(held[str(app["bot_id"])]["allow"]) & Permissions.SEND_MESSAGES)
            writable = cast("list[Json]", await server.ok("GET", f"/channels/{rooms[t('themes.channels.questions')]}/overwrites", owner.auth))
            self.assertFalse([entry for entry in writable if int(entry["deny"]) & Permissions.SEND_MESSAGES])

            wizard = await self.slash(owner, general, known["config"], [{"name": "demarrage", "options": cast("list[Json]", [])}])
            self.assertTrue(section(wizard, "app").get("ephemeral"))
            self.assertIn(t("setup.progress", step=1, steps=5), text_of(wizard))
            forward = [entry for entry in custom_ids(wizard) if ":setup:step:" in entry][-1]
            step = await self.click(owner, general, wizard, forward)
            self.assertIn(t("setup.progress", step=2, steps=5), text_of(step))
        finally:
            if nex is not None and task is not None:
                await self.halt(nex, task)
            for signum, handler in previous.items():
                signal.signal(signum, handler)
            for account in accounts:
                await account.watcher.close()
            folder.cleanup()
        with self.assertRaises(OSError):
            await asyncio.to_thread(fetch_health, port)
        self.assertIsInstance(cast("Any", health), dict)


if __name__ == "__main__":
    unittest.main()
