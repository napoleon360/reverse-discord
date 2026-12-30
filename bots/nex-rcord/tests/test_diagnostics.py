from __future__ import annotations

import contextlib
import http.server
import io
import json
import logging
import tempfile
import threading
import time
import unittest
from pathlib import Path
from typing import Any, ClassVar, cast
from unittest import mock

from rcord_bot import ForbiddenError, Permissions

from nex_rcord import __main__ as entry
from nex_rcord.cogs.tempvoice import GUILD_BITS, TempVoiceCog
from nex_rcord.core import ai
from nex_rcord.core.ai import AiUnavailable, Engine, ExternalAi, ExternalAiError, consult, engine_external, engine_from, external_from, pinned_address, post_pinned
from nex_rcord.core.config import Settings, SettingsError
from nex_rcord.core.errors import InvalidArgument
from nex_rcord.core.events import VoiceChange
from nex_rcord.core.guilds import ChannelInfo, VoiceMember
from nex_rcord.core.i18n import Catalog
from nex_rcord.core.tempvoice_gaps import tempvoice_gaps
from nex_rcord.core.tempvoice_store import TempVoiceStore
from nex_rcord.core.toolchain import Toolchain, ffmpeg_version, js_state, probe, probe_environment, report
from nex_rcord.core.ytdlp import ERROR_TAIL, RunResult, WebMusic, error_key, error_tail
from tests.slash import CHANNEL, Panels, Reply
from tests.support import BOT, BOT_ROLE, CATEGORY, CHIEF, GUILD, LOGS, MEMBER, OTHER, OWNER, role

STEP = 11.0
HUB = "2010"
KEY = "sk-test-0123456789abcdefABCDEF"
PUBLIC = "93.184.216.34"
JS_WARNING = "WARNING: [youtube] No supported JavaScript runtime could be found. Only deno is enabled by default; YouTube extraction without a JS runtime has been deprecated, and some formats may be missing."
SOLVER_WARNING = "WARNING: [youtube] abc: n challenge solving failed: Some formats may be missing. Ensure you have a supported JavaScript runtime and challenge solver script distribution installed."
REPORT_HINT = "; please report this issue on  https://github.com/yt-dlp/yt-dlp/issues?q= , filling out the appropriate issue template. Confirm you are on the latest version using  yt-dlp -U"
FULL = Toolchain("2026.11.23", "13.0.0", "2026.6", True, "7.1.1", True, "active", "deno")
VERSIONS = {"yt-dlp": "2026.11.23", "Pillow": "13.0.0", "tzdata": "2026.6"}


def fixed(path: str | None) -> str | None:
    return None if path is None else "7.1.1"


class Tools(unittest.TestCase):
    def test_versions_are_read_from_the_installed_metadata(self) -> None:
        tools = probe(ffmpeg="/usr/bin/ffmpeg", web_music=True, js_runtime="deno:/usr/bin/deno", js_disabled=False, version_of=VERSIONS.get, ffmpeg_version_of=fixed)
        self.assertEqual(tools, FULL)
        self.assertEqual(tools.missing_packages, ())
        bare = probe(ffmpeg=None, web_music=False, js_runtime=None, js_disabled=False, version_of=lambda name: None, ffmpeg_version_of=fixed)
        self.assertEqual(bare.missing_packages, ("yt-dlp", "Pillow", "tzdata"))
        self.assertFalse(bare.ffmpeg)
        self.assertIsNone(bare.ffmpeg_version)

    def test_the_javascript_runtime_has_four_states(self) -> None:
        self.assertEqual(js_state(True, "node:C:/node.exe", False), ("active", "node"))
        self.assertEqual(js_state(True, None, True), ("disabled", None))
        self.assertEqual(js_state(True, None, False), ("missing", None))
        self.assertEqual(js_state(False, None, True), ("unused", None))

    def test_the_environment_of_the_raspberry_pi_unit_is_understood(self) -> None:
        pi = probe_environment({"NEX_YTDLP_JS": "aucun", "NEX_FFMPEG": "aucun"}, version_of=VERSIONS.get, ffmpeg_version_of=fixed)
        self.assertEqual((pi.js, pi.ffmpeg, pi.web_music), ("disabled", False, True))
        lines = report(pi)
        self.assertIn("yt-dlp: 2026.11.23", lines)
        self.assertTrue(any(line.startswith("ffmpeg: MISSING") and "NEX_FFMPEG" in line for line in lines))
        self.assertTrue(any("disabled by NEX_YTDLP_JS" in line for line in lines))
        off = probe_environment({"NEX_YTDLP": "aucun"}, version_of=VERSIONS.get, ffmpeg_version_of=fixed)
        self.assertEqual((off.web_music, off.js), (False, "unused"))
        absent = probe_environment({}, version_of=lambda name: None, ffmpeg_version_of=fixed)
        self.assertFalse(absent.web_music)
        self.assertTrue(any(line.startswith("yt-dlp: MISSING") for line in report(absent)))
        self.assertTrue(any(line.startswith("Pillow: MISSING") for line in report(absent)))

    def test_the_doctor_command_prints_the_report_and_fails_without_a_required_package(self) -> None:
        pi = {"NEX_YTDLP_JS": "aucun"}
        for tools, code in ((FULL, 0), (Toolchain(None, "13.0.0", "2026.6", True, "7.1.1", False, "unused", None), 1), (Toolchain("2026.11.23", None, "2026.6", True, "7.1.1", True, "disabled", None), 1)):
            printed = io.StringIO()
            with mock.patch.object(entry, "merged_environment", return_value=pi), mock.patch.object(entry, "probe_environment", return_value=tools) as probed, contextlib.redirect_stdout(printed):
                self.assertEqual(entry.doctor(), code)
            probed.assert_called_once_with(pi)
            self.assertEqual(printed.getvalue().splitlines(), report(tools))

    def test_an_unreadable_ffmpeg_has_no_version(self) -> None:
        self.assertIsNone(ffmpeg_version(None))
        with tempfile.TemporaryDirectory() as folder:
            self.assertIsNone(ffmpeg_version(str(Path(folder) / "ffmpeg-absent")))


class MusicDiagnosis(unittest.IsolatedAsyncioTestCase):
    def test_a_missing_javascript_runtime_is_told_apart_from_other_refusals(self) -> None:
        cases = (
            (f"{JS_WARNING}\nERROR: [youtube] abc: Requested format is not available. Use --list-formats", "music.web_needs_js"),
            (f"{JS_WARNING}\nERROR: [youtube] abc: No video formats found!{REPORT_HINT}", "music.web_needs_js"),
            (f"{SOLVER_WARNING}\nERROR: [youtube] abc: Unable to extract nsig{REPORT_HINT}", "music.web_needs_js"),
            (f"{JS_WARNING}\nERROR: [youtube] abc: This video is DRM protected", "music.web_no_audio"),
            (f"{JS_WARNING}\nERROR: [youtube] abc: Private video. Sign in if you've been granted access", "music.web_private"),
            (f"{JS_WARNING}\nERROR: [youtube] abc: Sign in to confirm you’re not a bot", "music.web_blocked"),
            (f"{JS_WARNING}\nERROR: [youtube] abc: Unable to extract player response{REPORT_HINT}", "music.web_outdated"),
            (f"ERROR: [soundcloud] abc: Unable to download JSON metadata{REPORT_HINT}", "music.web_outdated"),
            ("ERROR: [youtube] abc: Requested format is not available", "music.web_no_audio"),
            ("ERROR: something odd happened", "music.web_failed"),
            (f"{JS_WARNING}\nERROR: something odd happened", "music.web_failed"),
        )
        for errors, key in cases:
            self.assertEqual(error_key(errors), key, errors)

    def test_the_logged_tail_is_bounded_and_has_no_control_character(self) -> None:
        tail = error_tail("début\x1b[31m\r\n" + "x" * 2000 + "\nERROR: fin\x00")
        self.assertLessEqual(len(tail), ERROR_TAIL)
        self.assertTrue(tail.endswith("ERROR: fin"))
        self.assertFalse(any(ord(char) < 32 for char in tail))

    async def test_an_unexplained_failure_is_logged_for_the_administrator_and_stays_clear_for_the_member(self) -> None:
        async def runner(arguments: list[str], timeout: float) -> RunResult:
            return RunResult(1, b"", f"{JS_WARNING}\nERROR: [youtube] abc: Unable to extract player response{REPORT_HINT}")

        logger = logging.getLogger("nex.test.webmusic")
        web = WebMusic(runner=runner, js_disabled=True, logger=logger)
        with self.assertLogs(logger, "WARNING") as captured:
            with self.assertRaises(InvalidArgument) as caught:
                await web.search("daft punk")
        self.assertEqual(caught.exception.key, "music.web_outdated")
        self.assertIn("javascript runtime: disabled", captured.output[0])
        self.assertIn("Unable to extract player response", captured.output[0])

    def test_every_music_refusal_says_what_to_do_in_both_languages(self) -> None:
        catalog = Catalog.load()
        expectations = {
            "music.web_needs_ffmpeg": ("ffmpeg", "apt install ffmpeg"),
            "music.web_missing": ("yt-dlp", "/config diagnostic"),
            "music.web_needs_js": ("JavaScript", "NEX_YTDLP_JS"),
            "music.web_outdated": ("yt-dlp", "/config diagnostic"),
            "music.web_failed": ("yt-dlp", "/config diagnostic"),
        }
        for locale in ("fr", "en"):
            for key, needles in expectations.items():
                text = catalog.text(locale, key)
                for needle in needles:
                    self.assertIn(needle, text, f"{locale} {key}")
                self.assertNotIn("Traceback", text)


class DiagnosticTools(unittest.IsolatedAsyncioTestCase):
    def setUp(self) -> None:
        self.panels = Panels()
        self.world = self.panels.world

    def tearDown(self) -> None:
        self.panels.close()

    def t(self, key: str, **values: object) -> str:
        return self.world.catalog.text("fr", key, **values)

    async def diagnostic(self, tools: Toolchain) -> Reply:
        self.panels.host.tools = tools
        self.world.clock.advance(STEP)
        return await self.panels.slash(OWNER, "config diagnostic")

    def problems(self, reply: Reply) -> int:
        description = str(reply.embeds[0]["description"])
        return 0 if description == self.t("diagnostic.all_good") else int(description.split(" ", 1)[0])

    def tools_field(self, reply: Reply) -> str:
        fields = cast("list[dict[str, Any]]", reply.embeds[0]["fields"])
        return "\n".join(str(field["value"]) for field in fields if str(field["name"]).startswith(self.t("diagnostic.tools")))

    async def test_the_media_chain_lists_every_tool_with_its_version(self) -> None:
        reply = await self.diagnostic(FULL)
        field = self.tools_field(reply)
        for line in ("yt-dlp 2026.11.23", "Pillow 13.0.0", "tzdata 2026.6", self.t("diagnostic.ffmpeg_ok", version="7.1.1"), self.t("diagnostic.js_active", kind="deno")):
            self.assertIn(f"✅ {line}", field)
        self.assertNotIn("⚠️", field)

    async def test_a_missing_ffmpeg_or_yt_dlp_is_a_problem_with_its_remedy(self) -> None:
        healthy = self.problems(await self.diagnostic(FULL))
        no_ffmpeg = await self.diagnostic(Toolchain("2026.11.23", "13.0.0", "2026.6", False, None, True, "active", "node"))
        self.assertIn(f"⚠️ {self.t('diagnostic.ffmpeg_missing')}", self.tools_field(no_ffmpeg))
        self.assertIn("sudo apt install ffmpeg", self.tools_field(no_ffmpeg))
        self.assertEqual(self.problems(no_ffmpeg), healthy + 1)
        bare = await self.diagnostic(Toolchain(None, None, None, False, None, False, "unused", None))
        field = self.tools_field(bare)
        for key in ("diagnostic.ytdlp_missing", "diagnostic.ffmpeg_missing", "diagnostic.pillow_missing", "diagnostic.tzdata_missing"):
            self.assertIn(f"⚠️ {self.t(key)}", field)
        self.assertIn(self.t("diagnostic.js_unused"), field)
        self.assertEqual(self.problems(bare), healthy + 4)

    async def test_the_raspberry_pi_mode_is_stated_without_counting_as_a_problem(self) -> None:
        healthy = self.problems(await self.diagnostic(FULL))
        pi = await self.diagnostic(Toolchain("2026.11.23", "13.0.0", "2026.6", True, "5.1.6-0+deb12u1", True, "disabled", None))
        field = self.tools_field(pi)
        self.assertIn(f"ℹ️ {self.t('diagnostic.js_disabled')}", field)
        self.assertIn("NEX_YTDLP_JS=aucun", field)
        self.assertEqual(self.problems(pi), healthy)
        missing = await self.diagnostic(Toolchain("2026.11.23", "13.0.0", "2026.6", True, "7.1.1", True, "missing", None))
        self.assertIn(f"ℹ️ {self.t('diagnostic.js_missing')}", self.tools_field(missing))
        self.assertEqual(self.problems(missing), healthy)
        off = await self.diagnostic(Toolchain("2026.11.23", "13.0.0", "2026.6", True, "7.1.1", False, "unused", None))
        self.assertIn(f"ℹ️ {self.t('diagnostic.ytdlp_off', version='2026.11.23')}", self.tools_field(off))
        self.assertEqual(self.problems(off), healthy)


class TempVoicePermissions(unittest.IsolatedAsyncioTestCase):
    async def asyncSetUp(self) -> None:
        self.panels = Panels()
        self.world = self.panels.world
        self.panels.host.tools = FULL
        guilds = self.world.guilds
        guilds.channel_list.append(ChannelInfo(HUB, "Créer un salon", "voice", CATEGORY))
        guilds.channel_guilds[HUB] = GUILD
        self.grant(GUILD_BITS)
        section = self.panels.host.sections.get("vocaux")
        assert section is not None
        self.cog = cast("TempVoiceCog", getattr(section.build, "__self__"))
        self.tv = TempVoiceStore(self.world.store)

    async def asyncTearDown(self) -> None:
        self.panels.close()

    def t(self, key: str, **values: object) -> str:
        return self.world.catalog.text("fr", key, **values)

    def grant(self, bits: int) -> None:
        guilds = self.world.guilds
        guilds.role_list = [role(BOT_ROLE, "Nex", 5, bits) if entry["id"] == BOT_ROLE else entry for entry in guilds.role_list]

    async def diagnostic(self) -> str:
        self.world.clock.advance(STEP)
        reply = await self.panels.slash(CHIEF, "config diagnostic")
        fields = cast("list[dict[str, Any]]", reply.embeds[0]["fields"])
        lines = [line for field in fields for line in str(field["value"]).split("\n")]
        return "\n".join(line for line in lines if self.t("diagnostic.tempvoice") in line)

    async def join(self, user: str) -> None:
        guilds = self.world.guilds
        guilds.voice = [entry for entry in guilds.voice if entry.user_id != user]
        guilds.voice.append(VoiceMember(user, HUB, False, True))
        await self.cog.voice_changed(VoiceChange(GUILD, user, HUB, False))

    def creations(self) -> int:
        return len([call for call in self.world.guilds.calls if call[0] == "create_voice_channel"])

    def staff_notices(self) -> list[str]:
        found: list[str] = []
        for post in self.world.sender.posts:
            if post.channel_id == LOGS:
                found.extend(json.dumps(cast("Any", embed).to_dict(), ensure_ascii=False) for embed in post.embeds)
        return found

    async def test_an_inactive_feature_raises_no_alert_even_without_any_permission(self) -> None:
        self.grant(Permissions.VIEW_CHANNEL | Permissions.SEND_MESSAGES | Permissions.ATTACH_FILES | Permissions.ADD_REACTIONS)
        self.assertIsNone(await tempvoice_gaps(self.world.access, self.tv, GUILD))
        line = await self.diagnostic()
        self.assertEqual(line, f"⚪ {self.t('diagnostic.tempvoice')} : {self.t('diagnostic.tempvoice_idle')}")
        self.assertNotIn("⚠️", line)

    async def test_an_active_hub_with_every_permission_raises_no_alert(self) -> None:
        self.tv.set_hubs(GUILD, [HUB])
        self.assertEqual(await tempvoice_gaps(self.world.access, self.tv, GUILD), [])
        self.assertEqual(await self.diagnostic(), f"✅ {self.t('diagnostic.tempvoice')}")

    async def test_each_missing_permission_is_named_exactly_once_a_hub_is_active(self) -> None:
        self.tv.set_hubs(GUILD, [HUB])
        labels = {
            Permissions.MANAGE_CHANNELS: "Gérer les salons",
            Permissions.MANAGE_ROLES: "Gérer les permissions",
            Permissions.MOVE_MEMBERS: "Déplacer des membres",
        }
        for bit, label in labels.items():
            self.grant(GUILD_BITS & ~bit)
            line = await self.diagnostic()
            self.assertEqual(line, f"⚠️ {self.t('diagnostic.tempvoice')} : {self.t('tempvoice.gap_server', permissions=label)}")
            for other in labels.values():
                if other != label:
                    self.assertNotIn(other, line)
        self.grant(GUILD_BITS & ~(Permissions.MANAGE_CHANNELS | Permissions.MANAGE_ROLES | Permissions.MOVE_MEMBERS))
        everything = await self.diagnostic()
        self.assertIn("Déplacer des membres, Gérer les salons, Gérer les permissions", everything)
        self.assertIn("rôle de Nex", everything)

    async def test_a_category_overwrite_that_takes_a_permission_away_is_reported_with_its_category(self) -> None:
        self.tv.set_hubs(GUILD, [HUB])
        self.world.guilds.channel_overrides[(CATEGORY, BOT)] = GUILD_BITS & ~Permissions.MOVE_MEMBERS
        gaps = await tempvoice_gaps(self.world.access, self.tv, GUILD)
        assert gaps is not None
        self.assertEqual([(gap.channel_id, gap.names) for gap in gaps], [(CATEGORY, ["MOVE_MEMBERS"])])
        line = await self.diagnostic()
        self.assertEqual(line, f"⚠️ {self.t('diagnostic.tempvoice')} : {self.t('tempvoice.gap_place', channel=f'<#{CATEGORY}>', permissions='Déplacer des membres')}")

    async def test_a_hub_joined_without_the_permissions_warns_the_staff_the_member_and_the_log(self) -> None:
        self.world.store.update_settings(GUILD, log_channel_id=LOGS)
        self.tv.set_hubs(GUILD, [HUB])
        self.grant(GUILD_BITS & ~Permissions.MANAGE_CHANNELS)
        with self.assertLogs(self.cog.log, "WARNING") as captured:
            await self.join(MEMBER)
        self.assertEqual(self.creations(), 0)
        self.assertIn("server: MANAGE_CHANNELS", captured.output[0])
        notices = self.staff_notices()
        self.assertEqual(len(notices), 1)
        self.assertIn(self.t("tempvoice.blocked_title"), notices[0])
        self.assertIn("Gérer les salons", notices[0])
        self.assertIn(f"<@{MEMBER}>", notices[0])
        told = [text for user, text in self.world.sender.dms if user == MEMBER]
        self.assertEqual(len(told), 1)
        self.assertIn("il lui manque des permissions", told[0])
        await self.join(MEMBER)
        await self.join(OTHER)
        self.assertEqual(len(self.staff_notices()), 1)
        self.assertEqual(len([user for user, _ in self.world.sender.dms if user == MEMBER]), 1)
        self.assertEqual(len([user for user, _ in self.world.sender.dms if user == OTHER]), 1)
        self.world.clock.advance(3601)
        await self.join(MEMBER)
        self.assertEqual(len(self.staff_notices()), 2)

    async def test_a_403_at_creation_is_never_silent(self) -> None:
        self.world.store.update_settings(GUILD, log_channel_id=LOGS)
        self.tv.set_hubs(GUILD, [HUB])
        self.world.guilds.scripted["create_voice_channel"] = [ForbiddenError(403, 50013, "missing permissions", method="POST", path="/guilds/1000/channels")]
        with self.assertLogs(self.cog.log, "WARNING") as captured:
            await self.join(MEMBER)
        self.assertIsNone(self.tv.by_owner(GUILD, MEMBER))
        self.assertTrue(any("the server answered 403" in line for line in captured.output))
        notices = self.staff_notices()
        self.assertEqual(len(notices), 1)
        self.assertIn(self.t("tempvoice.gap_unknown"), notices[0])
        self.assertIn("/config diagnostic", notices[0])
        self.assertEqual(len([user for user, _ in self.world.sender.dms if user == MEMBER]), 1)
        await self.join(MEMBER)
        self.assertEqual(self.creations(), 1)
        self.assertIsNotNone(self.tv.by_owner(GUILD, MEMBER))


class Provider(http.server.BaseHTTPRequestHandler):
    seen: ClassVar[list[dict[str, str]]] = []

    def do_POST(self) -> None:
        Provider.seen.append({name.lower(): value for name, value in self.headers.items()})
        self.rfile.read(int(self.headers.get("Content-Length", "0")))
        if self.path in ("/401", "/403", "/429"):
            self.send_response(int(self.path[1:]))
            self.send_header("Content-Length", "0")
            self.end_headers()
            return
        body = json.dumps({"choices": [{"message": {"content": "Paris"}}]}).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        if self.path == "/slow":
            self.send_header("Content-Length", str(len(body) + 1))
            self.end_headers()
            self.wfile.write(body)
            self.wfile.flush()
            time.sleep(1.5)
            return
        if self.path == "/unsized":
            self.end_headers()
            self.wfile.write(body)
            return
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, format: str, *args: Any) -> None:
        return


class ExternalRules(unittest.TestCase):
    def test_the_local_mode_is_the_default_and_refuses_public_addresses(self) -> None:
        self.assertIsNone(external_from(None, None, None))
        for endpoint in ("https://api.openai.com/v1/chat/completions", "https://api.mistral.ai/v1", "http://8.8.8.8:11434"):
            with self.assertRaises(AiUnavailable) as caught:
                engine_from({"enabled": True, "endpoint": endpoint, "model": "m"})
            self.assertEqual(caught.exception.reason, "endpoint", endpoint)
        local = engine_from({"enabled": True, "endpoint": "http://192.168.1.20:11434", "model": "m"})
        self.assertFalse(local.external)
        self.assertIsNone(local.key)
        with self.assertRaises(AiUnavailable) as caught:
            pinned_address(engine_from({"enabled": True, "endpoint": "http://ia.lan:11434", "model": "m"}), lambda host, port: [PUBLIC])
        self.assertEqual(caught.exception.reason, "endpoint")

    def test_an_external_provider_needs_https_a_public_host_a_model_and_a_key(self) -> None:
        accepted = external_from("https://api.mistral.ai/v1/chat/completions", "mistral-small-latest", KEY)
        assert accepted is not None
        self.assertEqual((accepted.host, accepted.model), ("api.mistral.ai", "mistral-small-latest"))
        refused = (
            ("http://api.mistral.ai/v1/chat/completions", "m", KEY),
            ("ftp://api.mistral.ai/v1", "m", KEY),
            ("https://localhost/v1", "m", KEY),
            ("https://ollama/v1", "m", KEY),
            ("https://ia.lan/v1", "m", KEY),
            ("https://192.168.1.20/v1", "m", KEY),
            ("https://169.254.169.254/latest/meta-data", "m", KEY),
            ("https://[fd00:ec2::254]/v1", "m", KEY),
            ("https://127.0.0.1/v1", "m", KEY),
            (f"https://user:{KEY}@api.mistral.ai/v1", "m", KEY),
            (f"https://api.mistral.ai/v1?key={KEY}", "m", KEY),
            ("https://api.mistral.ai/v1 x", "m", KEY),
            ("https://api.mistral.ai/v1", "bad model", KEY),
            ("https://api.mistral.ai/v1", "m" * 65, KEY),
            ("https://api.mistral.ai/v1", "m", "short"),
            ("https://api.mistral.ai/v1", "m", f"{KEY}\r\nX-Injected: 1"),
            ("https://api.mistral.ai/v1", "m", f"{KEY} trailing"),
            ("https://api.mistral.ai/v1", "m", None),
            ("https://api.mistral.ai/v1", None, KEY),
            (None, "m", KEY),
        )
        for endpoint, model, key in refused:
            with self.assertRaises(ExternalAiError, msg=str(endpoint)) as caught:
                external_from(endpoint, model, key)
            self.assertNotIn(KEY, str(caught.exception))

    def test_the_key_never_shows_in_a_representation_or_an_error(self) -> None:
        config = ExternalAi("https://api.mistral.ai/v1/chat/completions", "mistral-small-latest", KEY)
        engine = engine_external(config)
        self.assertEqual((engine.scheme, engine.host, engine.port, engine.path, engine.external), ("https", "api.mistral.ai", 443, "/v1/chat/completions", True))
        self.assertEqual(engine.key, KEY)
        for shown in (repr(config), str(config), repr(engine), str(engine)):
            self.assertNotIn(KEY, shown)
        bare = engine_external(ExternalAi("https://api.exemple.org", "m", KEY))
        self.assertEqual(bare.path, "/v1/chat/completions")

    def test_settings_read_the_option_from_the_environment_or_a_key_file(self) -> None:
        base = {"NEX_TOKEN": "jeton", "NEX_INSTANCE_URL": "http://127.0.0.1:8080", "NEX_YTDLP": "aucun", "NEX_FFMPEG": "aucun"}
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            self.assertIsNone(Settings.from_env(base, root).ai_external)
            direct = Settings.from_env({**base, "NEX_AI_EXTERNAL_URL": "https://api.mistral.ai/v1/chat/completions", "NEX_AI_EXTERNAL_MODEL": "mistral-small-latest", "NEX_AI_EXTERNAL_KEY": KEY}, root)
            assert direct.ai_external is not None
            self.assertEqual(direct.ai_external.key, KEY)
            self.assertNotIn(KEY, repr(direct))
            key_file = root / "cle-ia"
            key_file.write_text(f"{KEY}\n", encoding="utf-8")
            filed = Settings.from_env({**base, "NEX_AI_EXTERNAL_URL": "https://api.mistral.ai/v1/chat/completions", "NEX_AI_EXTERNAL_MODEL": "mistral-small-latest", "NEX_AI_EXTERNAL_KEY_FILE": str(key_file)}, root)
            assert filed.ai_external is not None
            self.assertEqual(filed.ai_external.key, KEY)
            for extra in (
                {"NEX_AI_EXTERNAL_URL": "http://api.mistral.ai/v1", "NEX_AI_EXTERNAL_MODEL": "m", "NEX_AI_EXTERNAL_KEY": KEY},
                {"NEX_AI_EXTERNAL_URL": "https://169.254.169.254/v1", "NEX_AI_EXTERNAL_MODEL": "m", "NEX_AI_EXTERNAL_KEY": KEY},
                {"NEX_AI_EXTERNAL_KEY": KEY},
                {"NEX_AI_EXTERNAL_URL": "https://api.mistral.ai/v1", "NEX_AI_EXTERNAL_MODEL": "m", "NEX_AI_EXTERNAL_KEY_FILE": str(root / "absente")},
            ):
                with self.assertRaises(SettingsError) as caught:
                    Settings.from_env({**base, **extra}, root)
                self.assertNotIn(KEY, str(caught.exception))

    def test_an_external_name_must_resolve_to_public_addresses_only(self) -> None:
        engine = engine_external(ExternalAi("https://api.exemple.org/v1/chat/completions", "m", KEY))
        self.assertEqual(pinned_address(engine, lambda host, port: [PUBLIC]), PUBLIC)
        for addresses in (["169.254.169.254"], ["127.0.0.1"], ["10.0.0.5"], [PUBLIC, "192.168.1.9"], ["fd00:ec2::254"], ["::1"], []):
            with self.assertRaises(AiUnavailable, msg=str(addresses)) as caught:
                pinned_address(engine, lambda host, port, found=addresses: list(found))
            self.assertEqual(caught.exception.reason, "external_private", addresses)
        seen: list[tuple[Engine, str]] = []

        def poster(target: Engine, address: str, body: bytes) -> bytes:
            seen.append((target, address))
            return json.dumps({"choices": [{"message": {"content": "Paris"}}]}).encode()

        answer = consult(engine, "consigne", "Capitale de la France ?", resolver=lambda host, port: [PUBLIC], poster=poster)
        self.assertEqual(answer.text, "Paris")
        self.assertEqual(seen, [(engine, PUBLIC)])
        with self.assertRaises(AiUnavailable) as caught:
            consult(engine, "consigne", "Question ?", resolver=lambda host, port: ["169.254.169.254"], poster=poster)
        self.assertEqual(caught.exception.reason, "external_private")
        self.assertEqual(len(seen), 1)


class ExternalPosts(unittest.TestCase):
    def setUp(self) -> None:
        Provider.seen.clear()
        self.server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Provider)
        self.port = int(self.server.server_address[1])
        self.thread = threading.Thread(target=self.server.serve_forever, daemon=True)
        self.thread.start()

    def tearDown(self) -> None:
        self.server.shutdown()
        self.server.server_close()
        self.thread.join(5)

    def local(self, path: str, key: str | None = None) -> Engine:
        return Engine("http", "ia.lan", self.port, path, "m", False, key)

    def test_an_external_engine_never_speaks_without_verified_tls(self) -> None:
        with self.assertRaises(AiUnavailable) as caught:
            post_pinned(Engine("http", "api.exemple.org", self.port, "/v1/chat/completions", "m", True, KEY), "127.0.0.1", b"{}")
        self.assertEqual(caught.exception.reason, "endpoint")
        with self.assertRaises(AiUnavailable) as caught:
            post_pinned(Engine("https", "api.exemple.org", self.port, "/v1/chat/completions", "m", True, KEY), "127.0.0.1", b"{}")
        self.assertEqual(caught.exception.reason, "unreachable")
        self.assertNotIn(KEY, repr(caught.exception.__cause__))
        self.assertFalse(any("authorization" in headers for headers in Provider.seen))

    def test_the_key_travels_only_as_a_bearer_header(self) -> None:
        self.assertIn(b"Paris", post_pinned(self.local("/v1/chat/completions"), "127.0.0.1", b"{}"))
        self.assertNotIn("authorization", Provider.seen[-1])
        self.assertIn(b"Paris", post_pinned(self.local("/v1/chat/completions", KEY), "127.0.0.1", b"{}"))
        self.assertEqual(Provider.seen[-1]["authorization"], f"Bearer {KEY}")
        self.assertIn(b"Paris", post_pinned(self.local("/unsized"), "127.0.0.1", b"{}"))

    def test_refusals_of_the_provider_are_told_apart(self) -> None:
        for path, reason in (("/401", "unauthorized"), ("/403", "unauthorized"), ("/429", "busy")):
            with self.assertRaises(AiUnavailable) as caught:
                post_pinned(self.local(path, KEY), "127.0.0.1", b"{}")
            self.assertEqual(caught.exception.reason, reason, path)
            self.assertNotIn(KEY, str(caught.exception))

    def test_the_whole_exchange_has_one_deadline(self) -> None:
        started = time.monotonic()
        with mock.patch.object(ai, "TIMEOUT", 0.4):
            with self.assertRaises(AiUnavailable) as caught:
                post_pinned(self.local("/slow"), "127.0.0.1", b"{}")
        self.assertEqual(caught.exception.reason, "timeout")
        self.assertLess(time.monotonic() - started, 1.4)


class ExternalAsk(unittest.IsolatedAsyncioTestCase):
    def setUp(self) -> None:
        self.panels = Panels(official=True)
        self.world = self.panels.world
        self.world.guilds.channel_list.append(ChannelInfo(CHANNEL, "discussion", "text", None))
        self.panels.host.tools = FULL
        self.panels.host.external_ai = ExternalAi("https://api.exemple.org/v1/chat/completions", "petit-modele", KEY)
        self.panels.host.resolver = lambda host, port: [PUBLIC]
        command = self.panels.registry.command(("ask",))
        assert command is not None
        self.cog: Any = getattr(command.handler, "__self__")
        self.posted: list[tuple[Engine, str, dict[str, Any]]] = []
        self.local_reads = 0

        def poster(target: Engine, address: str, body: bytes) -> bytes:
            self.posted.append((target, address, json.loads(body)))
            return json.dumps({"choices": [{"message": {"content": "Paris est la capitale."}}]}).encode()

        async def official_ai() -> dict[str, object]:
            self.local_reads += 1
            return {"enabled": False}

        self.cog.poster = poster
        setattr(self.panels.bot.api, "official_ai", official_ai)

    def tearDown(self) -> None:
        self.panels.close()

    async def test_ask_calls_only_the_configured_provider_and_says_so(self) -> None:
        reply = await self.panels.slash(MEMBER, "ask", question="Quelle est la capitale de la France ? https://169.254.169.254/")
        self.assertIn("Paris est la capitale.", reply.text)
        self.assertIn("IA externe (api.exemple.org)", reply.text)
        self.assertIn("votre question a quitté l’instance", reply.text)
        self.assertNotIn(KEY, json.dumps([call[2] for call in reply.calls], ensure_ascii=False, default=str))
        self.assertEqual(self.local_reads, 0)
        engine, address, body = self.posted[0]
        self.assertEqual((engine.host, engine.port, engine.scheme, engine.external, address), ("api.exemple.org", 443, "https", True, PUBLIC))
        self.assertEqual(body["model"], "petit-modele")
        self.assertEqual(sorted(body), ["max_tokens", "messages", "model", "stream"])
        self.assertNotIn(KEY, json.dumps(body))
        self.assertEqual(len(self.posted), 1)

    async def test_a_provider_that_resolves_to_a_metadata_address_is_refused_before_any_call(self) -> None:
        self.panels.host.resolver = lambda host, port: ["169.254.169.254"]
        reply = await self.panels.slash(MEMBER, "ask", question="Bonjour ?")
        self.assertIn(self.world.catalog.text("fr", "companion.ai_reasons.external_private"), reply.text)
        self.assertEqual(self.posted, [])

    async def test_only_the_official_bot_uses_the_external_provider(self) -> None:
        self.panels.registry.official = False
        reply = await self.panels.slash(MEMBER, "ask", question="Bonjour ?")
        self.assertIn(self.world.catalog.text("fr", "companion.ai_reasons.not_official"), reply.text)
        self.assertEqual(self.posted, [])

    async def test_the_summary_of_a_channel_never_leaves_the_instance(self) -> None:
        async def messages(channel_id: str, *, limit: int | None = None, before: str | None = None, after: str | None = None, around: str | None = None) -> list[dict[str, Any]]:
            return [{"id": str(80_000 + index), "channel_id": channel_id, "author_id": MEMBER, "content": f"Message {index}"} for index in range(5)]

        setattr(self.panels.bot.api, "messages", messages)
        reply = await self.panels.slash(MEMBER, "recap", nombre="20", ia=True)
        self.assertIn(self.world.catalog.text("fr", "companion.ai_reasons.recap_local"), reply.text)
        self.assertEqual(self.posted, [])
        self.assertEqual(self.local_reads, 1)

    async def test_the_diagnostic_names_the_provider_and_never_the_key(self) -> None:
        self.world.clock.advance(STEP)
        reply = await self.panels.slash(OWNER, "config diagnostic")
        self.assertIn(self.world.catalog.text("fr", "diagnostic.ai_external", host="api.exemple.org", model="petit-modele"), reply.text)
        self.assertNotIn(KEY, json.dumps([call[2] for call in reply.calls], ensure_ascii=False, default=str))


if __name__ == "__main__":
    unittest.main()
