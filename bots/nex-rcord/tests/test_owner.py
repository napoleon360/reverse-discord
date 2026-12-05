from __future__ import annotations

import asyncio
import json
import unittest
from pathlib import Path
from typing import Any, cast
from unittest import mock

from nex_rcord.cogs import COG_ORDER, reload_cog
from nex_rcord.core.backup import hot_backup
from nex_rcord.core.config import Settings, SettingsError
from nex_rcord.core.health import Health, HealthServer, answer
from tests.slash import Panels, Reply, quiet
from tests.support import CHIEF, GUILD, MEMBER, OWNER

BASE = {"NEX_TOKEN": "abc", "NEX_INSTANCE_URL": "http://127.0.0.1:8080"}


def private(reply: Reply) -> bool:
    for method, path, body in reply.calls:
        if method == "POST" and path.endswith("/callback"):
            data = cast("dict[str, Any]", cast("dict[str, Any]", body).get("data") or {})
            return bool(data.get("ephemeral"))
    return False


class OwnerSettings(unittest.TestCase):
    def test_owner_ids_and_health_settings_are_checked(self) -> None:
        settings = Settings.from_env({**BASE, "NEX_OWNER_IDS": " 1001, 1002;1003  "}, Path("."))
        self.assertEqual(settings.owner_ids, frozenset({"1001", "1002", "1003"}))
        self.assertEqual((settings.health_host, settings.health_port), ("127.0.0.1", None))
        self.assertEqual(Settings.from_env(BASE, Path(".")).owner_ids, frozenset())
        for wrong in ("abc", "0123", "1001,@moi"):
            with self.assertRaises(SettingsError, msg=wrong):
                Settings.from_env({**BASE, "NEX_OWNER_IDS": wrong}, Path("."))
        local = Settings.from_env({**BASE, "HEALTHCHECK_HOST": "localhost", "HEALTHCHECK_PORT": "8095"}, Path("."))
        self.assertEqual((local.health_host, local.health_port), ("127.0.0.1", 8095))
        self.assertEqual(Settings.from_env({**BASE, "HEALTHCHECK_HOST": "0.0.0.0"}, Path(".")).health_host, "0.0.0.0")
        for key, value in (("HEALTHCHECK_HOST", "sonde.example.org"), ("HEALTHCHECK_PORT", "0"), ("HEALTHCHECK_PORT", "70000"), ("HEALTHCHECK_PORT", "huit")):
            with self.assertRaises(SettingsError, msg=value):
                Settings.from_env({**BASE, key: value}, Path("."))

    def test_the_sdk_variable_names_are_accepted(self) -> None:
        settings = Settings.from_env({"RCORD_BOT_TOKEN": "jeton", "RCORD_URL": "http://127.0.0.1:8080/"}, Path("."))
        self.assertEqual((settings.token, settings.instance_url), ("jeton", "http://127.0.0.1:8080"))
        preferred = Settings.from_env({**BASE, "RCORD_BOT_TOKEN": "autre"}, Path("."))
        self.assertEqual(preferred.token, "abc")


class HealthProbe(unittest.IsolatedAsyncioTestCase):
    def test_requests_are_answered_by_path_and_method(self) -> None:
        ready = Health(True, 42, 3, "1.2.3")
        head = b"GET /health HTTP/1.1\r\nHost: x\r\n\r\n"
        reply = answer(lambda: ready, head)
        status, _, body = reply.partition(b"\r\n\r\n")
        self.assertTrue(status.startswith(b"HTTP/1.1 200 OK"))
        self.assertEqual(json.loads(body), {"status": "ok", "latency_ms": 42, "guilds": 3, "version": "1.2.3"})
        self.assertIn(b"Cache-Control: no-store", status)
        self.assertTrue(answer(lambda: ready, b"HEAD /health HTTP/1.1\r\n\r\n").endswith(b"\r\n\r\n"))
        self.assertTrue(answer(lambda: ready, b"POST /health HTTP/1.1\r\n\r\n").startswith(b"HTTP/1.1 405"))
        self.assertTrue(answer(lambda: ready, b"GET /metrics HTTP/1.1\r\n\r\n").startswith(b"HTTP/1.1 404"))
        self.assertTrue(answer(lambda: ready, b"n'importe quoi\r\n\r\n").startswith(b"HTTP/1.1 400"))
        down = answer(lambda: Health(False, None, 0, "1.2.3"), head)
        self.assertTrue(down.startswith(b"HTTP/1.1 503"))
        self.assertEqual(json.loads(down.partition(b"\r\n\r\n")[2])["status"], "unavailable")

    async def fetch(self, port: int) -> bytes:
        reader, writer = await asyncio.open_connection("127.0.0.1", port)
        writer.write(b"GET /health HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n")
        await writer.drain()
        data = await asyncio.wait_for(reader.read(), 5)
        writer.close()
        await writer.wait_closed()
        return data

    async def test_the_server_reports_200_then_503_and_stops_cleanly(self) -> None:
        state: dict[str, bool | None] = {"ready": True}

        def probe() -> Health:
            if state["ready"] is None:
                raise RuntimeError("sonde cassée")
            return Health(bool(state["ready"]), 12, 1, "9.9.9")

        server = HealthServer(probe, "127.0.0.1", 0, quiet())
        await server.start()
        try:
            self.assertTrue(server.serving)
            port = server.port
            self.assertNotEqual(port, 0)
            self.assertTrue((await self.fetch(port)).startswith(b"HTTP/1.1 200"))
            state["ready"] = False
            self.assertTrue((await self.fetch(port)).startswith(b"HTTP/1.1 503"))
            state["ready"] = None
            self.assertTrue((await self.fetch(port)).startswith(b"HTTP/1.1 503"))
        finally:
            await server.close()
        self.assertFalse(server.serving)
        with self.assertRaises(OSError):
            await self.fetch(port)
        await server.close()


class OwnerCommands(unittest.IsolatedAsyncioTestCase):
    async def asyncSetUp(self) -> None:
        self.panels = Panels()
        self.world = self.panels.world
        self.host = self.panels.host

    async def asyncTearDown(self) -> None:
        self.panels.close()

    def t(self, key: str, **values: object) -> str:
        return self.world.catalog.text("fr", key, **values)

    async def slash(self, author: str, path: str, **options: object) -> Reply:
        self.world.clock.advance(31)
        return await self.panels.slash(author, path, **options)

    async def test_every_owner_command_is_refused_while_no_owner_is_set(self) -> None:
        for path in ("owner sync", "owner backup", "owner botstats"):
            refused = await self.slash(OWNER, path)
            self.assertTrue(refused.ephemeral, path)
            self.assertIn(self.t("errors.bot_owner_only"), refused.text, path)
        reload = await self.slash(OWNER, "owner reload", module="fun")
        self.assertIn(self.t("errors.bot_owner_only"), reload.text)
        self.assertEqual(await self.panels.autocomplete(OWNER, "owner reload", "module", "f"), [])
        self.panels.registry.owner_ids = frozenset({CHIEF})
        still = await self.slash(OWNER, "owner botstats")
        self.assertIn(self.t("errors.bot_owner_only"), still.text)

    async def test_sync_backup_and_statistics_for_an_owner(self) -> None:
        self.panels.registry.owner_ids = frozenset({MEMBER})
        unready = await self.slash(MEMBER, "owner sync")
        self.assertIn(self.t("owner.sync_unready"), unready.text)

        async def sync() -> int:
            return 42

        self.host.sync_commands = sync
        synced = await self.slash(MEMBER, "owner sync")
        self.assertTrue(private(synced))
        self.assertIn(self.t("owner.sync_text", count=42), synced.text)
        db = self.world.db

        async def backup() -> Path:
            return hot_backup(db.path, db.backups, self.world.clock())

        self.host.backup_now = backup
        self.host.backup_state = lambda: self.world.clock()
        saved = await self.slash(MEMBER, "owner backup")
        self.assertTrue(private(saved))
        self.assertIn(self.t("owner.backup_integrity"), saved.text)
        self.assertIn("nex-", saved.text)
        self.assertEqual(saved.uploads, [])
        self.world.store.ensure_guild(GUILD)
        stats = await self.slash(MEMBER, "owner botstats")
        self.assertTrue(private(stats))
        self.assertIn(self.t("owner.stats_title"), stats.text)
        self.assertIn(self.t("owner.database_text", size="", version=db.version).split(", ")[1], stats.text)
        fields = {field["name"]: field["value"] for field in stats.embeds[0]["fields"]}
        self.assertEqual(fields[self.t("info.servers")], "1")
        self.assertEqual(fields[self.t("info.members")], "6")

    async def test_a_module_reloads_without_duplicated_handlers_or_tasks(self) -> None:
        self.panels.registry.owner_ids = frozenset({MEMBER})
        choices = await self.panels.autocomplete(MEMBER, "owner reload", "module", "con")
        self.assertEqual([choice["value"] for choice in choices], [name for name in COG_ORDER if "con" in name])
        before = self.snapshot()
        handler = next(command.handler for command in self.panels.registry.commands if command.path == ("fun", "8ball"))
        reloaded = await self.slash(MEMBER, "owner reload", module="fun")
        self.assertIn(self.t("owner.reload_title"), reloaded.text)
        self.assertEqual(self.snapshot(), before)
        fresh = next(command.handler for command in self.panels.registry.commands if command.path == ("fun", "8ball"))
        self.assertIsNot(fresh, handler)
        await reload_cog(self.host, "config_utils")
        await reload_cog(self.host, "config_utils")
        self.assertEqual(self.snapshot(), before)
        ball = await self.slash(MEMBER, "fun 8ball", question="Tout va bien ?")
        self.assertIn("Tout va bien ?", ball.text)
        unknown = await self.slash(MEMBER, "owner reload", module="inexistant")
        self.assertIn(self.t("owner.reload_unknown", name="inexistant", modules=", ".join(COG_ORDER)), unknown.text)

    async def test_a_broken_reload_keeps_the_previous_version(self) -> None:
        self.panels.registry.owner_ids = frozenset({MEMBER})
        before = self.snapshot()
        with mock.patch("nex_rcord.cogs.importlib.reload", side_effect=SyntaxError("module cassé")):
            failed = await self.slash(MEMBER, "owner reload", module="utility")
        self.assertIn(self.t("owner.reload_failed", name="utility", reason="SyntaxError"), failed.text)
        self.assertEqual(self.snapshot(), before)
        ping = await self.slash(MEMBER, "ping")
        self.assertIn(self.t("info.ping_title"), ping.text)

    def snapshot(self) -> tuple[object, ...]:
        registry = self.panels.registry
        return (
            [command.path for command in registry.commands],
            len(registry.menus),
            self.host.pipeline.registered,
            self.host.events.registered,
            list(self.host.sections.names),
            len(self.host.closers),
        )


if __name__ == "__main__":
    unittest.main()
