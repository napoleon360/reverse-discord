from __future__ import annotations

import email.parser
import email.policy
import json
import unittest
from typing import cast

from rcord_bot import AttachmentBuilder, BuilderError, ContextMenuCommandBuilder, Interaction, RcordBot, RestClient, SlashCommandBuilder, validate_commands
from rcord_bot.models import CommandSpec, InteractionContext, InteractionPayload, User
from rcord_bot.rest import Transport

Call = tuple[str, str, bytes | None, dict[str, str]]


def recording(calls: list[Call], answers: list[object]) -> Transport:
    def transport(method: str, url: str, data: bytes | None, headers: dict[str, str], timeout: float) -> tuple[int, dict[str, str], str]:
        calls.append((method, url.replace("http://127.0.0.1:9/api/v1", ""), data, dict(headers)))
        return 200, {"content-type": "application/json"}, json.dumps(answers.pop(0) if answers else {})

    return transport


def recording_rest(calls: list[Call], answers: list[object]) -> RestClient:
    return RestClient("http://127.0.0.1:9", "secret", transport=recording(calls, answers), rate_limit=False, max_retries=0)


class DirectInteractionTest(unittest.IsolatedAsyncioTestCase):
    async def test_a_direct_message_interaction_has_no_server(self) -> None:
        calls: list[Call] = []
        rest = recording_rest(calls, [{"id": "70", "dm_id": "40", "author_id": "20", "content": "Bonjour"}])
        user: User = {"id": "50", "username": "alice"}
        payload: InteractionPayload = {
            "id": "10",
            "token": "jeton",
            "application_id": "20",
            "context": "bot_dm",
            "dm_id": "40",
            "channel_id": "40",
            "user": user,
            "data": {"type": "command", "command_id": "9", "name": "aide", "options": []},
        }
        interaction = Interaction(payload, rest)
        self.assertTrue(interaction.in_dm)
        self.assertEqual(interaction.guild_id, "")
        self.assertEqual(interaction.dm_id, "40")
        self.assertEqual(interaction.context, "bot_dm")
        await interaction.reply_ephemeral("Bonjour")
        method, path, data, _ = calls[0]
        self.assertEqual((method, path), ("POST", "/interactions/10/jeton/callback"))
        self.assertEqual(json.loads(data or b"{}")["data"]["ephemeral"], True)

    def test_a_server_interaction_keeps_its_server(self) -> None:
        rest = recording_rest([], [])
        user: User = {"id": "50", "username": "alice"}
        interaction = Interaction(
            {"id": "11", "token": "t", "application_id": "20", "guild_id": "30", "channel_id": "41", "user": user, "data": {"type": "command", "command_id": "9", "name": "aide", "options": []}},
            rest,
        )
        self.assertFalse(interaction.in_dm)
        self.assertEqual(interaction.guild_id, "30")
        self.assertIsNone(interaction.dm_id)


class ContextsTest(unittest.TestCase):
    def test_slash_commands_declare_where_they_run(self) -> None:
        everywhere = SlashCommandBuilder("aide", "Aide", contexts=["guild", "bot_dm"]).to_dict()
        self.assertEqual(everywhere.get("contexts"), ["guild", "bot_dm"])
        self.assertNotIn("contexts", SlashCommandBuilder("ping", "Pong").to_dict())
        self.assertEqual(SlashCommandBuilder("x", "X").set_contexts(["bot_dm"]).to_dict().get("contexts"), ["bot_dm"])
        for wrong in ([], ["guild", "guild"], ["dm"]):
            with self.assertRaises(BuilderError):
                SlashCommandBuilder("x", "X", contexts=cast("list[InteractionContext]", wrong)).to_dict()
        menu = ContextMenuCommandBuilder("Profil", "user").to_dict()
        menu["contexts"] = ["guild", "bot_dm"]
        with self.assertRaises(BuilderError):
            validate_commands([menu])
        spec: CommandSpec = {"name": "y", "description": "Y", "contexts": ["guild"]}
        self.assertEqual(validate_commands([spec])[0].get("contexts"), ["guild"])


class RichDirectMessageTest(unittest.IsolatedAsyncioTestCase):
    async def test_send_dm_carries_embeds_components_and_files(self) -> None:
        calls: list[Call] = []
        transport = recording(
            calls,
            [
                {"id": "40", "kind": "dm", "recipients": []},
                {"id": "70", "dm_id": "40", "author_id": "20", "content": "Carte", "app": {"application_id": "20", "embeds": [{"title": "Carte"}]}},
                {"id": "71", "dm_id": "40", "author_id": "20", "content": "Rappel"},
            ],
        )
        bot = RcordBot("secret", "http://127.0.0.1:9", transport=transport, rate_limit=False)
        sent = await bot.send_dm(
            "50",
            "Carte",
            embeds=[{"title": "Carte"}],
            components=[{"components": [{"type": "button", "style": "primary", "label": "Suite", "custom_id": "suite"}]}],
            files=[AttachmentBuilder(b"png", name="carte.png", description="Une carte")],
        )
        self.assertEqual(sent.get("app", {}).get("embeds", [{}])[0].get("title"), "Carte")
        self.assertEqual(calls[0][:2], ("POST", "/users/@me/channels"))
        method, path, data, headers = calls[1]
        self.assertEqual((method, path), ("POST", "/dms/40/messages"))
        document = b"Content-Type: " + headers["Content-Type"].encode() + b"\r\n\r\n" + (data or b"")
        message = email.parser.BytesParser(policy=email.policy.HTTP).parsebytes(document)
        parts = {part.get_param("name", header="content-disposition"): part for part in message.iter_parts()}
        body = json.loads(cast("bytes", parts["payload_json"].get_payload(decode=True)))
        self.assertEqual(body["embeds"][0]["title"], "Carte")
        self.assertEqual(body["components"][0]["components"][0]["custom_id"], "suite")
        self.assertEqual(body["attachments"][0]["description"], "Une carte")
        await bot.send_dm("50", "Rappel")
        method, path, data, _ = calls[2]
        self.assertEqual((method, path), ("POST", "/dms/40/messages"))
        self.assertEqual(json.loads(data or b"{}"), {"content": "Rappel"})
        with self.assertRaises(BuilderError):
            await bot.send_dm("50", "   ")


if __name__ == "__main__":
    unittest.main()
