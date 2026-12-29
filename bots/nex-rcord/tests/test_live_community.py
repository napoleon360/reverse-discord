from __future__ import annotations

import asyncio
import datetime as dt
import logging
import random
import signal
import tempfile
import time
import unittest
from collections.abc import Awaitable, Callable
from pathlib import Path
from typing import cast

from rcord_bot import Intents, Permissions

from nex_rcord.app import Nex
from nex_rcord.core.config import Settings
from nex_rcord.core.i18n import Catalog

from .live_support import LIVE, REASON, Account, Json, Server, custom_ids, embeds_of, section, until

BOT_PERMISSIONS = (
    Permissions.VIEW_CHANNEL
    | Permissions.SEND_MESSAGES
    | Permissions.MANAGE_CHANNELS
    | Permissions.MANAGE_ROLES
    | Permissions.MANAGE_GUILD
    | Permissions.MOVE_MEMBERS
    | Permissions.CONNECT
    | Permissions.SPEAK
)
INTENTS = Intents.GUILDS | Intents.GUILD_MEMBERS | Intents.GUILD_MESSAGES | Intents.GUILD_VOICE_STATES
ZONE = dt.timezone(dt.timedelta(hours=1))
IDEA = "Organiser une soirée jeux de société chaque premier vendredi du mois"


def text_of(message: Json) -> str:
    return f"{message.get('content', '')}\n{embeds_of(message)}"


def labels_of(message: Json) -> list[str]:
    found: list[str] = []
    for row in cast("list[Json]", section(message, "app").get("components") or []):
        for component in cast("list[Json]", row.get("components") or []):
            found.append(str(component.get("label", "")))
    return found


def control(message: Json, action: str) -> str:
    for custom_id in custom_ids(message):
        parts = custom_id.split(":")
        if len(parts) >= 3 and f"{parts[1]}:{parts[2]}" == action:
            return custom_id
    raise AssertionError(f"no {action} control in {custom_ids(message)}")


@unittest.skipUnless(LIVE, REASON)
class CommunityAgainstRealServer(unittest.IsolatedAsyncioTestCase):
    server: Server

    @classmethod
    def setUpClass(cls) -> None:
        cls.server = Server("community")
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

    async def known_commands(self, owner: Account, guild_id: str, application_id: str) -> dict[str, str] | None:
        known = await self.server.commands(owner, guild_id, application_id)
        return known if {"giveaway", "evenement", "suggestion", "birthday", "config"} <= set(known) else None

    async def bot_message(self, account: Account, fragment: str, channel: str | None = None) -> Json:
        def check(message: Json) -> bool:
            return (channel is None or str(message.get("channel_id")) == channel) and any(fragment in entry for entry in custom_ids(message))

        return await account.watcher.seek("MESSAGE_CREATE", check, 45.0)

    async def dm_to(self, account: Account, fragment: str) -> Json:
        found = await account.watcher.seek("DM_MESSAGE_CREATE", lambda event: fragment in str(section(event, "message").get("content", "")), 45.0)
        return section(found, "message")

    async def launch(self, settings: Settings) -> tuple[Nex, asyncio.Task[int]]:
        nex = Nex(settings, console_logs=False, randomness=random.Random(51))
        return nex, asyncio.get_running_loop().create_task(nex.run())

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

    async def roles_of(self, owner: Account, guild_id: str, user_id: str) -> list[str]:
        listed = cast("list[Json]", await self.server.ok("GET", f"/guilds/{guild_id}/member-roles", owner.auth))
        for entry in listed:
            if str(entry.get("user_id")) == user_id:
                return [str(role) for role in cast("list[object]", entry.get("role_ids") or [])]
        return []

    async def channel_ids(self, owner: Account, guild_id: str) -> set[str]:
        listed = cast("list[Json]", await self.server.ok("GET", f"/guilds/{guild_id}/channels", owner.auth))
        return {str(entry["id"]) for entry in listed}

    async def test_community_modules_from_the_panels_to_the_dms(self) -> None:
        server = self.server
        catalog = Catalog.load()

        def t(key: str, **values: object) -> str:
            return catalog.text("fr", key, **values)

        owner = await server.register("cm_patronne")
        camille = await server.register("cm_camille")
        sam = await server.register("cm_sam")
        await server.open_private_messages(owner, camille, sam)
        accounts = (owner, camille, sam)
        folder = tempfile.TemporaryDirectory()
        previous = {signum: signal.getsignal(signum) for signum in (signal.SIGINT, signal.SIGTERM)}
        nex: Nex | None = None
        task: asyncio.Task[int] | None = None
        try:
            guild = await server.guild(owner, "Café communautaire")
            gid, general = guild["id"], guild["text"]
            for member in (camille, sam):
                await server.join(owner, gid, member)
            hub = str((await server.ok("POST", f"/guilds/{gid}/channels", owner.auth, {"name": "Créer un salon", "kind": "voice"}))["id"])
            app = await server.application(owner, gid, "Nex", BOT_PERMISSIONS, INTENTS)
            await server.ok("PATCH", f"/guilds/{gid}/roles/{app['role_id']}", owner.auth, {"position": 10})
            party = str((await server.ok("POST", f"/guilds/{gid}/roles", owner.auth, {"name": "Anniversaire", "permissions": 0, "position": 1}))["id"])
            root = Path(folder.name) / "nex"
            settings = Settings.from_env(
                {"NEX_TOKEN": str(app["token"]), "NEX_INSTANCE_URL": server.base, "NEX_ALLOW_INSECURE": "1", "NEX_DATA_DIR": str(root / "data"), "NEX_LOG_DIR": str(root / "logs"), "NEX_LOG_LEVEL": "INFO"},
                root,
            )
            nex, task = await self.launch(settings)
            known = cast("dict[str, str]", await until("Nex commands", lambda: self.known_commands(owner, gid, str(app["id"])), 60.0))

            home = await self.slash(owner, general, known["config"], [{"name": "voir", "options": cast("list[Json]", [])}])
            self.assertTrue(section(home, "app").get("ephemeral"))
            page = await self.click(owner, general, home, control(home, "cfg:community"), ["evenements"])
            form = await self.modal_for(owner, {"type": "component", "channel_id": general, "message_id": home["id"], "custom_id": control(page, "evc:tz")})
            page = await self.submit_update(owner, home, form, {"fuseau": "UTC+01:00"})
            self.assertIn(t("events.zone_set", zone="UTC+01:00"), text_of(page))
            page = await self.click(owner, general, home, control(page, "cfg:home"))
            page = await self.click(owner, general, home, control(page, "cfg:community"), ["suggestions"])
            page = await self.click(owner, general, home, control(page, "sgc:channel"), [general])
            self.assertIn(t("suggestions.channel_set", channel=f"<#{general}>"), text_of(page))
            page = await self.click(owner, general, home, control(page, "cfg:home"))
            page = await self.click(owner, general, home, control(page, "cfg:community"), ["anniversaires"])
            page = await self.click(owner, general, home, control(page, "bdc:channel"), [general])
            page = await self.click(owner, general, home, control(page, "bdc:role"), [party])
            self.assertIn(t("birthdays.role_set", role=f"<@&{party}>"), text_of(page))
            form = await self.modal_for(owner, {"type": "component", "channel_id": general, "message_id": home["id"], "custom_id": control(page, "bdc:hour")})
            page = await self.submit_update(owner, home, form, {"heure": "0"})
            self.assertIn(t("birthdays.hour_set", hour="00"), text_of(page))
            page = await self.click(owner, general, home, control(page, "cfg:home"))
            page = await self.click(owner, general, home, control(page, "cfg:community"), ["vocaux"])
            page = await self.click(owner, general, home, control(page, "tvc:hubs"), [hub])
            self.assertIn(t("tempvoice.hubs_set", count=1), text_of(page))

            builder = await self.slash(
                owner,
                general,
                known["giveaway"],
                [{"name": "creer", "options": [{"name": "prix", "value": "Clavier mécanique"}, {"name": "duree", "value": "1h"}, {"name": "gagnants", "value": 1}, {"name": "salon", "value": general}]}],
            )
            self.assertIn("Clavier mécanique", text_of(builder))
            published = await self.click(owner, general, builder, control(builder, "gwa:publish"))
            self.assertIn(t("giveaways.published_title"), text_of(published))
            raffle = await self.bot_message(camille, "nexp:gw:join:", general)
            joined = await self.reply(camille, general, raffle, control(raffle, "gw:join"))
            self.assertTrue(section(joined, "app").get("ephemeral"))
            self.assertIn(t("giveaways.joined"), text_of(joined))
            number = int(control(raffle, "gw:join").rsplit(":", 1)[-1])
            ended = await self.slash(owner, general, known["giveaway"], [{"name": "end", "options": [{"name": "giveaway", "value": number}]}])
            self.assertIn(t("giveaways.ended_now", count=1, entrants=1), text_of(ended))
            won = await camille.watcher.seek("MESSAGE_CREATE", lambda message: str(message.get("channel_id")) == general and f"<@{camille.id}>" in str(message.get("content", "")), 45.0)
            self.assertIn("Clavier mécanique", str(won.get("content")))

            when = (dt.datetime.now(ZONE) + dt.timedelta(days=2)).strftime("%d/%m/%Y %H:%M")
            created = await self.slash(
                owner,
                general,
                known["evenement"],
                [{"name": "creer", "options": [{"name": "titre", "value": "Soirée jeux"}, {"name": "date", "value": when}, {"name": "places", "value": 1}, {"name": "salon", "value": general}]}],
            )
            self.assertIn(f"{when} (UTC+01:00)", text_of(created))
            board = await self.bot_message(sam, "nexp:ev:rsvp:", general)
            prefix = control(board, "ev:rsvp").rsplit(":", 1)[0]
            first = await self.reply(camille, general, board, f"{prefix}:going")
            self.assertIn(t("events.answer_saved", answer=t("events.rsvp.going")), text_of(first))
            waiting = await self.reply(sam, general, board, f"{prefix}:going")
            self.assertIn(t("events.answer_waiting", position=1), text_of(waiting))
            await asyncio.sleep(3.2)
            freed = await self.reply(camille, general, board, f"{prefix}:declined")
            self.assertIn(t("events.answer_saved", answer=t("events.rsvp.declined")), text_of(freed))
            promoted = await self.dm_to(sam, "Soirée jeux")
            self.assertIn("Une place s’est libérée", str(promoted.get("content")))
            self.assertEqual(str(promoted.get("author_id")), str(app["bot_id"]))
            self.assertFalse(promoted.get("embeds"))
            self.assertFalse(promoted.get("attachments"))

            posted = await self.slash(camille, general, known["suggestion"], [{"name": "creer", "options": [{"name": "texte", "value": IDEA}]}])
            self.assertIn(t("suggestions.published_title"), text_of(posted))
            card = await self.bot_message(sam, "nexp:sg:vote:", general)
            voted = await self.click(sam, general, card, control(card, "sg:vote"))
            self.assertEqual(labels_of(voted)[:2], ["1", "0"])
            staff = await self.reply(owner, general, card, control(card, "sg:staff"))
            self.assertTrue(section(staff, "app").get("ephemeral"))
            form = await self.modal_for(owner, {"type": "component", "channel_id": general, "message_id": staff["id"], "custom_id": control(staff, "sgs:status"), "values": ["accepted"]})
            saved = await self.submit_update(owner, staff, form, {"raison": "Prévu pour vendredi"})
            self.assertIn(t("suggestions.status_saved", status=t("suggestions.statuses.accepted")), text_of(saved))
            verdict = await self.dm_to(camille, "« Acceptée »")
            self.assertIn("Prévu pour vendredi", str(verdict.get("content")))
            self.assertFalse(verdict.get("embeds"))

            await server.ok("POST", "/voice/join", camille.auth, {"guild_id": gid, "channel_id": hub})
            started = time.monotonic()
            controls = await self.bot_message(camille, "nexp:tv:lock:")
            room = str(controls.get("channel_id"))
            self.assertNotEqual(room, hub)
            self.assertIn(room, await self.channel_ids(owner, gid))
            locked = await self.click(camille, room, controls, control(controls, "tv:lock"))
            self.assertIn(t("tempvoice.locked"), text_of(locked))
            await asyncio.sleep(3.5)
            hidden = await self.click(camille, room, controls, control(controls, "tv:hide"))
            self.assertIn(t("tempvoice.hidden"), text_of(hidden))
            seen = cast("list[Json]", await server.ok("GET", f"/guilds/{gid}/channels", camille.auth))
            self.assertIn(room, {str(entry["id"]) for entry in seen})
            await asyncio.sleep(3.5)
            shown = await self.click(camille, room, controls, control(controls, "tv:hide"))
            self.assertIn(t("tempvoice.visible"), text_of(shown))

            today = dt.datetime.now(ZONE).date()
            menu = await self.slash(camille, general, known["birthday"], [{"name": "menu", "options": cast("list[Json]", [])}])
            form = await self.modal_for(camille, {"type": "component", "channel_id": general, "message_id": menu["id"], "custom_id": control(menu, "bdm:set")})
            birthday = f"{today:%d/%m}/2000"
            mine = await self.submit_update(camille, menu, form, {"date": birthday})
            self.assertIn(t("birthdays.saved", date=birthday), text_of(mine))
            await self.halt(nex, task)
            nex, task = await self.launch(settings)
            wish = await camille.watcher.seek("MESSAGE_CREATE", lambda message: str(message.get("channel_id")) == general and "Joyeux anniversaire" in str(message.get("content", "")), 60.0)
            self.assertIn(f"<@{camille.id}> ({today.year - 2000} ans)", str(wish.get("content")))

            async def celebrated() -> bool | None:
                return True if party in await self.roles_of(owner, gid, camille.id) else None

            await until("birthday role", celebrated, 30.0)

            await asyncio.sleep(max(0.0, 16.0 - (time.monotonic() - started)))
            await server.ok("POST", "/voice/join", sam.auth, {"guild_id": gid, "channel_id": hub})
            second = await sam.watcher.seek("MESSAGE_CREATE", lambda message: str(message.get("channel_id")) not in (room, general) and any("nexp:tv:lock:" in entry for entry in custom_ids(message)), 45.0)
            await asyncio.sleep(2.0)
            reopened = await self.click(camille, room, controls, control(controls, "tv:lock"))
            self.assertIn(t("tempvoice.unlocked"), text_of(reopened))
            self.assertIn(room, await self.channel_ids(owner, gid))
            await server.ok("POST", "/voice/leave", camille.auth, {})

            async def removed() -> bool | None:
                return True if room not in await self.channel_ids(owner, gid) else None

            await until("temporary channel removal", removed, 45.0)
            self.assertIn(str(second.get("channel_id")), await self.channel_ids(owner, gid))
        except Exception as error:
            log_file = Path(folder.name) / "nex" / "logs" / "nex.log"
            tail = log_file.read_text(encoding="utf-8", errors="replace")[-5000:] if log_file.exists() else ""
            raise AssertionError(f"{error}\n--- nex ---\n{tail}\n--- server ---\n{''.join(server.output[-40:])}") from error
        finally:
            if nex is not None and task is not None:
                await self.halt(nex, task)
            for signum, handler in previous.items():
                signal.signal(signum, handler)
            for account in accounts:
                await account.watcher.close()
            folder.cleanup()


if __name__ == "__main__":
    unittest.main()
