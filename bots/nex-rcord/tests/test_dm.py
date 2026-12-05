from __future__ import annotations

import unittest
from typing import Any, cast

from rcord_bot import Intents

from nex_rcord.app import REQUESTED_INTENTS, ready_official
from nex_rcord.ui.ids import is_nex_id

from .slash import Panels
from .support import MEMBER, OWNER

SERVER_ONLY = "ne fonctionne que dans un serveur"


class DirectMessageSpecs(unittest.TestCase):
    def test_contexts_are_declared_only_by_the_official_bot(self) -> None:
        for official in (False, True):
            panels = Panels(official=official)
            try:
                specs = cast("list[dict[str, Any]]", panels.registry.specs())
                reachable = {spec["name"] for spec in specs if "contexts" in spec}
                if not official:
                    self.assertEqual(reachable, set())
                    continue
                roots_with_dm = {command.path[0] for command in panels.registry.dm_commands}
                self.assertEqual(reachable, roots_with_dm - {"config", "owner"})
                self.assertIn("help", reachable)
                self.assertNotIn("mod", reachable)
                for spec in specs:
                    if "contexts" in spec:
                        self.assertEqual(spec["contexts"], ["guild", "bot_dm"])
                        self.assertIsNone(spec.get("default_member_permissions"), spec["name"])
                    self.assertNotEqual(spec.get("type", 1) in (2, 3) and "contexts" in spec, True)
            finally:
                panels.close()

    def test_the_digest_follows_the_official_flag(self) -> None:
        plain = Panels()
        official = Panels(official=True)
        try:
            self.assertNotEqual(plain.registry.digest(), official.registry.digest())
        finally:
            plain.close()
            official.close()

    def test_direct_messages_are_requested_and_official_is_read_from_ready(self) -> None:
        self.assertTrue(REQUESTED_INTENTS & Intents.DIRECT_MESSAGES)
        self.assertTrue(ready_official({"user": {"id": "1", "username": "Nex", "bot": True, "official": True}}))
        self.assertFalse(ready_official({"user": {"id": "1", "username": "Nex", "bot": True}}))
        self.assertFalse(ready_official({"user": {"id": "1", "official": "true"}}))
        self.assertFalse(ready_official(None))


class DirectMessageCommands(unittest.IsolatedAsyncioTestCase):
    async def test_every_server_command_refuses_a_direct_message_and_the_rest_runs(self) -> None:
        panels = Panels(official=True)
        try:
            for command in panels.registry.commands:
                reply = await panels.dm_slash(MEMBER, " ".join(command.path))
                if command.dm:
                    self.assertNotIn(SERVER_ONLY, reply.text, command.key)
                else:
                    self.assertIn(SERVER_ONLY, reply.text, command.key)
                    self.assertTrue(reply.ephemeral, command.key)
            stray = panels.world.store.db.one("SELECT COUNT(*) AS n FROM guild_settings WHERE guild_id = ''")
            self.assertEqual(int(cast("dict[str, Any]", stray)["n"]), 0)
        finally:
            panels.close()

    async def test_a_third_party_copy_of_nex_ignores_direct_messages(self) -> None:
        panels = Panels(official=False)
        try:
            reply = await panels.dm_slash(MEMBER, "help")
            self.assertEqual(reply.calls, [])
        finally:
            panels.close()

    async def test_help_in_a_direct_message_lists_only_what_runs_there(self) -> None:
        panels = Panels(official=True)
        try:
            home = await panels.dm_slash(MEMBER, "help")
            self.assertNotIn(SERVER_ONLY, home.text)
            panels.world.clock.advance(5)
            found = await panels.dm_slash(MEMBER, "help", recherche="ping")
            self.assertIn("/ping", found.text)
            panels.world.clock.advance(5)
            hidden = await panels.dm_slash(MEMBER, "help", recherche="warn")
            self.assertNotIn("/mod warn", hidden.text)
            picker = home.control("help:cat")
            categories = {str(option["value"]) for option in picker.get("options", [])}
            self.assertNotIn("moderation", categories)
            self.assertNotIn("menus", categories)
            browsed = await panels.click(MEMBER, str(picker["custom_id"]), ["general"], dm=True)
            self.assertIn("/ping", browsed.text)
        finally:
            panels.close()

    async def test_a_server_panel_cannot_be_driven_from_a_direct_message(self) -> None:
        panels = Panels(official=True)
        try:
            served = await panels.slash(OWNER, "config voir")
            identifiers = [identifier for identifier in served.custom_ids if is_nex_id(identifier)]
            self.assertTrue(identifiers)
            refused = await panels.click(OWNER, identifiers[0], dm=True)
            self.assertIn(SERVER_ONLY, refused.text)
        finally:
            panels.close()


if __name__ == "__main__":
    unittest.main()
