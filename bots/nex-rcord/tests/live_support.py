from __future__ import annotations

import asyncio
import json
import os
import re
import secrets
import shutil
import signal
import socket
import subprocess
import sys
import threading
import time
import urllib.error
import urllib.request
from collections.abc import Awaitable, Callable
from pathlib import Path
from typing import Any, cast

from rcord_bot import WebSocket

ROOT = Path(__file__).resolve().parents[1]
REPO = ROOT.parents[1]
SDK = REPO / "sdk" / "python"
SUFFIX = ".exe" if os.name == "nt" else ""
SERVER = Path(os.environ.get("RCORD_SERVER_BIN", str(REPO / "target" / "debug" / f"rcord-server{SUFFIX}")))
LIVE = SERVER.exists()
REASON = f"build {SERVER.name} first (cargo build -p rcord-server)"
VOICE = Path(os.environ.get("RCORD_VOICE_BIN", str(REPO / "target" / "debug" / f"rcord-voice{SUFFIX}")))
VOICE_LIVE = LIVE and VOICE.exists()
VOICE_REASON = f"build {SERVER.name} and {VOICE.name} first (cargo build -p rcord-server -p rcord-voice)"
HEARTBEAT_MS = 1_000
ANSI = re.compile(r"\x1b\[[0-9;]*m")

Json = dict[str, Any]


def free_port() -> int:
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as probe:
        probe.bind(("127.0.0.1", 0))
        port: int = probe.getsockname()[1]
        return port


async def until(label: str, probe: Callable[[], Awaitable[object]], timeout: float = 30.0) -> Any:
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        try:
            found = await probe()
        except Exception:
            found = None
        if found:
            return found
        await asyncio.sleep(0.2)
    raise AssertionError(f"timed out waiting for {label}")


class Watcher:
    def __init__(self, socket_: WebSocket) -> None:
        self.socket = socket_
        self.frames: list[Json] = []
        self._sequence: int | None = None
        self._tasks: list[asyncio.Task[None]] = []

    @classmethod
    async def open(cls, base: str, token: str) -> Watcher:
        connection = await WebSocket.connect(base.replace("http", "ws", 1) + "/gateway")
        watcher = cls(connection)
        watcher._tasks.append(asyncio.get_running_loop().create_task(watcher._read()))
        await connection.send_text(json.dumps({"op": 2, "d": {"token": token}}))
        await watcher.seek("READY", lambda data: True)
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

    def matching(self, event: str, check: Callable[[Json], bool]) -> list[Json]:
        found: list[Json] = []
        for frame in list(self.frames):
            if frame.get("op") == 0 and frame.get("t") == event:
                data = cast("Json", frame.get("d"))
                if check(data):
                    found.append(data)
        return found

    async def seek(self, event: str, check: Callable[[Json], bool], timeout: float = 30.0) -> Json:
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline:
            found = self.matching(event, check)
            if found:
                return found[-1]
            await asyncio.sleep(0.05)
        raise AssertionError(f"timed out seeking {event}")

    def answered(self, interaction_id: str) -> Json | None:
        check = answer_to(interaction_id)
        created = self.matching("MESSAGE_CREATE", check)
        ids = {str(message.get("id")) for message in created}
        edited = self.matching("MESSAGE_UPDATE", lambda message: str(message.get("id")) in ids or check(message))
        for message in reversed(created + edited):
            if message.get("content") or section(message, "app").get("embeds"):
                return message
        return None

    async def answer(self, interaction_id: str, timeout: float = 30.0) -> Json:
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline:
            found = self.answered(interaction_id)
            if found is not None:
                return found
            await asyncio.sleep(0.05)
        raise AssertionError(f"timed out waiting for the answer to interaction {interaction_id}")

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


def section(value: object, key: str) -> Json:
    if not isinstance(value, dict):
        return {}
    found: object = cast("Json", value).get(key)
    return cast("Json", found) if isinstance(found, dict) else {}


def answer_to(interaction_id: str) -> Callable[[Json], bool]:
    def check(message: Json) -> bool:
        return section(section(message, "app"), "interaction").get("id") == interaction_id

    return check


def embeds_of(message: Json) -> list[Json]:
    return cast("list[Json]", section(message, "app").get("embeds") or [])


def custom_ids(message: Json) -> list[str]:
    app = section(message, "app")
    found: list[str] = []
    for row in cast("list[Json]", app.get("components") or []):
        for component in cast("list[Json]", row.get("components") or []):
            if isinstance(component.get("custom_id"), str):
                found.append(component["custom_id"])
    return found


def process_alive(pid: int) -> bool:
    if os.name == "nt":
        listed = subprocess.run(["tasklist", "/FI", f"PID eq {pid}", "/NH", "/FO", "CSV"], capture_output=True, text=True, check=False)
        return f'"{pid}"' in listed.stdout
    try:
        os.kill(pid, 0)
    except ProcessLookupError:
        return False
    except PermissionError:
        return True
    return True


def force_kill(pid: int) -> None:
    if os.name == "nt":
        subprocess.run(["taskkill", "/PID", str(pid), "/F"], capture_output=True, check=False)
        return
    try:
        os.kill(pid, signal.SIGKILL)
    except ProcessLookupError:
        return


def reachable(port: int) -> bool:
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as probe:
        probe.settimeout(0.5)
        return probe.connect_ex(("127.0.0.1", port)) == 0


class Server:
    def __init__(self, label: str, sfu: bool = False, official: bool = False, colaunch: bool = False) -> None:
        self.data = REPO / "target" / f"nex-live-{os.getpid()}-{label}"
        self.process: subprocess.Popen[bytes] | None = None
        self.voice_process: subprocess.Popen[bytes] | None = None
        self.voice_env: dict[str, str] = {}
        self.sfu = sfu
        self.official = official or colaunch
        self.colaunch = colaunch
        self.base = ""
        self.output: list[str] = []

    def spawn(self, label: str, env: dict[str, str]) -> subprocess.Popen[bytes]:
        binary = VOICE if label == "voice" else SERVER
        process = subprocess.Popen([str(binary)], cwd=self.data, env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
        prefix = "[voice] " if label == "voice" else ""

        def pump() -> None:
            stream = process.stdout
            if stream is None:
                return
            with stream:
                for line in stream:
                    self.output.append(prefix + line.decode("utf-8", errors="replace"))

        threading.Thread(target=pump, daemon=True).start()
        return process

    def start(self) -> None:
        shutil.rmtree(self.data, ignore_errors=True)
        (self.data / "attachments").mkdir(parents=True)
        port = free_port()
        self.base = f"http://127.0.0.1:{port}"
        secret = secrets.token_hex(32)
        control = ""
        if self.sfu:
            media = free_port()
            control_port = free_port()
            control = f"127.0.0.1:{control_port}"
            self.voice_env = {
                "RCORD_VOICE_BIND": f"127.0.0.1:{media}",
                "RCORD_VOICE_CONTROL_BIND": control,
                "RCORD_VOICE_PUBLIC_ADDR": f"127.0.0.1:{media}",
                "RCORD_VOICE_TOKEN_SECRET": secret,
            }
            self.voice_process = self.spawn("voice", {**os.environ, **self.voice_env, "RUST_LOG": "warn"})
            deadline = time.monotonic() + 20
            while not reachable(control_port):
                if time.monotonic() > deadline:
                    raise AssertionError("rcord-voice did not open its control port")
                time.sleep(0.1)
        env = {
            **{key: value for key, value in os.environ.items() if not key.startswith("NEX_")},
            "DATABASE_URL": f"sqlite://{self.data.as_posix()}/rcord.db?mode=rwc",
            "RCORD_DATA_DIR": str(self.data),
            "RCORD_ATTACHMENT_DIR": str(self.data / "attachments"),
            "RCORD_HTTP_BIND": f"127.0.0.1:{port}",
            "RCORD_PUBLIC_HOST": "127.0.0.1",
            "RCORD_VOICE_TOKEN_SECRET": secret,
            "RCORD_GATEWAY_HEARTBEAT_MS": str(HEARTBEAT_MS),
            "RCORD_OFFICIAL_BOT_PROVISION": "1" if self.official else "0",
            "RCORD_OFFICIAL_BOT_AUTOSTART": "1" if self.colaunch else "0",
            "RUST_LOG": "warn",
        }
        if self.colaunch:
            nex_folder = self.data / "nex"
            env.update(
                {
                    "RUST_LOG": "warn,rcord_server::supervisor=info,rcord_server::official_bot=info",
                    "RCORD_NEX_DIR": str(ROOT),
                    "NEX_PYTHON": sys.executable,
                    "NEX_DATA_DIR": str(nex_folder / "data"),
                    "NEX_LOG_DIR": str(nex_folder / "logs"),
                    "NEX_ALLOW_INSECURE": "1",
                    "NEX_LOG_LEVEL": "INFO",
                    "PYTHONUTF8": "1",
                }
            )
        if control:
            env["RCORD_VOICE_CONTROL_ADDR"] = control
        self.process = self.spawn("server", env)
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

    def official_token(self) -> str | None:
        try:
            token = (self.data / "official-bot" / "token").read_text(encoding="utf-8").strip()
        except OSError:
            return None
        return token or None

    @property
    def text(self) -> str:
        return "".join(self.output)

    def supervised_pids(self) -> list[int]:
        found: list[int] = []
        for line in list(self.output):
            plain = ANSI.sub("", line)
            if "official bot started" not in plain:
                continue
            for word in plain.replace(",", " ").split():
                if word.startswith("pid="):
                    digits = word.removeprefix("pid=").strip('"')
                    if digits.isdigit() and int(digits) > 0:
                        found.append(int(digits))
        return found

    def terminate(self) -> int | None:
        process = self.process
        if process is None or process.poll() is not None:
            return None if process is None else process.returncode
        if os.name == "nt":
            process.kill()
        else:
            process.send_signal(signal.SIGTERM)
        try:
            return process.wait(timeout=30)
        except subprocess.TimeoutExpired:
            process.kill()
            return process.wait(timeout=10)

    def stop(self) -> None:
        children = self.supervised_pids()
        if self.colaunch:
            self.terminate()
        for process in (self.process, self.voice_process):
            if process is None:
                continue
            if process.poll() is None:
                process.kill()
            try:
                process.wait(timeout=10)
            except subprocess.TimeoutExpired:
                pass
        for pid in children:
            deadline = time.monotonic() + 20
            while process_alive(pid) and time.monotonic() < deadline:
                time.sleep(0.25)
            if process_alive(pid):
                force_kill(pid)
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

    def sfu_status(self) -> Json:
        completed = subprocess.run([str(VOICE), "status"], cwd=self.data, env={**os.environ, **self.voice_env, "RUST_LOG": "off"}, capture_output=True, timeout=20)
        if completed.returncode != 0:
            raise AssertionError(f"rcord-voice status failed: {completed.stdout!r} {completed.stderr!r}")
        return cast("Json", json.loads(completed.stdout))

    def download(self, url: str, auth: str) -> bytes:
        target = url if url.startswith("http") else self.base + url
        request = urllib.request.Request(target, headers={"Authorization": auth})
        with urllib.request.urlopen(request, timeout=15) as response:
            payload: bytes = response.read()
            return payload

    async def ok(self, method: str, path: str, auth: str | None = None, body: object = None) -> Any:
        status, parsed = await asyncio.to_thread(self.call, method, path, auth, body)
        if not 200 <= status < 300:
            raise AssertionError(f"{method} {path} -> {status} {parsed}")
        return parsed

    async def register(self, name: str) -> Account:
        registered = await self.ok("POST", "/auth/register", None, {"username": name, "password": "nex live correct horse battery"})
        token = str(registered["token"])
        me = await self.ok("GET", "/users/me", f"Bearer {token}")
        return Account(name, str(me["id"]), token, await Watcher.open(self.base, token))

    async def open_private_messages(self, *accounts: Account) -> None:
        for account in accounts:
            await self.ok("PATCH", "/users/@me/settings", account.auth, {"ui": {"dm_privacy": "guild_members"}})

    async def guild(self, owner: Account, name: str) -> Json:
        created = await self.ok("POST", "/guilds", owner.auth, {"name": name})
        channels = cast("list[Json]", await self.ok("GET", f"/guilds/{created['id']}/channels", owner.auth))
        text = next(channel["id"] for channel in channels if channel["kind"] == "text")
        return {"id": str(created["id"]), "text": str(text)}

    async def join(self, owner: Account, guild_id: str, member: Account) -> None:
        invite = await self.ok("POST", f"/guilds/{guild_id}/invites", owner.auth, {})
        await self.ok("POST", f"/invites/{invite['code']}", member.auth, {})

    async def application(self, owner: Account, guild_id: str, name: str, permissions: int, intents: int) -> Json:
        created = await self.ok("POST", "/applications", owner.auth, {"name": name, "description": "Robot de modération de test"})
        application_id = str(created["application"]["id"])
        await self.ok("PUT", f"/applications/{application_id}/intents", owner.auth, {"intents": intents})
        installed = await self.ok("POST", f"/applications/{application_id}/install", owner.auth, {"guild_id": guild_id, "permissions": permissions})
        return {"id": application_id, "token": str(created["token"]), "bot_id": str(created["application"]["bot"]["id"]), "role_id": str(installed["role_id"])}

    async def interact(self, account: Account, body: Json) -> Json:
        for _ in range(20):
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
        return {str(entry["name"]): str(entry["id"]) for entry in listed if str(entry["application_id"]) == application_id}


class NexProcess:
    def __init__(self, server: Server, token: str, folder: Path, label: str) -> None:
        self.server = server
        self.token = token
        self.folder = folder
        self.label = label
        self.process: subprocess.Popen[bytes] | None = None
        self.output: list[str] = []

    def start(self) -> None:
        self.folder.mkdir(parents=True, exist_ok=True)
        env = {key: value for key, value in os.environ.items() if not key.startswith("NEX_")}
        env.update(
            {
                "NEX_TOKEN": self.token,
                "NEX_INSTANCE_URL": self.server.base,
                "NEX_ALLOW_INSECURE": "1",
                "NEX_DATA_DIR": str(self.folder / "data"),
                "NEX_LOG_DIR": str(self.folder / "logs"),
                "PYTHONPATH": os.pathsep.join([str(ROOT), str(SDK)]),
                "PYTHONUNBUFFERED": "1",
                "PYTHONIOENCODING": "utf-8",
                "PYTHONDONTWRITEBYTECODE": "1",
                "NEX_LOG_LEVEL": os.environ.get("NEX_LIVE_LOG_LEVEL", "INFO"),
            }
        )
        process = subprocess.Popen([sys.executable, "-m", "nex_rcord"], cwd=self.folder, env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
        self.process = process

        def pump() -> None:
            stream = process.stdout
            if stream is None:
                return
            with stream:
                for line in stream:
                    self.output.append(line.decode("utf-8", errors="replace"))

        threading.Thread(target=pump, daemon=True).start()

    @property
    def text(self) -> str:
        return "".join(self.output)

    @property
    def alive(self) -> bool:
        return self.process is not None and self.process.poll() is None

    async def wait_for(self, fragment: str, timeout: float = 30.0) -> None:
        await until(f"{self.label} log {fragment!r}", lambda: asyncio.sleep(0, fragment in self.text), timeout)

    async def exited(self, timeout: float = 30.0) -> int:
        process = self.process
        if process is None:
            raise AssertionError("Nex was never started")
        code = await asyncio.to_thread(process.wait, timeout)
        return int(code)

    async def stop(self) -> int | None:
        process = self.process
        if process is None or process.poll() is not None:
            return None if process is None else process.returncode
        if os.name == "nt":
            process.kill()
            await asyncio.to_thread(process.wait, 15)
            return None
        process.send_signal(signal.SIGTERM)
        try:
            code = await asyncio.to_thread(process.wait, 20)
        except subprocess.TimeoutExpired:
            process.kill()
            raise
        return int(code)
