from __future__ import annotations

import asyncio
import logging
import random
import signal
import tempfile
import time
import unittest
from pathlib import Path
from typing import cast

from rcord_bot import Intents, Permissions

from nex_rcord.app import Nex
from nex_rcord.core.audio_sources import find_ffmpeg
from nex_rcord.core.config import Settings
from nex_rcord.core.i18n import Catalog

from .live_support import VOICE_LIVE, VOICE_REASON, Account, Json, Server, custom_ids, embeds_of, section, until

BOT_PERMISSIONS = Permissions.VIEW_CHANNEL | Permissions.SEND_MESSAGES | Permissions.CONNECT | Permissions.SPEAK
INTENTS = Intents.GUILDS | Intents.GUILD_MEMBERS | Intents.GUILD_MESSAGES | Intents.GUILD_VOICE_STATES
FFMPEG = find_ffmpeg(None)
PACE_SECONDS = 5.0


def text_of(message: Json) -> str:
    return f"{message.get('content', '')}\n{embeds_of(message)}"


def options(path: tuple[str, ...], values: dict[str, object]) -> list[Json]:
    nested: list[Json] = [{"name": name, "value": value} for name, value in values.items()]
    for name in reversed(path):
        nested = [{"name": name, "options": nested}]
    return nested


@unittest.skipUnless(VOICE_LIVE, VOICE_REASON)
class MusicAgainstRealServer(unittest.IsolatedAsyncioTestCase):
    server: Server

    @classmethod
    def setUpClass(cls) -> None:
        cls.server = Server("music", sfu=True)
        try:
            cls.server.start()
        except BaseException:
            cls.server.stop()
            raise

    @classmethod
    def tearDownClass(cls) -> None:
        cls.server.stop()

    def injected(self, bot_id: str, channel_id: str) -> Json | None:
        status = self.server.sfu_status()
        participants = cast("list[Json]", status.get("participants") or [])
        return next((entry for entry in participants if entry.get("user_id") == bot_id and entry.get("injected") and entry.get("channel_id") == channel_id), None)

    def frames(self, bot_id: str, channel_id: str) -> int:
        entry = self.injected(bot_id, channel_id)
        return -1 if entry is None else int(entry.get("frames_in", 0))

    async def flowing(self, bot_id: str, channel_id: str) -> int | None:
        count = await asyncio.to_thread(self.frames, bot_id, channel_id)
        return count if count > 0 else None

    def snapshot(self, bot_id: str, channels: tuple[str, ...]) -> tuple[float, dict[str, int]]:
        before = time.monotonic()
        status = self.server.sfu_status()
        after = time.monotonic()
        participants = cast("list[Json]", status.get("participants") or [])
        counts = {channel: next((int(entry.get("frames_in", 0)) for entry in participants if entry.get("user_id") == bot_id and entry.get("injected") and entry.get("channel_id") == channel), -1) for channel in channels}
        return (before + after) / 2, counts

    async def pace(self, bot_id: str, *channels: str) -> dict[str, float]:
        first_at, first = await asyncio.to_thread(self.snapshot, bot_id, channels)
        await asyncio.sleep(PACE_SECONDS)
        second_at, second = await asyncio.to_thread(self.snapshot, bot_id, channels)
        return {channel: (second[channel] - first[channel]) / (second_at - first_at) for channel in channels}

    async def command(self, account: Account, channel: str, known: dict[str, str], root: str, *path: str, **values: object) -> Json:
        accepted = await self.server.interact(account, {"type": "command", "channel_id": channel, "command_id": known[root], "options": options(path, values)})
        return await account.watcher.answer(str(accepted["id"]), 45.0)

    async def controller(self, account: Account, channel: str) -> Json:
        def check(message: Json) -> bool:
            return str(message.get("channel_id")) == channel and any(entry.startswith("nexp:mu:pause") for entry in custom_ids(message))

        return await account.watcher.seek("MESSAGE_CREATE", check, 30.0)

    async def voice_channel(self, owner: Account, guild_id: str) -> str:
        channels = cast("list[Json]", await self.server.ok("GET", f"/guilds/{guild_id}/channels", owner.auth))
        found = next((str(entry["id"]) for entry in channels if entry.get("kind") == "voice"), None)
        if found is not None:
            return found
        created = await self.server.ok("POST", f"/guilds/{guild_id}/channels", owner.auth, {"name": "Salon vocal", "kind": "voice"})
        return str(created["id"])

    async def known_commands(self, owner: Account, guild_id: str, application_id: str) -> dict[str, str] | None:
        known = await self.server.commands(owner, guild_id, application_id)
        return known if "music" in known else None

    async def unseen_room(self, owner: Account, guild_id: str, text: str, known: dict[str, str], bot_id: str, refusal: str) -> None:
        name = "Réserve du conseil"
        created = await self.server.ok("POST", f"/guilds/{guild_id}/channels", owner.auth, {"name": name, "kind": "voice"})
        room = str(created["id"])
        await self.server.ok("PUT", f"/channels/{room}/overwrites/{guild_id}", owner.auth, {"target_kind": "role", "allow": 0, "deny": int(Permissions.VIEW_CHANNEL)})
        await self.server.ok("POST", "/voice/join", owner.auth, {"guild_id": guild_id, "channel_id": room})
        refused = await self.command(owner, text, known, "music", "play", titre="station:vagues")
        self.assertIn(refusal, text_of(refused))
        self.assertNotIn(name, str(refused))
        self.assertNotIn(f"<#{room}>", str(refused))
        await asyncio.sleep(2)
        self.assertIsNone(await asyncio.to_thread(self.injected, bot_id, room), "the robot never enters a room it cannot see")

    async def scenario(self, label: str, ffmpeg: str) -> None:
        server = self.server
        catalog = Catalog.load()

        def t(key: str, **values: object) -> str:
            return catalog.text("fr", key, **values)

        alpha = await server.register(f"radio_alpha_{label}")
        beta = await server.register(f"radio_beta_{label}")
        accounts = (alpha, beta)
        folder = tempfile.TemporaryDirectory()
        previous = {signum: signal.getsignal(signum) for signum in (signal.SIGINT, signal.SIGTERM)}
        nex: Nex | None = None
        task: asyncio.Task[int] | None = None
        try:
            first = await server.guild(alpha, f"Radio Alpha {label}")
            second = await server.guild(beta, f"Radio Beta {label}")
            g1, t1 = first["id"], first["text"]
            g2, t2 = second["id"], second["text"]
            v1 = await self.voice_channel(alpha, g1)
            v2 = await self.voice_channel(beta, g2)
            app = await server.application(alpha, g1, "Nex", BOT_PERMISSIONS, INTENTS)
            await server.ok("POST", f"/applications/{app['id']}/install", beta.auth, {"guild_id": g2, "permissions": BOT_PERMISSIONS})
            bot_id = str(app["bot_id"])
            root = Path(folder.name) / "nex"
            settings = Settings.from_env(
                {
                    "NEX_TOKEN": str(app["token"]),
                    "NEX_INSTANCE_URL": server.base,
                    "NEX_ALLOW_INSECURE": "1",
                    "NEX_DATA_DIR": str(root / "data"),
                    "NEX_LOG_DIR": str(root / "logs"),
                    "NEX_LOG_LEVEL": "INFO",
                    "NEX_FFMPEG": ffmpeg,
                },
                root,
            )
            self.assertEqual(settings.ffmpeg is None, ffmpeg == "aucun")
            nex = Nex(settings, console_logs=False, randomness=random.Random(51))
            task = asyncio.get_running_loop().create_task(nex.run())
            known1 = cast("dict[str, str]", await until("Nex commands in the first server", lambda: self.known_commands(alpha, g1, str(app["id"])), 60.0))
            known2 = cast("dict[str, str]", await until("Nex commands in the second server", lambda: self.known_commands(beta, g2, str(app["id"])), 60.0))

            outside = await self.command(alpha, t1, known1, "music", "radio", station="lofi")
            self.assertIn(t("music.join_voice_first"), text_of(outside))
            await self.unseen_room(alpha, g1, t1, known1, bot_id, t("music.join_voice_first"))
            await server.ok("POST", "/voice/join", alpha.auth, {"guild_id": g1, "channel_id": v1})
            await server.ok("POST", "/voice/join", beta.auth, {"guild_id": g2, "channel_id": v2})

            started = await self.command(alpha, t1, known1, "music", "radio", station="lofi")
            self.assertTrue(section(started, "app").get("ephemeral"))
            self.assertIn(t("music.stations.lofi"), text_of(started))
            panel1 = await self.controller(alpha, t1)
            self.assertIn(t("music.stations.lofi"), text_of(panel1))
            await self.command(beta, t2, known2, "music", "radio", station="pluie")
            panel2 = await self.controller(beta, t2)
            self.assertIn(t("music.stations.pluie"), text_of(panel2))

            await until("audio in the first server", lambda: self.flowing(bot_id, v1), 20.0)
            await until("audio in the second server", lambda: self.flowing(bot_id, v2), 20.0)
            for rate in (await self.pace(bot_id, v1, v2)).values():
                self.assertGreater(rate, 40.0)
                self.assertLess(rate, 60.0)

            queued = await self.command(alpha, t1, known1, "music", "play", titre="station:vagues")
            self.assertIn(t("music.stations.vagues"), text_of(queued))
            skipped = await self.command(alpha, t1, known1, "music", "skip")
            self.assertIn(t("music.stations.lofi"), text_of(skipped))

            def edited(message: Json) -> bool:
                return str(message.get("id")) == str(panel1["id"]) and t("music.stations.vagues") in text_of(message)

            await alpha.watcher.seek("MESSAGE_UPDATE", edited, 20.0)
            self.assertGreater((await self.pace(bot_id, v1))[v1], 40.0)

            volume = await self.command(alpha, t1, known1, "music", "volume", valeur=150)
            self.assertIn("150 %", text_of(volume))
            if ffmpeg == "aucun":
                self.assertIn(t("music.volume_needs_ffmpeg"), text_of(volume))
            else:
                self.assertNotIn(t("music.volume_needs_ffmpeg"), text_of(volume))
                filtered = await self.command(alpha, t1, known1, "music", "filter", filtre="nightcore")
                self.assertIn(t("music.filter_applied"), text_of(filtered))
            for rate in (await self.pace(bot_id, v1, v2)).values():
                self.assertGreater(rate, 40.0)

            left = await self.command(alpha, t1, known1, "music", "leave")
            self.assertIn(t("music.left"), text_of(left))
            await until("the first feed closed", lambda: asyncio.to_thread(lambda: self.injected(bot_id, v1) is None), 20.0)
            self.assertGreater((await self.pace(bot_id, v2))[v2], 40.0)
            stopped = await self.command(beta, t2, known2, "music", "stop")
            self.assertIn(t("music.stopped"), text_of(stopped))
            gone = await self.command(beta, t2, known2, "music", "leave")
            self.assertIn(t("music.left"), text_of(gone))
            await until("the second feed closed", lambda: asyncio.to_thread(lambda: self.injected(bot_id, v2) is None), 20.0)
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

    async def test_radio_plays_on_two_servers_without_ffmpeg(self) -> None:
        await self.scenario("brut", "aucun")

    @unittest.skipIf(FFMPEG is None, "ffmpeg is not installed")
    async def test_radio_plays_on_two_servers_with_ffmpeg(self) -> None:
        assert FFMPEG is not None
        await self.scenario("ffmpeg", FFMPEG)


if __name__ == "__main__":
    unittest.main()
