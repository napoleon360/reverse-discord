from __future__ import annotations

import asyncio
import logging
import random
import signal
import tempfile
import unittest
from collections.abc import MutableSequence
from pathlib import Path
from typing import Any, cast

from rcord_bot import Intents, Permissions

from nex_rcord.app import Nex
from nex_rcord.core.config import Settings
from nex_rcord.core.i18n import Catalog
from nex_rcord.core.png_engine import CHART_HEIGHT, CHART_WIDTH, inspect

from .live_support import LIVE, REASON, Account, Json, Server, answer_to, custom_ids, embeds_of, section, until

SEED = 2053
BOT_PERMISSIONS = Permissions.VIEW_CHANNEL | Permissions.SEND_MESSAGES | Permissions.ATTACH_FILES | Permissions.MANAGE_ROLES | Permissions.MANAGE_GUILD
INTENTS = Intents.GUILDS | Intents.GUILD_MEMBERS | Intents.GUILD_MESSAGES
COOLDOWN = 3.2
PAIR_DEAL = ("8♠", "8♥", "10♦", "7♣", "K♠", "K♥")


class StackedDeck(random.Random):
    def __init__(self, seed: int) -> None:
        super().__init__(seed)
        self.top: tuple[str, ...] = ()

    def shuffle(self, x: MutableSequence[Any]) -> None:
        super().shuffle(x)
        wanted = self.top
        if not wanted or any(card not in x for card in wanted):
            return
        self.top = ()
        for card in wanted:
            x.remove(card)
        x.extend(reversed(wanted))


def text_of(message: Json) -> str:
    return f"{message.get('content', '')}\n{embeds_of(message)}"


def control(message: Json, action: str) -> str:
    for custom_id in custom_ids(message):
        parts = custom_id.split(":")
        if len(parts) >= 3 and f"{parts[1]}:{parts[2]}" == action:
            return custom_id
    raise AssertionError(f"no {action} control in {custom_ids(message)}")


def options(path: tuple[str, ...], values: dict[str, object]) -> list[Json]:
    nested: list[Json] = [{"name": name, "value": value} for name, value in values.items()]
    for name in reversed(path):
        nested = [{"name": name, "options": nested}]
    return nested


def footer_of(message: Json) -> str:
    return str(cast("Json", embeds_of(message)[0].get("footer") or {}).get("text", ""))


@unittest.skipUnless(LIVE, REASON)
class EconomyAgainstRealServer(unittest.IsolatedAsyncioTestCase):
    server: Server
    known: dict[str, str]

    @classmethod
    def setUpClass(cls) -> None:
        cls.server = Server("economy")
        cls.server.start()

    @classmethod
    def tearDownClass(cls) -> None:
        cls.server.stop()

    async def command(self, account: Account, channel: str, root: str, *path: str, **values: object) -> Json:
        accepted = await self.server.interact(account, {"type": "command", "channel_id": channel, "command_id": self.known[root], "options": options(path, values)})
        return await account.watcher.answer(str(accepted["id"]))

    async def card(self, account: Account, channel: str, root: str, *path: str, **values: object) -> Json:
        accepted = await self.server.interact(account, {"type": "command", "channel_id": channel, "command_id": self.known[root], "options": options(path, values)})
        check = answer_to(str(accepted["id"]))

        async def found() -> Json | None:
            for message in reversed(account.watcher.matching("MESSAGE_CREATE", check) + account.watcher.matching("MESSAGE_UPDATE", check)):
                status, stored = await asyncio.to_thread(self.server.call, "GET", f"/channels/{channel}/messages/{message['id']}", account.auth)
                if status == 200 and isinstance(stored, dict) and cast("Json", stored).get("attachments"):
                    return {**message, **cast("Json", stored)}
            return None

        return cast("Json", await until("a public chart", found, 45.0))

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

    async def has_role(self, owner: Account, guild_id: str, user_id: str, role_id: str) -> bool:
        listed = cast("list[Json]", await self.server.ok("GET", f"/guilds/{guild_id}/member-roles", owner.auth))
        return any(str(entry["user_id"]) == user_id and role_id in {str(role) for role in entry["role_ids"]} for entry in listed)

    async def known_commands(self, owner: Account, guild_id: str, application_id: str) -> dict[str, str] | None:
        known = await self.server.commands(owner, guild_id, application_id)
        return known if {"eco", "boutique", "bourse", "casino", "config"} <= set(known) else None

    async def test_daily_work_shop_market_chart_and_casino(self) -> None:
        server = self.server
        catalog = Catalog.load()

        def t(key: str, **values: object) -> str:
            return catalog.text("fr", key, **values)

        owner = await server.register("eco_patronne")
        camille = await server.register("eco_camille")
        dominique = await server.register("eco_dominique")
        accounts: list[Account] = [owner, camille, dominique]
        folder = tempfile.TemporaryDirectory()
        previous = {signum: signal.getsignal(signum) for signum in (signal.SIGINT, signal.SIGTERM)}
        nex: Nex | None = None
        task: asyncio.Task[int] | None = None
        try:
            guild = await server.guild(owner, "Économie du café")
            gid, general = guild["id"], guild["text"]
            await server.join(owner, gid, camille)
            await server.join(owner, gid, dominique)
            app = await server.application(owner, gid, "Nex", BOT_PERMISSIONS, INTENTS)
            await server.ok("PATCH", f"/guilds/{gid}/roles/{app['role_id']}", owner.auth, {"position": 10})
            created = await server.ok("POST", f"/guilds/{gid}/roles", owner.auth, {"name": "VIP", "permissions": 0})
            vip = str(created["id"])

            root = Path(folder.name) / "nex"
            settings = Settings.from_env({"NEX_TOKEN": str(app["token"]), "NEX_INSTANCE_URL": server.base, "NEX_ALLOW_INSECURE": "1", "NEX_DATA_DIR": str(root / "data"), "NEX_LOG_DIR": str(root / "logs"), "NEX_LOG_LEVEL": "INFO"}, root)
            deck = StackedDeck(SEED)
            nex = Nex(settings, console_logs=False, randomness=deck)
            task = asyncio.get_running_loop().create_task(nex.run())
            self.known = cast("dict[str, str]", await until("Nex commands", lambda: self.known_commands(owner, gid, str(app["id"])), 60.0))

            closed = await self.command(camille, general, "eco", "crime")
            self.assertTrue(section(closed, "app").get("ephemeral"))
            self.assertIn(t("economy.disabled"), text_of(closed))
            admin = await self.command(owner, general, "eco", "admin")
            self.assertTrue(section(admin, "app").get("ephemeral"))
            enabled = await self.press_in_place(owner, general, admin, control(admin, "ecoa:toggle"))
            self.assertIn(t("economy.toggled.enabled_on"), text_of(enabled))

            daily = await self.command(camille, general, "eco", "daily")
            self.assertFalse(section(daily, "app").get("ephemeral"))
            self.assertIn(t("economy.daily_got", amount="250 \U0001FA99"), text_of(daily))
            jobs = await self.command(camille, general, "eco", "metier")
            preview = await self.press_in_place(camille, general, jobs, control(jobs, "ecoj:pick"), ["boulanger"])
            self.assertIn(t("economy.job_blurb.boulanger"), text_of(preview))
            taken = await self.press_in_place(camille, general, jobs, control(preview, "ecoj:take"))
            self.assertIn(t("economy.jobs.boulanger"), text_of(taken))
            work = await self.command(camille, general, "eco", "work")
            self.assertFalse(section(work, "app").get("ephemeral"))
            self.assertIn(t("economy.work_title"), text_of(work))
            self.assertIn(t("economy.jobs.boulanger"), text_of(work))

            sensitive = await server.ok("POST", f"/guilds/{gid}/roles", owner.auth, {"name": "Videur", "permissions": Permissions.KICK_MEMBERS})
            refused = await self.command(owner, general, "boutique", "ajouter-article", nom="Videur", prix=10, type="role", role=str(sensitive["id"]))
            self.assertIn(t("permissions.auto_role_sensitive", role="Videur", permissions="KICK_MEMBERS"), text_of(refused))
            await asyncio.sleep(COOLDOWN)
            added = await self.command(owner, general, "boutique", "ajouter-article", nom="VIP", prix=100, type="role-temporaire", role=vip, duree="1h", categorie="Rôles")
            self.assertIn(t("shop.added_title"), text_of(added))
            await asyncio.sleep(COOLDOWN)
            await self.command(owner, general, "boutique", "ajouter-article", nom="Bourse", prix=50, type="conso-argent", valeur="100-200", stock=3)
            bought = await self.command(camille, general, "boutique", "acheter", article="VIP")
            self.assertIn(t("shop.bought", item="VIP", price="100 \U0001FA99"), text_of(bought))
            await until("temporary role", lambda: self.has_role(owner, gid, camille.id, vip))
            await asyncio.sleep(COOLDOWN)
            await self.command(camille, general, "boutique", "acheter", article="#2")
            inventory = await self.command(camille, general, "boutique", "inventaire")
            self.assertIn("Bourse", text_of(inventory))
            self.assertIn(f"<@&{vip}>", text_of(inventory))
            used = await self.command(camille, general, "boutique", "utiliser", article="Bourse")
            self.assertIn(t("shop.used_title"), text_of(used))

            market = await self.command(camille, general, "bourse", "marche")
            self.assertIn(t("market.title"), text_of(market))
            shares = await self.command(camille, general, "bourse", "acheter", actif="NEX", montant="100")
            self.assertIn(t("market.bought_title"), text_of(shares))
            chart = await self.card(camille, general, "bourse", "graphique", actif="NEX")
            self.assertFalse(section(chart, "app").get("ephemeral"))
            attachments = cast("list[Json]", chart.get("attachments") or [])
            self.assertEqual(len(attachments), 1)
            self.assertEqual(attachments[0].get("content_type"), "image/png")
            picture = await asyncio.to_thread(self.server.download, str(attachments[0].get("url")), camille.auth)
            self.assertEqual(picture[:8], b"\x89PNG\r\n\x1a\n")
            self.assertEqual((inspect(picture).width, inspect(picture).height), (CHART_WIDTH, CHART_HEIGHT))
            self.assertIn("NEX", str(attachments[0].get("description")))

            footer = t("casino.footer")
            hand = await self.command(camille, general, "casino", "blackjack", mise=50)
            self.assertFalse(section(hand, "app").get("ephemeral"))
            self.assertEqual(footer_of(hand), footer)
            if custom_ids(hand):
                stood = await self.press_in_place(camille, general, hand, control(hand, "bj:stand"))
                self.assertEqual(custom_ids(stood), [])
                self.assertEqual(footer_of(stood), footer)
            await asyncio.sleep(COOLDOWN)
            deck.top = PAIR_DEAL
            pair = await self.command(camille, general, "casino", "blackjack", mise=20)
            self.assertIn("`8♠` `8♥` (16)", text_of(pair))
            halves = await self.press_in_place(camille, general, pair, control(pair, "bj:split"))
            self.assertIn(t("casino.bj_hand_active", number=1), text_of(halves))
            self.assertIn(t("casino.bj_hand", number=2), text_of(halves))
            self.assertIn("`8♠` `K♠` (18)", text_of(halves))
            self.assertIn("`8♥` `K♥` (18)", text_of(halves))
            self.assertIn(t("casino.bj_turn_hand", player=f"<@{camille.id}>", number=1, count=2), text_of(halves))
            second = await self.press_in_place(camille, general, pair, control(halves, "bj:stand"))
            self.assertIn(t("casino.bj_hand_active", number=2), text_of(second))
            settled = await self.press_in_place(camille, general, pair, control(second, "bj:stand"))
            self.assertEqual(custom_ids(settled), [])
            for number in (1, 2):
                self.assertIn(t("casino.bj_hand_outcome", number=number, outcome=t("casino.bj_outcomes.win")), text_of(settled))
            self.assertIn(t("casino.won", amount="40 \U0001FA99"), text_of(settled))
            self.assertEqual(footer_of(settled), footer)
            invite = await self.command(camille, general, "casino", "pile-ou-face", mise=50, adversaire=dominique.id)
            self.assertFalse(section(invite, "app").get("ephemeral"))
            self.assertEqual(str(invite.get("content", "")), f"<@{dominique.id}>")
            self.assertEqual([str(user.get("id")) for user in cast("list[Json]", invite.get("mentions") or [])], [dominique.id])
            duel = await self.press_in_place(dominique, general, invite, control(invite, "duel:accept"))
            self.assertEqual(custom_ids(duel), [])
            self.assertEqual(footer_of(duel), footer)
            self.assertTrue(f"<@{camille.id}>" in text_of(duel) or f"<@{dominique.id}>" in text_of(duel))
            stats = await self.command(dominique, general, "casino", "stats")
            self.assertIn(t("casino.stats_title"), text_of(stats))
        except Exception as error:
            log_file = Path(folder.name) / "nex" / "logs" / "nex.log"
            tail = log_file.read_text(encoding="utf-8", errors="replace")[-4000:] if log_file.exists() else ""
            events = "\n".join(f"{frame.get('t')} {str(frame.get('d'))[:240]}" for frame in [entry for entry in camille.watcher.frames if entry.get("op") == 0][-15:])
            raise AssertionError(f"{error}\n--- nex ---\n{tail}\n--- camille ---\n{events}\n--- server ---\n{''.join(server.output[-40:])}") from error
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
