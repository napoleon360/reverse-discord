from __future__ import annotations

import asyncio
import json
import unittest
from typing import Any

from rcord_bot import (
    ActionRow,
    Button,
    Embed,
    EntitySelect,
    GatewayConnection,
    Interaction,
    Modal,
    OPUS_SILENCE,
    TextInput,
    VoiceLimits,
    is_bot_opus_packet,
    opus_packet_duration_us,
    voice_url_of,
    GatewayFatalError,
    Intents,
    Opcode,
    RcordApi,
    RcordApiError,
    RestClient,
    SelectMenu,
    WebSocket,
    WebSocketClosed,
    backoff_delay,
    close_decision,
    gateway_url_of,
    is_cleartext_remote,
    message_body,
    normalize_base_url,
    parse_color,
    retry_delay,
    snowflake_time,
)
from rcord_bot.models import User
from rcord_bot.websocket import OP_PING, OP_PONG, OP_TEXT, accept_key, apply_mask, encode_frame, read_frame


def ignore(event: str, data: Any) -> None:
    return None


class BuildersTest(unittest.TestCase):
    def test_embeds_and_buttons_have_the_wire_shape_of_rcord(self) -> None:
        embed = Embed(title="Pong !", description="12 ms", color="#5865F2").add_field("Essai", "1", inline=True).set_footer("starter")
        self.assertEqual(
            embed.to_dict(),
            {
                "title": "Pong !",
                "description": "12 ms",
                "color": 0x5865F2,
                "fields": [{"name": "Essai", "value": "1", "inline": True}],
                "footer": {"text": "starter"},
            },
        )
        row = ActionRow(Button.primary("ping:again", "Relancer"), Button.link("https://example.org", "Docs")).to_dict()
        self.assertEqual(row["components"][0], {"type": "button", "style": "primary", "label": "Relancer", "custom_id": "ping:again"})
        self.assertEqual(row["components"][1]["url"], "https://example.org")
        with self.assertRaises(ValueError):
            Embed(title="")
        with self.assertRaises(ValueError):
            parse_color(0x1000000)
        with self.assertRaises(ValueError):
            Button("primary", label="Sans identifiant").to_dict()
        with self.assertRaises(ValueError):
            Button.link("http://example.org", "Docs")
        menu = SelectMenu("couleur").add_option("Vert", "green")
        with self.assertRaises(ValueError):
            ActionRow(menu, Button.primary("a", "A")).to_dict()
        with self.assertRaises(ValueError):
            ActionRow(*[Button.secondary(f"b{index}", "B") for index in range(6)]).to_dict()
        body = message_body("salut", [embed], [row])
        self.assertEqual(body["content"], "salut")
        self.assertEqual(body["embeds"][0]["title"], "Pong !")

    def test_addresses_snowflakes_and_intents_follow_the_protocol(self) -> None:
        self.assertEqual(normalize_base_url("https://pi.local/"), "https://pi.local")
        self.assertEqual(normalize_base_url("http://127.0.0.1:8080/api/v1"), "http://127.0.0.1:8080")
        with self.assertRaises(ValueError):
            normalize_base_url("ftp://pi.local")
        self.assertEqual(gateway_url_of("https://pi.local"), "wss://pi.local/gateway")
        self.assertEqual(gateway_url_of("http://127.0.0.1:8080/"), "ws://127.0.0.1:8080/gateway")
        self.assertTrue(is_cleartext_remote("http://192.168.1.20:8080"))
        self.assertFalse(is_cleartext_remote("http://127.0.0.1:8080"))
        self.assertFalse(is_cleartext_remote("https://pi.local"))
        self.assertEqual(snowflake_time(str((5000 << 22) | 7)), 1_767_225_605_000)
        self.assertEqual(Intents.GUILDS | Intents.GUILD_MESSAGES, 513)
        self.assertEqual(RestClient("http://127.0.0.1:1", "t").url("/guilds", {"guild_id": "9", "skip": None}), "http://127.0.0.1:1/api/v1/guilds?guild_id=9")

    def test_reconnection_waits_grow_and_fatal_codes_stop(self) -> None:
        self.assertEqual(backoff_delay(0, rng=lambda: 0.0), 0.5)
        self.assertEqual(backoff_delay(3, rng=lambda: 1.0), 8.0)
        self.assertEqual(backoff_delay(20, ceiling=60.0, rng=lambda: 1.0), 60.0)
        self.assertEqual(close_decision(4014, "").kind, "fatal")
        self.assertEqual(close_decision(4013, "reconnecting too fast, retry_after=8").wait, 8.0)
        self.assertEqual(close_decision(4009, "").kind, "resume")
        self.assertEqual(retry_delay(0, {"retry_after": 7}, None), 7.0)
        self.assertEqual(retry_delay(0, {"code": 40029}, "3"), 3.0)
        self.assertEqual(retry_delay(2, {}, None), 2.0)
        self.assertEqual(retry_delay(0, {}, "999"), 30.0)


class FramesTest(unittest.IsolatedAsyncioTestCase):
    async def test_frames_round_trip_with_masks_and_extended_lengths(self) -> None:
        for size in (0, 5, 125, 126, 70_000):
            payload = bytes(index % 251 for index in range(size))
            reader = asyncio.StreamReader()
            reader.feed_data(encode_frame(OP_TEXT, payload, b"\x01\x02\x03\x04"))
            reader.feed_eof()
            fin, opcode, decoded = await read_frame(reader)
            self.assertTrue(fin)
            self.assertEqual(opcode, OP_TEXT)
            self.assertEqual(decoded, payload)
        self.assertEqual(apply_mask(apply_mask(b"rcord", b"abcd"), b"abcd"), b"rcord")
        self.assertEqual(accept_key("dGhlIHNhbXBsZSBub25jZQ=="), "s3pPLMBiTxaQ9kYGzzhZRbK+xOo=")

    async def test_the_client_handshakes_answers_pings_and_reports_the_close_code(self) -> None:
        seen: dict[str, Any] = {}

        async def serve(reader: asyncio.StreamReader, writer: asyncio.StreamWriter) -> None:
            head = (await reader.readuntil(b"\r\n\r\n")).decode("latin-1")
            key = next(line.split(":", 1)[1].strip() for line in head.split("\r\n") if line.lower().startswith("sec-websocket-key"))
            seen["path"] = head.split(" ")[1]
            writer.write(
                (
                    "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n"
                    f"Sec-WebSocket-Accept: {accept_key(key)}\r\n\r\n"
                ).encode("ascii")
            )
            await writer.drain()
            _, _, hello = await read_frame(reader)
            seen["hello"] = hello.decode()
            writer.write(encode_frame(OP_PING, b"beat"))
            writer.write(encode_frame(OP_TEXT, b'{"op":10}', fin=False))
            writer.write(encode_frame(0x0, b""))
            await writer.drain()
            _, opcode, pong = await read_frame(reader)
            seen["pong"] = (opcode, pong)
            writer.write(encode_frame(0x8, (4009).to_bytes(2, "big") + b"silence"))
            await writer.drain()
            await asyncio.sleep(0.1)
            writer.close()

        server = await asyncio.start_server(serve, "127.0.0.1", 0)
        port: int = server.sockets[0].getsockname()[1]
        async with server:
            socket = await WebSocket.connect(f"ws://127.0.0.1:{port}/gateway?v=1")
            await socket.send_text("bonjour")
            self.assertEqual(json.loads(await socket.recv()), {"op": 10})
            with self.assertRaises(WebSocketClosed) as closed:
                await socket.recv()
            self.assertEqual(closed.exception.code, 4009)
            self.assertEqual(closed.exception.reason, "silence")
        self.assertEqual(seen["path"], "/gateway?v=1")
        self.assertEqual(seen["hello"], "bonjour")
        self.assertEqual(seen["pong"], (OP_PONG, b"beat"))


class FakeSocket:
    def __init__(self) -> None:
        self.incoming: asyncio.Queue[object] = asyncio.Queue()
        self.sent: list[dict[str, Any]] = []
        self.aborted = False

    def frame(self, value: dict[str, Any]) -> None:
        self.incoming.put_nowait(json.dumps(value))

    def drop(self, code: int, reason: str = "") -> None:
        self.incoming.put_nowait(WebSocketClosed(code, reason))

    async def send_text(self, text: str) -> None:
        self.sent.append(json.loads(text))

    async def recv(self) -> str:
        item = await self.incoming.get()
        if isinstance(item, WebSocketClosed):
            raise item
        return str(item)

    async def close(self, code: int = 1000, reason: str = "") -> None:
        self.abort()

    def abort(self) -> None:
        self.aborted = True
        self.incoming.put_nowait(WebSocketClosed(1006, "aborted"))


class GatewayTest(unittest.IsolatedAsyncioTestCase):
    async def test_the_gateway_identifies_resumes_and_stops_on_fatal_codes(self) -> None:
        sockets: list[FakeSocket] = []
        events: list[str] = []

        async def connect(url: str) -> FakeSocket:
            socket = FakeSocket()
            sockets.append(socket)
            return socket

        def record(event: str, data: Any) -> None:
            events.append(event)

        gateway = GatewayConnection("ws://pi.local/gateway", "secret", 513, record, connect=connect, backoff_base=0.001, backoff_ceiling=0.002)
        running = asyncio.create_task(gateway.run())
        await asyncio.sleep(0.01)
        first = sockets[0]
        first.frame({"op": Opcode.HELLO, "d": {"heartbeat_interval": 60_000}})
        await asyncio.sleep(0.01)
        self.assertEqual(first.sent[0], {"op": Opcode.IDENTIFY, "d": {"token": "Bot secret", "intents": 513}})
        first.frame({"op": 0, "t": "READY", "s": 1, "d": {"session_id": "abc", "user": {"id": "1", "username": "bot"}}})
        first.frame({"op": 0, "t": "MESSAGE_CREATE", "s": 2, "d": {}})
        first.drop(4009)
        await asyncio.sleep(0.05)
        second = sockets[1]
        second.frame({"op": Opcode.HELLO, "d": {"heartbeat_interval": 60_000}})
        await asyncio.sleep(0.01)
        self.assertEqual(second.sent[0], {"op": Opcode.RESUME, "d": {"token": "Bot secret", "session_id": "abc", "seq": 2}})
        second.frame({"op": 0, "t": "RESUMED", "s": 3, "d": {}})
        second.frame({"op": Opcode.HEARTBEAT})
        await asyncio.sleep(0.01)
        self.assertEqual(second.sent[1], {"op": Opcode.HEARTBEAT, "d": 3})
        second.drop(4014)
        with self.assertRaises(GatewayFatalError) as fatal:
            await asyncio.wait_for(running, 1)
        self.assertEqual(fatal.exception.close_code, 4014)
        self.assertEqual(events, ["READY", "MESSAGE_CREATE", "RESUMED"])
        refused = GatewayConnection("ws://pi.local/gateway", "bad", 513, ignore, connect=connect)
        attempt = asyncio.create_task(refused.run())
        await asyncio.sleep(0.01)
        third = sockets[2]
        third.frame({"op": Opcode.HELLO, "d": {"heartbeat_interval": 60_000}})
        await asyncio.sleep(0.01)
        third.frame({"op": Opcode.INVALID_SESSION, "d": False})
        with self.assertRaises(GatewayFatalError):
            await asyncio.wait_for(attempt, 1)
        self.assertTrue(third.aborted)

    async def test_a_refused_upgrade_stops_the_gateway(self) -> None:
        async def refuse(reader: asyncio.StreamReader, writer: asyncio.StreamWriter) -> None:
            await reader.readuntil(b"\r\n\r\n")
            writer.write(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\n\r\n")
            await writer.drain()
            writer.close()

        server = await asyncio.start_server(refuse, "127.0.0.1", 0)
        port: int = server.sockets[0].getsockname()[1]
        async with server:
            gateway = GatewayConnection(f"ws://127.0.0.1:{port}/gateway", "secret", 513, ignore)
            with self.assertRaises(GatewayFatalError) as raised:
                await asyncio.wait_for(gateway.run(), 5)
        self.assertIn("403", str(raised.exception))


class RestTest(unittest.IsolatedAsyncioTestCase):
    async def test_the_rest_client_retries_a_429_and_raises_api_errors(self) -> None:
        calls: list[tuple[str, str, dict[str, str]]] = []
        answers = [
            (429, {"content-type": "application/json"}, json.dumps({"code": 40029, "message": "rate limited", "retry_after": 0})),
            (200, {"content-type": "application/json"}, json.dumps([{"id": "1", "name": "ping"}])),
            (400, {"content-type": "application/json"}, json.dumps({"code": 40047, "message": "too many commands"})),
        ]

        def transport(method: str, url: str, data: bytes | None, headers: dict[str, str], timeout: float) -> tuple[int, dict[str, str], str]:
            calls.append((method, url, dict(headers)))
            return answers.pop(0)

        rest = RestClient("http://127.0.0.1:2", "secret", transport=transport)
        listed: Any = await rest.put("/applications/5/commands", [{"name": "ping", "description": "Pong"}])
        self.assertEqual(listed[0]["name"], "ping")
        self.assertEqual(len(calls), 2)
        self.assertEqual(calls[0][2]["Authorization"], "Bot secret")
        with self.assertRaises(RcordApiError) as raised:
            await rest.get("/x", auth=False)
        self.assertEqual(raised.exception.status, 400)
        self.assertEqual(raised.exception.code, 40047)
        self.assertNotIn("Authorization", calls[2][2])

    async def test_reaction_users_ask_for_super_reactions_only_when_told_to(self) -> None:
        urls: list[str] = []

        def transport(method: str, url: str, data: bytes | None, headers: dict[str, str], timeout: float) -> tuple[int, dict[str, str], str]:
            urls.append(url)
            return 200, {"content-type": "application/json"}, json.dumps({"emoji": "🔥", "count": 1, "users": [], "burst": len(urls) > 1})

        api = RcordApi(RestClient("http://127.0.0.1:3", "secret", transport=transport))
        self.assertFalse((await api.reaction_users("1", "2", "🔥")).get("burst"))
        self.assertTrue((await api.reaction_users("1", "2", "🔥", burst=True)).get("burst"))
        self.assertEqual(
            [url.replace("http://127.0.0.1:3/api/v1", "") for url in urls],
            ["/channels/1/messages/2/reactions/%F0%9F%94%A5", "/channels/1/messages/2/reactions/%F0%9F%94%A5?burst=true"],
        )



class J45Test(unittest.IsolatedAsyncioTestCase):
    def test_modals_entity_menus_rich_embeds_and_opus_checks(self) -> None:
        modal = Modal("ticket", "Nouveau ticket", TextInput("subject", "Sujet", min_length=3, max_length=40), TextInput("details", "Détails", paragraph=True, required=False))
        built = modal.to_dict()
        self.assertEqual(built["components"][0], {"custom_id": "subject", "label": "Sujet", "style": "short", "required": True, "min_length": 3, "max_length": 40})
        self.assertEqual(built["components"][1].get("style"), "paragraph")
        with self.assertRaises(ValueError):
            Modal("x", "X").to_dict()
        with self.assertRaises(ValueError):
            Modal("x", "y" * 46)
        with self.assertRaises(ValueError):
            Modal("x", "X", TextInput("a", "A"), TextInput("a", "B")).to_dict()
        with self.assertRaises(ValueError):
            TextInput("a", "A", min_length=9, max_length=3)
        picker = EntitySelect.users("assignee", placeholder="Membre", max_values=3).to_dict()
        self.assertEqual(picker["type"], "user_select")
        self.assertNotIn("default_values", picker)
        anyone = EntitySelect.mentionables("cibles", max_values=3, default_values=["7"]).to_dict()
        self.assertEqual((anyone["type"], anyone["max_values"], anyone["default_values"]), ("mentionable_select", 3, ["7"]))
        with self.assertRaises(ValueError):
            EntitySelect("mentionable_select", "cibles", channel_types=["text"])
        logs = EntitySelect.channels("logs", min_values=0, channel_types=["text"], default_values=["42"]).to_dict()
        self.assertEqual((logs["channel_types"], logs["default_values"], logs["min_values"]), (["text"], ["42"], 0))
        with self.assertRaises(ValueError):
            EntitySelect.roles("roles").set_channel_types("text")
        with self.assertRaises(ValueError):
            EntitySelect.channels("logs", channel_types=["text", "text"])
        with self.assertRaises(ValueError):
            EntitySelect.users("who", default_values=["1", "2"])
        with self.assertRaises(ValueError):
            EntitySelect.users("who", default_values=["bob"])
        menu = SelectMenu("categorie").add_option("Journal", "logs", emoji="📋", default=True).add_option("Langue", "langue").to_dict()
        self.assertEqual(menu["options"][0], {"label": "Journal", "value": "logs", "emoji": "📋", "default": True})
        self.assertNotIn("emoji", menu["options"][1])
        with self.assertRaises(ValueError):
            SelectMenu("x").add_option("A", "a", emoji="e" * 33)
        with self.assertRaises(ValueError):
            SelectMenu("x").add_option("A", "a", default=True).add_option("B", "b", default=True).to_dict()
        with self.assertRaises(ValueError):
            ActionRow(picker, Button.primary("a", "A")).to_dict()
        embed = Embed(title="T").set_author("Modération", url="https://example.org").set_image("https://example.org/i.png").set_timestamp(1_795_000_000_000).set_footer("rcord").set_footer_icon("https://example.org/f.png").to_dict()
        self.assertEqual(embed.get("author"), {"name": "Modération", "url": "https://example.org"})
        self.assertEqual(embed.get("timestamp"), 1_795_000_000_000)
        self.assertEqual(embed.get("footer"), {"text": "rcord", "icon_url": "https://example.org/f.png"})
        with self.assertRaises(ValueError):
            Embed().set_author("a" + chr(10) + "b")
        self.assertEqual(opus_packet_duration_us(OPUS_SILENCE), 20_000)
        self.assertTrue(is_bot_opus_packet(OPUS_SILENCE))
        self.assertFalse(is_bot_opus_packet(bytes([0x50, 1, 2])))
        self.assertFalse(is_bot_opus_packet(bytes([0xF8]) + bytes(VoiceLimits.PACKET_MAX_BYTES)))
        self.assertTrue(is_bot_opus_packet(bytes([(29 << 3) | 3, 4, 1])))
        self.assertEqual(voice_url_of("https://chat.example.org/api/v1", "/api/v1/voice/bot"), "wss://chat.example.org/api/v1/voice/bot")

    async def test_interactions_defer_open_modals_follow_up_and_answer_autocomplete(self) -> None:
        calls: list[tuple[str, str, Any, dict[str, str]]] = []

        def transport(method: str, url: str, data: bytes | None, headers: dict[str, str], timeout: float) -> tuple[int, dict[str, str], str]:
            calls.append((method, url.replace("http://127.0.0.1:2/api/v1", ""), None if data is None else json.loads(data), dict(headers)))
            return (200, {"content-type": "application/json"}, json.dumps({"id": "9"}))

        rest = RestClient("http://127.0.0.1:2", "secret", transport=transport)
        user: User = {"id": "5", "username": "bob"}
        command = Interaction(
            {
                "id": "77",
                "token": "tok/en",
                "application_id": "1",
                "guild_id": "2",
                "channel_id": "3",
                "user": user,
                "app_permissions": 3,
                "data": {"type": "command", "command_id": "4", "name": "ticket", "options": [{"name": "open", "type": "subcommand", "options": [{"name": "topic", "type": "string", "value": "aide"}]}]},
            },
            rest,
        )
        self.assertEqual(command.subcommand, ["open"])
        self.assertEqual(command.option("topic"), "aide")
        self.assertEqual(command.app_permissions, 3)
        await command.show_modal(Modal("ticket", "Ticket", TextInput("subject", "Sujet")))
        with self.assertRaises(RuntimeError):
            await command.defer()
        submitted = Interaction(
            {"id": "78", "token": "t2", "application_id": "1", "guild_id": "2", "channel_id": "3", "user": user, "data": {"type": "modal_submit", "custom_id": "ticket", "fields": [{"custom_id": "subject", "value": "Aide"}]}},
            rest,
        )
        self.assertEqual(submitted.fields, {"subject": "Aide"})
        self.assertEqual(submitted.field("subject"), "Aide")
        with self.assertRaises(RuntimeError):
            await submitted.show_modal(Modal("x", "X", TextInput("a", "A")))
        await submitted.defer(ephemeral=True)
        await submitted.edit_reply("Ticket ouvert")
        await submitted.follow_up("Seul toi vois ceci", ephemeral=True)
        await submitted.delete_follow_up("90")
        typing = Interaction(
            {"id": "79", "token": "t3", "application_id": "1", "guild_id": "2", "channel_id": "3", "user": user, "data": {"type": "autocomplete", "command_id": "4", "name": "play", "options": [{"name": "song", "type": "string", "value": "bea", "focused": True}]}},
            rest,
        )
        self.assertEqual(typing.focused, ("song", "bea"))
        await typing.autocomplete([{"name": "Beatles", "value": "beatles"}])
        self.assertEqual(
            [(method, path, "Authorization" in headers) for method, path, _, headers in calls],
            [
                ("POST", "/interactions/77/tok%2Fen/callback", False),
                ("POST", "/interactions/78/t2/callback", False),
                ("PATCH", "/interactions/78/t2/messages/@original", False),
                ("POST", "/interactions/78/t2/followups", False),
                ("DELETE", "/interactions/78/t2/messages/90", False),
                ("POST", "/interactions/79/t3/callback", False),
            ],
        )
        self.assertEqual(calls[0][2]["type"], "modal")
        self.assertEqual(calls[1][2], {"type": "deferred_channel_message", "data": {"ephemeral": True}})
        self.assertEqual(calls[3][2]["ephemeral"], True)
        self.assertEqual(calls[5][2], {"type": "autocomplete_result", "data": {"choices": [{"name": "Beatles", "value": "beatles"}]}})


if __name__ == "__main__":
    unittest.main()
