from __future__ import annotations

import asyncio
import email.parser
import email.policy
import json
import logging
import re
import unittest
from datetime import datetime, timezone
from pathlib import Path
from typing import Any, cast

from rcord_bot import (
    CHANNEL_SCOPED_PERMISSIONS,
    AttachmentBuilder,
    BuilderError,
    ContextMenuCommandBuilder,
    ContextMenuLimitError,
    DmBlockedError,
    DmClosedError,
    DmNoSharedGuildError,
    EmbedBuilder,
    EphemeralFilesError,
    ErrorCodes,
    ForbiddenError,
    Interaction,
    InteractionExpiredError,
    InteractionRouter,
    MemberAccess,
    NotFoundError,
    OverwriteRoleAboveError,
    Permissions,
    RcordApiError,
    RestClient,
    ServerError,
    SlashCommandBuilder,
    api_error,
    audit_reason_header,
    channel_permissions,
    format_duration,
    format_timestamp,
    layered_overwrites,
    multipart_body,
    parse_duration,
    permission_names,
    prepare_files,
    timeout_seconds,
    validate_commands,
)
from rcord_bot.models import InteractionPayload, JsonObject

HERE = Path(__file__).resolve().parent
PROTO = HERE.parents[2] / "crates" / "rcord-proto" / "src"
Call = tuple[str, str, bytes | None, dict[str, str]]


def recording_rest(calls: list[Call], status: int = 200, body: object | None = None) -> RestClient:
    answer = json.dumps(body if body is not None else {"id": "1", "channel_id": "2", "author_id": "3", "content": ""})

    def transport(method: str, url: str, data: bytes | None, headers: dict[str, str], timeout: float) -> tuple[int, dict[str, str], str]:
        calls.append((method, url, data, dict(headers)))
        return status, {"content-type": "application/json"}, answer

    return RestClient("http://127.0.0.1:9", "secret", transport=transport, rate_limit=False, max_retries=0)


def payload(data: JsonObject) -> InteractionPayload:
    return {"id": "10", "token": "jeton", "application_id": "20", "guild_id": "30", "channel_id": "40", "user": {"id": "50", "username": "alice"}, "data": data}


COMMAND: JsonObject = {"type": "command", "command_id": "9", "name": "ping", "options": []}
USER_MENU: JsonObject = {"type": "user_command", "command_id": "7", "name": "Profil", "target_id": "60", "resolved": {}}


class DurationTest(unittest.TestCase):
    def test_durations_and_timestamps(self) -> None:
        self.assertEqual([parse_duration(text) for text in ("10s", "5m", "2h", "7d", " 1h 30m ", "90")], [10, 300, 7_200, 604_800, 5_400, 90])
        self.assertEqual(parse_duration(45), 45)
        for wrong in ("", "3 ans", "10x", "-5m", "1.5h"):
            with self.assertRaises(BuilderError, msg=wrong):
                parse_duration(wrong)
        self.assertEqual(timeout_seconds("28d"), 2_419_200)
        for wrong in ("9s", "28d1s"):
            with self.assertRaises(BuilderError):
                timeout_seconds(wrong)
        self.assertEqual([format_duration(value) for value in (86_400, 5_400, 90, 0)], ["1 j", "1 h 30 min", "1 min 30 s", "0 s"])
        self.assertEqual(format_timestamp(1_767_225_600.5, "R"), "<t:1767225600:R>")
        self.assertEqual(format_timestamp(datetime(1970, 1, 1, 0, 0, 1, tzinfo=timezone.utc)), "<t:1>")
        with self.assertRaises(BuilderError):
            format_timestamp(float("nan"))

    def test_audit_reason_header(self) -> None:
        self.assertEqual(audit_reason_header("Spam répété : ça suffit"), "Spam%20r%C3%A9p%C3%A9t%C3%A9%20%3A%20%C3%A7a%20suffit")
        self.assertIsNone(audit_reason_header("   "))
        self.assertIsNone(audit_reason_header(None))
        with self.assertRaises(BuilderError):
            audit_reason_header("x" * 513)


class FilesTest(unittest.IsolatedAsyncioTestCase):
    async def test_multipart_round_trip_and_reason_header(self) -> None:
        calls: list[Call] = []
        rest = recording_rest(calls)
        files = await prepare_files([AttachmentBuilder(b"bonjour", name="note.txt", description="Une note"), AttachmentBuilder(bytes([1, 2, 3]), name="data.bin", spoiler=True)])
        await rest.post("/channels/2/messages", {"content": "Pièces"}, files=files, reason="Rapport mensuel")
        method, _, data, headers = calls[0]
        self.assertEqual(method, "POST")
        self.assertEqual(headers["X-Audit-Log-Reason"], "Rapport%20mensuel")
        self.assertTrue(headers["Content-Type"].startswith("multipart/form-data; boundary="))
        document = b"Content-Type: " + headers["Content-Type"].encode() + b"\r\n\r\n" + (data or b"")
        message = email.parser.BytesParser(policy=email.policy.HTTP).parsebytes(document)
        parts = {part.get_param("name", header="content-disposition"): part for part in message.iter_parts()}
        self.assertEqual(json.loads(cast("bytes", parts["payload_json"].get_payload(decode=True))), {"content": "Pièces"})
        self.assertEqual(parts["files[0]"].get_filename(), "note.txt")
        self.assertEqual(parts["files[0]"].get_content_type(), "text/plain")
        self.assertEqual(parts["files[0]"].get_payload(decode=True), b"bonjour")
        self.assertEqual(parts["files[1]"].get_payload(decode=True), bytes([1, 2, 3]))
        body, content_type = multipart_body({"a": 1}, files)
        self.assertIn(b'name="files[1]"; filename="data.bin"', body)
        self.assertTrue(content_type.startswith("multipart/form-data"))

    async def test_attachments_need_a_name_and_give_an_attachment_url(self) -> None:
        from_path = AttachmentBuilder(HERE.parent / "examples" / "assets" / "melody.opus")
        self.assertEqual((from_path.name, from_path.url), ("melody.opus", "attachment://melody.opus"))
        self.assertGreater(len((await from_path.prepare()).data), 1_000)

        async def chunks():
            yield b"a"
            yield b"b"

        self.assertEqual((await AttachmentBuilder(chunks(), name="flux.txt").prepare()).data, b"ab")
        with self.assertRaises(BuilderError):
            _ = AttachmentBuilder(b"x").name
        for name in ("", " a.txt", "a/b.txt", "a\nb"):
            with self.assertRaises(BuilderError, msg=name):
                AttachmentBuilder(b"x", name=name)
        with self.assertRaises(BuilderError):
            AttachmentBuilder(b"x", name="a.txt", description="x" * 1_025)
        with self.assertRaises(BuilderError):
            await prepare_files([AttachmentBuilder(b"1", name="a.txt"), AttachmentBuilder(b"2", name="a.txt")])
        with self.assertRaises(BuilderError):
            await AttachmentBuilder(b"", name="vide.txt").prepare()
        with self.assertRaises(BuilderError):
            await prepare_files([AttachmentBuilder(b"x", name=f"f{index}.txt") for index in range(11)])
        self.assertEqual(EmbedBuilder("Courbe").set_image("attachment://courbe.png").to_dict().get("image"), {"url": "attachment://courbe.png"})
        with self.assertRaises(BuilderError):
            EmbedBuilder("Vide").set_image("attachment://")
        with self.assertRaises(BuilderError):
            EmbedBuilder("Dossier").set_thumbnail("attachment://a/b.png")


class CommandsTest(unittest.TestCase):
    def test_context_menus_are_validated_by_type(self) -> None:
        user = ContextMenuCommandBuilder.user("Profil rapide", default_member_permissions=Permissions.MODERATE_MEMBERS)
        self.assertEqual(user.to_dict(), {"name": "Profil rapide", "description": "", "type": 2, "default_member_permissions": Permissions.MODERATE_MEMBERS})
        self.assertEqual(ContextMenuCommandBuilder("Signaler", "message").to_dict(), {"name": "Signaler", "description": "", "type": 3})
        for wrong in (" espace", "x" * 33, ""):
            with self.assertRaises(BuilderError):
                ContextMenuCommandBuilder.user(wrong)
        slash = SlashCommandBuilder("signaler", "Signale", default_member_permissions=0).to_dict()
        self.assertEqual(slash.get("default_member_permissions"), 0)
        self.assertEqual(len(validate_commands([slash, ContextMenuCommandBuilder.message("signaler").to_dict()])), 2)
        with self.assertRaisesRegex(BuilderError, "declared twice"):
            validate_commands([user.to_dict(), user.to_dict()])
        with self.assertRaisesRegex(BuilderError, "at most 5 message context menus"):
            validate_commands([ContextMenuCommandBuilder.message(f"Menu {index}").to_dict() for index in range(6)])
        with self.assertRaisesRegex(BuilderError, "neither a description nor options"):
            validate_commands([{"name": "Menu", "description": "décrit", "type": 2}])
        full = (
            [SlashCommandBuilder(f"c{index}", "Commande").to_dict() for index in range(50)]
            + [ContextMenuCommandBuilder.user(f"U {index}").to_dict() for index in range(5)]
            + [ContextMenuCommandBuilder.message(f"M {index}").to_dict() for index in range(5)]
        )
        self.assertEqual(len(validate_commands(full)), 60)


class ErrorsTest(unittest.TestCase):
    def test_every_refusal_is_typed(self) -> None:
        blocked = api_error(403, ErrorCodes.BOT_DM_BLOCKED, "the member blocked you", method="POST", path="/users/@me/channels")
        self.assertIsInstance(blocked, DmBlockedError)
        self.assertIsInstance(blocked, ForbiddenError)
        self.assertEqual((blocked.code_name, blocked.server_message), ("BOT_DM_BLOCKED", "the member blocked you"))
        self.assertEqual(str(blocked), "the member blocked the bot, or the bot blocked the member [40107 BOT_DM_BLOCKED] on POST /users/@me/channels (server: the member blocked you)")
        self.assertIsInstance(api_error(403, 40106, "x"), DmNoSharedGuildError)
        self.assertIsInstance(api_error(403, 40108, "x"), DmClosedError)
        self.assertIsInstance(api_error(400, 40111, "x"), EphemeralFilesError)
        self.assertIsInstance(api_error(400, 40105, "x"), ContextMenuLimitError)
        self.assertIsInstance(api_error(403, 40114, "x"), OverwriteRoleAboveError)
        self.assertIsInstance(api_error(404, 40004, "unknown resource"), NotFoundError)
        self.assertIsInstance(api_error(503, 50003, "down"), ServerError)
        unread = api_error(503, ErrorCodes.VOICE_RIGHTS_UNREADABLE, "x")
        self.assertIsInstance(unread, ServerError)
        self.assertEqual(unread.code_name, "VOICE_RIGHTS_UNREADABLE")
        unknown = api_error(418, 49999, "teapot")
        self.assertIs(type(unknown), RcordApiError)
        self.assertEqual(str(unknown), "teapot [49999]")

    def test_permissions_and_codes_match_rcord_proto(self) -> None:
        source = (PROTO / "permissions.rs").read_text(encoding="utf-8")
        bits = {name: 1 << int(shift) for name, shift in re.findall(r"const (\w+)\s*= 1 << (\d+);", source)}
        mine = {name: value for name, value in vars(Permissions).items() if name.isupper()}
        self.assertEqual(mine, bits)
        scoped = re.search(r"pub fn channel_scoped\(\) -> Self \{([^}]*)\}", source)
        self.assertIsNotNone(scoped)
        total = 0
        for name in re.findall(r"Self::(\w+)", cast("re.Match[str]", scoped).group(1)):
            total |= bits[name]
        self.assertEqual(CHANNEL_SCOPED_PERMISSIONS, total)
        codes: dict[str, int] = {}
        for file in PROTO.glob("*.rs"):
            for name, value in re.findall(r"pub const (\w+)_CODE: i32 = (\d+);", file.read_text(encoding="utf-8")):
                codes[name] = int(value)
        self.assertGreater(len(codes), 80)
        for name, value in codes.items():
            self.assertEqual(getattr(ErrorCodes, name, None), value, f"{name} = {value}")
        published = {name: value for name, value in vars(ErrorCodes).items() if name.isupper()}
        self.assertEqual(published, codes)
        self.assertEqual(len(set(codes.values())), len(codes))


class PermissionsTest(unittest.TestCase):
    def test_effective_channel_permissions(self) -> None:
        base = Permissions.VIEW_CHANNEL | Permissions.SEND_MESSAGES | Permissions.ADD_REACTIONS
        access = MemberAccess("1", "9", ["5"], base)
        category: list[dict[str, Any]] = [{"id": "1", "type": 0, "allow": 0, "deny": Permissions.SEND_MESSAGES}]
        own: list[dict[str, Any]] = [{"id": "5", "type": 0, "allow": Permissions.SEND_MESSAGES, "deny": 0}, {"id": "9", "type": 1, "allow": 0, "deny": Permissions.ADD_REACTIONS}]
        layered = layered_overwrites(category, own)
        self.assertEqual(channel_permissions(access, layered), Permissions.VIEW_CHANNEL | Permissions.SEND_MESSAGES)
        self.assertEqual(channel_permissions(MemberAccess("1", "9", [], base), layered), Permissions.VIEW_CHANNEL)
        hidden: list[dict[str, Any]] = [{"id": "1", "type": "role", "allow": 0, "deny": Permissions.VIEW_CHANNEL}]
        self.assertEqual(channel_permissions(access, hidden), 0)
        self.assertTrue(channel_permissions(MemberAccess("1", "9", ["5"], base | Permissions.ADMINISTRATOR), hidden) & Permissions.SEND_MESSAGES)
        self.assertEqual(channel_permissions(access, [{"id": "1", "type": 0, "allow": Permissions.MANAGE_GUILD, "deny": 0}]) & Permissions.MANAGE_GUILD, 0)
        self.assertEqual(permission_names(Permissions.SEND_MESSAGES | Permissions.MANAGE_ROLES), ["SEND_MESSAGES", "MANAGE_ROLES"])


class InteractionTest(unittest.IsolatedAsyncioTestCase):
    async def test_context_menu_targets_and_deadlines(self) -> None:
        rest = recording_rest([])
        menu = Interaction(
            payload(
                {
                    "type": "user_command",
                    "command_id": "7",
                    "name": "Profil",
                    "target_id": "60",
                    "resolved": {"users": {"60": {"id": "60", "username": "bob"}}, "members": {"60": {"role_ids": ["4"], "permissions": 3, "nick": "Bobby"}}},
                }
            ),
            rest,
        )
        self.assertTrue(menu.is_user_command)
        self.assertEqual((menu.command_name, menu.command_type, menu.deadline), ("Profil", 2, 3.0))
        self.assertEqual(menu.target_user, {"id": "60", "username": "bob"})
        self.assertEqual(menu.target_member, {"user": {"id": "60", "username": "bob"}, "role_ids": ["4"], "permissions": 3, "nick": "Bobby"})
        message = Interaction(
            payload(
                {
                    "type": "message_command",
                    "command_id": "8",
                    "name": "Signaler",
                    "target_id": "70",
                    "resolved": {"messages": {"70": {"id": "70", "channel_id": "40", "author_id": "60", "content": "Salut"}}, "users": {"60": {"id": "60", "username": "bob"}}},
                }
            ),
            rest,
        )
        self.assertEqual(message.target_message and message.target_message["content"], "Salut")
        self.assertEqual(message.target_user, {"id": "60", "username": "bob"})
        self.assertIsNone(message.target_member)
        self.assertEqual(Interaction(payload(COMMAND), rest).deadline, 5.0)

    async def test_expired_responses_and_tokens(self) -> None:
        calls: list[Call] = []
        now = [0.0]
        late = Interaction(payload(USER_MENU), recording_rest(calls), clock=lambda: now[0])
        now[0] = 3.001
        with self.assertRaises(InteractionExpiredError) as caught:
            await late.reply("Trop tard")
        self.assertEqual(caught.exception.phase, "response")
        self.assertEqual(calls, [])
        answered = Interaction(payload(COMMAND), recording_rest(calls), clock=lambda: now[0])
        await answered.reply("Bonjour")
        now[0] += 15 * 60 + 1
        with self.assertRaises(InteractionExpiredError) as expired:
            await answered.follow_up("Encore")
        self.assertEqual(expired.exception.phase, "token")
        with self.assertRaises(InteractionExpiredError):
            await answered.edit_reply("Encore")
        self.assertEqual(len(calls), 1)
        gone = Interaction(payload(COMMAND), recording_rest([], 404, {"code": 40004, "message": "unknown resource"}))
        with self.assertRaises(InteractionExpiredError) as missing:
            await gone.reply("Bonjour")
        self.assertIsInstance(missing.exception.__cause__, NotFoundError)

    async def test_ephemeral_answers_refuse_files(self) -> None:
        calls: list[Call] = []
        interaction = Interaction(payload(COMMAND), recording_rest(calls))
        files = [AttachmentBuilder(b"x", name="a.txt")]
        with self.assertRaises(EphemeralFilesError):
            await interaction.reply_ephemeral("x", files=files)
        await interaction.defer(ephemeral=True)
        with self.assertRaises(EphemeralFilesError):
            await interaction.edit_reply(files=files)
        with self.assertRaises(EphemeralFilesError):
            await interaction.follow_up(files=files, ephemeral=True)
        self.assertEqual(len(calls), 1)

    async def test_auto_defer(self) -> None:
        calls: list[Call] = []
        now = [0.0]
        interaction = Interaction(payload(USER_MENU), recording_rest(calls), clock=lambda: now[0])
        now[0] = 2.0
        interaction.auto_defer(ephemeral=True)
        for _ in range(200):
            if calls:
                break
            await asyncio.sleep(0.005)
        self.assertTrue(calls[0][1].endswith("/interactions/10/jeton/callback"))
        self.assertEqual(json.loads(calls[0][2] or b"{}"), {"type": "deferred_channel_message", "data": {"ephemeral": True}})
        self.assertTrue(interaction.auto_deferred)
        await interaction.reply_ephemeral("Terminé")
        self.assertEqual(calls[1][0], "PATCH")
        self.assertTrue(calls[1][1].endswith("messages/@original"))
        quick: list[Call] = []
        fast = Interaction(payload(COMMAND), recording_rest(quick))
        fast.auto_defer()
        await fast.reply("Tout de suite")
        await asyncio.sleep(0.02)
        self.assertEqual(len(quick), 1)
        self.assertEqual(json.loads(quick[0][2] or b"{}")["type"], "channel_message")

    async def test_router_keys_by_type_and_arms_auto_defer(self) -> None:
        async def nothing(interaction: Interaction) -> None:
            await asyncio.sleep(0)

        async def slow(interaction: Interaction) -> None:
            await asyncio.sleep(0.05)

        router = InteractionRouter()
        router.command(SlashCommandBuilder("signaler", "Signale"), nothing)
        router.message_command("signaler", nothing)
        router.user_command("Profil", nothing, auto_defer=True, default_member_permissions=Permissions.KICK_MEMBERS)
        with self.assertRaisesRegex(BuilderError, "already registered"):
            router.user_command("Profil", nothing)
        with self.assertRaisesRegex(BuilderError, "not a message context menu"):
            router.message_command(ContextMenuCommandBuilder.user("Autre"), nothing)
        specs = router.specs()[None]
        self.assertEqual([(spec["name"], spec.get("type", 1), spec.get("default_member_permissions")) for spec in specs], [("signaler", 1, None), ("signaler", 3, None), ("Profil", 2, Permissions.KICK_MEMBERS)])
        unknown = Interaction(payload({"type": "something_new", "custom_id": "x"}), recording_rest([]))
        self.assertFalse(router.handles(unknown))
        calls: list[Call] = []
        now = [0.0]
        interaction = Interaction(payload(USER_MENU), recording_rest(calls), clock=lambda: now[0])
        self.assertTrue(router.handles(interaction))
        now[0] = 2.5
        armed = InteractionRouter()
        armed.user_command("Profil", slow, auto_defer=True)
        self.assertTrue(await armed.dispatch(interaction, logging_stub()))
        self.assertEqual(json.loads(calls[0][2] or b"{}")["type"], "deferred_channel_message")


def logging_stub() -> logging.Logger:
    logger = logging.getLogger("rcord_bot.tests.j50b")
    logger.disabled = True
    return logger
