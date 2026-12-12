from __future__ import annotations

import dataclasses
import unittest
from typing import Any, cast

from rcord_bot import Intents, Permissions
from rcord_bot.models import Message

from nex_rcord.app import REQUESTED_INTENTS
from nex_rcord.core.automod import RuleConfig
from nex_rcord.core.commands import CLOSE_ROUTE, GUARD_MARGIN
from nex_rcord.core.errors import InvalidArgument
from nex_rcord.core.events import MemberLeave
from nex_rcord.core.guilds import ChannelInfo, MemberInfo, VoiceMember, voice_member
from nex_rcord.core.levels import (
    LEVEL_MAX,
    XP_MAX,
    Curve,
    ImageCache,
    MultiplierEntry,
    Reward,
    check_announcement,
    check_curve,
    combined_percent,
    level_for,
    parse_multipliers,
    progress,
    reward_diff,
    starts,
    too_short,
    top_level,
    total_for,
)
from nex_rcord.core.png_engine import encode_rgb, inspect
from nex_rcord.core.png_engine.codec import RgbaImage
from nex_rcord.core.safe_fetch import IMAGE_BYTES_MAX, check_image_url, fetch_image
from nex_rcord.core.security_store import SecurityStore
from nex_rcord.core.xp_service import LevelsService
from nex_rcord.core.xp_store import Multiplier, XpStore

from .slash import CHANNEL, PANEL_MESSAGE, Panels, Reply
from .support import BOT, BOT_ROLE, CATEGORY, GENERAL, GUILD, HELPER_ROLE, MEMBER, NESTED, OTHER, OWNER, Clock, World, role

BRONZE = "3040"
SILVER = "3041"
GOLD = "3042"
SENSITIVE = "3043"
VOICEY = "3044"
ABOVE = "3045"
BOOST = "3046"
ROOM = "2010"
HOSTS = ("i.imgur.com",)
TINY = encode_rgb(4, 4, bytes(range(48)))


def set_bot(world: World, bits: int) -> None:
    world.guilds.role_list = [role(BOT_ROLE, "Nex", 5, bits) if entry["id"] == BOT_ROLE else entry for entry in world.guilds.role_list]


def public(host: str, port: int) -> list[str]:
    return ["151.101.1.1"]


def metadata(host: str, port: int) -> list[str]:
    return ["169.254.169.254"]


def unreachable(host: str, port: int) -> list[str]:
    raise OSError("no such host")


def error_key(action: Any) -> str:
    try:
        action()
    except InvalidArgument as error:
        return error.key
    return ""


class Curves(unittest.TestCase):
    def test_linear_needs_the_next_level_times_the_base(self) -> None:
        curve = Curve("linear", 300, 110)
        self.assertEqual([curve.step(level) for level in range(4)], [300, 600, 900, 1200])
        self.assertEqual(starts(curve)[:4], (0, 300, 900, 1800))
        self.assertEqual([level_for(curve, xp) for xp in (0, 299, 300, 899, 900, 1800)], [0, 0, 1, 1, 2, 3])
        state = progress(curve, 1000)
        self.assertEqual((state.level, state.into, state.needed, state.top), (2, 100, 900, False))
        self.assertAlmostEqual(state.ratio, 100 / 900)

    def test_soft_exponential_is_base_times_factor_to_the_level(self) -> None:
        curve = check_curve("exponential", 1000, 120)
        self.assertEqual([curve.step(level) for level in range(4)], [1000, 1200, 1440, 1728])
        self.assertEqual(total_for(curve, 4), 5368)

    def test_the_curve_settings_are_bounded(self) -> None:
        self.assertEqual(error_key(lambda: check_curve("linear", 9, 110)), "levels.base_range")
        self.assertEqual(error_key(lambda: check_curve("exponential", 300, 201)), "levels.factor_range")
        self.assertEqual(error_key(lambda: check_curve("exponential", 300, 99)), "levels.factor_range")
        self.assertEqual(error_key(lambda: check_curve("cubic", 300, 110)), "levels.formula_unknown")

    def test_levels_and_xp_stay_under_their_ceilings(self) -> None:
        steep = Curve("exponential", 100_000, 200)
        self.assertLess(top_level(steep), LEVEL_MAX)
        self.assertLessEqual(starts(steep)[-1], XP_MAX)
        self.assertTrue(progress(steep, XP_MAX).top)
        self.assertEqual(error_key(lambda: total_for(steep, top_level(steep) + 1)), "levels.level_range")
        self.assertEqual(top_level(Curve("linear", 10, 110)), LEVEL_MAX)


class Multipliers(unittest.TestCase):
    def test_the_parser_reads_mentions_ids_booster_and_both_decimal_marks(self) -> None:
        entries = parse_multipliers("<@&123>:1.5, <#456>:0,5 ; booster = x2  789:1,25")
        self.assertEqual(
            entries,
            [MultiplierEntry("role", "123", 150), MultiplierEntry("channel", "456", 50), MultiplierEntry("booster", "booster", 200), MultiplierEntry("any", "789", 125)],
        )

    def test_the_parser_refuses_absurd_values_and_noise(self) -> None:
        for text in ("<@&1>:0", "<@&1>:5.5", "<@&1>:-2", "<@&1>:1e9", "bonjour", "<@&1>", "", "<@&1>:1.5 n’importe quoi"):
            with self.subTest(text=text), self.assertRaises(InvalidArgument):
                parse_multipliers(text)

    def test_best_role_bonus_times_channel_or_its_category(self) -> None:
        roles = {"1": 150, "2": 120, "3": 50}
        channels = {"10": 200, "20": 50}
        self.assertEqual(combined_percent(("1", "2"), ("11", "10"), roles, channels), 300)
        self.assertEqual(combined_percent(("3",), ("20",), roles, channels), 25)
        self.assertEqual(combined_percent((), ("99",), roles, channels), 100)
        self.assertEqual(combined_percent(("7",), ("99",), roles, channels, "7", 200), 200)
        self.assertEqual(combined_percent(("1", "7"), ("99",), roles, channels, "7", 120), 150)

    def test_reward_diffs_stack_replace_and_drop(self) -> None:
        rewards = [Reward(1, "a"), Reward(5, "b"), Reward(10, "c")]
        stacked = reward_diff(6, ("x",), rewards, "stack")
        self.assertEqual((stacked.add, stacked.remove), (("a", "b"), ()))
        replaced = reward_diff(6, ("a",), rewards, "replace")
        self.assertEqual((replaced.add, replaced.remove), (("b",), ("a",)))
        dropped = reward_diff(2, ("a", "b", "c"), rewards, "stack")
        self.assertEqual((dropped.add, dropped.remove), ((), ("b", "c")))
        skipped = reward_diff(10, (), rewards, "stack", frozenset({"c"}))
        self.assertEqual(skipped.add, ("a", "b"))

    def test_announcement_templates_only_take_known_variables(self) -> None:
        self.assertEqual(check_announcement(" Bravo {user}, niveau {level} sur {server} "), "Bravo {user}, niveau {level} sur {server}")
        self.assertEqual(error_key(lambda: check_announcement("Bravo {joueur}")), "levels.announce_variables")
        self.assertEqual(error_key(lambda: check_announcement("x" * 1001)), "levels.announce_long")
        self.assertTrue(too_short("ok !"))
        self.assertFalse(too_short("Salut"))


class Images(unittest.TestCase):
    def test_the_image_cache_is_bounded_and_expires(self) -> None:
        clock = Clock(0.0)
        cache = ImageCache(2, 10.0, clock)
        pixel = RgbaImage(1, 1, b"\x00\x00\x00\xff")
        cache.put("a", pixel)
        cache.put("b", pixel)
        self.assertIs(cache.get("a"), pixel)
        cache.put("c", None)
        self.assertIn("a", cache)
        self.assertNotIn("b", cache)
        self.assertIn("c", cache)
        self.assertIsNone(cache.get("c"))
        clock.advance(11)
        self.assertNotIn("a", cache)
        self.assertEqual(len(cache), 1)
        cache.put("guild:1", pixel)
        self.assertEqual(cache.drop("guild:"), 1)

    def test_background_links_need_https_an_allowed_host_and_a_public_address(self) -> None:
        self.assertEqual(check_image_url("https://i.imgur.com/fond.png", HOSTS, public).host, "i.imgur.com")
        cases = {
            "http://i.imgur.com/fond.png": ("levels.background_https", public),
            "https://evil.example/fond.png": ("levels.background_host", public),
            "https://i.imgur.com:8443/fond.png": ("levels.background_host", public),
            "ftp://i.imgur.com/fond.png": ("levels.background_url", public),
            "https://i.imgur.com/latest/meta-data": ("levels.background_private", metadata),
            "https://i.imgur.com/absent.png": ("levels.background_unreachable", unreachable),
        }
        for url, (key, resolver) in cases.items():
            with self.subTest(url=url):
                self.assertEqual(error_key(lambda: check_image_url(url, HOSTS, resolver)), key)
        self.assertEqual(IMAGE_BYTES_MAX, 5 * 1024 * 1024)
        self.assertIsNone(fetch_image("https://169.254.169.254/latest/meta-data"))
        self.assertIsNone(fetch_image("http://i.imgur.com/fond.png"))

    def test_voice_states_are_read_from_the_gateway_flags(self) -> None:
        self.assertEqual(voice_member({"channel_id": "1", "user_id": "2"}), VoiceMember("2", "1", False, True))
        for flag in ("self_mute", "self_deaf", "server_mute", "server_deaf", "suppress"):
            found = voice_member({"channel_id": "1", "user_id": "2", flag: True})
            assert found is not None
            self.assertFalse(found.active, flag)
        listener = voice_member({"channel_id": "1", "user_id": "2", "stage_role": "listener"})
        assert listener is not None
        self.assertFalse(listener.active)
        robot = voice_member({"channel_id": "1", "user_id": "2", "bot": True})
        assert robot is not None
        self.assertTrue(robot.bot)
        self.assertIsNone(voice_member({"channel_id": None, "user_id": "2"}))


class Base(unittest.IsolatedAsyncioTestCase):
    def setUp(self) -> None:
        self.panels = Panels()
        self.world = self.panels.world
        self.guilds = self.world.guilds
        self.xp = XpStore(self.world.store)
        service = self.panels.host.levels
        assert service is not None
        self.service: LevelsService = service
        self.guilds.role_list.extend(
            [
                role(BRONZE, "Bronze", 2),
                role(SILVER, "Argent", 3),
                role(GOLD, "Or", 4),
                role(SENSITIVE, "Sensible", 2, Permissions.KICK_MEMBERS),
                role(VOICEY, "Voix", 2, Permissions.SPEAK),
                role(ABOVE, "Haut", 7),
                role(BOOST, "Soutien", 2),
            ]
        )
        self.guilds.channel_list.append(ChannelInfo(ROOM, "vocal", "voice", None))
        set_bot(self.world, Permissions.MODERATE_MEMBERS | Permissions.KICK_MEMBERS | Permissions.BAN_MEMBERS | Permissions.MANAGE_MESSAGES | Permissions.MANAGE_GUILD | Permissions.ATTACH_FILES)
        self.fetched: list[str] = []
        self.image: bytes | None = TINY
        self.panels.host.fetch_image = self.fetch
        self.panels.host.resolver = public
        self.panels.host.image_hosts = HOSTS
        self.xp.update(GUILD, enabled=True)
        self.counter = 0

    def tearDown(self) -> None:
        self.panels.close()

    def fetch(self, url: str) -> bytes | None:
        self.fetched.append(url)
        return self.image

    def text(self, key: str, **values: object) -> str:
        return self.world.catalog.text("fr", key, **values)

    async def slash(self, author: str, path: str, **options: object) -> Reply:
        self.world.clock.advance(31)
        return await self.panels.slash(author, path, **options)

    async def say(self, author: str, content: str, channel: str = GENERAL) -> str:
        self.counter += 1
        message = cast("Message", {"id": str(40_000 + self.counter), "channel_id": channel, "guild_id": GUILD, "author_id": author, "content": content})
        outcomes = await self.panels.pipeline.process(message)
        return "blocked" if any(outcome.status == "blocked" for outcome in outcomes) else "allowed"

    async def tick(self, seconds: float = 0) -> None:
        self.world.clock.advance(seconds)
        await self.panels.events.tick()

    def give(self, user: str, *roles: str) -> None:
        member = self.guilds.members[user]
        self.guilds.members[user] = dataclasses.replace(member, role_ids=(*member.role_ids, *roles))

    async def confirm(self, reply: Reply, action: str, author: str = OWNER) -> Reply:
        return await self.panels.click(author, reply.control(action)["custom_id"])


class MessageXp(Base):
    async def test_a_message_earns_xp_once_per_cooldown_and_every_message_counts(self) -> None:
        await self.say(MEMBER, "Bonjour à tous")
        first = self.xp.profile(GUILD, MEMBER)
        self.assertTrue(15 <= first.total_xp <= 25)
        self.assertEqual((first.messages, first.week_messages), (1, 1))
        await self.say(MEMBER, "Encore un message")
        second = self.xp.profile(GUILD, MEMBER)
        self.assertEqual((second.total_xp, second.messages), (first.total_xp, 2))
        self.world.clock.advance(61)
        await self.say(MEMBER, "Et un troisième")
        self.assertGreater(self.xp.profile(GUILD, MEMBER).total_xp, first.total_xp)

    async def test_gains_raised_above_the_old_maximum_are_saved_together(self) -> None:
        reply = await self.slash(OWNER, "xp config general", gain_min=60, gain_max=60, delai="5s")
        self.assertIn(self.text("levels.general_saved"), reply.text)
        settings = self.xp.settings(GUILD)
        self.assertEqual((settings.gain_min, settings.gain_max, settings.cooldown_secs), (60, 60, 5))
        inverted = await self.slash(OWNER, "xp config general", gain_min=80, gain_max=70)
        self.assertTrue(inverted.ephemeral)
        self.assertEqual(self.xp.settings(GUILD).gain_min, 60)

    async def test_webhook_robot_and_automation_messages_earn_nothing_even_under_a_member_id(self) -> None:
        marks: list[dict[str, object]] = [
            {"author_bot": True},
            {"app": {"webhook_id": "7701", "embeds": [], "components": []}},
            {"app": {"automation_id": "7702", "embeds": [], "components": []}},
            {"app": {"application_id": "7703", "embeds": [], "components": []}},
        ]
        for index, mark in enumerate(marks):
            message = cast("Message", {"id": str(41_000 + index), "channel_id": GENERAL, "guild_id": GUILD, "author_id": MEMBER, "content": "Bonjour à tous les amis", **mark})
            await self.panels.pipeline.process(message)
        self.assertEqual((self.xp.profile(GUILD, MEMBER).messages, self.xp.profile(GUILD, MEMBER).total_xp), (0, 0))

    async def test_a_disabled_system_and_robots_earn_nothing(self) -> None:
        self.xp.update(GUILD, enabled=False)
        await self.say(MEMBER, "Bonjour à tous")
        self.assertEqual(self.xp.profile(GUILD, MEMBER).messages, 0)
        self.xp.update(GUILD, enabled=True)
        await self.say(BOT, "Je suis un robot")
        self.assertEqual(self.xp.profile(GUILD, BOT).messages, 0)

    async def test_a_message_blocked_by_automod_earns_nothing(self) -> None:
        SecurityStore(self.world.store).save_rule(GUILD, dataclasses.replace(RuleConfig.default("words"), enabled=True, entries=("interdit",)))
        self.assertEqual(await self.say(MEMBER, "un mot interdit ici"), "blocked")
        self.assertEqual(self.xp.profile(GUILD, MEMBER).messages, 0)
        self.assertEqual(await self.say(MEMBER, "un message correct"), "allowed")
        self.assertEqual(self.xp.profile(GUILD, MEMBER).messages, 1)

    async def test_anti_farm_skips_short_and_repeated_messages(self) -> None:
        await self.say(MEMBER, "ok")
        self.assertEqual((self.xp.profile(GUILD, MEMBER).total_xp, self.xp.profile(GUILD, MEMBER).messages), (0, 1))
        await self.say(MEMBER, "Salut tout le monde")
        earned = self.xp.profile(GUILD, MEMBER).total_xp
        self.assertGreater(earned, 0)
        self.world.clock.advance(61)
        await self.say(MEMBER, "salut   TOUT le monde")
        self.assertEqual(self.xp.profile(GUILD, MEMBER).total_xp, earned)
        self.xp.update(GUILD, antifarm=False)
        await self.say(MEMBER, "ok")
        self.assertGreater(self.xp.profile(GUILD, MEMBER).total_xp, earned)

    async def test_excluded_channels_categories_and_roles_earn_nothing(self) -> None:
        self.xp.set_exclusions(GUILD, "channel", [CATEGORY])
        await self.say(MEMBER, "Dans la catégorie", channel=NESTED)
        self.assertEqual(self.xp.profile(GUILD, MEMBER).messages, 0)
        await self.say(MEMBER, "Dans le salon général")
        self.assertEqual(self.xp.profile(GUILD, MEMBER).messages, 1)
        self.xp.set_exclusions(GUILD, "role", [HELPER_ROLE])
        await self.say(OTHER, "Bonjour l’équipe")
        self.assertEqual(self.xp.profile(GUILD, OTHER).messages, 0)

    async def test_role_channel_and_booster_multipliers_scale_the_gain(self) -> None:
        self.xp.update(GUILD, gain_min=20, gain_max=20)
        self.xp.set_multipliers(GUILD, [Multiplier("role", HELPER_ROLE, 150), Multiplier("channel", GENERAL, 200)], 50)
        await self.say(OTHER, "Bonjour l’équipe")
        self.assertEqual(self.xp.profile(GUILD, OTHER).total_xp, 60)
        reply = await self.slash(OWNER, "xp config multiplicateurs", booster=BOOST, valeurs="booster:3")
        self.assertIn(self.text("levels.multipliers_saved", count=1), reply.text)
        self.give(MEMBER, BOOST)
        await self.say(MEMBER, "Merci pour le soutien")
        self.assertEqual(self.xp.profile(GUILD, MEMBER).total_xp, 120)

    async def test_the_multiplier_command_resolves_ids_and_refuses_strangers(self) -> None:
        reply = await self.slash(OWNER, "xp config multiplicateurs", valeurs=f"{HELPER_ROLE}:1,5 {NESTED}:0.5")
        self.assertFalse(reply.ephemeral is False and "❌" in reply.text)
        self.assertEqual({(entry.kind, entry.target_id, entry.percent) for entry in self.xp.multipliers(GUILD)}, {("role", HELPER_ROLE, 150), ("channel", NESTED, 50)})
        refused = await self.slash(OWNER, "xp config multiplicateurs", valeurs="999999:2")
        self.assertIn(self.text("levels.multiplier_unknown", target="999999"), refused.text)
        boosterless = await self.slash(OWNER, "xp config multiplicateurs", valeurs="booster:2")
        self.assertIn(self.text("levels.booster_missing"), boosterless.text)
        await self.slash(OWNER, "xp config multiplicateurs", retirer=f"<@&{HELPER_ROLE}>")
        self.assertEqual([entry.target_id for entry in self.xp.multipliers(GUILD)], [NESTED])


class VoiceXp(Base):
    def room(self, *entries: tuple[str, bool, bool]) -> None:
        self.guilds.voice = [VoiceMember(user, ROOM, robot, active) for user, active, robot in entries]

    async def test_two_active_humans_earn_xp_each_minute(self) -> None:
        self.room((MEMBER, True, False), (OTHER, True, False))
        await self.tick()
        await self.tick(61)
        for user in (MEMBER, OTHER):
            profile = self.xp.profile(GUILD, user)
            self.assertEqual((profile.total_xp, profile.voice_seconds, profile.week_voice), (10, 61, 61))

    async def test_a_muted_partner_or_a_robot_brings_minutes_without_xp(self) -> None:
        self.room((MEMBER, True, False), (OTHER, False, False))
        await self.tick()
        await self.tick(61)
        self.assertEqual((self.xp.profile(GUILD, MEMBER).total_xp, self.xp.profile(GUILD, MEMBER).voice_seconds), (0, 61))
        self.assertEqual((self.xp.profile(GUILD, OTHER).total_xp, self.xp.profile(GUILD, OTHER).voice_seconds), (0, 61))
        self.room((MEMBER, True, False), (BOT, True, True))
        await self.tick(61)
        self.assertEqual(self.xp.profile(GUILD, MEMBER).total_xp, 0)
        self.assertEqual(self.xp.profile(GUILD, BOT).voice_seconds, 0)

    async def test_long_gaps_are_capped_and_voice_can_be_turned_off(self) -> None:
        self.room((MEMBER, True, False), (OTHER, True, False))
        await self.tick()
        await self.tick(600)
        self.assertEqual(self.xp.profile(GUILD, MEMBER).voice_seconds, 120)
        self.xp.update(GUILD, voice_enabled=False)
        await self.tick(61)
        self.assertEqual(self.xp.profile(GUILD, MEMBER).total_xp, 20)
        self.assertEqual(self.xp.profile(GUILD, MEMBER).voice_seconds, 181)


class Rewards(Base):
    async def reach(self, user: str, total: int) -> None:
        await self.service.settle(self.xp.set_total(GUILD, user, total))

    async def add_tiers(self) -> None:
        await self.slash(OWNER, "xp recompenses", action="ajouter", niveau=1, role=BRONZE)
        await self.slash(OWNER, "xp recompenses", action="ajouter", niveau=2, role=SILVER)
        await self.tick()

    async def test_stacked_rewards_follow_the_level_both_ways(self) -> None:
        await self.add_tiers()
        await self.reach(MEMBER, 900)
        self.assertTrue({BRONZE, SILVER} <= set(self.guilds.members[MEMBER].role_ids))
        await self.reach(MEMBER, 300)
        held = set(self.guilds.members[MEMBER].role_ids)
        self.assertIn(BRONZE, held)
        self.assertNotIn(SILVER, held)

    async def test_replace_mode_keeps_only_the_highest_tier(self) -> None:
        await self.add_tiers()
        await self.slash(OWNER, "xp recompenses", action="mode", mode="remplacer")
        await self.reach(MEMBER, 900)
        held = set(self.guilds.members[MEMBER].role_ids)
        self.assertIn(SILVER, held)
        self.assertNotIn(BRONZE, held)

    async def test_sensitive_higher_or_undelegable_roles_are_refused_when_configured(self) -> None:
        expected = {
            SENSITIVE: self.text("permissions.auto_role_sensitive", role="Sensible", permissions="KICK_MEMBERS"),
            ABOVE: self.text("autoroles.above_bot", role="Haut"),
            VOICEY: self.text("autoroles.role_permissions_missing", role="Voix"),
        }
        for role_id, message in expected.items():
            with self.subTest(role=role_id):
                reply = await self.slash(OWNER, "xp recompenses", action="ajouter", niveau=3, role=role_id)
                self.assertTrue(reply.ephemeral)
                self.assertIn(message, reply.text)
        self.assertEqual(self.xp.rewards(GUILD), [])

    async def test_a_formula_change_recalculates_levels_and_resyncs_roles(self) -> None:
        await self.add_tiers()
        await self.reach(MEMBER, 900)
        reply = await self.slash(OWNER, "xp config general", base=1000)
        self.assertIn(self.text("levels.curve_title"), reply.text)
        self.assertEqual(self.xp.settings(GUILD).base, 300)
        done = await self.confirm(reply, "xpg:curve")
        self.assertIn(self.text("levels.curve_applied", count=1), done.text)
        self.assertEqual(self.xp.profile(GUILD, MEMBER).level, 0)
        await self.tick(16)
        held = set(self.guilds.members[MEMBER].role_ids)
        self.assertFalse({BRONZE, SILVER} & held)
        self.assertFalse(self.xp.settings(GUILD).rewards_dirty)

    async def test_a_new_tier_reaches_members_who_already_have_the_level(self) -> None:
        self.xp.set_total(GUILD, OTHER, 2000)
        await self.slash(OWNER, "xp recompenses", action="ajouter", niveau=2, role=GOLD)
        await self.tick()
        self.assertIn(GOLD, self.guilds.members[OTHER].role_ids)
        self.assertNotIn(GOLD, self.guilds.members[MEMBER].role_ids)


class Announcements(Base):
    async def level_up(self) -> None:
        self.xp.update(GUILD, gain_min=25, gain_max=25, base=10)
        await self.say(MEMBER, "Bonjour à tous")

    async def test_the_message_channel_hears_about_it_with_only_the_member_mentioned(self) -> None:
        await self.level_up()
        post = self.world.sender.posts[-1]
        self.assertEqual(post.channel_id, GENERAL)
        self.assertEqual(post.content, f"Bravo <@{MEMBER}>, vous passez au niveau 1 !")

    async def test_a_dedicated_channel_can_get_an_embed_with_a_progress_bar(self) -> None:
        reply = await self.slash(OWNER, "xp config annonces", salon=NESTED, mode="salon", style="embed")
        self.assertIn(self.text("levels.announce_mode_set", mode=self.text("levels.announce_modes.channel")), reply.text)
        await self.level_up()
        post = self.world.sender.posts[-1]
        self.assertEqual((post.channel_id, post.content), (NESTED, f"<@{MEMBER}>"))
        embed = cast("Any", post.embeds[0]).to_dict()
        self.assertEqual(embed["title"], "Niveau 1 atteint")
        self.assertIn("▰", embed["fields"][0]["value"])

    async def test_direct_message_announcements_are_plain_text(self) -> None:
        await self.slash(OWNER, "xp config annonces", mode="mp", style="embed", texte="{username} : niveau {old_level} → {level} sur {server}, {next} XP avant le suivant.")
        await self.level_up()
        self.assertEqual(self.world.sender.posts, [])
        self.assertEqual(len(self.world.sender.dms), 1)
        user, content = self.world.sender.dms[0]
        self.assertEqual(user, MEMBER)
        self.assertTrue(content.startswith("Camille : niveau 0 → 1 sur "))
        self.assertTrue(content.endswith(", 5 XP avant le suivant."))

    async def test_disabled_announcements_and_unknown_variables(self) -> None:
        refused = await self.slash(OWNER, "xp config annonces", texte="Bravo {joueur}")
        self.assertTrue(refused.ephemeral)
        self.assertIsNone(self.xp.settings(GUILD).announce_text)
        await self.slash(OWNER, "xp config annonces", mode="desactivees")
        await self.level_up()
        self.assertEqual((self.world.sender.posts, self.world.sender.dms), ([], []))
        self.assertEqual(self.xp.profile(GUILD, MEMBER).level, 1)


class RankCard(Base):
    async def test_the_rank_card_is_a_public_900_by_280_png(self) -> None:
        self.xp.set_total(GUILD, MEMBER, 1000)
        self.xp.set_total(GUILD, OTHER, 2000)
        reply = await self.slash(MEMBER, "xp rang")
        self.assertEqual(cast("dict[str, Any]", reply.calls[0][2]), {"type": "deferred_channel_message", "data": {}})
        self.assertFalse(reply.ephemeral)
        self.assertEqual(len(reply.uploads), 1)
        upload = reply.uploads[0]
        info = inspect(upload.data)
        self.assertEqual((info.width, info.height), (900, 280))
        self.assertIn("Camille", upload.description)
        self.assertIn("rang 2 sur 2", upload.description)
        self.assertEqual([":".join(custom.split(":")[1:3]) for custom in reply.custom_ids], [CLOSE_ROUTE])
        closed = await self.panels.click(MEMBER, reply.custom_ids[0])
        self.assertTrue(closed.deleted)

    async def test_the_rank_card_needs_the_system_a_human_and_attach_files(self) -> None:
        self.xp.update(GUILD, enabled=False)
        off = await self.slash(MEMBER, "xp rang")
        self.assertTrue(off.ephemeral)
        self.assertIn(self.text("levels.disabled"), off.text)
        self.xp.update(GUILD, enabled=True)
        robot = await self.slash(MEMBER, "xp rang", membre=BOT)
        self.assertIn(self.text("levels.no_bots"), robot.text)
        set_bot(self.world, Permissions.MANAGE_GUILD)
        blocked = await self.slash(MEMBER, "xp rang")
        self.assertTrue(blocked.ephemeral)
        self.assertEqual(blocked.uploads, [])


class Backgrounds(Base):
    async def test_a_colour_preview_is_public_closable_and_applied_on_click(self) -> None:
        reply = await self.slash(MEMBER, "xp fond", couleur="#5865f2")
        self.assertEqual(cast("dict[str, Any]", reply.calls[0][2]), {"type": "deferred_channel_message", "data": {}})
        self.assertEqual(len(reply.uploads), 1)
        actions = [":".join(custom.split(":")[1:3]) for custom in reply.custom_ids]
        self.assertEqual(actions, ["xpf:apply", CLOSE_ROUTE])
        self.assertIsNone(self.xp.background(GUILD, MEMBER))
        await self.confirm(reply, "xpf:apply", MEMBER)
        saved = self.xp.background(GUILD, MEMBER)
        assert saved is not None
        self.assertEqual((saved.kind, saved.value), ("color", "#5865F2"))
        await self.tick(601)
        self.assertIn((CHANNEL, PANEL_MESSAGE), self.guilds.deleted)

    async def test_links_are_checked_before_any_download(self) -> None:
        for url, key in (("http://i.imgur.com/fond.png", "levels.background_https"), ("https://evil.example/fond.png", "levels.background_host")):
            reply = await self.slash(MEMBER, "xp fond", url=url)
            self.assertTrue(reply.ephemeral, url)
            self.assertEqual(reply.uploads, [])
            self.assertIn(self.text(key, host="evil.example", hosts="i.imgur.com"), reply.text)
        self.panels.host.resolver = metadata
        private = await self.slash(MEMBER, "xp fond", url="https://i.imgur.com/meta")
        self.assertIn(self.text("levels.background_private"), private.text)
        self.assertEqual(self.fetched, [])

    async def test_an_allowed_image_is_fetched_once_then_served_from_the_cache(self) -> None:
        url = "https://i.imgur.com/fond.png"
        reply = await self.slash(MEMBER, "xp fond", url=url)
        self.assertEqual(len(reply.uploads), 1)
        await self.confirm(reply, "xpf:apply", MEMBER)
        self.world.clock.advance(20)
        card = await self.slash(MEMBER, "xp rang")
        self.assertEqual(len(card.uploads), 1)
        self.assertEqual(self.fetched, [url])

    def attached(self, data: bytes, author: str = MEMBER) -> dict[str, Any]:
        path = "/api/v1/attachments/55/download?exp=1900000000&sig=" + "ab" * 32
        self.guilds.attachments[path] = data
        return {"id": "8001", "channel_id": GENERAL, "author_id": author, "content": "", "attachments": [{"id": "55", "filename": "fond.png", "content_type": "image/png", "size": len(data), "url": path}]}

    async def test_a_slow_attachment_still_lands_publicly_after_the_automatic_defer(self) -> None:
        message = self.attached(TINY)
        self.guilds.attachment_delay = GUARD_MARGIN + 0.3
        reply = await self.menu(MEMBER, message)
        self.assertEqual(cast("dict[str, Any]", reply.calls[0][2]), {"type": "deferred_channel_message", "data": {"ephemeral": True}})
        followups = [body for method, path, body in reply.calls if method == "POST" and path.endswith("/followups")]
        self.assertEqual(len(followups), 1)
        self.assertNotEqual(cast("dict[str, Any]", followups[0]).get("ephemeral"), True)
        self.assertFalse(any(method == "PATCH" and path.endswith("/messages/@original") for method, path, _body in reply.calls))
        self.assertTrue(reply.deleted)
        self.assertEqual(len(reply.uploads), 1)
        self.assertIn("xpf:apply", [":".join(custom.split(":")[1:3]) for custom in reply.custom_ids])
        await self.tick(601)
        self.assertIn((CHANNEL, PANEL_MESSAGE), self.guilds.deleted)

    async def test_a_refusal_after_the_automatic_defer_stays_private(self) -> None:
        message = self.attached(b"pas une image")
        self.guilds.attachment_delay = GUARD_MARGIN + 0.3
        reply = await self.menu(MEMBER, message)
        self.assertEqual(cast("dict[str, Any]", reply.calls[0][2]), {"type": "deferred_channel_message", "data": {"ephemeral": True}})
        self.assertFalse(any(path.endswith("/followups") for _method, path, _body in reply.calls))
        self.assertEqual(reply.uploads, [])
        self.assertIn(self.text("kit.error_title"), reply.text)

    async def test_a_stored_link_is_checked_again_before_a_cold_download(self) -> None:
        self.xp.set_background(GUILD, MEMBER, "url", "https://i.imgur.com/fond.png", None)
        self.panels.host.resolver = metadata
        card = await self.slash(MEMBER, "xp rang")
        self.assertEqual(len(card.uploads), 1)
        self.assertEqual(self.fetched, [])
        self.panels.host.resolver = public
        self.world.clock.advance(601)
        await self.slash(MEMBER, "xp rang")
        self.assertEqual(self.fetched, ["https://i.imgur.com/fond.png"])

    async def test_an_unreadable_or_missing_image_is_refused(self) -> None:
        self.image = b"pas une image"
        unreadable = await self.slash(MEMBER, "xp fond", url="https://i.imgur.com/faux.png")
        self.assertTrue(unreadable.ephemeral)
        self.assertEqual(unreadable.uploads, [])
        self.image = None
        missing = await self.slash(MEMBER, "xp fond", url="https://i.imgur.com/absent.png")
        self.assertIn(self.text("levels.background_fetch"), missing.text)

    async def menu(self, author: str, message: dict[str, Any]) -> Reply:
        return await self.panels.message_menu(author, "Fond de carte XP", message)

    async def test_an_attachment_of_your_own_becomes_the_background(self) -> None:
        message = self.attached(TINY)
        foreign = await self.menu(OTHER, message)
        self.assertIn(self.text("levels.background_not_yours"), foreign.text)
        reply = await self.menu(MEMBER, message)
        self.assertEqual(len(reply.uploads), 1)
        await self.confirm(reply, "xpf:apply", MEMBER)
        saved = self.xp.background(GUILD, MEMBER)
        assert saved is not None and saved.image is not None
        self.assertEqual((saved.kind, saved.value), ("image", "fond.png"))
        self.assertEqual((inspect(saved.image).width, inspect(saved.image).height), (450, 140))
        empty = await self.menu(MEMBER, {**message, "attachments": []})
        self.assertIn(self.text("levels.background_no_image"), empty.text)

    async def test_an_image_marked_spoiler_never_becomes_a_public_background(self) -> None:
        message = self.attached(TINY)
        veiled = {**message, "attachments": [{**message["attachments"][0], "spoiler": True}]}
        refused = await self.menu(MEMBER, veiled)
        self.assertIn(self.text("levels.background_spoiler"), refused.text)
        self.assertEqual(refused.uploads, [])
        self.assertIsNone(self.xp.background(GUILD, MEMBER))
        whole = await self.menu(MEMBER, {**message, "spoiler": True})
        self.assertIn(self.text("levels.background_spoiler"), whole.text)
        self.assertEqual(whole.uploads, [])
        mixed = {**message, "attachments": [{**message["attachments"][0], "id": "54", "filename": "fin.png", "spoiler": True}, message["attachments"][0]]}
        chosen = await self.menu(MEMBER, mixed)
        self.assertEqual(len(chosen.uploads), 1)
        await self.confirm(chosen, "xpf:apply", MEMBER)
        saved = self.xp.background(GUILD, MEMBER)
        assert saved is not None
        self.assertEqual(saved.value, "fond.png")

    async def test_only_administrators_reset_someone_else(self) -> None:
        self.xp.set_background(GUILD, MEMBER, "color", "#112233", None)
        refused = await self.slash(OTHER, "xp fond", reinitialiser=True, membre=MEMBER)
        self.assertTrue(refused.ephemeral)
        self.assertIsNotNone(self.xp.background(GUILD, MEMBER))
        done = await self.slash(OWNER, "xp fond", reinitialiser=True, membre=MEMBER)
        self.assertIn(self.text("levels.background_reset", member=f"<@{MEMBER}>"), done.text)
        self.assertIsNone(self.xp.background(GUILD, MEMBER))


class Leaderboards(Base):
    def seed(self, count: int) -> list[str]:
        users: list[str] = []
        for index in range(count):
            user = str(5000 + index)
            self.guilds.members[user] = MemberInfo(user, f"Membre {index}", (), None, False)
            self.xp.grant(GUILD, user, (index + 1) * 100, messages=count - index, voice_seconds=60 * index, now=self.world.clock())
            users.append(user)
        return users

    async def test_pages_and_filters_change_in_place(self) -> None:
        users = self.seed(12)
        first = await self.slash(OWNER, "xp classement")
        self.assertTrue(first.ephemeral)
        lines = first.embeds[0]["description"].split("\n")
        self.assertEqual(len(lines), 10)
        self.assertIn(f"<@{users[11]}>", lines[0])
        self.assertIn("niveau", lines[0])
        second = await self.panels.click(OWNER, first.button(self.text("kit.next"))["custom_id"])
        self.assertEqual(second.kind, "update_message")
        self.assertIn(f"<@{users[0]}>", second.embeds[0]["description"])
        by_messages = await self.panels.click(OWNER, first.control("xpc:kind")["custom_id"], ["messages"])
        self.assertIn(f"<@{users[0]}>", by_messages.embeds[0]["description"].split("\n")[0])
        by_voice = await self.panels.click(OWNER, first.control("xpc:kind")["custom_id"], ["vocal"])
        self.assertIn("11 min", by_voice.embeds[0]["description"].split("\n")[0])
        self.assertIn(self.text("levels.board_you_none"), first.text)

    async def test_the_weekly_board_forgets_last_week_and_left_members(self) -> None:
        self.xp.grant(GUILD, OTHER, 500, now=self.world.clock())
        self.world.clock.advance(8 * 86_400)
        self.xp.grant(GUILD, MEMBER, 100, now=self.world.clock())
        week = await self.slash(OWNER, "xp classement", periode="semaine")
        self.assertIn(f"<@{MEMBER}>", week.text)
        self.assertNotIn(f"<@{OTHER}>", week.text)
        total = await self.slash(OWNER, "xp classement", periode="total")
        self.assertIn(f"<@{OTHER}>", total.text)
        await self.panels.events.member_left(MemberLeave(GUILD, OTHER))
        self.world.clock.advance(6)
        gone = await self.slash(OWNER, "xp classement")
        self.assertNotIn(f"<@{OTHER}>", gone.text)

    async def test_the_auto_board_is_edited_at_most_every_five_minutes_and_only_on_change(self) -> None:
        self.xp.grant(GUILD, MEMBER, 100, now=self.world.clock())
        await self.slash(OWNER, "xp config classement-auto", salon=GENERAL)
        boards = [post for post in self.world.sender.posts if post.channel_id == GENERAL]
        self.assertEqual(len(boards), 1)
        self.xp.grant(GUILD, OTHER, 500, now=self.world.clock())
        await self.tick(61)
        self.assertEqual(self.world.sender.edits, [])
        await self.tick(250)
        self.assertEqual(len(self.world.sender.edits), 1)
        self.assertIn(f"<@{OTHER}>", cast("Any", self.world.sender.edits[0].embeds[0]).to_dict()["description"].split("\n")[0])
        await self.tick(400)
        self.assertEqual(len(self.world.sender.edits), 1)


class Administration(Base):
    async def test_adding_and_removing_xp_needs_a_confirmation_and_never_goes_below_zero(self) -> None:
        reply = await self.slash(OWNER, "xp add", membre=MEMBER, quantite=500)
        self.assertEqual(self.xp.profile(GUILD, MEMBER).total_xp, 0)
        await self.confirm(reply, "xpa:add")
        self.assertEqual((self.xp.profile(GUILD, MEMBER).total_xp, self.xp.profile(GUILD, MEMBER).level), (500, 1))
        self.assertEqual(self.xp.profile(GUILD, MEMBER).week_xp, 0)
        removal = await self.slash(OWNER, "xp add", membre=MEMBER, quantite=-800)
        await self.confirm(removal, "xpa:add")
        self.assertEqual(self.xp.profile(GUILD, MEMBER).total_xp, 0)

    async def test_setting_by_xp_or_by_level(self) -> None:
        by_level = await self.slash(OWNER, "xp set", membre=MEMBER, niveau=3)
        await self.confirm(by_level, "xpa:set")
        self.assertEqual((self.xp.profile(GUILD, MEMBER).total_xp, self.xp.profile(GUILD, MEMBER).level), (1800, 3))
        by_xp = await self.slash(OWNER, "xp set", membre=MEMBER, xp=299)
        await self.confirm(by_xp, "xpa:set")
        self.assertEqual(self.xp.profile(GUILD, MEMBER).level, 0)
        both = await self.slash(OWNER, "xp set", membre=MEMBER, xp=10, niveau=2)
        self.assertIn(self.text("levels.set_choose"), both.text)
        negative = await self.slash(OWNER, "xp set", membre=MEMBER, xp=-5)
        self.assertTrue(negative.ephemeral)
        self.assertEqual(self.xp.profile(GUILD, MEMBER).total_xp, 299)

    async def test_resetting_a_member_then_the_whole_server(self) -> None:
        self.xp.set_total(GUILD, MEMBER, 900)
        self.xp.set_total(GUILD, OTHER, 400)
        member = await self.slash(OWNER, "xp reset", membre=MEMBER)
        await self.confirm(member, "xpa:reset")
        self.assertEqual(self.xp.profile(GUILD, MEMBER).total_xp, 0)
        everyone = await self.slash(OWNER, "xp reset")
        self.assertIn(self.text("levels.wipe_body", count=1), everyone.text)
        done = await self.confirm(everyone, "xpa:wipe")
        self.assertIn(self.text("levels.wiped", count=1), done.text)
        self.assertEqual(self.xp.profile(GUILD, OTHER).total_xp, 0)

    async def test_erasing_the_server_data_removes_every_levels_table(self) -> None:
        self.xp.grant(GUILD, MEMBER, 900, messages=3)
        self.xp.set_multipliers(GUILD, [Multiplier("role", HELPER_ROLE, 150)], 50)
        self.xp.set_exclusions(GUILD, "channel", [NESTED])
        self.xp.set_reward(GUILD, 2, SILVER)
        self.xp.set_background(GUILD, MEMBER, "color", "#112233", None)
        self.assertGreaterEqual(self.world.store.guild_row_count(GUILD), 6)
        self.world.store.erase_guild(GUILD)
        self.assertEqual(self.world.store.guild_row_count(GUILD), 0)

    async def test_a_transfer_moves_xp_messages_and_voice(self) -> None:
        self.xp.grant(GUILD, MEMBER, 900, messages=4, voice_seconds=120)
        self.xp.grant(GUILD, OTHER, 100)
        same = await self.slash(OWNER, "xp transfer", source=MEMBER, cible=MEMBER)
        self.assertIn(self.text("levels.transfer_same"), same.text)
        reply = await self.slash(OWNER, "xp transfer", source=MEMBER, cible=OTHER)
        await self.confirm(reply, "xpa:move")
        moved = self.xp.profile(GUILD, OTHER)
        self.assertEqual((moved.total_xp, moved.messages, moved.voice_seconds, moved.level), (1000, 4, 120, 2))
        self.assertEqual(self.xp.profile(GUILD, MEMBER).total_xp, 0)

    async def test_members_without_manage_guild_cannot_administer(self) -> None:
        refused = await self.slash(MEMBER, "xp add", membre=OTHER, quantite=50)
        self.assertTrue(refused.ephemeral)
        reply = await self.slash(OWNER, "xp add", membre=OTHER, quantite=50)
        await self.panels.click(MEMBER, reply.control("xpa:add")["custom_id"])
        self.assertEqual(self.xp.profile(GUILD, OTHER).total_xp, 0)


class ConfigPanels(Base):
    def resolves(self, custom_id: str) -> bool:
        parts = custom_id.split(":")
        key = ":".join(parts[1:3])
        if parts[0] == "nexp":
            return key in self.panels.registry.public_route_names
        return key in self.panels.registry.route_names or key == CLOSE_ROUTE

    async def test_every_levels_control_leads_to_a_route(self) -> None:
        self.xp.set_total(GUILD, MEMBER, 900)
        self.xp.set_multipliers(GUILD, [Multiplier("role", HELPER_ROLE, 150)], 50)
        self.xp.set_reward(GUILD, 2, SILVER)
        seen: list[str] = []
        commands: list[tuple[str, dict[str, object]]] = [
            ("xp config general", {}),
            ("xp config vocal", {}),
            ("xp config multiplicateurs", {}),
            ("xp config exclusions", {"action": "voir"}),
            ("xp config annonces", {}),
            ("xp config classement-auto", {"salon": GENERAL}),
            ("xp recompenses", {"action": "voir"}),
            ("xp classement", {}),
            ("xp add", {"membre": MEMBER, "quantite": 5}),
            ("xp set", {"membre": MEMBER, "niveau": 1}),
            ("xp reset", {}),
            ("xp transfer", {"source": MEMBER, "cible": OTHER}),
            ("xp config general", {"formule": "exponentielle"}),
        ]
        for path, options in commands:
            self.world.clock.advance(31)
            reply = await self.slash(OWNER, path, **options)
            self.assertTrue(reply.custom_ids, path)
            seen.extend(reply.custom_ids)
        home = await self.slash(OWNER, "config voir")
        for section in ("niveaux", "multiplicateurs", "recompenses", "annonces"):
            self.assertIn(section, home.option_values("cfg:open"))
            opened = await self.panels.click(OWNER, home.control("cfg:open")["custom_id"], [section])
            self.assertTrue(opened.custom_ids, section)
            seen.extend(opened.custom_ids)
        unresolved = [custom for custom in seen if not self.resolves(custom)]
        self.assertEqual(unresolved, [])

    async def test_the_formula_form_previews_the_curve_before_applying(self) -> None:
        home = await self.slash(OWNER, "xp config general")
        form = await self.panels.click(OWNER, home.control("xpg:formform")["custom_id"])
        self.assertEqual(form.kind, "modal")
        modal_id = str(form.body["custom_id"])
        preview = await self.panels.submit(OWNER, modal_id, {"formule": "exponentielle", "base": "500", "facteur": "1,5"})
        self.assertIn(self.text("levels.curve_compare", level=1, before="300", after="500"), preview.text)
        self.assertEqual(self.xp.settings(GUILD).formula, "linear")
        await self.confirm(preview, "xpg:curve")
        settings = self.xp.settings(GUILD)
        self.assertEqual((settings.formula, settings.base, settings.factor_pct), ("exponential", 500, 150))
        bad = await self.panels.submit(OWNER, modal_id, {"formule": "exponentielle", "base": "500", "facteur": "2,5"})
        self.assertIn(self.text("levels.factor_range", minimum="1", maximum="2"), bad.text)

    async def test_section_menus_edit_exclusions_booster_and_rewards_in_place(self) -> None:
        home = await self.slash(OWNER, "config voir")
        section = await self.panels.click(OWNER, home.control("cfg:open")["custom_id"], ["multiplicateurs"])
        await self.panels.click(OWNER, section.control("xpm:exch")["custom_id"], [GENERAL, CATEGORY])
        await self.panels.click(OWNER, section.control("xpm:exrole")["custom_id"], [HELPER_ROLE])
        await self.panels.click(OWNER, section.control("xpm:booster")["custom_id"], [BOOST])
        exclusions = self.xp.exclusions(GUILD)
        self.assertEqual((exclusions.channels, exclusions.roles), (frozenset({GENERAL, CATEGORY}), frozenset({HELPER_ROLE})))
        self.assertEqual(self.xp.settings(GUILD).booster_role_id, BOOST)
        form = await self.panels.click(OWNER, section.control("xpm:form")["custom_id"])
        saved = await self.panels.submit(OWNER, str(form.body["custom_id"]), {"valeurs": f"<@&{BOOST}>:2 booster:1,5"})
        self.assertIn(self.text("levels.multipliers_saved", count=2), saved.text)
        rewards = await self.panels.click(OWNER, home.control("cfg:open")["custom_id"], ["recompenses"])
        level_form = await self.panels.click(OWNER, rewards.control("xpr:pick")["custom_id"], [GOLD])
        self.assertEqual(level_form.kind, "modal")
        await self.panels.submit(OWNER, str(level_form.body["custom_id"]), {"niveau": "4"})
        self.assertEqual(self.xp.rewards(GUILD), [Reward(4, GOLD)])
        refused_form = await self.panels.click(OWNER, rewards.control("xpr:pick")["custom_id"], [SENSITIVE])
        refused = await self.panels.submit(OWNER, str(refused_form.body["custom_id"]), {"niveau": "5"})
        self.assertTrue(refused.ephemeral)
        self.assertEqual(self.xp.rewards(GUILD), [Reward(4, GOLD)])

    async def test_the_diagnostic_names_the_missing_voice_intent_and_the_levels_module(self) -> None:
        self.panels.host.intents = lambda: REQUESTED_INTENTS & ~Intents.GUILD_VOICE_STATES
        home = await self.slash(OWNER, "config voir")
        missing = await self.panels.click(OWNER, home.control("cfg:open")["custom_id"], ["diagnostic"])
        self.assertIn(self.text("diagnostic.no_voice_states"), missing.text)
        self.assertIn(self.text("diagnostic.levels"), missing.text)
        self.panels.host.intents = lambda: REQUESTED_INTENTS
        present = await self.panels.click(OWNER, home.control("cfg:open")["custom_id"], ["diagnostic"])
        self.assertNotIn(self.text("diagnostic.no_voice_states"), present.text)

    async def test_the_announcement_test_is_an_ephemeral_sample(self) -> None:
        home = await self.slash(OWNER, "xp config annonces")
        sample = await self.panels.click(OWNER, home.control("xpn:test")["custom_id"])
        self.assertTrue(sample.ephemeral)
        self.assertIn("vous passez au niveau 1", sample.text)
        self.assertEqual(self.world.sender.posts, [])
