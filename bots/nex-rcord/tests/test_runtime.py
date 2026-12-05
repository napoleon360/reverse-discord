from __future__ import annotations

import asyncio
import logging
import logging.handlers
import os
import shutil
import signal
import subprocess
import sys
import tempfile
import time
import unittest
from pathlib import Path

import nex_rcord
from nex_rcord.app import EXIT_OK, Nex
from nex_rcord.core.config import LOG_BACKUPS, LOG_BYTES, Settings, SettingsError, configure_logging, merged_environment, read_env_file
from nex_rcord.core.instance import EXIT_CONFIG, EXIT_DUPLICATE, DataDirLock, InstanceLocked, ready_sessions

ROOT = Path(nex_rcord.__file__).resolve().parent.parent
SDK = ROOT.parent.parent / "sdk" / "python"


def child_env(**extra: str) -> dict[str, str]:
    env = {key: value for key, value in os.environ.items() if not key.startswith("NEX_")}
    env["PYTHONPATH"] = os.pathsep.join([str(ROOT), str(SDK)])
    env["PYTHONIOENCODING"] = "utf-8"
    env.update(extra)
    return env


class SettingsFromEnvironment(unittest.TestCase):
    def test_required_values(self) -> None:
        with self.assertRaises(SettingsError):
            Settings.from_env({})
        with self.assertRaises(SettingsError):
            Settings.from_env({"NEX_TOKEN": "abc"})

    def test_defaults_are_relative_to_the_working_folder(self) -> None:
        base = Path(tempfile.gettempdir()) / "nex-base"
        settings = Settings.from_env({"NEX_TOKEN": " abc ", "NEX_INSTANCE_URL": "https://chat.example.org/"}, base)
        self.assertEqual(settings.token, "abc")
        self.assertEqual(settings.instance_url, "https://chat.example.org")
        self.assertEqual(settings.data_dir, base / "data")
        self.assertEqual(settings.database, base / "data" / "nex.db")
        self.assertEqual(settings.log_dir, base / "logs")
        self.assertEqual(settings.backup_hours, 24)
        self.assertFalse(settings.allow_insecure)

    def test_translation_urls_must_be_safe(self) -> None:
        base = {"NEX_TOKEN": "abc", "NEX_INSTANCE_URL": "https://chat.example.org"}
        for url in ("http://traduction.example.org", "https://user:pass@traduction.example.org", "ftp://example.org", "localhost"):
            with self.assertRaises(SettingsError, msg=url):
                Settings.from_env({**base, "NEX_LIBRETRANSLATE_URL": url})
        local = Settings.from_env({**base, "NEX_LIBRETRANSLATE_URL": "http://localhost:5000/"})
        self.assertEqual(local.libretranslate_url, "http://localhost:5000")
        for hours in ("0", "200", "deux"):
            with self.assertRaises(SettingsError):
                Settings.from_env({**base, "NEX_BACKUP_HOURS": hours})
        with self.assertRaises(SettingsError):
            Settings.from_env({**base, "NEX_LOG_LEVEL": "BAVARD"})


class EnvironmentFile(unittest.TestCase):
    def test_file_values_comments_quotes_and_priority(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / ".env"
            path.write_text("# commentaire\n\nNEX_TOKEN=depuis-le-fichier\nexport NEX_INSTANCE_URL=\"https://chat.example.org\"\nNEX_LOG_LEVEL='debug'\nNEX_DATA_DIR=\n", encoding="utf-8")
            self.assertEqual(read_env_file(path), {"NEX_TOKEN": "depuis-le-fichier", "NEX_INSTANCE_URL": "https://chat.example.org", "NEX_LOG_LEVEL": "debug", "NEX_DATA_DIR": ""})
            merged = merged_environment({"NEX_TOKEN": "depuis-le-systeme", "NEX_LOG_LEVEL": "  "}, Path(folder))
            self.assertEqual(merged["NEX_TOKEN"], "depuis-le-systeme")
            self.assertEqual(merged["NEX_LOG_LEVEL"], "debug")
            settings = Settings.from_env(merged, Path(folder))
            self.assertEqual((settings.instance_url, settings.log_level, settings.data_dir), ("https://chat.example.org", "DEBUG", Path(folder) / "data"))

    def test_missing_and_broken_files(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            self.assertEqual(read_env_file(Path(folder) / ".env"), {})
            broken = Path(folder) / ".env"
            broken.write_text("NEX_TOKEN=abc\nceci n'est pas une variable\n", encoding="utf-8")
            with self.assertRaises(SettingsError) as caught:
                read_env_file(broken)
            self.assertIn("line 2", str(caught.exception))
            broken.write_text("A=" + "x" * 70_000, encoding="utf-8")
            with self.assertRaises(SettingsError):
                read_env_file(broken)


class ShippedFiles(unittest.TestCase):
    def test_env_example_is_valid_and_holds_no_secret(self) -> None:
        example = ROOT / ".env.example"
        self.assertNotIn(b"\r\n", example.read_bytes())
        values = read_env_file(example)
        known = {"NEX_TOKEN", "NEX_INSTANCE_URL", "NEX_DATA_DIR", "NEX_LOG_DIR", "NEX_LOG_LEVEL", "NEX_BACKUP_HOURS", "NEX_ALLOW_INSECURE", "NEX_DEEPL_KEY", "NEX_DEEPL_URL", "NEX_LIBRETRANSLATE_URL", "NEX_LIBRETRANSLATE_KEY", "NEX_OWNER_IDS"}
        self.assertLessEqual(set(values), known)
        for secret in ("NEX_TOKEN", "NEX_DEEPL_KEY", "NEX_LIBRETRANSLATE_KEY", "NEX_OWNER_IDS"):
            self.assertEqual(values.get(secret), "", secret)
        self.assertNotIn("NEX_DATA_DIR", values)
        self.assertNotIn("NEX_LOG_DIR", values)
        with self.assertRaises(SettingsError):
            Settings.from_env(values)
        filled = Settings.from_env({**values, "NEX_TOKEN": "abc"}, Path(tempfile.gettempdir()))
        self.assertEqual((filled.log_level, filled.backup_hours, filled.allow_insecure), ("INFO", 24, False))
        self.assertEqual((filled.owner_ids, filled.health_host, filled.health_port), (frozenset(), "127.0.0.1", None))

    def test_service_unit_retries_a_duplicate_but_not_a_bad_configuration(self) -> None:
        unit = ROOT / "deploy" / "nex-rcord.service"
        self.assertNotIn(b"\r\n", unit.read_bytes())
        lines = unit.read_text(encoding="utf-8").splitlines()
        self.assertIn(f"RestartPreventExitStatus={EXIT_CONFIG}", lines)
        self.assertIn("RestartSec=30", lines)
        self.assertIn("StartLimitIntervalSec=300", lines)
        self.assertIn("StartLimitBurst=5", lines)
        self.assertIn("ExecStart=/opt/nex-rcord/venv/bin/python -m nex_rcord", lines)
        self.assertIn("EnvironmentFile=/etc/nex-rcord/nex.env", lines)

    def test_service_unit_follows_rcord_server_and_reads_the_official_token_as_a_credential(self) -> None:
        lines = (ROOT / "deploy" / "nex-rcord.service").read_text(encoding="utf-8").splitlines()
        for needed in (
            "After=network-online.target rcord-server.service",
            "PartOf=rcord-server.service",
            "LoadCredential=rcord-bot-token:/var/lib/rcord/official-bot/token",
            "Environment=RCORD_BOT_TOKEN_FILE=%d/rcord-bot-token",
            "WantedBy=rcord-server.service",
        ):
            self.assertIn(needed, lines)
        self.assertFalse([line for line in lines if "TOKEN=" in line and "FILE" not in line])
        server = (ROOT.parent.parent / "deploy" / "systemd" / "rcord-server.service").read_text(encoding="utf-8").splitlines()
        self.assertIn("Wants=network-online.target nex-rcord.service", server)
        self.assertIn("Environment=RCORD_OFFICIAL_BOT_AUTOSTART=0", server)
        self.assertLess(server.index("Environment=RCORD_OFFICIAL_BOT_AUTOSTART=0"), server.index("EnvironmentFile=/etc/rcord/rcord.env"))

    def test_the_credential_file_is_used_when_the_example_leaves_the_token_empty(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            token_file = Path(folder) / "rcord-bot-token"
            token_file.write_text("jeton-officiel\n", encoding="utf-8")
            example = read_env_file(ROOT / ".env.example")
            self.assertEqual(example.get("NEX_TOKEN", "").strip(), "")
            values = {**example, "NEX_INSTANCE_URL": "http://127.0.0.1:8080", "RCORD_BOT_TOKEN_FILE": str(token_file)}
            settings = Settings.from_env(values, Path(folder))
            self.assertEqual(settings.token, "jeton-officiel")
            self.assertEqual(settings.instance_url, "http://127.0.0.1:8080")


    def test_windows_launcher_has_help_defaults_and_no_comment(self) -> None:
        script = ROOT / "run-nex.ps1"
        raw = script.read_bytes()
        self.assertTrue(raw.startswith(b"\xef\xbb\xbf"))
        text = raw.decode("utf-8-sig")
        for needle in ("[string]$Url", "[switch]$Reinstall", "[switch]$Prepare", "[switch]$Help", "http://127.0.0.1:8080", "RCORD_BOT_TOKEN", '[version]"3.11"', "-m nex_rcord"):
            self.assertIn(needle, text)
        self.assertNotIn("<#", text)
        self.assertEqual([line for line in text.splitlines() if line.strip().startswith("#")], [])
        shells = [found for found in (shutil.which("pwsh"), shutil.which("powershell")) if found is not None]
        if not shells:
            self.skipTest("PowerShell is not installed")
        env = {**os.environ, "RCORD_BOT_TOKEN": "jeton-de-test"}
        for shell in shells:
            with self.subTest(shell=shell):
                base = [shell, "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File", str(script)]
                shown = subprocess.run([*base, "-Help"], capture_output=True, timeout=60, env=env)
                self.assertEqual(shown.returncode, 0, shown.stderr)
                self.assertIn(b"-Reinstall", shown.stdout)
                self.assertIn(b"-Check", shown.stdout)
                self.assertIn(b"-Prepare", shown.stdout)
                refused = subprocess.run([*base, "-Url", "ftp://exemple"], capture_output=True, timeout=60, env=env)
                self.assertEqual(refused.returncode, 2, refused.stdout + refused.stderr)
                self.assertIn(b"ftp://exemple", refused.stdout)

class Logging(unittest.TestCase):
    def test_rotating_file_hides_secrets(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            settings = Settings(token="jeton-tres-secret", instance_url="https://x", data_dir=Path(folder), log_dir=Path(folder) / "logs", deepl_key="cle-deepl-secrete")
            logger = configure_logging(settings, console=False)
            try:
                logger.getChild("runtime").info("jeton %s et cle %s", "jeton-tres-secret", "cle-deepl-secrete")
                logging.getLogger("rcord_bot").warning("le SDK voit jeton-tres-secret")
                handlers = list(logger.handlers)
                for handler in handlers:
                    handler.flush()
                content = (Path(folder) / "logs" / "nex.log").read_text(encoding="utf-8")
                self.assertNotIn("jeton-tres-secret", content)
                self.assertNotIn("cle-deepl-secrete", content)
                self.assertEqual(content.count("***"), 3)
                rotating = handlers[0]
                self.assertIsInstance(rotating, logging.handlers.RotatingFileHandler)
                assert isinstance(rotating, logging.handlers.RotatingFileHandler)
                self.assertEqual((rotating.maxBytes, rotating.backupCount), (LOG_BYTES, LOG_BACKUPS))
                self.assertEqual((LOG_BYTES, LOG_BACKUPS), (5 * 1024 * 1024, 5))
            finally:
                for handler in list(logger.handlers):
                    logger.removeHandler(handler)
                    handler.close()
                for handler in list(logging.getLogger("rcord_bot").handlers):
                    logging.getLogger("rcord_bot").removeHandler(handler)


UNREACHABLE = "http://127.0.0.1:9"


def drop_handlers() -> None:
    for name in ("nex", "rcord_bot"):
        logger = logging.getLogger(name)
        for handler in list(logger.handlers):
            logger.removeHandler(handler)
            handler.close()


def log_text(folder: Path) -> str:
    target = folder / "logs" / "nex.log"
    return target.read_text(encoding="utf-8") if target.exists() else ""


class CleanStop(unittest.TestCase):
    def test_a_stop_request_closes_the_base_and_frees_the_lock(self) -> None:
        with tempfile.TemporaryDirectory() as raw:
            folder = Path(raw)
            settings = Settings(token="jeton-de-test", instance_url=UNREACHABLE, data_dir=folder / "data", log_dir=folder / "logs", allow_insecure=True)
            nex = Nex(settings, console_logs=False)
            saved = {signum: signal.getsignal(signum) for signum in (signal.SIGINT, signal.SIGTERM)}

            async def scenario() -> int:
                running = asyncio.create_task(nex.run())
                deadline = time.monotonic() + 30
                while "Nex starts against" not in log_text(folder):
                    if running.done() or time.monotonic() > deadline:
                        raise AssertionError(f"Nex never started: {log_text(folder)}")
                    await asyncio.sleep(0.05)
                nex.request_stop()
                return await asyncio.wait_for(running, 30)

            try:
                code = asyncio.run(scenario())
            finally:
                drop_handlers()
                for signum, handler in saved.items():
                    signal.signal(signum, handler)
            self.assertEqual(code, EXIT_OK)
            journal = log_text(folder)
            self.assertIn("stopping Nex", journal)
            self.assertIn("Nex stopped", journal)
            self.assertTrue(settings.database.exists())
            again = DataDirLock(settings.lock_file)
            again.acquire()
            again.release()

    @unittest.skipIf(os.name == "nt", "Windows cannot deliver SIGTERM or SIGINT to a child without killing it")
    def test_sigterm_and_sigint_stop_the_process_cleanly(self) -> None:
        for signum in (signal.SIGTERM, signal.SIGINT):
            with tempfile.TemporaryDirectory() as raw:
                folder = Path(raw)
                env = child_env(NEX_TOKEN="jeton-de-test", NEX_INSTANCE_URL=UNREACHABLE, NEX_DATA_DIR=str(folder / "data"), NEX_LOG_DIR=str(folder / "logs"))
                child = subprocess.Popen([sys.executable, "-m", "nex_rcord"], cwd=folder, env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
                try:
                    deadline = time.monotonic() + 30
                    while "Nex starts against" not in log_text(folder):
                        if child.poll() is not None or time.monotonic() > deadline:
                            raise AssertionError(f"Nex never started: {log_text(folder)}")
                        time.sleep(0.05)
                    child.send_signal(signum)
                    code = child.wait(timeout=30)
                finally:
                    if child.poll() is None:
                        child.kill()
                        child.wait(timeout=10)
                self.assertEqual(code, EXIT_OK, f"{signum}: {log_text(folder)}")
                self.assertIn("Nex stopped", log_text(folder))
                again = DataDirLock(folder / "data" / "nex.lock")
                again.acquire()
                again.release()


class SingleInstance(unittest.TestCase):
    def test_ready_sessions(self) -> None:
        self.assertEqual(ready_sessions({"application": {"id": "1", "intents": 0, "sessions": 2}}), 2)
        self.assertIsNone(ready_sessions({"application": {"id": "1", "intents": 0}}))
        self.assertIsNone(ready_sessions({"application": {"sessions": True}}))
        self.assertIsNone(ready_sessions(None))

    def test_data_folder_lock_is_exclusive_across_processes(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            lock = DataDirLock(Path(folder) / "nex.lock")
            lock.acquire()
            try:
                script = "import sys; from pathlib import Path; from nex_rcord.core.instance import DataDirLock, InstanceLocked\ntry:\n    DataDirLock(Path(sys.argv[1])).acquire()\nexcept InstanceLocked as error:\n    sys.stderr.write(str(error))\n    sys.exit(3)\n"
                child = subprocess.run([sys.executable, "-c", script, str(Path(folder) / "nex.lock")], env=child_env(), capture_output=True, text=True, encoding="utf-8", timeout=60)
                self.assertEqual(child.returncode, 3, child.stderr)
                self.assertIn("déjà lancé", child.stderr)
            finally:
                lock.release()
            again = DataDirLock(Path(folder) / "nex.lock")
            again.acquire()
            again.release()

    def test_second_lock_in_the_same_process_is_refused(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            first = DataDirLock(Path(folder) / "nex.lock")
            first.acquire()
            try:
                with self.assertRaises(InstanceLocked):
                    DataDirLock(Path(folder) / "nex.lock").acquire()
            finally:
                first.release()

    def test_entry_point_reports_configuration_and_lock_problems(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            missing = subprocess.run([sys.executable, "-m", "nex_rcord"], cwd=folder, env=child_env(), capture_output=True, text=True, encoding="utf-8", timeout=60)
            self.assertEqual(missing.returncode, EXIT_CONFIG)
            self.assertIn("NEX_TOKEN", missing.stderr)
            lock = DataDirLock(Path(folder) / "data" / "nex.lock")
            lock.acquire()
            try:
                env = child_env(NEX_TOKEN="abc", NEX_INSTANCE_URL="http://127.0.0.1:9", NEX_DATA_DIR=str(Path(folder) / "data"))
                locked = subprocess.run([sys.executable, "-m", "nex_rcord"], cwd=folder, env=env, capture_output=True, text=True, encoding="utf-8", timeout=60)
            finally:
                lock.release()
            self.assertEqual(locked.returncode, EXIT_DUPLICATE)
            self.assertIn("déjà lancé", locked.stderr)
            self.assertFalse((Path(folder) / "data" / "nex.db").exists())

    def test_entry_point_reads_the_env_file_of_its_working_folder(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            (Path(folder) / ".env").write_text("NEX_TOKEN=abc\nNEX_INSTANCE_URL=http://127.0.0.1:9\nNEX_DATA_DIR=donnees\n", encoding="utf-8")
            lock = DataDirLock(Path(folder) / "donnees" / "nex.lock")
            lock.acquire()
            try:
                locked = subprocess.run([sys.executable, "-m", "nex_rcord"], cwd=folder, env=child_env(), capture_output=True, text=True, encoding="utf-8", timeout=60)
            finally:
                lock.release()
            self.assertEqual(locked.returncode, EXIT_DUPLICATE, locked.stderr)
            (Path(folder) / ".env").write_text("NEX_TOKEN abc\n", encoding="utf-8")
            broken = subprocess.run([sys.executable, "-m", "nex_rcord"], cwd=folder, env=child_env(), capture_output=True, text=True, encoding="utf-8", timeout=60)
            self.assertEqual(broken.returncode, EXIT_CONFIG)
            self.assertIn("line 1", broken.stderr)


if __name__ == "__main__":
    unittest.main()
