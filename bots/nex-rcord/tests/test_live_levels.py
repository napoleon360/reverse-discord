from __future__ import annotations

import asyncio
import json
import logging
import random
import signal
import tempfile
import unittest
import urllib.request
from pathlib import Path
from typing import cast

from rcord_bot import Intents, Permissions

from nex_rcord.app import Nex
from nex_rcord.cogs.levels import BACKGROUND_MENU
from nex_rcord.core.config import Settings
from nex_rcord.core.guilds import INSTANCE_ATTACHMENT_PATH
from nex_rcord.core.i18n import Catalog
from nex_rcord.core.media import instance_origin, instance_path
from nex_rcord.core.png_engine import inspect

from .live_support import LIVE, REASON, Account, Json, Server, answer_to, custom_ids, embeds_of, section, until

SEED = 2052
EXTRAS = 10
BOT_PERMISSIONS = (
    Permissions.VIEW_CHANNEL
    | Permissions.SEND_MESSAGES
    | Permissions.ATTACH_FILES
    | Permissions.MANAGE_MESSAGES
    | Permissions.MANAGE_ROLES
    | Permissions.MANAGE_GUILD
)
INTENTS = Intents.GUILDS | Intents.GUILD_MEMBERS | Intents.GUILD_MESSAGES | Intents.MESSAGE_CONTENT | Intents.GUILD_VOICE_STATES


def text_of(message: Json) -> str:
    return f"{message.get('content', '')}\n{embeds_of(message)}"


def control(message: Json, action: str) -> str:
    for custom_id in custom_ids(message):
        parts = custom_id.split(":")
        if len(parts) >= 3 and f"{parts[1]}:{parts[2]}" == action:
            return custom_id
    raise AssertionError(f"no {action} control in {custom_ids(message)}")


def labelled(message: Json, label: str) -> str:
    for row in cast("list[Json]", section(message, "app").get("components") or []):
        for component in cast("list[Json]", row.get("components") or []):
            if component.get("label") == label and isinstance(component.get("custom_id"), str):
                return str(component["custom_id"])
    raise AssertionError(f"no {label!r} button in {custom_ids(message)}")


def lines_of(message: Json) -> list[str]:
    return [line for line in str(embeds_of(message)[0].get("description", "")).split("\n") if line]


def options(path: tuple[str, ...], values: dict[str, object]) -> list[Json]:
    leaves: list[Json] = [{"name": name, "value": value} for name, value in values.items()]
    nested = leaves
    for name in reversed(path):
        nested = [{"name": name, "options": nested}]
    return nested


@unittest.skipUnless(LIVE, REASON)
class LevelsAgainstRealServer(unittest.IsolatedAsyncioTestCase):
    server: Server

    @classmethod
    def setUpClass(cls) -> None:
        cls.server = Server("levels")
        cls.server.start()

    @classmethod
    def tearDownClass(cls) -> None:
        cls.server.stop()

    async def command(self, account: Account, channel: str, root: str, *path: str, **values: object) -> Json:
        accepted = await self.server.interact(account, {"type": "command", "channel_id": channel, "command_id": self.known[root], "options": options(path, values)})
        return await account.watcher.answer(str(accepted["id"]))

    async def card(self, account: Account, channel: str, root: str, *path: str, **values: object) -> Json:
        return await self.card_for(account, channel, {"type": "command", "channel_id": channel, "command_id": self.known[root], "options": options(path, values)})

    def post_file(self, account: Account, channel: str, name: str, data: bytes) -> Json:
        boundary = "nex-levels-live-boundary"
        head = f'--{boundary}\r\nContent-Disposition: form-data; name="channel_id"\r\n\r\n{channel}\r\n--{boundary}\r\nContent-Disposition: form-data; name="file"; filename="{name}"\r\nContent-Type: image/png\r\n\r\n'
        body = head.encode("utf-8") + data + f"\r\n--{boundary}--\r\n".encode("utf-8")
        request = urllib.request.Request(f"{self.server.base}/api/v1/uploads", data=body, headers={"Authorization": account.auth, "Content-Type": f"multipart/form-data; boundary={boundary}"}, method="POST")
        with urllib.request.urlopen(request, timeout=15) as response:
            return cast("Json", json.loads(response.read().decode("utf-8")))

    async def card_for(self, account: Account, channel: str, body: Json) -> Json:
        accepted = await self.server.interact(account, body)
        check = answer_to(str(accepted["id"]))

        async def found() -> Json | None:
            for message in reversed(account.watcher.matching("MESSAGE_CREATE", check) + account.watcher.matching("MESSAGE_UPDATE", check)):
                status, stored = await asyncio.to_thread(self.server.call, "GET", f"/channels/{channel}/messages/{message['id']}", account.auth)
                if status == 200 and isinstance(stored, dict) and cast("Json", stored).get("attachments"):
                    return {**message, "attachments": cast("Json", stored)["attachments"]}
            return None

        return cast("Json", await until("a public card", found, 45.0))

    async def press_in_place(self, account: Account, channel: str, message: Json, custom_id: str, values: list[str] | None = None) -> Json:
        def same(data: Json) -> bool:
            return str(data.get("id")) == str(message["id"])

        before = len(account.watcher.matching("MESSAGE_UPDATE", same))
        body: Json = {"type": "component", "channel_id": channel, "message_id": message["id"], "custom_id": custom_id}
        if values is not None:
            body["values"] = values
        await self.server.interact(account, body)

        async def newer() -> Json | None:
            found = account.watcher.matching("MESSAGE_UPDATE", same)
            return found[-1] if len(found) > before else None

        return cast("Json", await until("panel update", newer))

    async def say(self, account: Account, channel: str, content: str) -> Json:
        return cast("Json", await self.server.ok("POST", f"/channels/{channel}/messages", account.auth, {"content": content}))

    async def roles_of(self, owner: Account, guild_id: str, user_id: str) -> set[str]:
        listed = cast("list[Json]", await self.server.ok("GET", f"/guilds/{guild_id}/member-roles", owner.auth))
        for entry in listed:
            if str(entry["user_id"]) == user_id:
                return {str(role) for role in entry["role_ids"]}
        return set()

    async def has_role(self, owner: Account, guild_id: str, user_id: str, role_id: str) -> bool:
        return role_id in await self.roles_of(owner, guild_id, user_id)

    async def lacks_role(self, owner: Account, guild_id: str, user_id: str, role_id: str) -> bool:
        return role_id not in await self.roles_of(owner, guild_id, user_id)

    async def png_of(self, account: Account, message: Json) -> tuple[bytes, Json]:
        attachments = cast("list[Json]", message.get("attachments") or [])
        self.assertEqual(len(attachments), 1)
        self.assertEqual(attachments[0].get("content_type"), "image/png")
        data = await asyncio.to_thread(self.server.download, str(attachments[0].get("url")), account.auth)
        return data, attachments[0]

    def bot_posts(self, account: Account, channel: str, bot_id: str, fragment: str) -> list[Json]:
        return account.watcher.matching("MESSAGE_CREATE", lambda message: str(message["channel_id"]) == channel and str(message["author_id"]) == bot_id and fragment in text_of(message))

    async def known_commands(self, owner: Account, guild_id: str, application_id: str) -> dict[str, str] | None:
        known = await self.server.commands(owner, guild_id, application_id)
        return known if {"xp", "config", BACKGROUND_MENU} <= set(known) else None

    async def test_message_xp_rank_card_backgrounds_boards_rewards_and_admin(self) -> None:
        server = self.server
        catalog = Catalog.load()
        owner = await server.register("niv_patronne")
        camille = await server.register("niv_camille")
        dominique = await server.register("niv_dominique")
        accounts: list[Account] = [owner, camille, dominique]
        folder = tempfile.TemporaryDirectory()
        previous = {signum: signal.getsignal(signum) for signum in (signal.SIGINT, signal.SIGTERM)}
        nex: Nex | None = None
        gid = ""
        task: asyncio.Task[int] | None = None
        try:
            guild = await server.guild(owner, "Niveaux du café")
            gid, general = guild["id"], guild["text"]
            await server.join(owner, gid, camille)
            await server.join(owner, gid, dominique)
            extras: list[Account] = []
            for index in range(EXTRAS):
                extra = await server.register(f"niv_membre{index}")
                accounts.append(extra)
                extras.append(extra)
                await server.join(owner, gid, extra)
            app = await server.application(owner, gid, "Nex", BOT_PERMISSIONS, INTENTS)
            bot_id = str(app["bot_id"])
            await server.ok("PATCH", f"/guilds/{gid}/roles/{app['role_id']}", owner.auth, {"position": 10})
            created = await server.ok("POST", f"/guilds/{gid}/roles", owner.auth, {"name": "Habitué", "permissions": 0})
            regular = str(created["id"])

            root = Path(folder.name) / "nex"
            settings = Settings.from_env({"NEX_TOKEN": str(app["token"]), "NEX_INSTANCE_URL": server.base, "NEX_ALLOW_INSECURE": "1", "NEX_DATA_DIR": str(root / "data"), "NEX_LOG_DIR": str(root / "logs"), "NEX_LOG_LEVEL": "INFO"}, root)
            nex = Nex(settings, console_logs=False, randomness=random.Random(SEED))
            task = asyncio.get_running_loop().create_task(nex.run())
            known = await until("Nex commands", lambda: self.known_commands(owner, gid, str(app["id"])), 60.0)
            self.known = cast("dict[str, str]", known)

            await self.command(owner, general, "config", "automod", "regle", regle="mots", actif=True)
            await self.command(owner, general, "config", "automod", "liste", regle="mots", action="ajouter", valeur="interdit")
            curve = await self.command(owner, general, "xp", "config", "general", actif=True, base=100, gain_min=60, gain_max=60, delai="5s")
            self.assertIn(catalog.text("fr", "levels.curve_title"), text_of(curve))
            applied = await self.press_in_place(owner, general, curve, control(curve, "xpg:curve"))
            self.assertIn(catalog.text("fr", "levels.curve_applied", count=0), text_of(applied))
            rewards = await self.command(owner, general, "xp", "recompenses", action="ajouter", niveau=1, role=regular)
            self.assertIn(f"<@&{regular}>", text_of(rewards))

            blocked = await self.say(camille, general, "un mot interdit ici")
            await owner.watcher.seek("MESSAGE_DELETE", lambda data: str(data.get("id")) == str(blocked["id"]))
            await asyncio.sleep(5.3)
            await self.say(camille, general, "Bonjour tout le monde")
            for index, extra in enumerate(extras):
                await self.say(extra, general, f"Bonjour, ici le membre numéro {index}")
            rank = await self.card(camille, general, "xp", "rang")
            self.assertFalse(section(rank, "app").get("ephemeral"))
            picture, attachment = await self.png_of(camille, rank)
            info = inspect(picture)
            self.assertEqual((info.width, info.height), (900, 280))
            self.assertIn("niveau 0", str(attachment.get("description")))
            self.assertIn(catalog.text("fr", "levels.card_progress", current="60", needed="100"), str(attachment.get("description")))
            await self.server.interact(camille, {"type": "component", "channel_id": general, "message_id": rank["id"], "custom_id": control(rank, "panel:close")})
            await owner.watcher.seek("MESSAGE_DELETE", lambda data: str(data.get("id")) == str(rank["id"]))
            self.assertEqual(self.bot_posts(owner, general, bot_id, catalog.text("fr", "levels.announce_default", user=f"<@{camille.id}>", level=1)), [])

            await asyncio.sleep(5.3)
            await self.say(camille, general, "Me revoilà pour discuter")
            expected = catalog.text("fr", "levels.announce_default", user=f"<@{camille.id}>", level=1)
            announced = await owner.watcher.seek("MESSAGE_CREATE", lambda message: str(message["author_id"]) == bot_id and str(message["channel_id"]) == general and str(message.get("content", "")) == expected, 45.0)
            self.assertEqual([str(user.get("id")) for user in cast("list[Json]", announced.get("mentions") or [])], [camille.id])
            await until("level reward", lambda: self.has_role(owner, gid, camille.id, regular))

            plain = await self.command(camille, general, "xp", "fond", url="http://169.254.169.254/latest/meta-data")
            self.assertTrue(section(plain, "app").get("ephemeral"))
            self.assertIn(catalog.text("fr", "levels.background_https"), text_of(plain))
            metadata = await self.command(dominique, general, "xp", "fond", url="https://169.254.169.254/latest/meta-data")
            self.assertTrue(section(metadata, "app").get("ephemeral"))
            self.assertIn(catalog.text("fr", "levels.background_host", host="169.254.169.254", hosts="").split(" Domaines")[0], text_of(metadata))
            self.assertEqual(metadata.get("attachments") or [], [])
            preview = await self.card(extras[0], general, "xp", "fond", couleur="#5865F2")
            self.assertFalse(section(preview, "app").get("ephemeral"))
            tinted, _ = await self.png_of(extras[0], preview)
            self.assertEqual((inspect(tinted).width, inspect(tinted).height), (900, 280))
            saved = await self.press_in_place(extras[0], general, preview, control(preview, "xpf:apply"))
            self.assertIn(catalog.text("fr", "levels.background_saved"), text_of(saved))
            pending = await asyncio.to_thread(self.post_file, camille, general, "fond.png", picture)
            posted = await server.ok("POST", f"/channels/{general}/messages", camille.auth, {"content": "", "attachment_ids": [str(pending["id"])]})
            stored = cast("list[Json]", posted.get("attachments") or [])
            self.assertEqual(len(stored), 1)
            self.assertIsNotNone(INSTANCE_ATTACHMENT_PATH.fullmatch(instance_path(str(stored[0]["url"]), instance_origin(server.base)) or ""))
            foreign = await self.server.interact(dominique, {"type": "message_command", "channel_id": general, "command_id": self.known[BACKGROUND_MENU], "target_id": posted["id"]})
            refused = await dominique.watcher.answer(str(foreign["id"]))
            self.assertIn(catalog.text("fr", "levels.background_not_yours"), text_of(refused))
            menu = await self.card_for(camille, general, {"type": "message_command", "channel_id": general, "command_id": self.known[BACKGROUND_MENU], "target_id": posted["id"]})
            self.assertFalse(section(menu, "app").get("ephemeral"))
            framed, _ = await self.png_of(camille, menu)
            self.assertEqual((inspect(framed).width, inspect(framed).height), (900, 280))
            kept = await self.press_in_place(camille, general, menu, control(menu, "xpf:apply"))
            self.assertIn(catalog.text("fr", "levels.background_saved"), text_of(kept))

            board = await self.command(owner, general, "xp", "classement")
            self.assertTrue(section(board, "app").get("ephemeral"))
            first = lines_of(board)
            self.assertEqual(len(first), 10)
            self.assertIn(f"<@{camille.id}>", first[0])
            second = await self.press_in_place(owner, general, board, labelled(board, catalog.text("fr", "kit.next")))
            self.assertEqual(len(lines_of(second)), 1)
            self.assertIn(catalog.text("fr", "kit.page", page=2, pages=2), str(section(second, "app").get("components")))
            by_messages = await self.press_in_place(owner, general, board, control(second, "xpc:kind"), ["messages"])
            self.assertIn(catalog.text("fr", "levels.kinds.messages"), str(embeds_of(by_messages)[0].get("title")))
            self.assertIn(f"<@{camille.id}>", lines_of(by_messages)[0])
            self.assertIn(catalog.text("fr", "levels.board_messages", count="3"), lines_of(by_messages)[0])
            weekly = await self.press_in_place(owner, general, board, control(by_messages, "xpc:period"), ["semaine"])
            title = str(embeds_of(weekly)[0].get("title"))
            self.assertIn(catalog.text("fr", "levels.periods.semaine"), title)
            self.assertIn(catalog.text("fr", "levels.kinds.messages"), title)
            self.assertIn(f"<@{camille.id}>", lines_of(weekly)[0])

            added = await self.command(owner, general, "xp", "add", membre=dominique.id, quantite=500)
            await self.press_in_place(owner, general, added, control(added, "xpa:add"))
            await until("reward from xp add", lambda: self.has_role(owner, gid, dominique.id, regular))
            fixed = await self.command(owner, general, "xp", "set", membre=dominique.id, niveau=0)
            await self.press_in_place(owner, general, fixed, control(fixed, "xpa:set"))
            await until("reward removed by xp set", lambda: self.lacks_role(owner, gid, dominique.id, regular))
            self.assertEqual([post for post in self.bot_posts(owner, general, bot_id, f"<@{dominique.id}>") if not section(post, "app").get("ephemeral")], [])
        except Exception as error:
            log_file = Path(folder.name) / "nex" / "logs" / "nex.log"
            tail = log_file.read_text(encoding="utf-8", errors="replace")[-4000:] if log_file.exists() else ""
            events = "\n".join(f"{frame.get('t')} {str(frame.get('d'))[:240]}" for frame in [entry for entry in owner.watcher.frames if entry.get("op") == 0][-15:])
            raise AssertionError(f"{error}\n--- nex ---\n{tail}\n--- owner ---\n{events}\n--- server ---\n{''.join(server.output[-40:])}") from error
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
