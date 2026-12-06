from __future__ import annotations

import asyncio
import datetime as dt
import unittest
import zoneinfo
from typing import Any, cast

from rcord_bot import ForbiddenError, Intents, NotFoundError, Permissions, RateLimitError

from nex_rcord.app import REQUESTED_INTENTS
from nex_rcord.core.community import ZoneBook, ZoneLoader
from nex_rcord.core.community_store import CommunityStore
from nex_rcord.core.custom import CustomStore
from nex_rcord.core.economy_store import EconomyStore
from nex_rcord.core.events import MemberJoin, VoiceChange
from nex_rcord.core.guilds import MemberInfo, VoiceMember
from nex_rcord.core.stats import ONLINE_POLL, RENAME_WINDOW, RenameLimiter, StatsStore, counter_name
from nex_rcord.cogs.config_utils import THEME_BITS
from nex_rcord.core.themes import THEMES, ThemeStore
from nex_rcord.core.xp_store import XpStore
from tests.slash import Panels, Reply
from tests.support import BOT, BOT_ROLE, CHIEF, GENERAL, GUILD, MEMBER, Clock, role

STEP = 3.5
BASE_BITS = Permissions.MODERATE_MEMBERS | Permissions.KICK_MEMBERS | Permissions.BAN_MEMBERS | Permissions.MANAGE_MESSAGES


class Counters(unittest.TestCase):
    def test_the_limiter_allows_two_renames_per_ten_minutes(self) -> None:
        clock = Clock()
        limiter = RenameLimiter(clock)
        self.assertTrue(limiter.allowed("2200"))
        limiter.record("2200")
        clock.advance(60)
        limiter.record("2200")
        self.assertFalse(limiter.allowed("2200"))
        self.assertAlmostEqual(limiter.wait("2200"), RENAME_WINDOW - 60)
        self.assertTrue(limiter.allowed("2201"))
        clock.advance(RENAME_WINDOW - 59)
        self.assertTrue(limiter.allowed("2200"))
        limiter.seed("2300", clock() - 10)
        limiter.record("2300")
        self.assertFalse(limiter.allowed("2300"))
        limiter.forget("2300")
        self.assertTrue(limiter.allowed("2300"))

    def test_counter_names_follow_the_announced_format(self) -> None:
        self.assertEqual(counter_name("En vocal", "voice", 3, None), "🔊 • En vocal : 3")
        self.assertEqual(counter_name("Objectif", "goal", 150, 200), "🎯 • Objectif : 150/200")
        self.assertEqual(counter_name("Objectif", "goal", 200, 200), "🎉 • Objectif : 200/200")
        self.assertEqual(counter_name("Membres", "members", 6, None), "👥 • Membres : 6")


NAMED_ZONES: dict[str, dt.tzinfo] = {"Europe/Paris": dt.timezone(dt.timedelta(hours=1)), "America/Toronto": dt.timezone(dt.timedelta(hours=-5))}


def named_loader(name: str) -> dt.tzinfo:
    if name not in NAMED_ZONES:
        raise zoneinfo.ZoneInfoNotFoundError(name)
    return NAMED_ZONES[name]


def missing_loader(name: str) -> dt.tzinfo:
    raise zoneinfo.ZoneInfoNotFoundError(name)


class ToolsCase(unittest.IsolatedAsyncioTestCase):
    async def asyncSetUp(self) -> None:
        self.panels = Panels()
        self.world = self.panels.world
        self.guilds = self.world.guilds
        self.use_zones(named_loader)

    def use_zones(self, loader: ZoneLoader) -> None:
        for command in self.panels.registry.commands:
            owner: object = getattr(command.handler, "__self__", None)
            if isinstance(getattr(owner, "zones", None), ZoneBook):
                setattr(owner, "zones", ZoneBook(loader))

    async def asyncTearDown(self) -> None:
        self.panels.close()

    def t(self, key: str, **values: object) -> str:
        return self.world.catalog.text("fr", key, **values)

    def grant(self, bits: int) -> None:
        self.guilds.role_list = [role(BOT_ROLE, "Nex", 5, BASE_BITS | bits) if entry["id"] == BOT_ROLE else entry for entry in self.guilds.role_list]

    async def slash(self, author: str, path: str, **options: object) -> Reply:
        self.world.clock.advance(STEP)
        return await self.panels.slash(author, path, **options)

    async def click(self, author: str, custom_id: str, values: list[str] | None = None) -> Reply:
        self.world.clock.advance(STEP)
        return await self.panels.click(author, custom_id, values)

    async def submit(self, author: str, custom_id: str, fields: dict[str, str]) -> Reply:
        self.world.clock.advance(STEP)
        return await self.panels.submit(author, custom_id, fields)

    async def section(self, name: str) -> Reply:
        home = await self.slash(CHIEF, "config voir")
        return await self.click(CHIEF, home.control("cfg:config")["custom_id"], [name])

    def names(self, kind: str) -> list[str]:
        return [call[2] for call in self.guilds.calls if call[0] == kind]


class StatsChannels(ToolsCase):
    async def test_counters_are_locked_voice_channels_renamed_within_the_limit(self) -> None:
        self.grant(Permissions.MANAGE_CHANNELS | Permissions.MANAGE_ROLES)
        section = await self.section("stats")
        self.assertIn(self.t("stats.online_note"), section.text)
        self.assertEqual(section.option_values("stats:add"), ["members", "humans", "online", "bots", "voice", "goal"])
        created = await self.click(CHIEF, section.control("stats:add")["custom_id"], ["members"])
        self.assertIn(self.t("stats.created", channel="")[:10], created.text)
        self.assertEqual(self.names("create_category"), [self.t("stats.category")])
        self.assertEqual(self.names("create_voice_channel"), ["👥 • Membres : 6"])
        members = StatsStore(self.world.store).of_kind(GUILD, "members")
        assert members is not None
        self.assertIn(("set_overwrite", members.channel_id, GUILD, str(Permissions.VIEW_CHANNEL), str(Permissions.CONNECT)), self.guilds.calls)
        voice = await self.click(CHIEF, created.control("stats:add")["custom_id"], ["voice"])
        form = await self.click(CHIEF, voice.control("stats:add")["custom_id"], ["goal"])
        self.assertEqual(form.kind, "modal")
        await self.submit(CHIEF, form.body["custom_id"], {"objectif": "200"})
        self.assertEqual(self.names("create_voice_channel"), ["👥 • Membres : 6", "🔊 • En vocal : 0", "🎯 • Objectif : 6/200"])
        self.assertEqual(len(self.names("create_category")), 1)
        for index, user in enumerate(("1010", "1011", "1012")):
            self.guilds.members[user] = MemberInfo(user, f"Nouveau {index}", (), None, False)
            await self.panels.events.member_joined(MemberJoin(GUILD, user, f"nouveau{index}", f"Nouveau {index}", False))
            self.world.clock.advance(61)
            await self.panels.events.tick()
        renamed = [call[2] for call in self.guilds.calls if call[0] == "edit_channel" and call[1] == members.channel_id]
        self.assertEqual(renamed, ["👥 • Membres : 7", "👥 • Membres : 8"])
        self.world.clock.advance(RENAME_WINDOW)
        await self.panels.events.tick()
        renamed = [call[2] for call in self.guilds.calls if call[0] == "edit_channel" and call[1] == members.channel_id]
        self.assertEqual(renamed[-1], "👥 • Membres : 9")
        self.guilds.voice.append(VoiceMember(MEMBER, "2400", False, True))
        await self.panels.events.voice_changed(VoiceChange(GUILD, MEMBER, "2400"))
        self.world.clock.advance(61)
        await self.panels.events.tick()
        self.assertIn("🔊 • En vocal : 1", [call[2] for call in self.guilds.calls if call[0] == "edit_channel"])

    async def test_the_online_counter_polls_an_anonymous_total_every_five_minutes(self) -> None:
        self.grant(Permissions.MANAGE_CHANNELS | Permissions.MANAGE_ROLES)
        section = await self.section("stats")
        self.guilds.online = None
        refused = await self.click(CHIEF, section.control("stats:add")["custom_id"], ["online"])
        self.assertIn(self.t("stats.online_failed"), refused.text)
        self.assertEqual(self.names("create_voice_channel"), [])
        self.guilds.online = 4
        section = await self.section("stats")
        created = await self.click(CHIEF, section.control("stats:add")["custom_id"], ["online"])
        self.assertIn(self.t("stats.created", channel="")[:10], created.text)
        self.assertEqual(self.names("create_voice_channel"), ["🟢 • En ligne : 4"])
        online = StatsStore(self.world.store).of_kind(GUILD, "online")
        assert online is not None

        def renamed() -> list[str]:
            return [call[2] for call in self.guilds.calls if call[0] == "edit_channel" and call[1] == online.channel_id]

        self.world.clock.advance(61)
        await self.panels.events.tick()
        self.guilds.online = 9
        self.world.clock.advance(61)
        await self.panels.events.tick()
        self.assertEqual(renamed(), [])
        self.world.clock.advance(ONLINE_POLL)
        await self.panels.events.tick()
        self.assertEqual(renamed(), ["🟢 • En ligne : 9"])
        self.guilds.online = None
        self.world.clock.advance(ONLINE_POLL + 61)
        await self.panels.events.tick()
        self.assertEqual(renamed(), ["🟢 • En ligne : 9"])
        self.guilds.online = 2
        self.world.clock.advance(ONLINE_POLL + 61)
        await self.panels.events.tick()
        self.assertEqual(renamed(), ["🟢 • En ligne : 9", "🟢 • En ligne : 2"])

    async def test_a_reached_goal_turns_into_a_party_and_a_lost_channel_is_dropped(self) -> None:
        self.grant(Permissions.MANAGE_CHANNELS | Permissions.MANAGE_ROLES)
        section = await self.section("stats")
        form = await self.click(CHIEF, section.control("stats:add")["custom_id"], ["goal"])
        invalid = await self.submit(CHIEF, form.body["custom_id"], {"objectif": "zéro"})
        self.assertIn(self.t("stats.goal_invalid", limit=10_000_000), invalid.text)
        panel = await self.submit(CHIEF, form.body["custom_id"], {"objectif": "200"})
        edit = await self.click(CHIEF, panel.control("stats:goal")["custom_id"])
        saved = await self.submit(CHIEF, edit.body["custom_id"], {"objectif": "6"})
        self.assertIn(self.t("stats.goal_saved", goal=6), saved.text)
        self.world.clock.advance(61)
        await self.panels.events.tick()
        self.assertIn("🎉 • Objectif : 6/6", [call[2] for call in self.guilds.calls if call[0] == "edit_channel"])
        goal = StatsStore(self.world.store).of_kind(GUILD, "goal")
        assert goal is not None
        self.guilds.scripted["edit_channel"] = [NotFoundError(404, 10003, "unknown channel", method="PATCH", path="/fake")]
        edit = await self.click(CHIEF, saved.control("stats:goal")["custom_id"])
        await self.submit(CHIEF, edit.body["custom_id"], {"objectif": "9"})
        self.world.clock.advance(RENAME_WINDOW + 61)
        await self.panels.events.tick()
        self.assertIsNone(StatsStore(self.world.store).of_kind(GUILD, "goal"))

    async def test_without_permissions_nothing_is_created(self) -> None:
        section = await self.section("stats")
        self.assertIn(self.t("stats.missing_permissions"), section.text)
        refused = await self.click(CHIEF, section.control("stats:add")["custom_id"], ["members"])
        self.assertTrue(refused.ephemeral)
        self.assertEqual(self.names("create_voice_channel"), [])
        removed = await self.section("stats")
        self.assertNotIn("stats:rm", [cid.split(":")[1] + ":" + cid.split(":")[2] for cid in removed.custom_ids])


class Themes(ToolsCase):
    def patch_sleep(self) -> list[float]:
        slept: list[float] = []

        async def sleep(seconds: float) -> None:
            slept.append(seconds)

        self.panels.host.sleep = sleep
        return slept

    async def deployed(self) -> None:
        for _ in range(200):
            running = [task for task in asyncio.all_tasks() if task.get_name().startswith("nex-theme-")]
            if not running:
                return
            await asyncio.gather(*running)

    async def preview(self, theme: str) -> Reply:
        section = await self.section("themes")
        self.assertEqual(section.option_values("theme:preview"), list(THEMES))
        return await self.click(CHIEF, section.control("theme:preview")["custom_id"], [theme])

    async def test_a_theme_is_previewed_confirmed_then_created_without_touching_anything(self) -> None:
        self.grant(THEME_BITS)
        preview = await self.preview("communaute")
        theme = THEMES["communaute"]
        self.assertIn(self.t("themes.to_create", count=theme.size - 1), preview.text)
        self.assertIn("💬・général", preview.text.split(self.t("themes.existing", count=1))[1])
        confirm = await self.click(CHIEF, preview.button(self.t("themes.continue"))["custom_id"])
        self.assertIn(self.t("themes.confirm_title", theme="🏡 Communauté"), confirm.text)
        run = await self.click(CHIEF, confirm.button(self.t("themes.deploy"))["custom_id"])
        self.assertIn(self.t("themes.running_title"), run.text)
        await self.deployed()
        self.assertIn(self.t("themes.report_title"), run.text)
        self.assertIn(self.t("themes.report_skipped", count=1), run.text)
        self.assertEqual(len(self.names("create_role")), len(theme.roles))
        self.assertEqual(self.names("create_category"), ["🏡 Accueil", "💬 Discussions", "🔊 Vocaux"])
        self.assertNotIn("delete_channel", [call[0] for call in self.guilds.calls])
        created_roles = [entry for entry in self.guilds.role_list if entry["name"] in {self.t(f"themes.roles.{item.key}") for item in theme.roles}]
        self.assertTrue(all(entry["permissions"] == 0 for entry in created_roles))
        parents = {call[1]: call[2] for call in self.guilds.calls if call[0] == "create_category"}
        rules = next(call for call in self.guilds.calls if call[0] == "create_channel" and call[2] == "📜・règlement")
        self.assertEqual(parents[rules[3]], "🏡 Accueil")
        self.assertIn("📜・règlement 🔒", preview.text)
        self.assertIn(self.t("themes.preview_read_only", role=self.t("themes.roles.moderation")), preview.text)
        staff = next(entry["id"] for entry in self.guilds.role_list if entry["name"] == self.t("themes.roles.moderation"))
        send = str(int(Permissions.SEND_MESSAGES))
        both = str(int(Permissions.VIEW_CHANNEL | Permissions.SEND_MESSAGES))
        overwrites = [call[1:] for call in self.guilds.calls if call[0] == "set_overwrite"]
        locked = sorted({call[0] for call in overwrites})
        self.assertEqual(len(locked), 3)
        for channel in locked:
            self.assertEqual([call[1:] for call in overwrites if call[0] == channel], [(BOT, both, "0"), (staff, send, "0"), (GUILD, "0", send)])
        self.assertNotIn(self.t("themes.report_unprotected", count=3), run.text)
        active = ThemeStore(self.world.store).active(GUILD)
        assert active is not None
        self.assertEqual(active[0], "communaute")
        again = await self.preview("communaute")
        self.assertTrue(again.button(self.t("themes.continue")).get("disabled"))

    async def test_one_deployment_at_a_time_and_rate_limits_are_waited_out(self) -> None:
        self.grant(THEME_BITS)
        store = ThemeStore(self.world.store)
        busy = store.claim(GUILD, "etudes", CHIEF)
        preview = await self.preview("gaming")
        confirm = await self.click(CHIEF, preview.button(self.t("themes.continue"))["custom_id"])
        refused = await self.click(CHIEF, confirm.button(self.t("themes.deploy"))["custom_id"])
        self.assertIn(self.t("themes.already_running"), refused.text)
        store.finish(busy.deployment_id, "interrupted", 0, 0, 0)
        slept = self.patch_sleep()
        self.guilds.scripted["create_role"] = [RateLimitError(429, None, "slow down", 0.4, method="POST", path="/fake")]
        run = await self.click(CHIEF, confirm.button(self.t("themes.deploy"))["custom_id"])
        await self.deployed()
        self.assertEqual(slept, [1.0])
        self.assertIn(self.t("themes.report_title"), run.text)
        self.assertEqual(len(self.names("create_role")), len(THEMES["gaming"].roles))

    async def test_a_refusal_stops_the_deployment_and_the_report_says_so(self) -> None:
        self.grant(THEME_BITS)
        self.patch_sleep()
        self.guilds.scripted["create_category"] = [ForbiddenError(403, 50013, "missing permissions", method="POST", path="/fake")]
        preview = await self.preview("etudes")
        confirm = await self.click(CHIEF, preview.button(self.t("themes.continue"))["custom_id"])
        run = await self.click(CHIEF, confirm.button(self.t("themes.deploy"))["custom_id"])
        await self.deployed()
        self.assertIn(self.t("themes.report_partial"), run.text)
        self.assertEqual(self.names("create_channel"), [])
        history = ThemeStore(self.world.store).history(GUILD)
        self.assertEqual(history[0].status, "failed")
        self.assertIsNone(ThemeStore(self.world.store).active(GUILD))

    async def test_a_channel_that_could_not_be_locked_is_reported_as_left_open(self) -> None:
        self.grant(THEME_BITS)
        self.guilds.failing.add("set_overwrite")
        preview = await self.preview("etudes")
        confirm = await self.click(CHIEF, preview.button(self.t("themes.continue"))["custom_id"])
        run = await self.click(CHIEF, confirm.button(self.t("themes.deploy"))["custom_id"])
        await self.deployed()
        self.assertIn(self.t("themes.report_partial"), run.text)
        self.assertIn(self.t("themes.report_unprotected", count=3), run.text)
        self.assertEqual(len(self.names("create_channel")), sum(1 for category in THEMES["etudes"].categories for channel in category.channels if channel.kind == "text"))
        self.assertEqual(ThemeStore(self.world.store).history(GUILD)[0].status, "failed")

    async def test_without_manage_roles_the_theme_cannot_start(self) -> None:
        self.grant(Permissions.MANAGE_GUILD | Permissions.MANAGE_CHANNELS)
        preview = await self.preview("gaming")
        self.assertIn(self.t("themes.missing_permissions"), preview.text)
        self.assertTrue(preview.button(self.t("themes.continue")).get("disabled"))

    async def test_without_manage_guild_the_theme_cannot_start(self) -> None:
        preview = await self.preview("gaming")
        self.assertIn(self.t("themes.missing_permissions"), preview.text)
        self.assertTrue(preview.button(self.t("themes.continue")).get("disabled"))


class SetupAndDiagnostic(ToolsCase):
    async def test_the_wizard_saves_language_zone_logs_and_modules(self) -> None:
        refused = await self.slash(MEMBER, "config demarrage")
        self.assertNotIn(self.t("setup.title"), refused.text)
        first = await self.slash(CHIEF, "config demarrage")
        self.assertTrue(first.ephemeral)
        self.assertIn(self.t("setup.progress", step=1, steps=5), first.text)
        english = await self.click(CHIEF, first.control("setup:lang")["custom_id"], ["en"])
        self.assertIn("Nex setup", english.text)
        french = await self.click(CHIEF, english.control("setup:lang")["custom_id"], ["fr"])
        second = await self.click(CHIEF, french.button(self.t("setup.next"))["custom_id"])
        zoned = await self.click(CHIEF, second.control("setup:zone")["custom_id"], ["Europe/Paris"])
        self.assertEqual(CommunityStore(self.world.store).settings(GUILD).timezone, "Europe/Paris")
        third = await self.click(CHIEF, zoned.button(self.t("setup.next"))["custom_id"])
        logged = await self.click(CHIEF, third.control("setup:logs")["custom_id"], [GENERAL])
        self.assertIn(self.t("config.logs_set", channel=f"<#{GENERAL}>"), logged.text)
        self.assertEqual(self.world.store.settings(GUILD).log_channel_id, GENERAL)
        fourth = await self.click(CHIEF, logged.button(self.t("setup.next"))["custom_id"])
        saved = await self.click(CHIEF, fourth.control("setup:mods")["custom_id"], ["levels"])
        self.assertIn(self.t("setup.modules_saved"), saved.text)
        self.assertTrue(XpStore(self.world.store).settings(GUILD).enabled)
        self.assertFalse(EconomyStore(self.world.store).settings(GUILD).enabled)
        last = await self.click(CHIEF, saved.button(self.t("setup.next"))["custom_id"])
        self.assertIn(self.t("setup.done_text"), last.text)
        self.assertIn("Europe/Paris", last.text)
        self.assertTrue(last.button(self.t("setup.next")).get("disabled"))

    async def test_without_the_iana_database_the_wizard_offers_fixed_offsets(self) -> None:
        self.use_zones(missing_loader)
        first = await self.slash(CHIEF, "config demarrage")
        second = await self.click(CHIEF, first.button(self.t("setup.next"))["custom_id"])
        self.assertIn(self.t("setup.zone_fixed_only"), second.text)
        offered = second.option_values("setup:zone")
        self.assertIn("UTC+01:00", offered)
        self.assertFalse([zone for zone in offered if "/" in zone])
        zoned = await self.click(CHIEF, second.control("setup:zone")["custom_id"], ["UTC+01:00"])
        self.assertIn(self.t("events.zone_set", zone="UTC+01:00"), zoned.text)
        self.assertEqual(CommunityStore(self.world.store).settings(GUILD).timezone, "UTC+01:00")

    async def test_the_control_centre_lists_the_server_tools(self) -> None:
        home = await self.slash(CHIEF, "config voir")
        self.assertEqual(home.option_values("cfg:config"), ["fuseau", "perso", "stats", "themes"])
        self.assertIn(self.t("config.groups.config"), home.text)
        self.assertLessEqual(len(cast("list[Any]", home.body.get("components", []))), 5)
        zone = await self.click(CHIEF, home.control("cfg:config")["custom_id"], ["fuseau"])
        form = await self.click(CHIEF, zone.control("evc:tz")["custom_id"])
        saved = await self.submit(CHIEF, form.body["custom_id"], {"fuseau": "America/Toronto"})
        self.assertIn(self.t("events.zone_set", zone="America/Toronto"), saved.text)
        self.assertIn(self.t("config.sections.fuseau"), saved.text)

    async def test_the_diagnostic_covers_new_permissions_lost_channels_and_trigger_words(self) -> None:
        self.world.store.update_settings(GUILD, log_channel_id="2999")
        CustomStore(self.world.store).save(GUILD, CHIEF, "regles", "!regles", "Lisez le règlement", None)
        self.panels.host.intents = lambda: REQUESTED_INTENTS & ~Intents.MESSAGE_CONTENT
        report = await self.slash(CHIEF, "config diagnostic")
        for key in ("diagnostic.stats", "diagnostic.themes", "diagnostic.tempvoice"):
            self.assertIn(self.t(key), report.text)
        self.assertIn(self.t("permissions.MANAGE_CHANNELS"), report.text)
        self.assertIn(self.t("diagnostic.channel_gone", module=self.t("diagnostic.logs_channel"), channel="<#2999>"), report.text)
        self.assertIn(self.t("diagnostic.custom_keywords"), report.text)


if __name__ == "__main__":
    unittest.main()
