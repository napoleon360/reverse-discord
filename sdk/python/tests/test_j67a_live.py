from __future__ import annotations

import base64
import unittest
from typing import Any, ClassVar, cast

from documented import NODE, documented_examples, run_example
from test_live import LIVE, REASON, Server, quiet_logger, running, stopped

from rcord_bot import AttachmentBuilder, ErrorCodes, FileBuilder, MessageFlags, Permissions, RcordApiError, RcordBot

Json = dict[str, Any]
PNG = base64.b64decode("iVBORw0KGgoAAAANSUhEUgAAAAIAAAACCAIAAAD91JpzAAAAEElEQVR4nGP4z8AARAwQCgAf7gP9i18U1AAAAABJRU5ErkJggg==")


@unittest.skipUnless(LIVE and NODE is not None, REASON)
class LiveLayoutTest(unittest.IsolatedAsyncioTestCase):
    server: ClassVar[Server]

    @classmethod
    def setUpClass(cls) -> None:
        cls.server = Server("j67a", False)
        try:
            cls.server.start()
        except BaseException:
            cls.server.stop()
            raise

    @classmethod
    def tearDownClass(cls) -> None:
        cls.server.stop()

    async def test_the_documented_layout_runs_against_the_server(self) -> None:
        server = self.server
        owner = await server.register("py5chef")
        home = await server.guild(owner, "SDK Python 0.5")
        room = str(home["text"])
        app = await server.application(owner, str(home["id"]), "Cantine", Permissions.VIEW_CHANNEL | Permissions.SEND_MESSAGES | Permissions.ATTACH_FILES)
        bot = RcordBot(str(app["token"]), server.base, logger=quiet_logger("j67a"))
        task = await running(bot)
        try:
            files: dict[str, object] = {
                "pizza": AttachmentBuilder(PNG, name="pizza.png"),
                "dessert": AttachmentBuilder(PNG, name="dessert.png"),
                "recipe": AttachmentBuilder(b"Farine, eau, sel.", name="recette.txt"),
            }
            await run_example(documented_examples()["layout"], {"bot": bot, "channel_id": room, **files})
            sent = cast("list[Json]", await server.ok("GET", f"/channels/{room}/messages", owner.auth))[0]
            self.assertEqual((sent["flags"], sent["app"]["layout"][0]["type"]), (MessageFlags.IS_COMPONENTS_V2, "container"))
            self.assertIn("Menu du soir", sent["content"])
            await server.interact(owner, {"type": "component", "channel_id": room, "message_id": sent["id"], "custom_id": "menu:part", "values": []})
            changed = await owner.watcher.seek("MESSAGE_UPDATE", lambda data: data.get("id") == sent["id"])
            self.assertEqual(changed["content"], f"Part réservée par **{owner.name}**.")
            after = cast("list[Json]", await server.ok("GET", f"/channels/{room}/messages", owner.auth))[0]
            self.assertEqual((after["flags"], after.get("attachments", [])), (MessageFlags.IS_COMPONENTS_V2, []))
            with self.assertRaises(RcordApiError) as locked:
                await bot.edit_message(room, str(sent["id"]), "du texte")
            self.assertEqual(locked.exception.code, ErrorCodes.LAYOUT_LOCKED)
            with self.assertRaises(RcordApiError) as absent:
                await bot.send_message(room, components=[FileBuilder("attachment://absent.txt")])
            self.assertEqual(absent.exception.code, ErrorCodes.LAYOUT_MEDIA_REFUSED)
        finally:
            await stopped(bot, task)


if __name__ == "__main__":
    unittest.main()
