from __future__ import annotations

import asyncio
import base64
import contextlib
import io
import json
import os
import subprocess
import textwrap
import time
import unittest
from collections.abc import AsyncIterator, Awaitable, Callable
from typing import Any, ClassVar, cast

import rcord_bot
from rcord_bot import (
    BuilderError,
    ContextMenuCommandBuilder,
    ContextMenuLimitError,
    EmbedAttachmentError,
    EphemeralFilesError,
    FilesLimitError,
    ForbiddenError,
    Interaction,
    InteractionExpiredError,
    NotFoundError,
    OverwriteManageRolesError,
    OverwriteNotHeldError,
    OverwriteRoleAboveError,
    Permissions,
    PreparedFile,
    RcordBot,
    SlashCommandBuilder,
    WebSocket,
    validate_commands,
)
from rcord_bot.models import AuditLogItem
from test_live import DEV_DOCS, INTENTS, LIVE, MELODY, MELODY_FILE, NODE, REASON, SWEEP_PERMISSIONS, Account, Server, quiet_logger, running, stopped, until

Json = dict[str, Any]
TINY_PNG = base64.b64decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8DwHwAFBQIAX8jx0gAAAABJRU5ErkJggg==")


def documented_examples() -> dict[str, str]:
    script = "const docs = await import(process.argv[1]); const out = {}; for (const example of docs.SDK_EXAMPLES) { out[example.id] = example.python; } console.log(JSON.stringify(out));"
    completed = subprocess.run([str(NODE), "--input-type=module", "-e", script, DEV_DOCS.as_uri()], capture_output=True, timeout=60)
    if completed.returncode != 0:
        raise AssertionError(completed.stderr.decode("utf-8", errors="replace"))
    return cast("dict[str, str]", json.loads(completed.stdout))


async def run_example(code: str, context: dict[str, object]) -> list[str]:
    namespace: dict[str, Any] = {name: getattr(rcord_bot, name) for name in rcord_bot.__all__}
    namespace.update({"asyncio": asyncio, "time": time})
    namespace.update(context)
    source = f"async def documented({', '.join(context)}):\n" + textwrap.indent(code, "    ") + "\n"
    exec(compile(source, "<documented example>", "exec"), namespace)
    example = cast("Callable[..., Awaitable[object]]", namespace["documented"])
    buffer = io.StringIO()
    with contextlib.redirect_stdout(buffer):
        await example(**context)
    return [line for line in buffer.getvalue().splitlines() if line]


async def collected(source: AsyncIterator[AuditLogItem]) -> list[AuditLogItem]:
    return [entry async for entry in source]


def changes(entry: AuditLogItem) -> Json:
    value: object = entry["changes"]
    return cast("Json", value) if isinstance(value, dict) else {}


def side(entry: AuditLogItem, key: str) -> Json:
    value: object = changes(entry).get(key)
    return cast("Json", value) if isinstance(value, dict) else {}


@unittest.skipUnless(LIVE and NODE is not None, REASON)
class LiveSdk03Test(unittest.IsolatedAsyncioTestCase):
    server: ClassVar[Server]

    @classmethod
    def setUpClass(cls) -> None:
        cls.server = Server("j50b", True)
        try:
            cls.server.start()
        except BaseException:
            cls.server.stop()
            raise

    @classmethod
    def tearDownClass(cls) -> None:
        cls.server.stop()

    async def role(self, owner: Account, guild_id: str, name: str, permissions: int, position: int) -> str:
        created = await self.server.ok("POST", f"/guilds/{guild_id}/roles", owner.auth, {"name": name, "permissions": permissions})
        await self.server.ok("PATCH", f"/guilds/{guild_id}/roles/{created['id']}", owner.auth, {"position": position})
        return str(created["id"])

    async def ephemeral(self, account: Account, accepted: Json, timeout: float = 10.0) -> Json:
        created = await account.watcher.next("MESSAGE_CREATE", lambda message: message.get("app", {}).get("interaction", {}).get("id") == accepted["id"] and message.get("app", {}).get("ephemeral") is True, timeout)
        if not created.get("app", {}).get("interaction", {}).get("deferred"):
            return created
        completed = await account.watcher.next("MESSAGE_UPDATE", lambda message: message["id"] == created["id"], timeout)
        return {**created, **completed}

    async def public(self, account: Account, accepted: Json, timeout: float = 15.0) -> Json:
        created = await account.watcher.next("MESSAGE_CREATE", lambda message: message.get("app", {}).get("interaction", {}).get("id") == accepted["id"] and message.get("app", {}).get("ephemeral") is not True, timeout)
        if not created.get("app", {}).get("interaction", {}).get("deferred"):
            return created
        completed = await account.watcher.next("MESSAGE_UPDATE", lambda message: message["id"] == created["id"], timeout)
        return {**created, **completed}

    async def test_every_new_function_runs_as_documented(self) -> None:
        server = self.server
        examples = documented_examples()
        owner = await server.register("py3chef")
        alice = await server.register("py3alice")
        carol = await server.register("py3carol")
        dave = await server.register("py3dave")
        haut = await server.register("py3haut")
        stranger = await server.register("py3inconnu")
        guild = await server.guild(owner, "SDK Python 0.3")
        other = await server.guild(owner, "SDK Python 0.3 bis")
        gid = str(guild["id"])
        text = str(guild["text"])
        for member in (alice, carol, dave, haut):
            await server.join(owner, gid, member)
        app = await server.application(owner, gid, "Robot Python 0.3", SWEEP_PERMISSIONS, INTENTS)
        bot_id = str(app["bot_id"])
        await server.ok("POST", f"/applications/{app['id']}/install", owner.auth, {"guild_id": other["id"], "permissions": SWEEP_PERMISSIONS})
        await server.ok("PATCH", f"/guilds/{gid}/roles/{app['role_id']}", owner.auth, {"position": 10})
        moderator_role_id = await self.role(owner, gid, "Modérateurs", Permissions.MANAGE_MESSAGES, 3)
        founders_role_id = await self.role(owner, gid, "Fondateurs", 0, 12)
        await server.ok("PUT", f"/guilds/{gid}/members/{haut.id}/roles/{founders_role_id}", owner.auth, {})
        await server.ok("PUT", f"/friends/{bot_id}/block", carol.auth, {})
        await server.ok("PATCH", "/users/@me/settings", dave.auth, {"ui": {"dm_privacy": "friends_only"}})
        await server.ok("PATCH", "/users/@me/settings", alice.auth, {"ui": {"dm_privacy": "guild_members"}})
        skew = [0.0]
        voice_sockets: list[WebSocket] = []

        async def voice_connect(url: str) -> WebSocket:
            socket = await WebSocket.connect(url, max_size=4096)
            voice_sockets.append(socket)
            return socket

        bot = RcordBot(str(app["token"]), server.base, intents=INTENTS, logger=quiet_logger("j50b"), clock=lambda: time.monotonic() + skew[0], voice_connect=voice_connect)
        late: list[BaseException] = []
        secret: list[BaseException] = []
        task = await running(bot)
        try:
            await run_example(examples["context-menu"], {"bot": bot})
            await run_example(examples["defer"], {"bot": bot})

            async def slow_analysis(interaction: Interaction) -> None:
                await asyncio.sleep(2.5)
                await interaction.reply("Analyse terminée.")

            bot.commands.user_command("Analyse lente", slow_analysis, auto_defer=True)

            async def reminder(interaction: Interaction) -> None:
                await interaction.reply("Rappel noté.")
                skew[0] = 16 * 60.0
                try:
                    await run_example(examples["expired"], {"bot": bot, "interaction": interaction})
                finally:
                    skew[0] = 0.0

            async def tardy(interaction: Interaction) -> None:
                skew[0] = -6.0
                await asyncio.sleep(6.0)
                try:
                    await interaction.reply("Trop tard.")
                except InteractionExpiredError as error:
                    late.append(error)
                finally:
                    skew[0] = 0.0

            async def export(interaction: Interaction) -> None:
                await run_example(examples["reply-files"], {"bot": bot, "interaction": interaction})
                await interaction.follow_up("Annexe publique.", files=[rcord_bot.AttachmentBuilder(b"annexe", name="annexe.txt")])
                await interaction.edit_reply("Voici l'export des membres, complété.", files=[rcord_bot.AttachmentBuilder("complément".encode(), name="complement.txt")])

            async def summary(interaction: Interaction) -> None:
                await asyncio.sleep(4.5)
                await interaction.reply("Bilan public.")

            async def hidden(interaction: Interaction) -> None:
                await interaction.defer(ephemeral=True)
                files = [PreparedFile("secret.txt", b"secret", "text/plain", None, False)]
                try:
                    await bot.rest.patch(f"/interactions/{interaction.id}/{interaction.token}/messages/@original", {"content": "Secret"}, auth=False, files=files)
                except EphemeralFilesError as error:
                    secret.append(error)
                await interaction.edit_reply("Rien à joindre ici.")

            bot.commands.command(SlashCommandBuilder("rappel", "Rappel après le délai du jeton"), reminder)
            bot.commands.command(SlashCommandBuilder("tardif", "Répond après l'échéance du serveur"), tardy)
            bot.commands.command(SlashCommandBuilder("export", "Exporte les membres"), export)
            bot.commands.command(SlashCommandBuilder("bilan", "Bilan lent rendu public"), summary, auto_defer=rcord_bot.AutoDefer(ephemeral=True))
            bot.commands.command(SlashCommandBuilder("secret", "Fichier refusé par une réponse éphémère"), hidden)
            await bot.sync_commands()
            listed = cast("list[Json]", await server.ok("GET", f"/guilds/{gid}/commands", owner.auth))

            def command_of(name: str, kind: int) -> str:
                found = next((entry for entry in listed if entry["name"] == name and entry.get("type", 1) == kind and entry["application_id"] == app["id"]), None)
                self.assertIsNotNone(found, f"{name} ({kind}) is registered")
                return str(cast("Json", found)["id"])

            async def slash(name: str) -> Json:
                return await server.interact(owner, {"type": "command", "channel_id": text, "command_id": command_of(name, 1), "options": []})

            with self.subTest("context menus"):
                accepted = await server.interact(owner, {"type": "user_command", "channel_id": text, "command_id": command_of("Profil rapide", 2), "target_id": alice.id})
                self.assertEqual(accepted["deadline_ms"], 3000)
                self.assertEqual((await self.ephemeral(owner, accepted))["content"], f"{alice.name} a 0 rôle(s).")
                target = await server.ok("POST", f"/channels/{text}/messages", alice.auth, {"content": "Message à signaler"})
                opened = await server.interact(owner, {"type": "message_command", "channel_id": text, "command_id": command_of("Signaler", 3), "target_id": target["id"]})
                form = await owner.watcher.next("INTERACTION_MODAL_CREATE", lambda data: data.get("interaction_id") == opened["id"])
                self.assertEqual((form["custom_id"], form["title"]), (f"signaler:{target['id']}", "Signaler un message"))
                visible = cast("list[Json]", await server.ok("GET", f"/guilds/{gid}/commands", alice.auth))
                self.assertFalse(any(entry["name"] == "Signaler" for entry in visible))
                status, _ = await asyncio.to_thread(server.call, "POST", "/interactions", alice.auth, {"type": "message_command", "channel_id": text, "command_id": command_of("Signaler", 3), "target_id": target["id"]})
                self.assertEqual(status, 403)
                menus = [ContextMenuCommandBuilder.user(f"Menu {index}").to_dict() for index in range(6)]
                with self.assertRaises(BuilderError):
                    validate_commands(menus)
                with self.assertRaises(ContextMenuLimitError):
                    await bot.api.set_commands(str(app["id"]), menus, gid)

            with self.subTest("automatic defer and expired tokens"):
                report = await slash("rapport")
                thinking = await owner.watcher.next("MESSAGE_CREATE", lambda message: message.get("app", {}).get("interaction", {}).get("id") == report["id"], 8.0)
                self.assertTrue(thinking["app"]["interaction"]["deferred"])
                ready = await owner.watcher.next("MESSAGE_UPDATE", lambda message: message["id"] == thinking["id"], 10.0)
                self.assertEqual(ready["content"], "Rapport prêt : 12 nouveaux membres cette semaine.")
                slow = await server.interact(owner, {"type": "user_command", "channel_id": text, "command_id": command_of("Analyse lente", 2), "target_id": alice.id})
                deferred = await owner.watcher.next("MESSAGE_CREATE", lambda message: message.get("app", {}).get("interaction", {}).get("id") == slow["id"], 5.0)
                self.assertTrue(deferred["app"]["interaction"]["deferred"])
                self.assertTrue(deferred["app"]["interaction"]["context_menu"])
                self.assertEqual((await owner.watcher.next("MESSAGE_UPDATE", lambda message: message["id"] == deferred["id"], 8.0))["content"], "Analyse terminée.")
                reminded = await slash("rappel")
                self.assertEqual((await self.public(owner, reminded))["content"], "Rappel noté.")
                fallback = await owner.watcher.next("MESSAGE_CREATE", lambda message: message["channel_id"] == text and message["author_id"] == bot_id and message["content"] == "Le rapport est prêt.")
                self.assertNotIn("interaction", fallback.get("app", {}))
                asked = await slash("bilan")
                placeholder = await owner.watcher.next("MESSAGE_CREATE", lambda message: message.get("app", {}).get("interaction", {}).get("id") == asked["id"], 8.0)
                self.assertTrue(placeholder["app"]["ephemeral"])
                self.assertTrue(placeholder["app"]["interaction"]["deferred"])
                shared = await owner.watcher.next("MESSAGE_CREATE", lambda message: message["channel_id"] == text and message["author_id"] == bot_id and message["content"] == "Bilan public.", 8.0)
                self.assertNotEqual(shared.get("app", {}).get("ephemeral"), True)
                await owner.watcher.next("MESSAGE_DELETE", lambda removed: removed.get("id") == placeholder["id"], 8.0)
                await slash("tardif")
                await until("the late answer failed", lambda: asyncio.sleep(0, bool(late)), 15.0)
                self.assertIsInstance(late[0], InteractionExpiredError)
                self.assertEqual(cast("InteractionExpiredError", late[0]).phase, "response")
                self.assertIsInstance(late[0].__cause__, NotFoundError)

            with self.subTest("files"):
                folder = server.data / "fichiers-python"
                folder.mkdir(parents=True, exist_ok=True)
                (folder / "courbe.png").write_bytes(TINY_PNG)
                previous = os.getcwd()
                os.chdir(folder)
                try:
                    await run_example(examples["files"], {"bot": bot, "channel_id": text})
                finally:
                    os.chdir(previous)
                posted = await owner.watcher.next("MESSAGE_CREATE", lambda message: message["channel_id"] == text and message["author_id"] == bot_id and len(message.get("attachments", [])) == 2)
                by_name = {entry["filename"]: entry for entry in cast("list[Json]", posted["attachments"])}
                self.assertEqual(by_name["courbe.png"].get("description"), "Courbe des inscriptions")
                self.assertTrue(by_name["total.txt"].get("spoiler"))
                image = str(posted["app"]["embeds"][0]["image"]["url"])
                self.assertFalse(image.startswith("attachment://"))
                self.assertIn("attachment", image)
                appended = await bot.edit_message(text, str(posted["id"]), "Mise à jour", files=[rcord_bot.AttachmentBuilder(b"annexe", name="annexe.txt")])
                self.assertEqual(len(appended.get("attachments", [])), 3)
                trimmed = await bot.edit_message(text, str(posted["id"]), attachments=[str(by_name["courbe.png"]["id"])], files=[rcord_bot.AttachmentBuilder("résumé".encode(), name="resume.txt", description="Résumé")])
                self.assertEqual(sorted(entry["filename"] for entry in trimmed.get("attachments", [])), ["courbe.png", "resume.txt"])
                with self.assertRaises(BuilderError):
                    await bot.edit_message(text, str(posted["id"]), files=[rcord_bot.AttachmentBuilder(b"x", name="x.txt", description="x")])
                with self.assertRaises(EmbedAttachmentError):
                    await bot.send_message(text, embeds=[rcord_bot.EmbedBuilder("Absent").set_image("attachment://absent.png")], files=[rcord_bot.AttachmentBuilder(b"x", name="autre.txt")])
                eleven = [PreparedFile(f"f{index}.txt", b"x", "text/plain", None, False) for index in range(11)]
                with self.assertRaises(FilesLimitError):
                    await bot.rest.post(f"/channels/{text}/messages", {"content": "onze"}, files=eleven)
                with self.assertRaises(BuilderError):
                    await rcord_bot.prepare_files([rcord_bot.AttachmentBuilder(b"x", name=f"f{index}.txt") for index in range(11)])
                exported = await slash("export")
                answer = await owner.watcher.next("MESSAGE_CREATE", lambda message: message.get("app", {}).get("interaction", {}).get("id") == exported["id"] and message.get("app", {}).get("ephemeral") is not True)
                self.assertEqual([(entry["filename"], entry.get("description")) for entry in cast("list[Json]", answer["attachments"])], [("membres.csv", "Export CSV")])
                self.assertEqual((await self.ephemeral(owner, exported))["content"], "Une réponse éphémère ne peut pas porter de fichier.")
                annex = await owner.watcher.next("MESSAGE_CREATE", lambda message: message["channel_id"] == text and message["content"] == "Annexe publique.")
                self.assertEqual([entry["filename"] for entry in cast("list[Json]", annex["attachments"])], ["annexe.txt"])
                await owner.watcher.next("MESSAGE_UPDATE", lambda message: message["id"] == answer["id"] and message.get("content") == "Voici l'export des membres, complété.")
                completed = await server.ok("GET", f"/channels/{text}/messages/{answer['id']}", owner.auth)
                self.assertEqual(sorted(entry["filename"] for entry in cast("list[Json]", completed["attachments"])), ["complement.txt", "membres.csv"])
                await slash("secret")
                await until("the server refused the ephemeral file", lambda: asyncio.sleep(0, bool(secret)), 10.0)
                refusal = cast("EphemeralFilesError", secret[0])
                self.assertEqual((refusal.code, refusal.code_name), (40111, "EPHEMERAL_FILES"))

            with self.subTest("direct messages"):
                self.assertEqual(await run_example(examples["dm"], {"bot": bot, "member_id": alice.id}), [])
                self.assertEqual(await run_example(examples["dm"], {"bot": bot, "member_id": dave.id}), ["ses messages privés sont réservés à ses amis"])
                self.assertEqual(await run_example(examples["dm"], {"bot": bot, "member_id": carol.id}), ["le robot est bloqué"])
                self.assertEqual(await run_example(examples["dm"], {"bot": bot, "member_id": stranger.id}), ["aucun serveur en commun"])
                conversations = cast("list[Json]", await server.ok("GET", "/dms", alice.auth))
                opened_dm = next(conversation for conversation in conversations if any(user["id"] == bot_id for user in conversation["recipients"]))
                history = cast("list[Json]", await server.ok("GET", f"/dms/{opened_dm['id']}/messages", alice.auth))
                self.assertTrue(any(message["content"] == "Bienvenue sur le serveur !" for message in history))
                with self.assertRaises(BuilderError):
                    await bot.send_dm(alice.id, "   ")

            with self.subTest("channel overwrites"):
                logged = await run_example(examples["permissions"], {"bot": bot, "channel_id": text, "guild_id": gid, "moderator_role_id": moderator_role_id})
                self.assertEqual(len(logged), 1)
                self.assertIn(f"role {gid} : SEND_MESSAGES", logged[0])
                remaining = await bot.permission_overwrites(text)
                self.assertEqual([(entry["id"], entry["type"], entry["allow"], entry["deny"]) for entry in remaining], [(moderator_role_id, "role", Permissions.SEND_MESSAGES, 0)])
                created = await collected(bot.audit_logs(gid, action="overwrite_create", limit=10))
                self.assertEqual(next(entry for entry in created if changes(entry).get("target_id") == gid)["reason"], "Verrouillage pendant l'annonce")
                removed = await collected(bot.audit_logs(gid, action="overwrite_delete", limit=10))
                self.assertEqual(next(entry for entry in removed if changes(entry).get("target_id") == gid)["reason"], "Fin de l'annonce")
                alice_user = (await bot.api.member(gid, alice.id))["user"]
                typed = await bot.set_permissions(text, alice_user, deny=Permissions.ADD_REACTIONS)
                self.assertEqual(typed, {"id": alice.id, "type": "member", "allow": 0, "deny": Permissions.ADD_REACTIONS})

                async def cached() -> bool:
                    channel = bot.cache.get_channel(text)
                    return channel is not None and any(entry["id"] == alice.id for entry in channel.get("permission_overwrites", []))

                await until("the cache saw the member overwrite", cached, 5.0)
                seen = await server.ok("GET", f"/channels/{text}/permissions", alice.auth)
                self.assertEqual(await bot.cache.member_channel_permissions(text, alice.id), seen["permissions"])
                self.assertEqual(await bot.cache.member_channel_permissions(text, bot_id), (await bot.api.channel_permissions(text))["permissions"])
                await bot.remove_permissions(text, alice.id)
                with self.assertRaises(OverwriteNotHeldError):
                    await bot.set_permissions(text, moderator_role_id, allow=Permissions.PRIORITY_SPEAKER)
                with self.assertRaises(OverwriteManageRolesError):
                    await bot.set_permissions(text, moderator_role_id, allow=Permissions.MANAGE_ROLES)
                with self.assertRaises(OverwriteRoleAboveError):
                    await bot.set_permissions(text, founders_role_id, deny=Permissions.ADD_REACTIONS)
                await bot.remove_permissions(text, moderator_role_id)

            with self.subTest("timeouts"):
                await run_example(examples["timeout"], {"bot": bot, "guild_id": gid, "member_id": alice.id})
                lifted = await server.ok("GET", f"/guilds/{gid}/members/{alice.id}", owner.auth)
                self.assertIsNone(lifted.get("timed_out_until"))
                sent: list[str] = []
                original = bot.rest.request

                async def counting(*args: Any, **kwargs: Any) -> Any:
                    sent.append(str(args[1]) if len(args) > 1 else "")
                    return await original(*args, **kwargs)

                setattr(bot.rest, "request", counting)
                try:
                    for duration in ("5s", "29d", "3 ans"):
                        with self.assertRaises(BuilderError):
                            await bot.timeout(gid, alice.id, duration)
                finally:
                    setattr(bot.rest, "request", original)
                self.assertEqual(sent, [], "out-of-range durations never reach the server")
                muted = await bot.timeout(gid, alice.id, 600, "Dix minutes")
                self.assertLess(abs(muted.get("communication_disabled_until", 0) - (time.time() + 600)), 60)
                await bot.untimeout(gid, {"id": alice.id})
                with self.assertRaises(ForbiddenError):
                    await bot.timeout(gid, haut.id, "1m")

            with self.subTest("audit log"):
                name = bot.user["username"] if bot.user else "?"
                logged = await run_example(examples["audit-log"], {"bot": bot, "guild_id": gid})
                self.assertIn(f"{name} → {alice.id} : Spam répété", logged)
                newest = await collected(bot.audit_logs(gid, user=bot_id, action="member_timeout", page_size=2, limit=None))
                self.assertGreaterEqual(len(newest), 3)
                self.assertEqual(len({entry["id"] for entry in newest}), len(newest))
                self.assertTrue(all(entry["actor"] is not None and entry["actor"]["id"] == bot_id for entry in newest))
                oldest = await collected(bot.audit_logs(gid, user=bot_id, action="member_timeout", page_size=2, limit=None, after="1"))
                self.assertEqual([entry["id"] for entry in oldest], [entry["id"] for entry in reversed(newest)])

            with self.subTest("bulk delete, voice channels and categories"):
                for content in ("un", "deux", "trois"):
                    await server.ok("POST", f"/channels/{text}/messages", owner.auth, {"content": content})
                logged = await run_example(examples["bulk-delete"], {"bot": bot, "channel_id": text})
                self.assertRegex(logged[0], r"^\d+ message\(s\) supprimé\(s\)$")
                page = await server.ok("GET", f"/guilds/{gid}/audit-logs?action_type=message_bulk_delete", owner.auth)
                self.assertEqual(page["entries"][0]["reason"], "Nettoyage après un raid")
                with self.assertRaises(BuilderError):
                    await bot.bulk_delete(text, ["1"])
                with self.assertRaises(BuilderError):
                    await bot.bulk_delete(text, [str(index + 1) for index in range(101)])
                await run_example(examples["voice-channels"], {"bot": bot, "guild_id": gid})
                created_channels = await collected(bot.audit_logs(gid, user=bot_id, action="channel_create", limit=5))
                category = next(entry for entry in created_channels if side(entry, "new").get("kind") == "category")
                lounge = next(entry for entry in created_channels if side(entry, "new").get("kind") == "voice")
                self.assertEqual(category["reason"], "Soirée jeux")
                self.assertEqual(side(lounge, "new").get("parent_id"), side(category, "new").get("id"))
                updated = await collected(bot.audit_logs(gid, user=bot_id, action="channel_update", limit=10))
                self.assertTrue(any(side(entry, "new").get("name") == "Salon calme" and side(entry, "new").get("user_limit") == 3 for entry in updated))
                self.assertTrue(any(side(entry, "new").get("name") == "Salon détente" and side(entry, "new").get("user_limit") == 5 for entry in updated))
                deleted = await collected(bot.audit_logs(gid, user=bot_id, action="channel_delete", limit=5))
                self.assertEqual(next(entry for entry in deleted if side(entry, "old").get("kind") == "voice")["reason"], "Soirée terminée")
                self.assertTrue(any(side(entry, "old").get("kind") == "category" for entry in deleted))

            with self.subTest("voice in two servers"):

                def injected(channel_id: str) -> bool:
                    status = server.sfu_status()
                    return any(entry["user_id"] == bot_id and entry.get("injected") and entry["channel_id"] == channel_id for entry in cast("list[Json]", status["participants"]))

                running_example = asyncio.ensure_future(
                    run_example(examples["voice-guilds"], {"bot": bot, "first_guild_id": gid, "first_channel_id": guild["voice"], "second_guild_id": other["id"], "second_channel_id": other["voice"]})
                )
                await until("feeds in both servers", lambda: asyncio.to_thread(lambda: injected(str(guild["voice"])) and injected(str(other["voice"]))), 10.0)
                self.assertEqual(await running_example, ["2 connexions, 100 et 100 trames"])
                second = bot.voice_connection(str(other["id"]))
                assert second is not None
                left: asyncio.Future[str] = asyncio.get_running_loop().create_future()
                second.on("disconnect", lambda info: left.done() or left.set_result(info.reason))
                await bot.api.leave_guild(str(other["id"]))
                self.assertEqual(await asyncio.wait_for(left, 10.0), "guild_left")
                self.assertIsNone(bot.voice_connection(str(other["id"])))
                first = bot.voice_connection(gid)
                assert first is not None and first.ready
                playing = asyncio.ensure_future(first.play(rcord_bot.ogg_opus_packets(MELODY_FILE)))
                await asyncio.sleep(0.6)
                for socket in voice_sockets:
                    if socket.closed is None:
                        await socket.close()
                result = await playing
                self.assertEqual((result.sent, result.dropped), (len(MELODY), 0))
                self.assertGreaterEqual(result.interruptions, 1)
                self.assertTrue(first.ready)

            with self.subTest("typed errors and helpers"):
                refused = await run_example(examples["errors"], {"bot": bot, "guild_id": gid, "member_id": haut.id})
                self.assertEqual(len(refused), 1)
                self.assertRegex(refused[0], r"^refus 403 40003 FORBIDDEN : the bot lacks a permission needed for this action \[40003 FORBIDDEN\] on DELETE /guilds/\d+/members/\d+")
                self.assertEqual(await run_example(examples["helpers"], {"bot": bot, "channel_id": text, "member_id": alice.id}), ["peut écrire"])
                pause = await owner.watcher.next("MESSAGE_CREATE", lambda message: message["channel_id"] == text and str(message["content"]).startswith("Pause de"))
                self.assertRegex(str(pause["content"]), r"^Pause de 1 h 30 min, reprise <t:\d+:R>\.$")
        except BaseException:
            print("".join(server.output))
            raise
        finally:
            await stopped(bot, task)
            for account in (owner, alice, carol, dave, haut, stranger):
                await account.watcher.close()
