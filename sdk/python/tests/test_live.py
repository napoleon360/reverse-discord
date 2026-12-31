from __future__ import annotations

import asyncio
import json
import logging
import os
import secrets
import shutil
import socket
import struct
import subprocess
import sys
import threading
import time
import unittest
import urllib.error
import urllib.request
from collections.abc import Awaitable, Callable
from pathlib import Path
from typing import Any, ClassVar, cast

from rcord_bot import (
    BOT_ROUTES,
    ActionRowBuilder,
    ButtonBuilder,
    Cog,
    EmbedBuilder,
    ForbiddenError,
    Intents,
    Interaction,
    ModalBuilder,
    Permissions,
    RateLimitEvent,
    RcordApi,
    RcordBot,
    SelectMenuBuilder,
    SlashCommandBuilder,
    SubcommandBuilder,
    TextInputBuilder,
    VoiceConnection,
    WebSocket,
    button,
    listener,
    modal,
    ogg_opus_packets,
    read_ogg_opus,
    select,
    silence,
    slash,
    slash_group,
)
from rcord_bot.models import CommandChoice, MemberAddPayload

SDK = Path(__file__).resolve().parents[1]
REPO = SDK.parents[1]
SUFFIX = ".exe" if os.name == "nt" else ""
SERVER = Path(os.environ.get("RCORD_SERVER_BIN", str(REPO / "target" / "debug" / f"rcord-server{SUFFIX}")))
VOICE = Path(os.environ.get("RCORD_VOICE_BIN", str(REPO / "target" / "debug" / f"rcord-voice{SUFFIX}")))
MELODY_FILE = SDK / "examples" / "assets" / "melody.opus"
MELODY = read_ogg_opus(MELODY_FILE.read_bytes()).packets
DEV_DOCS = REPO / "apps" / "desktop" / "ui" / "src" / "lib" / "devDocs.ts"
NODE = shutil.which("node")
LIVE = SERVER.exists() and VOICE.exists()
REASON = f"build {SERVER.name} and {VOICE.name} first (cargo build -p rcord-server -p rcord-voice)"
HEARTBEAT_MS = 1_000
INTENTS = Intents.GUILDS | Intents.GUILD_MEMBERS | Intents.GUILD_MESSAGES | Intents.GUILD_VOICE_STATES
MANAGE_ROLES = 1 << 22
SWEEP_PERMISSIONS = (
    Permissions.VIEW_CHANNEL
    | Permissions.SEND_MESSAGES
    | Permissions.MANAGE_MESSAGES
    | Permissions.CONNECT
    | Permissions.SPEAK
    | Permissions.MUTE_MEMBERS
    | Permissions.MOVE_MEMBERS
    | Permissions.MANAGE_CHANNELS
    | MANAGE_ROLES
    | Permissions.MANAGE_GUILD
    | Permissions.KICK_MEMBERS
    | Permissions.BAN_MEMBERS
    | Permissions.ADD_REACTIONS
    | Permissions.DEAFEN_MEMBERS
    | Permissions.MODERATE_MEMBERS
    | Permissions.VIEW_AUDIT_LOG
    | Permissions.MANAGE_WEBHOOKS
    | Permissions.MANAGE_NICKNAMES
)
Json = dict[str, Any]


def free_port() -> int:
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as probe:
        probe.bind(("127.0.0.1", 0))
        port: int = probe.getsockname()[1]
        return port


def reachable(port: int) -> bool:
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as probe:
        probe.settimeout(0.5)
        return probe.connect_ex(("127.0.0.1", port)) == 0


async def until(label: str, probe: Callable[[], Awaitable[object]], timeout: float = 20.0) -> Any:
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        try:
            found = await probe()
        except Exception:
            found = None
        if found:
            return found
        await asyncio.sleep(0.15)
    raise AssertionError(f"timed out waiting for {label}")


def follows_melody(heard: list[bytes]) -> bool:
    cursor = 0
    for frame in heard:
        payload = frame[18:]
        while cursor < len(MELODY) and MELODY[cursor] != payload:
            cursor += 1
        if cursor == len(MELODY):
            return False
        cursor += 1
    return True


class Watcher:
    def __init__(self, socket_: WebSocket) -> None:
        self.socket = socket_
        self.frames: list[Json] = []
        self._cursor = 0
        self._sequence: int | None = None
        self._tasks: list[asyncio.Task[None]] = []

    @classmethod
    async def open(cls, base: str, token: str) -> Watcher:
        connection = await WebSocket.connect(base.replace("http", "ws", 1) + "/gateway")
        watcher = cls(connection)
        watcher._tasks.append(asyncio.get_running_loop().create_task(watcher._read()))
        await connection.send_text(json.dumps({"op": 2, "d": {"token": token}}))
        await watcher.next("READY", lambda data: True)
        return watcher

    async def _beat(self, interval: float) -> None:
        while True:
            await asyncio.sleep(interval)
            await self.socket.send_text(json.dumps({"op": 1, "d": self._sequence}))

    async def _read(self) -> None:
        try:
            while True:
                frame = cast("Json", json.loads(await self.socket.recv()))
                if isinstance(frame.get("s"), int):
                    self._sequence = frame["s"]
                if frame.get("op") == 10:
                    interval = float(cast("Json", frame["d"])["heartbeat_interval"]) / 1000
                    self._tasks.append(asyncio.get_running_loop().create_task(self._beat(interval)))
                self.frames.append(frame)
        except Exception:
            return

    async def next(self, event: str, check: Callable[[Json], bool], timeout: float = 30.0) -> Json:
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline:
            while self._cursor < len(self.frames):
                frame = self.frames[self._cursor]
                self._cursor += 1
                if frame.get("op") == 0 and frame.get("t") == event and check(cast("Json", frame.get("d"))):
                    return cast("Json", frame["d"])
            await asyncio.sleep(0.05)
        raise AssertionError(f"timed out waiting for {event}")

    async def seek(self, event: str, check: Callable[[Json], bool], timeout: float = 30.0) -> Json:
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline:
            for frame in self.frames:
                if frame.get("op") == 0 and frame.get("t") == event and check(cast("Json", frame.get("d"))):
                    return cast("Json", frame["d"])
            await asyncio.sleep(0.05)
        raise AssertionError(f"timed out seeking {event}")

    async def close(self) -> None:
        for task in self._tasks:
            task.cancel()
        await self.socket.close()


class Account:
    def __init__(self, name: str, user_id: str, token: str, watcher: Watcher) -> None:
        self.name = name
        self.id = user_id
        self.token = token
        self.auth = f"Bearer {token}"
        self.watcher = watcher


class Server:
    def __init__(self, label: str, sfu: bool) -> None:
        self.label = label
        self.sfu = sfu
        self.data = REPO / "target" / f"sdk-python-live-{os.getpid()}-{label}"
        self.processes: list[subprocess.Popen[bytes]] = []
        self.base = ""
        self.secret = secrets.token_hex(32)
        self.voice_env: dict[str, str] = {}
        self.output: list[str] = []

    def spawn(self, label: str, command: list[str], env: dict[str, str], cwd: Path) -> subprocess.Popen[bytes]:
        process = subprocess.Popen(command, cwd=cwd, env={**os.environ, **env}, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
        self.processes.append(process)

        def pump() -> None:
            stream = process.stdout
            if stream is None:
                return
            for line in stream:
                self.output.append(f"[{label}] {line.decode('utf-8', errors='replace')}")

        threading.Thread(target=pump, daemon=True).start()
        return process

    def start(self) -> None:
        shutil.rmtree(self.data, ignore_errors=True)
        (self.data / "attachments").mkdir(parents=True)
        port = free_port()
        self.base = f"http://127.0.0.1:{port}"
        control = ""
        if self.sfu:
            media = free_port()
            control_port = free_port()
            control = f"127.0.0.1:{control_port}"
            self.voice_env = {
                "RCORD_VOICE_BIND": f"127.0.0.1:{media}",
                "RCORD_VOICE_CONTROL_BIND": control,
                "RCORD_VOICE_PUBLIC_ADDR": f"127.0.0.1:{media}",
                "RCORD_VOICE_TOKEN_SECRET": self.secret,
            }
            self.spawn("voice", [str(VOICE)], {**self.voice_env, "RUST_LOG": "warn"}, self.data)
            deadline = time.monotonic() + 20
            while not reachable(control_port):
                if time.monotonic() > deadline:
                    raise AssertionError("rcord-voice did not open its control port")
                time.sleep(0.1)
        database = f"sqlite://{self.data.as_posix()}/rcord.db?mode=rwc"
        env = {
            "DATABASE_URL": database,
            "RCORD_DATA_DIR": str(self.data),
            "RCORD_ATTACHMENT_DIR": str(self.data / "attachments"),
            "RCORD_HTTP_BIND": f"127.0.0.1:{port}",
            "RCORD_PUBLIC_HOST": "127.0.0.1",
            "RCORD_VOICE_TOKEN_SECRET": self.secret,
            "RCORD_VOICE_CONTROL_ADDR": control,
            "RCORD_GATEWAY_HEARTBEAT_MS": str(HEARTBEAT_MS),
            "RCORD_OFFICIAL_BOT_PROVISION": "0",
            "RCORD_OFFICIAL_BOT_AUTOSTART": "0",
            "RUST_LOG": "warn",
        }
        self.spawn("server", [str(SERVER)], env, self.data)
        deadline = time.monotonic() + 30
        while True:
            try:
                with urllib.request.urlopen(f"{self.base}/health", timeout=1) as response:
                    if response.status == 200:
                        return
            except OSError:
                pass
            if time.monotonic() > deadline:
                raise AssertionError("rcord-server did not answer /health")
            time.sleep(0.15)

    def stop(self) -> None:
        for process in reversed(self.processes):
            if process.poll() is None:
                process.kill()
            try:
                process.wait(timeout=10)
            except subprocess.TimeoutExpired:
                pass
        for _ in range(20):
            try:
                shutil.rmtree(self.data)
                return
            except FileNotFoundError:
                return
            except OSError:
                time.sleep(0.25)

    def call(self, method: str, path: str, auth: str | None = None, body: object = None) -> tuple[int, Any]:
        headers = {"Accept": "application/json"}
        data = None
        if auth is not None:
            headers["Authorization"] = auth
        if body is not None:
            headers["Content-Type"] = "application/json"
            data = json.dumps(body).encode("utf-8")
        request = urllib.request.Request(f"{self.base}/api/v1{path}", data=data, headers=headers, method=method)
        try:
            with urllib.request.urlopen(request, timeout=15) as response:
                status: int = response.status
                text = response.read().decode("utf-8")
        except urllib.error.HTTPError as error:
            status = error.code
            text = error.read().decode("utf-8")
        try:
            return status, json.loads(text)
        except json.JSONDecodeError:
            return status, text

    async def ok(self, method: str, path: str, auth: str | None = None, body: object = None) -> Any:
        status, parsed = await asyncio.to_thread(self.call, method, path, auth, body)
        if not 200 <= status < 300:
            raise AssertionError(f"{method} {path} -> {status} {parsed}")
        return parsed

    async def register(self, name: str) -> Account:
        registered = await self.ok("POST", "/auth/register", None, {"username": name, "password": "sdk live correct horse battery"})
        token = str(registered["token"])
        me = await self.ok("GET", "/users/me", f"Bearer {token}")
        return Account(name, str(me["id"]), token, await Watcher.open(self.base, token))

    async def guild(self, owner: Account, name: str) -> Json:
        created = await self.ok("POST", "/guilds", owner.auth, {"name": name})
        channels = cast("list[Json]", await self.ok("GET", f"/guilds/{created['id']}/channels", owner.auth))
        text = next(channel["id"] for channel in channels if channel["kind"] == "text")
        voice = next(channel["id"] for channel in channels if channel["kind"] == "voice")
        return {"id": created["id"], "text": text, "voice": voice}

    async def join(self, owner: Account, guild_id: str, member: Account) -> None:
        invite = await self.ok("POST", f"/guilds/{guild_id}/invites", owner.auth, {})
        await self.ok("POST", f"/invites/{invite['code']}", member.auth, {})

    async def application(self, owner: Account, guild_id: str, name: str, permissions: int, intents: int | None = None) -> Json:
        created = await self.ok("POST", "/applications", owner.auth, {"name": name, "description": "Robot de test"})
        application_id = str(created["application"]["id"])
        if intents is not None:
            await self.ok("PUT", f"/applications/{application_id}/intents", owner.auth, {"intents": intents})
        installed = await self.ok("POST", f"/applications/{application_id}/install", owner.auth, {"guild_id": guild_id, "permissions": permissions})
        return {"id": application_id, "token": created["token"], "bot_id": created["application"]["bot"]["id"], "role_id": installed["role_id"]}

    async def interact(self, account: Account, body: Json) -> Json:
        for _ in range(15):
            status, parsed = await asyncio.to_thread(self.call, "POST", "/interactions", account.auth, body)
            if status == 429:
                await asyncio.sleep(1.1)
                continue
            if status not in (200, 202):
                raise AssertionError(f"interaction -> {status} {parsed}")
            return cast("Json", parsed)
        raise AssertionError("interactions stayed rate limited")

    async def commands(self, account: Account, guild_id: str, application_id: str) -> dict[str, str]:
        listed = cast("list[Json]", await self.ok("GET", f"/guilds/{guild_id}/commands", account.auth))
        return {str(entry["name"]): str(entry["id"]) for entry in listed if entry["application_id"] == application_id}

    async def relay(self, account: Account) -> tuple[WebSocket, list[bytes], asyncio.Task[None]]:
        connection = await WebSocket.connect(self.base.replace("http", "ws", 1) + "/api/v1/voice/relay", max_size=1 << 16)
        await connection.send_text(json.dumps({"op": "hello", "token": account.token}))
        heard: list[bytes] = []

        async def read() -> None:
            try:
                while True:
                    message = await connection.receive()
                    if isinstance(message, bytes):
                        heard.append(message)
            except Exception:
                return

        return connection, heard, asyncio.get_running_loop().create_task(read())

    def sfu_status(self) -> Json:
        completed = subprocess.run([str(VOICE), "status"], cwd=self.data, env={**os.environ, **self.voice_env, "RUST_LOG": "off"}, capture_output=True, timeout=20)
        if completed.returncode != 0:
            raise AssertionError(f"rcord-voice status failed: {completed.stdout!r} {completed.stderr!r}")
        return cast("Json", json.loads(completed.stdout))


def quiet_logger(name: str) -> logging.Logger:
    log = logging.getLogger(f"rcord_bot.live.{name}")
    log.addHandler(logging.NullHandler())
    log.propagate = False
    return log


class Recorder:
    def __init__(self, api: RcordApi) -> None:
        self._api = api
        self.called: set[str] = set()

    def __getattr__(self, name: str) -> Any:
        value = getattr(self._api, name)
        if callable(value):
            self.called.add(name)
        return value


class Boutique(Cog):
    name = "boutique"

    def __init__(self) -> None:
        super().__init__()
        self.arrivals: list[str] = []
        self.follow_ups: list[str] = []

    @slash(SlashCommandBuilder("suivi", "Parcourt les routes à jeton d'interaction"))
    async def follow(self, interaction: Interaction) -> None:
        await interaction.defer()
        await interaction.edit_reply("Étape 1")
        follow = await interaction.follow_up("Suivi")
        await interaction.edit_follow_up(follow["id"], "Suivi modifié")
        self.follow_ups.append(follow["id"])
        await interaction.delete_follow_up(follow["id"])
        await interaction.delete_reply()

    shop = slash_group(
        SlashCommandBuilder("boutique", "Boutique du serveur").add_subcommand(
            SubcommandBuilder("ouvrir", "Ouvre la boutique").add_string_option("article", "Article", required=True, autocomplete=True)
        ),
        cooldown=0.0,
    )

    @shop.subcommand("ouvrir")
    async def open_shop(self, interaction: Interaction) -> None:
        item = interaction.require_string("article")
        embed = EmbedBuilder("Boutique", f"Article : {item}", 0x57F287).add_field("Prix", "10 pièces", inline=True).set_footer("rcord-bot Python")
        buy = ActionRowBuilder(ButtonBuilder.primary(f"boutique:acheter:{item}", "Acheter"), ButtonBuilder.link("https://example.org/boutique", "Catalogue"))
        size = ActionRowBuilder(SelectMenuBuilder("boutique:taille", placeholder="Taille").add_option("S", "s").add_option("M", "m"))
        await interaction.reply(embeds=[embed], components=[buy, size])

    @shop.autocomplete("article")
    async def suggest(self, interaction: Interaction) -> None:
        typed = interaction.focused[1] if interaction.focused else ""
        catalogue: list[CommandChoice] = [{"name": "Casquette", "value": "casquette"}, {"name": "Tasse", "value": "tasse"}]
        await interaction.autocomplete([choice for choice in catalogue if typed in str(choice["value"])])

    @button("boutique:acheter:")
    async def buy(self, interaction: Interaction) -> None:
        await interaction.show_modal(ModalBuilder("boutique:commande", "Commande", TextInputBuilder("adresse", "Adresse", paragraph=True, min_length=5)))

    @modal("boutique:commande")
    async def order(self, interaction: Interaction) -> None:
        await interaction.defer(ephemeral=True)
        await interaction.edit_reply(f"Commande envoyée à {interaction.require_field('adresse')}")

    @select("boutique:taille")
    async def size(self, interaction: Interaction) -> None:
        await interaction.update(f"Taille choisie : {interaction.values[0]}")

    @listener("GUILD_MEMBER_ADD")
    async def arrived(self, member: MemberAddPayload) -> None:
        self.arrivals.append(member["user"]["id"])


async def running(bot: RcordBot) -> asyncio.Task[None]:
    task = asyncio.get_running_loop().create_task(bot.start())
    await bot.wait_until_ready(30.0)
    return task


async def stopped(bot: RcordBot, task: asyncio.Task[None]) -> None:
    bot.stop()
    try:
        await asyncio.wait_for(task, 10)
    except (asyncio.CancelledError, asyncio.TimeoutError):
        task.cancel()


@unittest.skipUnless(LIVE, REASON)
class LiveP2PTest(unittest.IsolatedAsyncioTestCase):
    server: ClassVar[Server]

    @classmethod
    def setUpClass(cls) -> None:
        cls.server = Server("p2p", False)
        try:
            cls.server.start()
        except BaseException:
            cls.server.stop()
            raise

    @classmethod
    def tearDownClass(cls) -> None:
        cls.server.stop()

    async def test_every_route_with_the_cache_and_the_rest_gate(self) -> None:
        server = self.server
        owner = await server.register("py_sweep_owner")
        alice = await server.register("py_alice")
        target = await server.register("py_cible")
        guild = await server.guild(owner, "Balayage Python")
        await server.join(owner, guild["id"], alice)
        await server.join(owner, guild["id"], target)
        app = await server.application(owner, guild["id"], "Balayage Python", SWEEP_PERMISSIONS, INTENTS)
        await server.ok("PATCH", f"/guilds/{guild['id']}/roles/{app['role_id']}", owner.auth, {"position": 10})
        limited: list[RateLimitEvent] = []
        bot = RcordBot(str(app["token"]), server.base, intents=INTENTS, logger=quiet_logger("sweep"), on_rate_limit=limited.append)
        api = Recorder(bot.api)
        task = await running(bot)
        try:
            gid, text = str(guild["id"]), str(guild["text"])
            cached_guild = bot.cache.get_guild(gid)
            self.assertEqual(None if cached_guild is None else cached_guild["name"], "Balayage Python")
            self.assertTrue(bot.cache.tracks_members)
            self.assertEqual((await api.me())["id"], app["bot_id"])
            self.assertEqual((await api.gateway_bot())["shards"], 1)
            with self.assertRaises(ForbiddenError):
                await api.official_ai()
            self.assertTrue(any(entry["id"] == gid for entry in await api.guilds()))
            self.assertEqual((await api.guild(gid))["owner_id"], owner.id)
            self.assertTrue(any(member["id"] == alice.id for member in await api.members(gid)))
            with self.assertRaises(ForbiddenError):
                await api.member_activities(gid, alice.id)
            counts = await api.guild_counts(gid)
            self.assertGreaterEqual(counts["member_count"], 2)
            self.assertLessEqual(counts["online_count"], counts["member_count"])
            self.assertEqual((await api.member(gid, alice.id))["role_ids"], [])
            self.assertTrue(any(entry["user_id"] == app["bot_id"] for entry in await api.member_roles(gid)))
            self.assertTrue(any(role["id"] == app["role_id"] for role in await api.roles(gid)))
            self.assertGreaterEqual(len(await api.channels(gid)), 2)
            self.assertEqual((await api.channel(text))["id"], text)
            self.assertTrue((await api.channel_permissions(text))["permissions"] & Permissions.MANAGE_CHANNELS)
            self.assertIsInstance(await api.overwrites(text), list)
            created = asyncio.ensure_future(bot.wait_for("CHANNEL_CREATE", lambda channel: channel["name"] == "balayage"))
            category = await api.create_channel(gid, "balayage", "category")
            await created
            cached = bot.cache.get_channel(category["id"])
            self.assertEqual(None if cached is None else cached["kind"], "category")
            room = await api.create_channel(gid, "salle", "text", parent_id=category["id"])
            self.assertEqual((await api.edit_channel(room["id"], topic="Banc Python", slowmode_secs=0)).get("topic"), "Banc Python")
            await api.set_overwrite(room["id"], alice.id, "member", allow=Permissions.VIEW_CHANNEL)
            self.assertTrue(any(entry["channel_id"] == room["id"] for entry in await api.guild_overwrites(gid)))
            await api.delete_overwrite(room["id"], alice.id)
            written = await api.set_permissions(room["id"], alice.id, 1, deny=Permissions.ADD_REACTIONS, reason="balayage")
            self.assertEqual((written["id"], written["type"], written["deny"]), (alice.id, 1, Permissions.ADD_REACTIONS))
            await api.delete_permissions(room["id"], alice.id, reason="balayage")
            dm = await api.open_dm(alice.id)
            self.assertEqual((await api.send_dm_message(dm["id"], "balayage"))["content"], "balayage")
            await api.set_overwrite(room["id"], alice.id, "member", allow=Permissions.VIEW_CHANNEL)
            self.assertIsInstance(await api.sync_permissions(room["id"]), list)
            posted = await api.send_message(
                room["id"],
                {
                    "content": "Balayage des routes",
                    "embeds": [EmbedBuilder("Balayage", color=0x123456).to_dict()],
                    "components": [ActionRowBuilder(ButtonBuilder.primary("sweep:a", "A")).to_dict()],
                },
            )
            self.assertEqual(posted["app"]["embeds"][0]["title"], "Balayage")
            self.assertEqual((await api.message(room["id"], posted["id"]))["content"], "Balayage des routes")
            self.assertEqual((await api.edit_message(room["id"], posted["id"], {"content": "Balayage modifié", "components": []}))["content"], "Balayage modifié")
            await api.typing(room["id"])
            self.assertTrue(any(reaction["emoji"] == "👍" for reaction in await api.react(room["id"], posted["id"], "👍")))
            self.assertEqual((await api.reaction_users(room["id"], posted["id"], "👍"))["users"][0]["id"], app["bot_id"])
            supers = await api.reaction_users(room["id"], posted["id"], "👍", burst=True)
            self.assertEqual((supers.get("burst"), supers["count"]), (True, 0))
            listed = next(message for message in await api.messages(room["id"]) if message["id"] == posted["id"])
            self.assertEqual(listed.get("reactions", [])[0].get("count_details"), {"normal": 1, "burst": 0})
            self.assertEqual(len(await api.reactions(room["id"], posted["id"])), 1)
            await api.unreact(room["id"], posted["id"], "👍")
            await api.react(room["id"], posted["id"], "🎉")
            self.assertEqual(await api.clear_reactions(room["id"], posted["id"]), [])
            await api.pin(room["id"], posted["id"])
            self.assertTrue(any(message["id"] == posted["id"] for message in await api.pins(room["id"])))
            await api.unpin(room["id"], posted["id"])
            thread = await api.create_thread(room["id"], posted["id"], "Fil Python")
            self.assertTrue(any(entry["id"] == thread["id"] for entry in await api.threads(room["id"])))
            self.assertEqual((await api.thread(thread["id"]))["name"], "Fil Python")
            self.assertEqual((await api.edit_thread(thread["id"], name="Fil renommé"))["name"], "Fil renommé")
            await api.send_thread_message(thread["id"], {"content": "Dans le fil"})
            self.assertTrue(any(message["content"] == "Dans le fil" for message in await api.thread_messages(thread["id"])))
            first = await api.send_message(room["id"], {"content": "premier"})
            second = await api.send_message(room["id"], {"content": "second"})
            third = await api.send_message(room["id"], {"content": "troisième"})
            self.assertTrue(any(message["id"] == third["id"] for message in await api.messages(room["id"], limit=5)))
            await api.delete_message(room["id"], third["id"])
            self.assertEqual(sorted((await api.bulk_delete(room["id"], [first["id"], second["id"]]))["ids"]), sorted([first["id"], second["id"]]))
            role_created = asyncio.ensure_future(bot.wait_for("GUILD_ROLE_CREATE", lambda role: role["name"] == "Balayeur"))
            role = await api.create_role(gid, name="Balayeur", permissions=0, color=0x00FF00)
            await role_created
            cached_role = bot.cache.get_role(role["id"])
            self.assertEqual(None if cached_role is None else cached_role["name"], "Balayeur")
            await api.edit_role(gid, role["id"], name="Balayeuse", position=2)
            await bot.cache.member(gid, alice.id)
            hits = bot.cache.stats.hits
            await bot.cache.member(gid, alice.id)
            self.assertEqual(bot.cache.stats.hits, hits + 1)
            updated = asyncio.ensure_future(bot.wait_for("GUILD_MEMBER_UPDATE", lambda update: update["user_id"] == alice.id and role["id"] in update["role_ids"]))
            await api.add_role(gid, alice.id, role["id"])
            await updated
            member = bot.cache.get_member(gid, alice.id)
            self.assertIn(role["id"], [] if member is None else member["role_ids"])
            await api.remove_role(gid, alice.id, role["id"])
            await api.delete_role(gid, role["id"])
            self.assertEqual((await api.set_nickname(gid, alice.id, "Alice balayeuse")).get("nick"), "Alice balayeuse")
            self.assertGreater((await api.timeout(gid, target.id, 60, "balayage")).get("communication_disabled_until", 0), 0)
            self.assertTrue(any(entry["user_id"] == target.id for entry in await api.timeouts(gid)))
            self.assertNotIn("communication_disabled_until", await api.edit_member(gid, target.id, clear_timeout=True))
            await server.ok("POST", "/voice/join", alice.auth, {"guild_id": gid, "channel_id": guild["voice"]})
            self.assertTrue((await api.moderate_voice(gid, alice.id, server_mute=True)).get("server_mute"))
            await server.ok("POST", "/voice/leave", alice.auth, {})
            self.assertGreater(len((await api.audit_logs(gid, limit=10))["entries"]), 0)
            hook = await api.create_webhook(gid, room["id"], "Crochet")
            self.assertTrue(any(entry["id"] == hook["id"] for entry in await api.webhooks(gid)))
            self.assertEqual((await api.execute_webhook(hook["id"], hook.get("token", ""), {"content": "Par le crochet"}))["content"], "Par le crochet")
            await api.delete_webhook(hook["id"])
            invite = await api.create_invite(gid, max_uses=5, ttl_secs=3600)
            self.assertTrue(any(entry["code"] == invite["code"] for entry in await api.invites(gid)))
            await api.kick(gid, target.id, "balayage")
            await server.ok("POST", f"/invites/{invite['code']}", target.auth, {})
            await api.revoke_invite(gid, invite["code"])
            self.assertEqual((await api.ban(gid, target.id, reason="balayage", delete_message_seconds=0))["user"]["id"], target.id)
            self.assertTrue(any(ban["user"]["id"] == target.id for ban in await api.bans(gid)))
            await api.unban(gid, target.id)
            self.assertEqual((await api.set_commands(str(app["id"]), [{"name": "balayage", "description": "Balayage"}], gid))[0]["name"], "balayage")
            self.assertEqual((await api.commands(str(app["id"]), gid))[0]["name"], "balayage")
            deleted = asyncio.ensure_future(bot.wait_for("CHANNEL_DELETE", lambda channel: channel["id"] == room["id"]))
            await api.delete_channel(room["id"])
            await deleted
            self.assertIsNone(bot.cache.get_channel(room["id"]))
            await api.delete_channel(category["id"])
            await api.leave_guild(gid)
            await until("cache forgets the guild", lambda: asyncio.sleep(0, bot.cache.get_guild(gid) is None))
            self.assertEqual(sorted(route.helper for route in BOT_ROUTES if route.helper not in api.called), [])
            self.assertEqual(limited, [])
        finally:
            await stopped(bot, task)
            for account in (owner, alice, target):
                await account.watcher.close()

    async def test_cogs_builders_modal_and_autocomplete_end_to_end(self) -> None:
        server = self.server
        owner = await server.register("py_shop_owner")
        alice = await server.register("py_shop_alice")
        bob = await server.register("py_shop_bob")
        guild = await server.guild(owner, "Boutique Python")
        app = await server.application(owner, guild["id"], "Boutique", Permissions.VIEW_CHANNEL | Permissions.SEND_MESSAGES, INTENTS)
        bot = RcordBot(str(app["token"]), server.base, intents=INTENTS, logger=quiet_logger("shop"), sync_commands=True)
        shop = Boutique()
        await bot.add_cog(shop)
        task = await running(bot)
        try:
            self.assertEqual(bot.cogs, ["boutique"])
            with self.assertRaisesRegex(Exception, "already"):
                await bot.add_cog(Boutique())
            self.assertEqual(bot.cogs, ["boutique"])
            self.assertTrue(await bot.set_presence({"status": "dnd", "activities": [{"kind": "playing", "name": "rcord"}], "activities_in_guilds": True}))
            presence = await owner.watcher.seek("PRESENCE_UPDATE", lambda update: update["user_id"] == app["bot_id"] and update.get("status") == "dnd")
            self.assertEqual(presence.get("activities", [{}])[0].get("name"), "rcord")
            known = await server.commands(owner, str(guild["id"]), str(app["id"]))
            self.assertEqual(sorted(known), ["boutique", "suivi"])
            followed = await server.interact(owner, {"type": "command", "channel_id": guild["text"], "command_id": known["suivi"]})
            placeholder = await owner.watcher.next(
                "MESSAGE_CREATE", lambda message: message.get("app", {}).get("interaction", {}).get("id") == followed["id"] and message.get("app", {}).get("interaction", {}).get("deferred") is True
            )
            self.assertEqual((await owner.watcher.next("MESSAGE_UPDATE", lambda message: message["id"] == placeholder["id"]))["content"], "Étape 1")
            extra = await owner.watcher.next("MESSAGE_CREATE", lambda message: message.get("app", {}).get("interaction", {}).get("id") == followed["id"] and message["content"] == "Suivi")
            self.assertEqual((await owner.watcher.next("MESSAGE_UPDATE", lambda message: message["id"] == extra["id"]))["content"], "Suivi modifié")
            await owner.watcher.next("MESSAGE_DELETE", lambda message: message["id"] == extra["id"])
            await owner.watcher.next("MESSAGE_DELETE", lambda message: message["id"] == placeholder["id"])
            self.assertEqual(shop.follow_ups, [extra["id"]])
            suggestions = await asyncio.to_thread(
                server.call,
                "POST",
                "/interactions",
                owner.auth,
                {
                    "type": "autocomplete",
                    "channel_id": guild["text"],
                    "command_id": known["boutique"],
                    "options": [{"name": "ouvrir", "options": [{"name": "article", "value": "cas"}]}],
                    "focused": "article",
                },
            )
            self.assertEqual(suggestions, (200, {"choices": [{"name": "Casquette", "value": "casquette"}]}))
            opened = await server.interact(
                owner,
                {"type": "command", "channel_id": guild["text"], "command_id": known["boutique"], "options": [{"name": "ouvrir", "options": [{"name": "article", "value": "casquette"}]}]},
            )
            reply = await owner.watcher.next("MESSAGE_CREATE", lambda message: message.get("app", {}).get("interaction", {}).get("id") == opened["id"])
            embed = reply["app"]["embeds"][0]
            self.assertEqual((embed["title"], embed["description"], embed["color"]), ("Boutique", "Article : casquette", 0x57F287))
            self.assertEqual(embed["fields"], [{"name": "Prix", "value": "10 pièces", "inline": True}])
            self.assertEqual(reply["app"]["components"][0]["components"][0]["custom_id"], "boutique:acheter:casquette")
            self.assertEqual(reply["app"]["components"][1]["components"][0]["type"], "select")
            clicked = await server.interact(owner, {"type": "component", "channel_id": guild["text"], "message_id": reply["id"], "custom_id": "boutique:acheter:casquette"})
            form = await owner.watcher.next("INTERACTION_MODAL_CREATE", lambda data: data["interaction_id"] == clicked["id"])
            self.assertEqual((form["custom_id"], form["title"], form["components"][0]["style"]), ("boutique:commande", "Commande", "paragraph"))
            submitted = await server.interact(owner, {"type": "modal_submit", "modal_id": form["id"], "values": [{"custom_id": "adresse", "value": "1 rue du Port"}]})
            done = await owner.watcher.next("MESSAGE_UPDATE", lambda message: message.get("app", {}).get("interaction", {}).get("id") == submitted["id"])
            self.assertEqual(done["content"], "Commande envoyée à 1 rue du Port")
            await server.interact(owner, {"type": "component", "channel_id": guild["text"], "message_id": reply["id"], "custom_id": "boutique:taille", "values": ["m"]})
            sized = await owner.watcher.next("MESSAGE_UPDATE", lambda message: message["id"] == reply["id"])
            self.assertEqual(sized["content"], "Taille choisie : m")
            await server.join(owner, str(guild["id"]), alice)
            await until("cog listener", lambda: asyncio.sleep(0, alice.id in shop.arrivals))
            await until("member cached", lambda: asyncio.sleep(0, bot.cache.get_member(str(guild["id"]), alice.id) is not None))
            self.assertTrue(await bot.remove_cog("boutique"))
            self.assertEqual(len(bot.commands), 0)
            await server.join(owner, str(guild["id"]), bob)
            await owner.watcher.seek("GUILD_MEMBER_ADD", lambda member: member["user"]["id"] == bob.id)
            await asyncio.sleep(0.5)
            self.assertEqual(shop.arrivals, [alice.id])
        finally:
            await stopped(bot, task)
            for account in (owner, alice, bob):
                await account.watcher.close()

    async def test_the_relay_carries_the_melody_byte_for_byte(self) -> None:
        server = self.server
        owner = await server.register("py_radio_owner")
        guild = await server.guild(owner, "Radio Python")
        app = await server.application(owner, guild["id"], "Radio", Permissions.VIEW_CHANNEL | Permissions.SEND_MESSAGES | Permissions.CONNECT | Permissions.SPEAK, INTENTS)
        bot = RcordBot(str(app["token"]), server.base, intents=INTENTS, logger=quiet_logger("radio"))
        task = await running(bot)
        await server.ok("POST", "/voice/join", owner.auth, {"guild_id": guild["id"], "channel_id": guild["voice"]})
        relay, heard, reader = await server.relay(owner)
        try:
            connection = await bot.join_voice(str(guild["id"]), str(guild["voice"]))
            self.assertEqual(connection.mode, "p2p")
            result = await connection.play(ogg_opus_packets(MELODY_FILE))
            self.assertEqual((result.frames, result.sent, result.dropped, result.aborted), (len(MELODY), len(MELODY), 0, False))
            await until("melody heard", lambda: asyncio.sleep(0, len(heard) >= 95))
            self.assertTrue(follows_melody(heard))
            sender = struct.unpack(">Q", heard[0][2:10])[0]
            self.assertEqual(str(sender), app["bot_id"])
            self.assertTrue(await bot.leave_voice(str(guild["id"])))
            self.assertIsNone(bot.voice_connection(str(guild["id"])))
            await owner.watcher.seek("VOICE_STATE_UPDATE", lambda state: state["user_id"] == app["bot_id"] and state.get("channel_id") is None)
        finally:
            reader.cancel()
            await relay.close()
            await server.ok("POST", "/voice/leave", owner.auth, {})
            await stopped(bot, task)
            await owner.watcher.close()

    @unittest.skipUnless(NODE is not None, "node reads the snippets of devDocs.ts")
    async def test_the_documented_python_snippets_run_as_written(self) -> None:
        server = self.server
        script = "const docs = await import(process.argv[1]); const out = {}; for (const topic of docs.SNIPPET_TOPICS) { out[topic.id] = docs.snippet(topic.id, 'python', process.argv[2]); } console.log(JSON.stringify(out));"
        completed = subprocess.run([str(NODE), "--input-type=module", "-e", script, DEV_DOCS.as_uri(), server.base], capture_output=True, timeout=60)
        self.assertEqual(completed.returncode, 0, completed.stderr)
        snippets = cast("dict[str, str]", json.loads(completed.stdout))
        self.assertEqual(sorted(snippets), ["builders", "cogs", "modal", "voice"])
        owner = await server.register("py_docs_owner")
        guild = await server.guild(owner, "Documentation Python")
        try:
            for topic, source in snippets.items():
                app = await server.application(owner, guild["id"], f"Doc {topic}", Permissions.VIEW_CHANNEL | Permissions.SEND_MESSAGES | Permissions.CONNECT | Permissions.SPEAK)
                folder = server.data / f"snippet-{topic}"
                folder.mkdir()
                shutil.copyfile(MELODY_FILE, folder / "musique.opus")
                (folder / "bot.py").write_text(source, encoding="utf-8")
                env = {"RCORD_BOT_TOKEN": str(app["token"]), "RCORD_URL": server.base, "PYTHONPATH": str(SDK), "PYTHONUTF8": "1", "PYTHONUNBUFFERED": "1", "PYTHONDONTWRITEBYTECODE": "1"}
                process = server.spawn(f"snippet-{topic}", [sys.executable, "-B", str(folder / "bot.py")], env, folder)
                try:
                    await until(f"{topic} snippet online", lambda: asyncio.sleep(0, any(f"[snippet-{topic}] prêt" in line for line in server.output)), 30)
                    await asyncio.sleep(3.5)
                    await self.exercise_snippet(owner, guild, str(app["id"]), topic)
                finally:
                    process.kill()
                    process.wait(timeout=10)
        finally:
            await owner.watcher.close()

    async def exercise_snippet(self, owner: Account, guild: Json, application_id: str, topic: str) -> None:
        server = self.server
        known = await server.commands(owner, str(guild["id"]), application_id)

        async def ask(name: str, options: list[Json] | None = None) -> Json:
            return await server.interact(owner, {"type": "command", "channel_id": guild["text"], "command_id": known[name], "options": options or []})

        async def answer(accepted: Json, ephemeral: bool = False) -> Json:
            return await owner.watcher.next(
                "MESSAGE_CREATE",
                lambda message: message.get("app", {}).get("interaction", {}).get("id") == accepted["id"] and bool(message.get("app", {}).get("ephemeral")) == ephemeral,
            )

        async def click(message: Json, custom_id: str, values: list[str] | None = None) -> Json:
            return await server.interact(owner, {"type": "component", "channel_id": guild["text"], "message_id": message["id"], "custom_id": custom_id, "values": values or []})

        if topic == "builders":
            posted = await answer(await ask("annonce", [{"name": "titre", "value": "Soirée jeux"}, {"name": "couleur", "value": "vert"}]))
            self.assertEqual((posted["app"]["embeds"][0]["title"], posted["app"]["embeds"][0]["color"]), ("Soirée jeux", 0x57F287))
            self.assertEqual((await answer(await click(posted, "annonce:oui"), True))["content"], "Inscription notée !")
            self.assertEqual((await answer(await click(posted, "annonce:creneau", ["soir"]), True))["content"], "Créneau choisi : soir")
        elif topic == "modal":
            opened = await ask("candidature")
            form = await owner.watcher.next("INTERACTION_MODAL_CREATE", lambda data: data["interaction_id"] == opened["id"])
            submitted = await server.interact(owner, {"type": "modal_submit", "modal_id": form["id"], "values": [{"custom_id": "pseudo", "value": "Alice"}, {"custom_id": "motivation", "value": "Passionnée de modération"}]})
            completed = await owner.watcher.next("MESSAGE_UPDATE", lambda message: message.get("app", {}).get("interaction", {}).get("id") == submitted["id"])
            self.assertEqual((completed["content"], completed["app"]["embeds"][0]["title"]), ("Merci, votre candidature est enregistrée.", "Candidature de Alice"))
        elif topic == "cogs":
            shown = await answer(await ask("compteur"))
            self.assertEqual(shown["content"], "Compteur : 0")
            await click(shown, "compteur:plus")
            self.assertEqual((await owner.watcher.next("MESSAGE_UPDATE", lambda message: message["id"] == shown["id"]))["content"], "Compteur : 1")
        else:
            await server.ok("POST", "/voice/join", owner.auth, {"guild_id": guild["id"], "channel_id": guild["voice"]})
            relay, heard, reader = await server.relay(owner)
            try:
                playing = await ask("musique", [{"name": "salon", "value": guild["voice"]}])
                done = await owner.watcher.next("MESSAGE_CREATE", lambda message: message.get("app", {}).get("interaction", {}).get("id") == playing["id"] and str(message.get("content", "")).endswith("trames envoyées."), 30)
                self.assertEqual(done["content"], f"{len(MELODY)} trames envoyées.")
                self.assertGreaterEqual(len(heard), 95)
                self.assertTrue(follows_melody(heard))
            finally:
                reader.cancel()
                await relay.close()
                await server.ok("POST", "/voice/leave", owner.auth, {})


@unittest.skipUnless(LIVE, REASON)
class LiveSfuTest(unittest.IsolatedAsyncioTestCase):
    server: ClassVar[Server]

    @classmethod
    def setUpClass(cls) -> None:
        cls.server = Server("sfu", True)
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
        self.assertEqual(status["op"], "STATUS")
        participants = cast("list[Json]", status["participants"])
        return next((entry for entry in participants if entry["user_id"] == bot_id and entry.get("injected") and entry["channel_id"] == channel_id), None)

    def flowing(self, bot_id: str, channel_id: str) -> Json | None:
        entry = self.injected(bot_id, channel_id)
        return entry if entry is not None and int(entry.get("frames_in", 0)) > 0 else None

    async def test_a_python_bot_streams_through_rcord_voice_and_recovers(self) -> None:
        server = self.server
        owner = await server.register("py_sfu_owner")
        guild = await server.guild(owner, "Scène Python")
        second = await server.ok("POST", f"/guilds/{guild['id']}/channels", owner.auth, {"name": "Scène 2", "kind": "voice"})
        intents = Intents.GUILDS | Intents.GUILD_VOICE_STATES
        app = await server.application(owner, guild["id"], "Radio SFU", Permissions.VIEW_CHANNEL | Permissions.SEND_MESSAGES | Permissions.CONNECT | Permissions.SPEAK, intents)
        sockets: list[WebSocket] = []

        async def connect(url: str) -> WebSocket:
            opened = await WebSocket.connect(url)
            sockets.append(opened)
            return opened

        bot = RcordBot(str(app["token"]), server.base, intents=intents, connect=connect, logger=quiet_logger("sfu"))
        task = await running(bot)
        bot_id, first, other = str(app["bot_id"]), str(guild["voice"]), str(second["id"])
        events: list[str] = []
        try:
            connection: VoiceConnection = await bot.join_voice(str(guild["id"]), first)
            self.assertEqual(connection.mode, "sfu")
            connection.on("move", lambda move: events.append(f"move:{move[1]}"))
            connection.on("disconnect", lambda info: events.append(f"disconnect:{info.reason}"))
            playing = asyncio.ensure_future(connection.play(ogg_opus_packets(MELODY_FILE)))
            feed = await until("injected feed with frames", lambda: asyncio.to_thread(self.flowing, bot_id, first), 10)
            self.assertTrue(feed["injected"])
            self.assertEqual((await playing).sent, len(MELODY))
            self.assertTrue(await connection.set_mute(True))
            await owner.watcher.seek("VOICE_STATE_UPDATE", lambda state: state["user_id"] == bot_id and state.get("self_mute") is True)
            self.assertTrue(await connection.set_mute(False))
            await owner.watcher.seek("VOICE_STATE_UPDATE", lambda state: state["user_id"] == bot_id and state.get("self_mute") is False and state.get("channel_id") == first)
            await server.ok("PATCH", f"/guilds/{guild['id']}/voice-states/{bot_id}", owner.auth, {"channel_id": other})
            await until("bot follows the move", lambda: asyncio.sleep(0, connection.channel_id == other and connection.ready), 10)
            keeping = asyncio.ensure_future(connection.play(silence(500)))
            await until("feed in the second channel", lambda: asyncio.to_thread(self.injected, bot_id, other), 10)
            connection.stop()
            self.assertTrue((await keeping).aborted)
            before = len(sockets)
            await sockets[-1].close(4000, "test drop")
            await until("gateway resumed", lambda: asyncio.sleep(0, len(sockets) > before and bot.connected), 15)
            await until("voice rejoined", lambda: asyncio.sleep(0, connection.ready), 15)
            again = asyncio.ensure_future(connection.play(silence(500)))
            await until("feed back after the drop", lambda: asyncio.to_thread(self.injected, bot_id, other), 10)
            connection.stop()
            resumed = await again
            self.assertGreater(resumed.sent, 0)
            await connection.move(first)
            self.assertEqual(connection.channel_id, first)
            back = asyncio.ensure_future(connection.play(silence(500)))
            await until("feed back in the first channel", lambda: asyncio.to_thread(self.injected, bot_id, first), 10)
            connection.stop()
            await back
            await server.ok("PATCH", f"/guilds/{guild['id']}/voice-states/{bot_id}", owner.auth, {"disconnect": True})
            await until("removal noticed", lambda: asyncio.sleep(0, connection.status == "disconnected"), 10)
            self.assertIn(f"move:{other}", events)
            self.assertEqual(events[-1], "disconnect:removed")
            await until("feed closed", lambda: asyncio.to_thread(lambda: self.injected(bot_id, first) is None), 10)
            self.assertIsNone(bot.voice_connection(str(guild["id"])))
        except BaseException:
            print("".join(server.output), file=sys.stderr)
            raise
        finally:
            await stopped(bot, task)
            await owner.watcher.close()


if __name__ == "__main__":
    unittest.main()
