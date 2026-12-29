from __future__ import annotations

import asyncio
import sqlite3
import tempfile
import unittest
from collections.abc import Awaitable, Callable
from pathlib import Path
from typing import cast

from rcord_bot import AttachmentBuilder, Intents, Permissions, RcordBot

from nex_rcord.core.png_engine import CARD_HEIGHT, CARD_WIDTH, CardData, decode, initials_of, inspect, render_card

from .live_support import LIVE, REASON, Account, Json, NexProcess, Server, answer_to, custom_ids, embeds_of, section, until
from .support import quiet_logger

MENUS = ("Infos membre", "Casier", "Warn rapide", "Signaler au staff", "Infos / Traduire message")
BOT_PERMISSIONS = (
    Permissions.VIEW_CHANNEL
    | Permissions.SEND_MESSAGES
    | Permissions.ATTACH_FILES
    | Permissions.MANAGE_MESSAGES
    | Permissions.MANAGE_CHANNELS
    | Permissions.MANAGE_ROLES
    | Permissions.KICK_MEMBERS
    | Permissions.BAN_MEMBERS
    | Permissions.MODERATE_MEMBERS
)
INTENTS = Intents.GUILDS | Intents.GUILD_MEMBERS | Intents.GUILD_MESSAGES | Intents.MESSAGE_CONTENT
MOD_PERMISSIONS = Permissions.MODERATE_MEMBERS | Permissions.KICK_MEMBERS | Permissions.MANAGE_CHANNELS | Permissions.MANAGE_MESSAGES


def cases_in(database: Path, kind: str, reason: str) -> int:
    connection = sqlite3.connect(f"file:{database.as_posix()}?mode=ro", uri=True, timeout=10)
    try:
        row = connection.execute("SELECT COUNT(*) FROM mod_cases WHERE kind = ? AND reason = ?", (kind, reason)).fetchone()
        return int(row[0])
    finally:
        connection.close()


def text_of(message: Json) -> str:
    return f"{message.get('content', '')}\n{embeds_of(message)}"


def control(message: Json, action: str) -> str:
    for custom_id in custom_ids(message):
        parts = custom_id.split(":")
        if len(parts) >= 3 and f"{parts[1]}:{parts[2]}" == action:
            return custom_id
    raise AssertionError(f"no {action} control in {custom_ids(message)}")


@unittest.skipUnless(LIVE, REASON)
class NexAgainstRealServer(unittest.IsolatedAsyncioTestCase):
    server: Server

    @classmethod
    def setUpClass(cls) -> None:
        cls.server = Server("moderation")
        cls.server.start()

    @classmethod
    def tearDownClass(cls) -> None:
        cls.server.stop()

    async def slash(self, account: Account, channel: str, command_id: str, options: list[Json]) -> Json:
        accepted = await self.server.interact(account, {"type": "command", "channel_id": channel, "command_id": command_id, "options": options})
        return await account.watcher.answer(str(accepted["id"]))

    async def modal_for(self, account: Account, body: Json) -> tuple[Json, Json]:
        accepted = await self.server.interact(account, body)
        form = await account.watcher.seek("INTERACTION_MODAL_CREATE", lambda data: data.get("interaction_id") == accepted["id"])
        return accepted, form

    async def say(self, account: Account, channel: str, content: str) -> Json:
        return cast("Json", await self.server.ok("POST", f"/channels/{channel}/messages", account.auth, {"content": content}))

    async def updated(self, account: Account, message: Json, send: Callable[[], Awaitable[object]]) -> Json:
        def same(data: Json) -> bool:
            return str(data.get("id")) == str(message["id"])

        before = len(account.watcher.matching("MESSAGE_UPDATE", same))
        await send()

        async def newer() -> Json | None:
            found = account.watcher.matching("MESSAGE_UPDATE", same)
            return found[-1] if len(found) > before else None

        return cast("Json", await until("panel update", newer))

    async def click(self, account: Account, channel: str, message: Json, custom_id: str, values: list[str] | None = None) -> Json:
        body: Json = {"type": "component", "channel_id": channel, "message_id": message["id"], "custom_id": custom_id}
        if values is not None:
            body["values"] = values
        return await self.updated(account, message, lambda: self.server.interact(account, body))

    async def submit(self, account: Account, message: Json, form: Json, values: dict[str, str]) -> Json:
        body: Json = {"type": "modal_submit", "modal_id": form["id"], "values": [{"custom_id": key, "value": value} for key, value in values.items()]}
        return await self.updated(account, message, lambda: self.server.interact(account, body))

    async def test_moderation_menus_card_and_single_instance(self) -> None:
        server = self.server
        owner = await server.register("nex_patronne")
        modo = await server.register("nex_modo")
        camille = await server.register("nex_camille")
        await server.open_private_messages(owner, modo, camille)
        accounts = (owner, modo, camille)
        folder = tempfile.TemporaryDirectory()
        nex: NexProcess | None = None
        twin: NexProcess | None = None
        try:
            guild = await server.guild(owner, "Café des modos")
            gid, text = guild["id"], guild["text"]
            await server.join(owner, gid, modo)
            await server.join(owner, gid, camille)
            logs = str((await server.ok("POST", f"/guilds/{gid}/channels", owner.auth, {"name": "journaux", "kind": "text"}))["id"])
            app = await server.application(owner, gid, "Nex", BOT_PERMISSIONS, INTENTS)
            await server.ok("PATCH", f"/guilds/{gid}/roles/{app['role_id']}", owner.auth, {"position": 10})
            moderators = await server.ok("POST", f"/guilds/{gid}/roles", owner.auth, {"name": "Modérateurs", "permissions": MOD_PERMISSIONS})
            await server.ok("PUT", f"/guilds/{gid}/members/{modo.id}/roles/{moderators['id']}", owner.auth)

            nex = NexProcess(server, str(app["token"]), Path(folder.name) / "nex", "nex")
            nex.start()
            await nex.wait_for("command(s) synchronised")
            known = await until("Nex commands", lambda: self.known_commands(owner, gid, str(app["id"])))
            self.assertTrue({"mod", "config", "langue", "help", *MENUS} <= set(known))

            configured = await self.slash(owner, text, known["config"], [{"name": "logs", "options": [{"name": "salon", "value": logs}]}])
            self.assertTrue(configured["app"]["ephemeral"])
            self.assertIn(f"<#{logs}>", text_of(configured))
            thresholds = await self.slash(owner, text, known["config"], [{"name": "moderation", "options": [{"name": "paliers", "options": [{"name": "valeur", "value": "3:timeout:10m"}]}]}])
            self.assertIn("3:timeout:10m", text_of(thresholds))

            panel = await self.slash(owner, text, known["config"], [{"name": "voir", "options": cast("list[Json]", [])}])
            self.assertIn("Configuration de Nex", text_of(panel))
            self.assertIn(f"<#{logs}>", text_of(panel))
            sanctions = await self.click(owner, text, panel, control(panel, "cfg:open"), ["sanctions"])
            self.assertIn("3:timeout:10m", text_of(sanctions))
            _opened, expiry = await self.modal_for(owner, {"type": "component", "channel_id": text, "message_id": panel["id"], "custom_id": control(sanctions, "cfg:exp")})
            self.assertEqual(expiry["components"][0].get("value"), "0")
            saved = await self.submit(owner, panel, expiry, {"jours": "30"})
            self.assertIn("Réglage enregistré", text_of(saved))
            self.assertIn("30 jour(s)", text_of(saved))
            settings = await self.slash(owner, text, known["config"], [{"name": "voir", "options": cast("list[Json]", [])}])
            self.assertIn("30 jour(s)", text_of(settings))

            warned = await self.slash(modo, text, known["mod"], [{"name": "warn", "options": [{"name": "membre1", "value": camille.id}, {"name": "raison", "value": "Spam répété"}]}])
            self.assertIn("Cas n° 1 · Avertissement", text_of(warned))
            self.assertIn(f"<@{camille.id}>", text_of(warned))
            self.assertIn("case:show", ":".join(custom_ids(warned)))
            logged = await owner.watcher.seek("MESSAGE_CREATE", lambda message: message["channel_id"] == logs and any("Cas n° 1" in str(embed.get("title")) for embed in embeds_of(message)))
            self.assertEqual(logged["author_id"], app["bot_id"])
            self.assertIn("Spam répété", str(embeds_of(logged)))

            timed = await self.slash(modo, text, known["mod"], [{"name": "timeout", "options": [{"name": "membre", "value": camille.id}, {"name": "duree", "value": "1h30"}, {"name": "raison", "value": "Flood"}]}])
            self.assertIn("1 h 30 min", text_of(timed))
            self.assertIn("Cas n° 2", text_of(timed))
            self.assertIn("prévenu par message privé", text_of(timed))
            dm = await camille.watcher.seek("DM_MESSAGE_CREATE", lambda event: "Exclusion temporaire" in str(section(event, "message").get("content", "")))
            self.assertEqual(dm["message"]["author_id"], app["bot_id"])
            self.assertIn("Café des modos", dm["message"]["content"])
            self.assertIn("Flood", dm["message"]["content"])
            audit = await server.ok("GET", f"/guilds/{gid}/audit-logs?target_id={camille.id}", owner.auth)
            self.assertTrue(any(entry.get("reason") == "Flood" for entry in audit["entries"]))

            sheet = await self.slash(modo, text, known["mod"], [{"name": "case", "options": [{"name": "numero", "value": 1}]}])
            self.assertTrue(control(sheet, "case:edit").endswith(":1"))
            self.assertTrue(control(sheet, "case:delete").endswith(":1"))
            _clicked, form = await self.modal_for(modo, {"type": "component", "channel_id": text, "message_id": sheet["id"], "custom_id": control(sheet, "case:edit")})
            field = form["components"][0]
            self.assertEqual(field.get("value"), "Spam répété")
            submitted = await server.interact(modo, {"type": "modal_submit", "modal_id": form["id"], "values": [{"custom_id": field["custom_id"], "value": "Spam répété dans le salon général"}]})
            edited = await modo.watcher.seek("MESSAGE_UPDATE", lambda message: message["id"] == sheet["id"] or answer_to(str(submitted["id"]))(message))
            self.assertTrue(any("Spam répété dans le salon général" in str(embed) for embed in embeds_of(edited)))
            await owner.watcher.seek("MESSAGE_CREATE", lambda message: message["channel_id"] == logs and any("Raison modifiée" in str(embed) for embed in embeds_of(message)))

            history = await self.slash(modo, text, known["mod"], [{"name": "history", "options": [{"name": "membre", "value": camille.id}]}])
            listing = str(embeds_of(history))
            self.assertIn("Spam répété dans le salon général", listing)
            self.assertIn("1 h 30 min", listing)

            lifted = await self.slash(modo, text, known["mod"], [{"name": "untimeout", "options": [{"name": "membre", "value": camille.id}]}])
            self.assertIn("Cas n° 3", text_of(lifted))
            locked = await self.slash(modo, text, known["mod"], [{"name": "lock", "options": [{"name": "raison", "value": f"@everyone <@&{moderators['id']}> on se calme"}]}])
            self.assertIn("verrouillé", text_of(locked))
            notice = await owner.watcher.seek("MESSAGE_CREATE", lambda message: message["channel_id"] == text and message["author_id"] == app["bot_id"] and message.get("content", "").startswith("🔒"))
            self.assertIn("\\@everyone", notice["content"])
            self.assertIn("\\@Modérateurs", notice["content"])
            self.assertEqual(notice.get("mention_roles") or [], [])
            self.assertFalse(notice.get("mention_everyone", False))
            overwrites = cast("list[Json]", await server.ok("GET", f"/channels/{text}/overwrites", owner.auth))
            everyone = next(entry for entry in overwrites if str(entry["target_id"]) == gid)
            self.assertTrue(int(everyone["deny"]) & Permissions.SEND_MESSAGES)
            refused, refusal = await asyncio.to_thread(server.call, "POST", f"/channels/{text}/messages", camille.auth, {"content": "je peux parler ?"})
            self.assertEqual(refused, 403)
            self.assertNotEqual(cast("Json", refusal).get("code"), 40035)
            inside: Json = {"type": "command", "channel_id": text, "command_id": known["mod"], "options": [{"name": "unlock", "options": cast("list[Json]", [])}]}
            stuck, _stuck_body = await asyncio.to_thread(server.call, "POST", "/interactions", modo.auth, inside)
            self.assertEqual(stuck, 403)
            unlocked = await self.slash(modo, logs, known["mod"], [{"name": "unlock", "options": [{"name": "salon", "value": text}]}])
            self.assertIn("déverrouillé", text_of(unlocked))
            after = cast("list[Json]", await server.ok("GET", f"/channels/{text}/overwrites", owner.auth))
            self.assertFalse(any(str(entry["target_id"]) == gid for entry in after))
            await self.say(camille, text, "merci")

            target = await self.say(modo, text, "Message à signaler pour le test")
            _report, form = await self.modal_for(camille, {"type": "message_command", "channel_id": text, "command_id": known["Signaler au staff"], "target_id": target["id"]})
            submitted = await server.interact(camille, {"type": "modal_submit", "modal_id": form["id"], "values": [{"custom_id": "raison", "value": "Contenu déplacé"}]})
            thanks = await camille.watcher.answer(str(submitted["id"]))
            self.assertIn("signalement", text_of(thanks))
            await owner.watcher.seek("MESSAGE_CREATE", lambda message: message["channel_id"] == logs and "Contenu déplacé" in str(embeds_of(message)))

            _quick, form = await self.modal_for(modo, {"type": "user_command", "channel_id": text, "command_id": known["Warn rapide"], "target_id": camille.id})
            self.assertTrue(form["custom_id"].startswith("nex:qwarn:submit:"))
            self.assertTrue(form["custom_id"].endswith(f":{camille.id}"))
            submitted = await server.interact(modo, {"type": "modal_submit", "modal_id": form["id"], "values": [{"custom_id": "raison", "value": "Langage"}]})
            quick = await modo.watcher.answer(str(submitted["id"]))
            self.assertIn("Cas n° 4", text_of(quick))
            first_warns = await self.slash(modo, text, known["mod"], [{"name": "warn", "options": [{"name": "membre1", "value": camille.id}, {"name": "raison", "value": "Troisième"}]}])
            self.assertIn("Palier", text_of(first_warns))
            self.assertIn("10 min", text_of(first_warns))

            infos = await self.server.interact(modo, {"type": "user_command", "channel_id": text, "command_id": known["Infos membre"], "target_id": camille.id})
            card = await modo.watcher.answer(str(infos["id"]))
            self.assertIn("nex_camille", str(embeds_of(card)))

            center = await self.slash(modo, text, known["help"], [])
            self.assertTrue(center["app"]["ephemeral"])
            self.assertIn("Centre d’aide de Nex", text_of(center))
            moderation = await self.click(modo, text, center, control(center, "help:cat"), ["moderation"])
            self.assertIn("🔒 `/mod ban`", text_of(moderation))
            following = next(custom_id for custom_id in custom_ids(moderation) if ":help:catp:" in custom_id and custom_id.endswith(":moderation:2"))
            second = await self.click(modo, text, center, following)
            self.assertIn("`/mod warn`", text_of(second))
            sheet_of_warn = await self.click(modo, text, center, control(second, "help:cmd"), ["slash:mod.warn"])
            self.assertIn("/mod warn membre1:@membre [raison:texte]", text_of(sheet_of_warn))
            self.assertIn("Exclure temporairement", text_of(sheet_of_warn))
            self.assertIn("Vous pouvez utiliser cette commande.", text_of(sheet_of_warn))
            home = await self.click(modo, text, center, control(sheet_of_warn, "help:home"))
            self.assertIn("Centre d’aide de Nex", text_of(home))
            _searching, search = await self.modal_for(modo, {"type": "component", "channel_id": text, "message_id": center["id"], "custom_id": control(home, "help:search")})
            self.assertEqual(search["components"][0]["custom_id"], "requete")
            found = await self.submit(modo, center, search, {"requete": "DEVERROUILLER"})
            self.assertIn("/mod unlock", text_of(found))
            self.assertIn("Syntaxe", text_of(found))


            sender = RcordBot(str(app["token"]), server.base, logger=quiet_logger(), allow_insecure=True)
            picture = render_card(CardData(title="Élodie Garçon", subtitle="Carte d’exemple", lines=("Niveau 12", "Été, forêt, œuvre"), initials=initials_of("Élodie Garçon"), progress=0.62, progress_label="62 %"))
            posted = await sender.send_message(text, "Carte d’exemple", files=[AttachmentBuilder(picture, name="carte-exemple.png")])
            attachments = posted.get("attachments") or []
            self.assertEqual(len(attachments), 1)
            self.assertEqual(attachments[0].get("content_type"), "image/png")
            downloaded = await asyncio.to_thread(server.download, str(attachments[0].get("url")), owner.auth)
            info = inspect(downloaded)
            self.assertEqual((info.width, info.height), (CARD_WIDTH, CARD_HEIGHT))
            self.assertEqual(decode(downloaded).pixels, decode(picture).pixels)

            code = await nex.stop()
            if code is not None:
                self.assertEqual(code, 0)
                self.assertIn("Nex stopped", nex.text)
            nex = NexProcess(server, str(app["token"]), Path(folder.name) / "nex", "nex-restart")
            nex.start()
            await nex.wait_for("nothing to synchronise")
            restarted = nex
            await until("Nex ready again", lambda: asyncio.sleep(0, "Nex is ready" in restarted.text))
            noted = await self.slash(modo, text, known["mod"], [{"name": "note", "options": [{"name": "membre", "value": camille.id}, {"name": "texte", "value": "unique"}]}])
            self.assertIn("Cas n° 7", text_of(noted))

            twin = NexProcess(server, str(app["token"]), Path(folder.name) / "twin", "twin")
            twin.start()
            self.assertEqual(await twin.exited(45), 3)
            self.assertIn("Une autre copie de Nex", twin.text)
            self.assertTrue(nex.alive)
            once = await server.interact(owner, {"type": "command", "channel_id": text, "command_id": known["mod"], "options": [{"name": "note", "options": [{"name": "membre", "value": camille.id}, {"name": "texte", "value": "une seule fois"}]}]})
            single = await owner.watcher.answer(str(once["id"]))
            self.assertIn("Cas n° 8", text_of(single))
            await asyncio.sleep(2)
            replies = owner.watcher.matching("MESSAGE_CREATE", answer_to(str(once["id"])))
            self.assertEqual(len(replies), 1)
            self.assertEqual(cases_in(Path(folder.name) / "nex" / "data" / "nex.db", "note", "une seule fois"), 1)
            self.assertFalse((Path(folder.name) / "twin" / "data" / "nex.db").exists() and cases_in(Path(folder.name) / "twin" / "data" / "nex.db", "note", "une seule fois") > 0)
        except Exception as error:
            newline = chr(10)
            tails = "".join(f"{newline}--- {process.label} ---{newline}{process.text[-3000:]}" for process in (nex, twin) if process is not None)
            recent = [f"{frame.get('t')} {str(frame.get('d'))[:300]}" for frame in [entry for entry in modo.watcher.frames if entry.get("op") == 0][-10:]]
            raise AssertionError(f"{error}{tails}{newline}--- server ---{newline}{''.join(server.output[-40:])}{newline}--- modo ---{newline}{newline.join(recent)}") from error
        finally:
            for process in (twin, nex):
                if process is not None:
                    await process.stop()
            for account in accounts:
                await account.watcher.close()
            folder.cleanup()

    async def known_commands(self, owner: Account, guild_id: str, application_id: str) -> dict[str, str] | None:
        known = await self.server.commands(owner, guild_id, application_id)
        return known if {"mod", "config", "langue", "help", *MENUS} <= set(known) else None


if __name__ == "__main__":
    unittest.main()
