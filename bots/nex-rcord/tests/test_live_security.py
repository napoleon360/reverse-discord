from __future__ import annotations

import asyncio
import logging
import random
import signal
import tempfile
import unittest
from collections.abc import Callable
from pathlib import Path
from typing import cast

from rcord_bot import Intents, Permissions

from nex_rcord.app import Nex
from nex_rcord.core.captcha import new_code, text_challenge
from nex_rcord.core.config import Settings
from nex_rcord.core.i18n import Catalog
from nex_rcord.core.png_engine import CARD_HEIGHT, CARD_WIDTH, inspect

from .live_support import LIVE, REASON, Account, Json, Server, custom_ids, embeds_of, until

SEED = 2051
BOT_PERMISSIONS = (
    Permissions.VIEW_CHANNEL
    | Permissions.SEND_MESSAGES
    | Permissions.ATTACH_FILES
    | Permissions.MANAGE_MESSAGES
    | Permissions.MANAGE_CHANNELS
    | Permissions.MANAGE_ROLES
    | Permissions.MANAGE_GUILD
    | Permissions.VIEW_AUDIT_LOG
    | Permissions.KICK_MEMBERS
    | Permissions.BAN_MEMBERS
    | Permissions.MODERATE_MEMBERS
)
INTENTS = Intents.GUILDS | Intents.GUILD_MEMBERS | Intents.GUILD_MESSAGES | Intents.MESSAGE_CONTENT


def text_of(message: Json) -> str:
    return f"{message.get('content', '')}\n{embeds_of(message)}"


def control(message: Json, action: str) -> str:
    for custom_id in custom_ids(message):
        parts = custom_id.split(":")
        if len(parts) >= 3 and f"{parts[1]}:{parts[2]}" == action:
            return custom_id
    raise AssertionError(f"no {action} control in {custom_ids(message)}")


def options(path: tuple[str, ...], values: dict[str, object]) -> list[Json]:
    leaves: list[Json] = [{"name": name, "value": value} for name, value in values.items()]
    nested = leaves
    for name in reversed(path):
        nested = [{"name": name, "options": nested}]
    return nested


@unittest.skipUnless(LIVE, REASON)
class SecurityAndWelcomeAgainstRealServer(unittest.IsolatedAsyncioTestCase):
    server: Server

    @classmethod
    def setUpClass(cls) -> None:
        cls.server = Server("security")
        cls.server.start()

    @classmethod
    def tearDownClass(cls) -> None:
        cls.server.stop()

    async def command(self, account: Account, channel: str, root: str, *path: str, **values: object) -> Json:
        accepted = await self.server.interact(account, {"type": "command", "channel_id": channel, "command_id": self.known[root], "options": options(path, values)})
        return await account.watcher.answer(str(accepted["id"]))

    async def press(self, account: Account, channel: str, message: Json, custom_id: str, values: list[str] | None = None) -> Json:
        body: Json = {"type": "component", "channel_id": channel, "message_id": message["id"], "custom_id": custom_id}
        if values is not None:
            body["values"] = values
        accepted = await self.server.interact(account, body)
        return await account.watcher.answer(str(accepted["id"]))

    async def press_in_place(self, account: Account, channel: str, message: Json, custom_id: str) -> Json:
        def same(data: Json) -> bool:
            return str(data.get("id")) == str(message["id"])

        before = len(account.watcher.matching("MESSAGE_UPDATE", same))
        await self.server.interact(account, {"type": "component", "channel_id": channel, "message_id": message["id"], "custom_id": custom_id})

        async def newer() -> Json | None:
            found = account.watcher.matching("MESSAGE_UPDATE", same)
            return found[-1] if len(found) > before else None

        return cast("Json", await until("panel update", newer))

    async def form(self, account: Account, channel: str, message: Json, custom_id: str) -> Json:
        accepted = await self.server.interact(account, {"type": "component", "channel_id": channel, "message_id": message["id"], "custom_id": custom_id})
        return await account.watcher.seek("INTERACTION_MODAL_CREATE", lambda data: data.get("interaction_id") == accepted["id"])

    async def fill(self, account: Account, form: Json, values: dict[str, str]) -> Json:
        accepted = await self.server.interact(account, {"type": "modal_submit", "modal_id": form["id"], "values": [{"custom_id": key, "value": value} for key, value in values.items()]})
        return await account.watcher.answer(str(accepted["id"]))

    async def say(self, account: Account, channel: str, content: str) -> Json:
        return cast("Json", await self.server.ok("POST", f"/channels/{channel}/messages", account.auth, {"content": content}))

    async def deleted(self, account: Account, channel: str, message_id: str) -> Json:
        return await account.watcher.seek("MESSAGE_DELETE", lambda data: str(data.get("id")) == message_id and str(data.get("channel_id")) == channel)

    async def roles_of(self, owner: Account, guild_id: str, user_id: str) -> set[str]:
        listed = cast("list[Json]", await self.server.ok("GET", f"/guilds/{guild_id}/member-roles", owner.auth))
        for entry in listed:
            if str(entry["user_id"]) == user_id:
                return {str(role) for role in entry["role_ids"]}
        return set()

    async def role(self, owner: Account, guild_id: str, name: str) -> str:
        created = await self.server.ok("POST", f"/guilds/{guild_id}/roles", owner.auth, {"name": name, "permissions": 0})
        return str(created["id"])

    async def channel(self, owner: Account, guild_id: str, name: str) -> str:
        return str((await self.server.ok("POST", f"/guilds/{guild_id}/channels", owner.auth, {"name": name, "kind": "text"}))["id"])

    async def everyone_denies_send(self, owner: Account, guild_id: str, channel: str) -> bool:
        overwrites = cast("list[Json]", await self.server.ok("GET", f"/channels/{channel}/overwrites", owner.auth))
        return any(str(entry["target_id"]) == guild_id and int(entry["deny"]) & Permissions.SEND_MESSAGES for entry in overwrites)

    async def bot_post(self, account: Account, channel: str, bot_id: str, check: Callable[[Json], bool]) -> Json:
        return await account.watcher.seek("MESSAGE_CREATE", lambda message: str(message["channel_id"]) == channel and str(message["author_id"]) == bot_id and check(message), 45.0)

    async def png_of(self, account: Account, message: Json) -> bytes:
        attachments = cast("list[Json]", message.get("attachments") or [])
        self.assertEqual(len(attachments), 1)
        self.assertEqual(attachments[0].get("content_type"), "image/png")
        return await asyncio.to_thread(self.server.download, str(attachments[0].get("url")), account.auth)

    async def known_commands(self, owner: Account, guild_id: str, application_id: str) -> dict[str, str] | None:
        known = await self.server.commands(owner, guild_id, application_id)
        return known if {"mod", "config"} <= set(known) else None

    async def test_automod_captcha_welcome_rules_panels_raid_and_ban_purge(self) -> None:
        server = self.server
        catalog = Catalog.load()
        mirror = random.Random(SEED)
        owner = await server.register("garde_patronne")
        camille = await server.register("garde_camille")
        accounts: list[Account] = [owner, camille]
        folder = tempfile.TemporaryDirectory()
        previous = {signum: signal.getsignal(signum) for signum in (signal.SIGINT, signal.SIGTERM)}
        nex: Nex | None = None
        gid = ""
        task: asyncio.Task[int] | None = None
        try:
            guild = await server.guild(owner, "Garde du café")
            gid, general = guild["id"], guild["text"]
            await server.join(owner, gid, camille)
            logs = await self.channel(owner, gid, "journaux")
            verify = await self.channel(owner, gid, "verification")
            app = await server.application(owner, gid, "Nex", BOT_PERMISSIONS, INTENTS)
            bot_id = str(app["bot_id"])
            await server.ok("PATCH", f"/guilds/{gid}/roles/{app['role_id']}", owner.auth, {"position": 10})
            unverified = await self.role(owner, gid, "Non vérifié")
            verified = await self.role(owner, gid, "Vérifié")
            member_role = await self.role(owner, gid, "Membre")
            red = await self.role(owner, gid, "Rouge")

            root = Path(folder.name) / "nex"
            settings = Settings.from_env({"NEX_TOKEN": str(app["token"]), "NEX_INSTANCE_URL": server.base, "NEX_ALLOW_INSECURE": "1", "NEX_DATA_DIR": str(root / "data"), "NEX_LOG_DIR": str(root / "logs"), "NEX_LOG_LEVEL": "INFO"}, root)
            nex = Nex(settings, console_logs=False, randomness=random.Random(SEED))
            task = asyncio.get_running_loop().create_task(nex.run())
            known = await until("Nex commands", lambda: self.known_commands(owner, gid, str(app["id"])), 60.0)
            self.known = cast("dict[str, str]", known)

            await self.command(owner, general, "config", "logs", salon=logs)
            await self.command(owner, general, "config", "automod", "regle", regle="mots", actif=True)
            listed = await self.command(owner, general, "config", "automod", "liste", regle="mots", action="ajouter", valeur="connard")
            self.assertIn("connard", text_of(listed))
            preview = await self.command(owner, general, "config", "automod", "tester", texte="quel c0nn4rd")
            self.assertTrue(preview["app"]["ephemeral"])
            self.assertIn("connard", text_of(preview))
            blocked = await self.say(camille, general, "quel c0nn4rd")
            await self.deleted(owner, general, str(blocked["id"]))
            await self.bot_post(owner, logs, bot_id, lambda message: "connard" in text_of(message))
            clean = await self.say(camille, general, "bonjour tout le monde")
            await asyncio.sleep(1.0)
            self.assertEqual(owner.watcher.matching("MESSAGE_DELETE", lambda data: str(data.get("id")) == str(clean["id"])), [])
            await server.ok("PATCH", f"/channels/{general}/messages/{clean['id']}", camille.auth, {"content": "en fait connard"})
            await self.deleted(owner, general, str(clean["id"]))

            await self.command(owner, general, "config", "accueil", "arrivee", salon=general, mode="carte", actif=True)
            await self.command(owner, general, "config", "autoroles", action="ajouter", role=member_role, mode="apres-reglement")
            await self.command(owner, general, "config", "reglement", salon=general, titre="Règlement du café", texte="Soyez courtois.\\nPas de publicité.", publier=True)
            rules = await self.bot_post(owner, general, bot_id, lambda message: any(custom.startswith("nexp:rules:accept") for custom in custom_ids(message)))
            self.assertIn("Soyez courtois.\nPas de publicité.", "".join(str(embed.get("description", "")) for embed in embeds_of(rules)))
            builder = await self.command(owner, general, "config", "panneaux-roles", "creer", titre="Couleurs")
            accepted = await self.server.interact(owner, {"type": "component", "channel_id": general, "message_id": builder["id"], "custom_id": control(builder, "wp:roles"), "values": [red]})
            self.assertTrue(accepted)
            await owner.watcher.seek("MESSAGE_UPDATE", lambda message: str(message.get("id")) == str(builder["id"]) and f"<@&{red}>" in text_of(message))
            await self.command(owner, general, "config", "panneaux-roles", "publier", numero=1, salon=general)
            panel = await self.bot_post(owner, general, bot_id, lambda message: any(custom.startswith("nexp:rp:t:") for custom in custom_ids(message)))

            setup = await self.command(owner, general, "config", "captcha", salon=verify, role_non_verifie=unverified, role_verifie=verified, actif=True)
            self.assertIn(f"<#{verify}>", text_of(setup))
            hidden = await self.press_in_place(owner, general, setup, control(setup, "cp:setup"))
            self.assertIn(f"<#{verify}>", text_of(hidden))

            newcomer = await server.register("garde_nouveau")
            accounts.append(newcomer)
            await server.join(owner, gid, newcomer)
            code = new_code(mirror)
            mirror.getrandbits(64)
            challenge = await self.bot_post(owner, verify, bot_id, lambda message: newcomer.id in str(message.get("content", "")))
            self.assertNotIn(code, text_of(challenge).upper())
            picture = await self.png_of(owner, challenge)
            self.assertTrue(picture.startswith(b"\x89PNG"))
            await until("unverified role", lambda: self.has_role(owner, gid, newcomer.id, unverified))
            self.assertEqual(owner.watcher.matching("MESSAGE_CREATE", lambda message: str(message["channel_id"]) == general and str(message["author_id"]) == bot_id and newcomer.id in str(message.get("content", ""))), [])
            wrong = await self.say(newcomer, verify, "AAAAAA")
            await self.deleted(owner, verify, str(wrong["id"]))
            typed = await self.say(newcomer, verify, code.lower())
            await self.deleted(owner, verify, str(typed["id"]))
            await until("verified role", lambda: self.has_role(owner, gid, newcomer.id, verified))
            self.assertNotIn(unverified, await self.roles_of(owner, gid, newcomer.id))
            welcome = await self.bot_post(owner, general, bot_id, lambda message: newcomer.id in str(message.get("content", "")))
            card = await self.png_of(owner, welcome)
            info = inspect(card)
            self.assertEqual((info.width, info.height), (CARD_WIDTH, CARD_HEIGHT))

            helper = await server.register("garde_aide")
            accounts.append(helper)
            await server.join(owner, gid, helper)
            new_code(mirror)
            mirror.getrandbits(64)
            second = await self.bot_post(owner, verify, bot_id, lambda message: helper.id in str(message.get("content", "")))
            await until("unverified role of the helper", lambda: self.has_role(owner, gid, helper.id, unverified))
            alternative = await self.press(helper, verify, second, control(second, "cap:alt"))
            question = text_challenge(catalog, "fr", mirror)
            self.assertTrue(alternative["app"]["ephemeral"])
            self.assertIn(question.question, text_of(alternative))
            self.assertEqual(alternative.get("attachments") or [], [])
            opened = await self.form(helper, verify, second, control(second, "cap:answer"))
            done = await self.fill(helper, opened, {"reponse": question.canonical})
            self.assertIn(catalog.text("fr", "captcha.passed_title"), text_of(done))
            await until("helper verified", lambda: self.has_role(owner, gid, helper.id, verified))

            thanks = await self.press(newcomer, general, rules, control(rules, "rules:accept"))
            self.assertTrue(thanks["app"]["ephemeral"])
            await until("rules role", lambda: self.has_role(owner, gid, newcomer.id, member_role))
            await asyncio.sleep(3.2)
            picked = await self.press(newcomer, general, panel, control(panel, "rp:t"))
            self.assertIn(f"<@&{red}>", text_of(picked))
            await until("panel role", lambda: self.has_role(owner, gid, newcomer.id, red))
            await asyncio.sleep(3.2)
            await self.press(newcomer, general, panel, control(panel, "rp:t"))
            await until("panel role removed", lambda: self.lacks_role(owner, gid, newcomer.id, red))

            await self.command(owner, general, "config", "captcha", actif=False)
            await self.command(owner, general, "config", "antiraid", "regler", actif=True, arrivees=2, secondes=120, minutes=30)
            raiders = [await server.register(f"garde_raid{index}") for index in range(2)]
            accounts.extend(raiders)
            for raider in raiders:
                await server.join(owner, gid, raider)
            await until("raid lock", lambda: self.everyone_denies_send(owner, gid, general), 45.0)
            self.assertFalse(await self.everyone_denies_send(owner, gid, verify))
            await self.bot_post(owner, logs, bot_id, lambda message: catalog.text("fr", "raid.locked_title") in text_of(message))
            lifted = await self.command(owner, logs, "config", "antiraid", "lever")
            self.assertTrue(lifted["app"]["ephemeral"])
            await self.bot_post(owner, logs, bot_id, lambda message: catalog.text("fr", "raid.lifted_title") in text_of(message))
            self.assertFalse(await self.everyone_denies_send(owner, gid, general))

            spam = [await self.say(raiders[0], general, f"publicité {index}") for index in range(2)]
            banned = await self.command(owner, general, "mod", "ban", membre=raiders[0].id, supprimer_messages="1h")
            self.assertIn(f"<@{raiders[0].id}>", text_of(banned))
            for message in spam:
                await until("purged message", lambda message=message: self.gone(owner, general, str(message["id"])))
        except Exception as error:
            log_file = Path(folder.name) / "nex" / "logs" / "nex.log"
            tail = log_file.read_text(encoding="utf-8", errors="replace")[-4000:] if log_file.exists() else ""
            listing = await asyncio.to_thread(server.call, "GET", f"/guilds/{gid}/member-roles", owner.auth) if gid else None
            tail += f"\n--- member-roles ---\n{listing}"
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

    async def has_role(self, owner: Account, guild_id: str, user_id: str, role_id: str) -> bool:
        return role_id in await self.roles_of(owner, guild_id, user_id)

    async def lacks_role(self, owner: Account, guild_id: str, user_id: str, role_id: str) -> bool:
        return role_id not in await self.roles_of(owner, guild_id, user_id)

    async def gone(self, owner: Account, channel: str, message_id: str) -> bool:
        status, _body = await asyncio.to_thread(self.server.call, "GET", f"/channels/{channel}/messages/{message_id}", owner.auth)
        return status == 404


if __name__ == "__main__":
    unittest.main()
