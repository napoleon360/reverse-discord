from __future__ import annotations

import json
import re
import unittest
from collections.abc import Callable
from typing import Any, cast

from documented import NODE, documented_examples, run_example

from rcord_bot import (
    ERROR_EXPLANATIONS,
    ActionRowBuilder,
    AttachmentBuilder,
    BuilderError,
    ButtonBuilder,
    ContainerBuilder,
    ErrorCodes,
    FileBuilder,
    Interaction,
    Limits,
    MediaGalleryBuilder,
    MessageFlags,
    RcordBot,
    SectionBuilder,
    SeparatorBuilder,
    TextDisplayBuilder,
    layout_of,
    message_body,
)
from rcord_bot.models import InteractionPayload

BASE = "http://127.0.0.1:9"
Answer = tuple[int, dict[str, str], str]
FILES = {"pizza": "pizza.png", "dessert": "dessert.png", "recipe": "recette.txt"}


class LayoutTest(unittest.IsolatedAsyncioTestCase):
    @unittest.skipUnless(NODE is not None, "node reads the examples of devDocs.ts")
    async def test_the_documented_layout_runs_as_written(self) -> None:
        bodies: list[tuple[dict[str, Any], list[str]]] = []

        def transport(method: str, url: str, data: bytes | None, headers: dict[str, str], timeout: float) -> Answer:
            text = (data or b"").decode("utf-8")
            start = text.index("{")
            end = len(text) if text.startswith("{") else text.index("\r\n--", start)
            bodies.append((cast("dict[str, Any]", json.loads(text[start:end])), re.findall(r'filename="([^"]+)"', text)))
            return 200, {}, '{"id": "1", "channel_id": "40", "author_id": "20", "content": ""}'

        bot = RcordBot("secret", BASE, transport=transport)
        files = {key: AttachmentBuilder(name.encode(), name=name) for key, name in FILES.items()}
        await run_example(documented_examples()["layout"], {"bot": bot, "channel_id": "40", **files})
        body, names = bodies[0]
        self.assertEqual((body["flags"], body["content"], "embeds" in body), (MessageFlags.IS_COMPONENTS_V2, "", False))
        self.assertEqual(names, list(FILES.values()))
        container = body["components"][0]
        self.assertEqual((container["type"], container["accent_color"]), ("container", 0x57F287))
        self.assertEqual([entry["type"] for entry in container["components"]], ["text_display", "section", "separator", "media_gallery", "file", "action_row"])
        payload = cast(
            "InteractionPayload",
            {
                "id": "10",
                "token": "jeton",
                "application_id": "20",
                "guild_id": "30",
                "channel_id": "40",
                "user": {"id": "50", "username": "alice"},
                "message": {"id": "1", "channel_id": "40", "author_id": "20", "content": ""},
                "data": {"type": "component", "component_type": "button", "custom_id": "menu:part", "values": []},
            },
        )
        with self.assertNoLogs("rcord_bot"):
            self.assertTrue(await bot.commands.dispatch(Interaction(payload, bot.rest), bot.log))
        data = bodies[1][0]["data"]
        self.assertEqual(data["components"], [{"type": "text_display", "content": "Part réservée par **alice**."}])
        self.assertEqual((data["flags"], data["attachments"]), (MessageFlags.IS_COMPONENTS_V2, []))

    def test_plain_rows_keep_the_body_of_the_previous_versions(self) -> None:
        body = message_body("Prêt ?", components=[ActionRowBuilder(ButtonBuilder.primary("oui", "Oui"))])
        button = {"type": "button", "style": "primary", "label": "Oui", "custom_id": "oui"}
        self.assertEqual(body, {"content": "Prêt ?", "embeds": [], "components": [{"components": [button]}]})

    def test_every_limit_of_the_server_stops_the_message(self) -> None:
        def eleven() -> object:
            gallery = MediaGalleryBuilder()
            for _ in range(11):
                gallery.add_item("attachment://a.png")
            return gallery

        text = TextDisplayBuilder
        refused: dict[str, Callable[[], object]] = {
            "no component": lambda: layout_of([]),
            "41 components": lambda: layout_of([text(f"t{index}") for index in range(41)]),
            "4 levels": lambda: layout_of([{"type": "container", "components": [ContainerBuilder(text("dedans")).to_dict()]}]),
            "4 001 characters": lambda: layout_of([text("a" * 4_000), text("b")]),
            "custom_id twice": lambda: layout_of([SectionBuilder("a").set_button(ButtonBuilder.primary("x", "X")), ActionRowBuilder(ButtonBuilder.primary("x", "X"))]),
            "content": lambda: message_body("texte", components=[text("a")]),
            "outside address": lambda: MediaGalleryBuilder().add_item("https://exemple.test/a.png"),
            "outside thumbnail": lambda: SectionBuilder("a").set_thumbnail("http://exemple.test/a.png"),
            "file by address": lambda: FileBuilder("/api/v1/attachments/1"),
            "11 media": eleven,
            "empty gallery": lambda: MediaGalleryBuilder().to_dict(),
            "4 texts": lambda: SectionBuilder("a", "b", "c", "d"),
            "no accessory": lambda: SectionBuilder("a").to_dict(),
            "blank text": lambda: text("  "),
            "long description": lambda: MediaGalleryBuilder().add_item("attachment://a.png", description="a" * 1_025),
            "empty container": lambda: ContainerBuilder().to_dict(),
            "color": lambda: ContainerBuilder(accent_color=0x1000000),
            "spacing": lambda: SeparatorBuilder(spacing=cast("Any", "huge")),
        }
        for what, build in refused.items():
            with self.subTest(what), self.assertRaises(BuilderError):
                build()
        self.assertEqual(len(layout_of([text(f"t{index}") for index in range(Limits.LAYOUT_COMPONENTS)])), 40)
        for code in (ErrorCodes.LAYOUT_INVALID, ErrorCodes.LAYOUT_MEDIA_REFUSED, ErrorCodes.LAYOUT_LOCKED):
            self.assertIn(code, ERROR_EXPLANATIONS)


if __name__ == "__main__":
    unittest.main()
