from __future__ import annotations

import asyncio
import json
import tempfile
import time
import unittest
from pathlib import Path
from typing import cast

from rcord_bot import Permissions

from nex_rcord.core.i18n import Catalog
from nex_rcord.migrate_echo import ECHO_REMOVED_AT, SourceError, migrate

from .live_support import LIVE, REASON, Account, Json, NexProcess, Server, custom_ids, embeds_of, process_alive, section, until

CATALOG = Catalog.load()
TEMP_VOICE_RIGHTS = (
    Permissions.VIEW_CHANNEL
    | Permissions.SEND_MESSAGES
    | Permissions.ATTACH_FILES
    | Permissions.ADD_REACTIONS
    | Permissions.MANAGE_CHANNELS
    | Permissions.MANAGE_ROLES
    | Permissions.MOVE_MEMBERS
    | Permissions.CONNECT
    | Permissions.SPEAK
)


def t(key: str, **values: object) -> str:
    return CATALOG.text("fr", key, **values)


def text_of(message: Json) -> str:
    return f"{message.get('content', '')}\n{json.dumps(embeds_of(message), ensure_ascii=False)}"


def control(message: Json, action: str) -> str:
    for custom_id in custom_ids(message):
        parts = custom_id.split(":")
        if len(parts) >= 3 and f"{parts[1]}:{parts[2]}" == action:
            return custom_id
    raise AssertionError(f"no {action} control in {custom_ids(message)}")


def interaction_of(message: Json) -> str | None:
    found = section(section(message, "app"), "interaction").get("id")
    return None if found is None else str(found)


def dm_messages(account: Account) -> list[Json]:
    created = [cast("Json", data["message"]) for data in account.watcher.matching("DM_MESSAGE_CREATE", lambda data: isinstance(data.get("message"), dict))]
    return created + account.watcher.matching("DM_MESSAGE_UPDATE", lambda data: True)


@unittest.skipUnless(LIVE, REASON)
class OfficialNexAgainstRealServer(unittest.IsolatedAsyncioTestCase):
    async def dm_answer(self, account: Account, interaction_id: str) -> Json:
        async def found() -> Json | None:
            messages = dm_messages(account)
            ids = {str(message.get("id")) for message in messages if interaction_of(message) == interaction_id}
            for message in reversed(messages):
                if str(message.get("id")) in ids and (message.get("content") or embeds_of(message)):
                    return message
            return None

        return cast("Json", await until(f"DM answer to {interaction_id}", found, 45.0))

    async def dm_slash(self, server: Server, account: Account, dm_id: str, command_id: str, options: list[Json]) -> Json:
        accepted = await server.interact(account, {"type": "command", "channel_id": dm_id, "command_id": command_id, "options": options})
        return await self.dm_answer(account, str(accepted["id"]))

    async def dm_update(self, account: Account, message_id: str, fragment: str) -> Json:
        async def found() -> Json | None:
            for message in reversed(account.watcher.matching("DM_MESSAGE_UPDATE", lambda data: str(data.get("id")) == message_id)):
                if fragment in text_of(message):
                    return message
            return None

        return cast("Json", await until(f"DM update {fragment!r}", found, 45.0))

    async def guild_slash(self, server: Server, account: Account, channel: str, command_id: str, options: list[Json]) -> Json:
        accepted = await server.interact(account, {"type": "command", "channel_id": channel, "command_id": command_id, "options": options})
        return await account.watcher.answer(str(accepted["id"]), 45.0)

    async def panel_update(self, server: Server, account: Account, message: Json, body: Json) -> Json:
        def same(data: Json) -> bool:
            return str(data.get("id")) == str(message["id"])

        before = len(account.watcher.matching("MESSAGE_UPDATE", same))
        await server.interact(account, body)

        async def newer() -> Json | None:
            found = account.watcher.matching("MESSAGE_UPDATE", same)
            return found[-1] if len(found) > before else None

        return cast("Json", await until("panel update", newer, 45.0))

    async def official_commands(self, server: Server, owner: Account, guild_id: str, names: set[str]) -> dict[str, str] | None:
        listed = cast("list[Json]", await server.ok("GET", f"/guilds/{guild_id}/commands", owner.auth))
        known = {str(entry["name"]): str(entry["id"]) for entry in listed}
        return known if names <= set(known) else None

    async def test_dm_and_guild_companion_round_trip(self) -> None:
        server = Server("official", official=True)
        folder = tempfile.TemporaryDirectory()
        nex: NexProcess | None = None
        accounts: list[Account] = []
        server.start()
        try:
            token = cast("str", await until("official token file", lambda: asyncio.sleep(0, server.official_token()), 30.0))
            bot = await server.ok("GET", "/users/me", f"Bot {token}")
            alice = await server.register("off_alice")
            bob = await server.register("off_bob")
            accounts.extend((alice, bob))
            guild = await server.guild(alice, "Salon du robot officiel")
            gid, general = guild["id"], guild["text"]
            await server.join(alice, gid, bob)
            members = cast("list[Json]", await server.ok("GET", f"/guilds/{gid}/members", alice.auth))
            self.assertIn(str(bot["id"]), {str(member["id"]) for member in members})
            nex = NexProcess(server, token, Path(folder.name) / "nex", "nex-official")
            nex.start()
            await nex.wait_for("synchronise", 90.0)
            opened = await server.ok("POST", "/users/@me/channels", alice.auth, {"recipient_id": str(bot["id"])})
            dm_id = str(opened["id"])

            async def dm_commands() -> dict[str, str] | None:
                listed = cast("list[Json]", await server.ok("GET", f"/dms/{dm_id}/commands", alice.auth))
                known = {str(entry["name"]): str(entry["id"]) for entry in listed}
                return known if {"calc", "timer", "ask", "help"} <= set(known) else None

            known = cast("dict[str, str]", await until("DM commands", dm_commands, 60.0))
            self.assertNotIn("ban", known)
            self.assertNotIn("config", known)

            calc = await self.dm_slash(server, alice, dm_id, known["calc"], [{"name": "expression", "value": "1 000 + 2,5"}])
            self.assertIn("1 002,5", text_of(calc))

            started = await self.dm_slash(server, alice, dm_id, known["timer"], [{"name": "lancer", "options": [{"name": "duree", "value": "2m"}, {"name": "nom", "value": "Thé"}]}])
            self.assertIn("Thé", text_of(started))
            await server.interact(alice, {"type": "component", "channel_id": dm_id, "message_id": started["id"], "custom_id": control(started, "tmr:pause")})
            paused = await self.dm_update(alice, str(started["id"]), t("companion.timer_paused_title"))
            control(paused, "tmr:resume")

            await asyncio.sleep(3.1)
            await self.dm_slash(server, alice, dm_id, known["timer"], [{"name": "lancer", "options": [{"name": "duree", "value": "5s"}, {"name": "nom", "value": "Pâtes"}]}])

            async def rang() -> Json | None:
                for message in reversed(dm_messages(alice)):
                    if str(message.get("author_id")) == str(bot["id"]) and t("companion.ring_title") in text_of(message) and "Pâtes" in text_of(message):
                        return message
                return None

            await until("timer ring by direct message", rang, 30.0)

            await asyncio.sleep(5.1)
            ask = await self.dm_slash(server, alice, dm_id, known["ask"], [{"name": "question", "value": "Quelle est la capitale de la France ?"}])
            self.assertIn("instance-ai", text_of(ask))

            in_guild = cast("dict[str, str]", await until("guild commands", lambda: self.official_commands(server, alice, gid, {"afk", "calc"}), 60.0))
            set_away = await self.guild_slash(server, alice, general, in_guild["afk"], [{"name": "activer", "options": [{"name": "raison", "value": "Au cinéma"}]}])
            self.assertTrue(section(set_away, "app").get("ephemeral"))
            await server.ok("POST", f"/channels/{general}/messages", bob.auth, {"content": f"<@{alice.id}> tu viens ?"})
            notice = await bob.watcher.seek("MESSAGE_CREATE", lambda data: str(data.get("author_id")) == str(bot["id"]) and "Au cinéma" in text_of(data), 30.0)
            self.assertEqual(str(notice.get("channel_id")), general)
            await asyncio.sleep(3.5)
            await server.ok("POST", f"/channels/{general}/messages", alice.auth, {"content": "Me revoilà"})
            back = await alice.watcher.seek("MESSAGE_CREATE", lambda data: str(data.get("author_id")) == str(bot["id"]) and any("afk:mentions" in entry for entry in custom_ids(data)), 30.0)
            self.assertIn(t("companion.back_title"), text_of(back))
            accepted = await server.interact(alice, {"type": "component", "channel_id": general, "message_id": back["id"], "custom_id": control(back, "afk:mentions")})
            listed = await alice.watcher.answer(str(accepted["id"]), 45.0)
            self.assertTrue(section(listed, "app").get("ephemeral"))
            self.assertIn(f"<@{bob.id}>", text_of(listed))
            self.assertNotIn(token, nex.text)

            hub = str((await server.ok("POST", f"/guilds/{gid}/channels", alice.auth, {"name": "Créer un salon", "kind": "voice"}))["id"])
            seats = cast("list[Json]", await server.ok("GET", f"/guilds/{gid}/member-roles", alice.auth))
            seat = next(str(role) for entry in seats if str(entry["user_id"]) == str(bot["id"]) for role in cast("list[object]", entry["role_ids"]))
            await server.ok("PATCH", f"/guilds/{gid}/roles/{seat}", alice.auth, {"permissions": int(TEMP_VOICE_RIGHTS), "position": 10})
            tuned = cast("dict[str, str]", await until("config command", lambda: self.official_commands(server, alice, gid, {"config"}), 60.0))
            home = await self.guild_slash(server, alice, general, tuned["config"], [{"name": "voir", "options": cast("list[Json]", [])}])
            pressed: Json = {"type": "component", "channel_id": general, "message_id": home["id"]}
            page = await self.panel_update(server, alice, home, {**pressed, "custom_id": control(home, "cfg:community"), "values": ["vocaux"]})
            page = await self.panel_update(server, alice, home, {**pressed, "custom_id": control(page, "tvc:hubs"), "values": [hub]})
            self.assertIn(t("tempvoice.hubs_set", count=1), text_of(page))
            asked = await server.interact(alice, {**pressed, "custom_id": control(page, "tvc:template")})
            form = await alice.watcher.seek("INTERACTION_MODAL_CREATE", lambda data: data.get("interaction_id") == asked["id"])
            page = await self.panel_update(server, alice, home, {"type": "modal_submit", "modal_id": form["id"], "values": [{"custom_id": "modele", "value": "{game} · {user}"}]})
            self.assertIn("{game} devient le jeu que le membre partage sur les serveurs", text_of(page))
            playing = {"kind": "playing", "name": "Hades", "started_at": int(time.time() * 1000) - 60_000}
            await bob.watcher.socket.send_text(json.dumps({"op": 3, "d": {"activities": [playing], "activities_in_guilds": True}}))

            async def shared() -> bool | None:
                seen = cast("Json", await server.ok("GET", f"/guilds/{gid}/members/{bob.id}/activities", alice.auth))
                return True if [str(entry["name"]) for entry in cast("list[Json]", seen["activities"])] == ["Hades"] else None

            await until("an activity shared with servers", shared, 30.0)
            await server.ok("POST", "/voice/join", bob.auth, {"guild_id": gid, "channel_id": hub})

            async def named() -> str | None:
                rooms = cast("list[Json]", await server.ok("GET", f"/guilds/{gid}/channels", alice.auth))
                return next((str(entry["name"]) for entry in rooms if str(entry["name"]).startswith("Hades · ")), None)

            await until("a temporary channel named after the shared game", named, 45.0)

            status, _ = await asyncio.to_thread(server.call, "PUT", "/users/@me/afk", bob.auth, {"reason": "Absent", "duration_secs": 3600})
            self.assertEqual(status, 404)
            with self.assertRaises(SourceError) as refused:
                await asyncio.to_thread(migrate, server.data / "rcord.db", Path(folder.name) / "import")
            self.assertIn(f"{ECHO_REMOVED_AT:04d}", str(refused.exception))
            self.assertIn("rcord-cli admin backup", str(refused.exception))
            self.assertFalse((Path(folder.name) / "import" / "nex.db").exists())
            await server.ok("GET", "/users/me", bob.auth)
        finally:
            for account in accounts:
                await account.watcher.close()
            if nex is not None:
                await nex.stop()
            server.stop()
            folder.cleanup()

    async def test_rcord_server_launches_and_stops_its_official_bot(self) -> None:
        server = Server("colaunch", colaunch=True)
        accounts: list[Account] = []
        server.start()
        try:
            await until("supervised Nex start", lambda: asyncio.sleep(0, server.supervised_pids()), 60.0)
            await until("supervised Nex commands", lambda: asyncio.sleep(0, "synchronise" in server.text), 90.0)
            token = server.official_token()
            assert token is not None
            alice = await server.register("colaunch_alice")
            accounts.append(alice)
            guild = await server.guild(alice, "Lancement conjoint")
            known = cast("dict[str, str]", await until("guild commands", lambda: self.official_commands(server, alice, guild["id"], {"calc"}), 60.0))
            answer = await self.guild_slash(server, alice, guild["text"], known["calc"], [{"name": "expression", "value": "6 × 7"}])
            self.assertIn("42", text_of(answer))
            self.assertNotIn(token, server.text)
            children = server.supervised_pids()
            self.assertEqual(len(children), 1, server.text)
            self.assertNotIn("closed the supervision pipe", server.text)
            server.terminate()
            await until("supervised Nex exit", lambda: asyncio.sleep(0, not any(process_alive(pid) for pid in children)), 30.0)
        finally:
            for account in accounts:
                await account.watcher.close()
            server.stop()
