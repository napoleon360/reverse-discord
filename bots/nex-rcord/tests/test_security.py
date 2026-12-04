from __future__ import annotations

import random
import unittest
from typing import Any, cast

from rcord_bot import ActionRowBuilder, AttachmentBuilder, Permissions
from rcord_bot.constants import RCORD_EPOCH_MS

from nex_rcord.core.captcha import new_code, text_challenge
from nex_rcord.core.commands import CLOSE_ROUTE
from nex_rcord.core.events import MemberJoin, join_event, leave_event
from nex_rcord.core.guilds import AuditEntry, MemberInfo, Overwrite
from nex_rcord.core.security_store import SecurityStore
from nex_rcord.core.welcome_store import WelcomeStore

from .slash import Panels
from .support import BOT_ROLE, CHIEF, GENERAL, GUILD, LOGS, NESTED, OTHER, OWNER, PRIVATE, THREAD_PARENT, VERIFY, Post, World, role

SEED = 51
UNVERIFIED = "3010"
VERIFIED = "3011"
QUARANTINE = "3012"
MANAGER = "3020"
NEWCOMER = "1100"
SEND = Permissions.SEND_MESSAGES


def give_bot(world: World, bits: int) -> None:
    world.guilds.role_list = [role(BOT_ROLE, "Nex", 5, entry["permissions"] | bits) if entry["id"] == BOT_ROLE else entry for entry in world.guilds.role_list]


def fresh_id(world: World, salt: int) -> str:
    return str(((int(world.clock() * 1000) - RCORD_EPOCH_MS) << 22) | salt)


async def payload_of(post: Post) -> tuple[str, bytes, str | None]:
    prepared = await AttachmentBuilder.of(post.files[0]).prepare()
    return prepared.name, prepared.data, prepared.description


def ids_of(post: Post) -> list[str]:
    found: list[str] = []
    for row in post.components:
        data = row.to_dict() if isinstance(row, ActionRowBuilder) else dict(row)
        for component in cast("list[dict[str, Any]]", data.get("components", [])):
            if "custom_id" in component:
                found.append(str(component["custom_id"]))
    return found


class Base(unittest.IsolatedAsyncioTestCase):
    def setUp(self) -> None:
        self.panels = Panels(randomness=random.Random(SEED))
        self.world = self.panels.world
        self.guilds = self.world.guilds
        self.security = SecurityStore(self.world.store)
        self.welcome = WelcomeStore(self.world.store)
        self.world.store.update_settings(GUILD, log_channel_id=LOGS)
        self.guilds.role_list.extend([role(UNVERIFIED, "Non vérifié", 3), role(VERIFIED, "Vérifié", 4), role(QUARANTINE, "Quarantaine", 3), role(MANAGER, "Gestion", 3, Permissions.MANAGE_CHANNELS)])
        give_bot(self.world, Permissions.MANAGE_GUILD | Permissions.MANAGE_ROLES)

    def tearDown(self) -> None:
        self.panels.close()

    async def join(self, user_id: str, name: str = "nouveau") -> MemberJoin:
        self.guilds.members[user_id] = MemberInfo(user_id, name, (), None, False)
        event = join_event({"guild_id": GUILD, "user": {"id": user_id, "username": name, "display_name": name.title(), "avatar_url": None, "bot": False}})
        assert event is not None
        await self.panels.events.member_joined(event)
        return event

    async def leave(self, user_id: str) -> None:
        self.guilds.members.pop(user_id, None)
        event = leave_event({"guild_id": GUILD, "user_id": user_id})
        assert event is not None
        await self.panels.events.member_left(event)

    def posts_in(self, channel: str) -> list[Post]:
        return [post for post in self.world.sender.posts if post.channel_id == channel]

    def greet_in_general(self) -> None:
        self.welcome.update_welcome(GUILD, join_enabled=True, join_channel_id=GENERAL, leave_enabled=True, leave_channel_id=GENERAL)


class AntiRaid(Base):
    def everyone_denies_send(self) -> set[str]:
        return {channel for (channel, target), entry in self.guilds.overwrite_map.items() if target == GUILD and entry.deny & SEND}

    async def test_a_raid_locks_public_channels_and_the_timer_restores_them(self) -> None:
        self.guilds.overwrite_map[(GENERAL, GUILD)] = Overwrite(GENERAL, GUILD, "role", Permissions.ADD_REACTIONS, 0)
        before = dict(self.guilds.overwrite_map)
        self.security.update(GUILD, raid_enabled=True, raid_joins=3, raid_window_secs=10, raid_unlock_minutes=5)
        for index in range(3):
            await self.join(f"11{index:02d}")
            self.world.clock.advance(1)
        self.assertIsNotNone(self.security.lockdown(GUILD))
        self.assertEqual(self.everyone_denies_send(), {GENERAL, VERIFY, THREAD_PARENT, NESTED})
        self.assertEqual(self.guilds.overwrite_map[(PRIVATE, GUILD)], before[(PRIVATE, GUILD)])
        self.assertEqual(self.guilds.overwrite_map[(GENERAL, GUILD)].allow, Permissions.ADD_REACTIONS)
        self.assertEqual(len(self.posts_in(LOGS)), 1)
        self.world.clock.advance(5 * 60)
        await self.panels.events.tick()
        self.assertIsNone(self.security.lockdown(GUILD))
        self.assertEqual(self.guilds.overwrite_map, before)
        self.assertEqual(len(self.posts_in(LOGS)), 2)

    async def test_the_log_channel_stays_open_for_the_alert(self) -> None:
        del self.guilds.overwrite_map[(LOGS, GUILD)]
        self.security.update(GUILD, raid_enabled=True, raid_joins=2, raid_window_secs=10)
        await self.join("1100")
        await self.join("1101")
        self.assertNotIn(LOGS, self.everyone_denies_send())
        self.assertIn(GENERAL, self.everyone_denies_send())

    async def test_the_verification_channel_stays_open_during_a_raid(self) -> None:
        self.security.update(GUILD, raid_enabled=True, raid_joins=2, raid_window_secs=10, captcha_channel_id=GENERAL)
        await self.join("1100")
        await self.join("1101")
        self.assertNotIn(GENERAL, self.everyone_denies_send())

    async def test_spaced_joins_do_not_trigger_the_lock(self) -> None:
        self.security.update(GUILD, raid_enabled=True, raid_joins=3, raid_window_secs=10)
        for index in range(4):
            await self.join(f"11{index:02d}")
            self.world.clock.advance(6)
        self.assertIsNone(self.security.lockdown(GUILD))
        self.assertEqual(self.everyone_denies_send(), set())

    async def test_raid_joins_are_neither_welcomed_nor_seen_off(self) -> None:
        self.greet_in_general()
        self.security.update(GUILD, raid_enabled=True, raid_joins=3, raid_window_secs=10)
        for index in range(4):
            await self.join(f"11{index:02d}")
        self.assertEqual(len(self.posts_in(GENERAL)), 2)
        await self.leave("1103")
        await self.leave("1102")
        self.assertEqual(len(self.posts_in(GENERAL)), 2)
        await self.leave("1100")
        self.assertEqual(len(self.posts_in(GENERAL)), 3)

    async def test_a_moderator_lifts_the_lock_from_slash(self) -> None:
        self.security.update(GUILD, raid_enabled=True, raid_joins=2, raid_window_secs=10)
        await self.join("1100")
        await self.join("1101")
        self.assertNotEqual(self.everyone_denies_send(), set())
        reply = await self.panels.slash(OWNER, "config antiraid lever")
        self.assertTrue(reply.ephemeral)
        self.assertIsNone(self.security.lockdown(GUILD))
        self.assertEqual(self.everyone_denies_send(), set())
        again = await self.panels.slash(OWNER, "config antiraid lever")
        self.assertIn(self.world.catalog.text("fr", "raid.not_active"), again.text)

    async def test_too_young_accounts_are_kicked_without_welcome_or_farewell(self) -> None:
        self.greet_in_general()
        self.security.update(GUILD, account_age_days=7)
        young = fresh_id(self.world, 1)
        await self.join(young)
        self.assertIn("kick", [call[0] for call in self.guilds.calls if len(call) > 1 and call[1] == young])
        await self.leave(young)
        self.assertEqual(self.posts_in(GENERAL), [])
        await self.join("1100")
        self.assertEqual(len(self.posts_in(GENERAL)), 1)

    async def test_too_young_accounts_can_be_quarantined(self) -> None:
        reply = await self.panels.slash(OWNER, "config antiraid regler", age_compte=3, action_jeune="quarantaine")
        self.assertIn(self.world.catalog.text("fr", "raid.quarantine_needs_role"), reply.text)
        await self.panels.slash(OWNER, "config antiraid regler", age_compte=3, action_jeune="quarantaine", role_quarantaine=QUARANTINE)
        young = fresh_id(self.world, 2)
        await self.join(young)
        self.assertEqual(self.guilds.members[young].role_ids, (QUARANTINE,))
        self.assertNotIn(("kick", young), [call[:2] for call in self.guilds.calls])

    async def test_a_sensitive_quarantine_role_is_refused(self) -> None:
        reply = await self.panels.slash(OWNER, "config antiraid regler", role_quarantaine=MANAGER)
        self.assertTrue(reply.ephemeral)
        self.assertIsNone(self.security.settings(GUILD).quarantine_role_id)


class AntiNuke(Base):
    async def arm(self) -> None:
        self.guilds.audit.append(AuditEntry("90", OTHER, "1", "channel_delete", 1))
        await self.panels.slash(OWNER, "config antinuke", actif=True, seuil=3, secondes=30)

    def burst(self, actor: str, action: str, count: int, start: int = 100) -> None:
        for index in range(count):
            self.guilds.audit.append(AuditEntry(str(start + index), actor, str(500 + index), action, int(self.world.clock()) + index))

    async def poll(self) -> None:
        self.world.clock.advance(11)
        await self.panels.events.tick()

    def removed(self, user_id: str) -> list[str]:
        return [call[2] for call in self.guilds.calls if call[0] == "remove_role" and call[1] == user_id]

    async def test_mass_deletions_strip_dangerous_roles_and_alert_the_owner(self) -> None:
        give_bot(self.world, Permissions.MANAGE_CHANNELS)
        self.guilds.members[OTHER] = MemberInfo(OTHER, "Dominique", ("3004", MANAGER), None, False)
        await self.arm()
        self.burst(OTHER, "channel_delete", 3)
        await self.poll()
        self.assertEqual(self.removed(OTHER), [MANAGER])
        self.assertEqual(len(self.posts_in(LOGS)), 1)
        self.assertEqual([user for user, _text in self.world.sender.dms], [OWNER])
        self.burst(OTHER, "role_delete", 3, 200)
        await self.poll()
        self.assertEqual(len(self.world.sender.dms), 1)

    async def test_the_old_audit_log_and_small_bursts_are_ignored(self) -> None:
        self.guilds.members[OTHER] = MemberInfo(OTHER, "Dominique", (MANAGER,), None, False)
        self.burst(OTHER, "channel_delete", 5, 10)
        await self.arm()
        self.burst(OTHER, "channel_delete", 2)
        self.burst(OTHER, "message_delete", 5, 300)
        await self.poll()
        self.assertEqual(self.removed(OTHER), [])
        self.assertEqual(self.world.sender.dms, [])

    async def test_trusted_members_the_owner_and_nex_are_never_targeted(self) -> None:
        self.guilds.members[OTHER] = MemberInfo(OTHER, "Dominique", (MANAGER,), None, False)
        await self.arm()
        await self.panels.slash(OWNER, "config antinuke", confiance=OTHER)
        self.burst(OTHER, "channel_create", 4)
        self.burst(OWNER, "channel_create", 4, 200)
        self.burst("1002", "webhook_create", 4, 300)
        await self.poll()
        self.assertEqual([call for call in self.guilds.calls if call[0] == "remove_role"], [])
        self.assertEqual(self.world.sender.dms, [])

    async def test_roles_above_nex_are_reported_as_kept(self) -> None:
        await self.arm()
        self.burst(CHIEF, "role_create", 3)
        await self.poll()
        self.assertEqual(self.removed(CHIEF), [])
        self.assertIn("Chefs", self.world.sender.dms[0][1])

    async def test_a_role_whose_permissions_nex_lacks_is_kept_and_reported(self) -> None:
        self.guilds.members[OTHER] = MemberInfo(OTHER, "Dominique", (MANAGER,), None, False)
        await self.arm()
        self.burst(OTHER, "channel_delete", 3)
        await self.poll()
        self.assertEqual(self.removed(OTHER), [])
        self.assertEqual(self.guilds.members[OTHER].role_ids, (MANAGER,))
        self.assertIn("Gestion", self.world.sender.dms[0][1])
        self.assertIn("Gestion", str(cast("Any", self.posts_in(LOGS)[0].embeds[0]).to_dict()))

    async def test_the_panel_explains_what_nex_needs_to_strip_a_role(self) -> None:
        reply = await self.panels.slash(OWNER, "config antinuke")
        self.assertIn(self.world.catalog.text("fr", "nuke.strip_rule"), reply.text)

    async def test_an_unreadable_audit_log_is_reported_once(self) -> None:
        await self.arm()
        self.guilds.failing.add("audit_entries")
        await self.poll()
        await self.poll()
        self.assertEqual(self.world.sender.dms, [])


class Captcha(Base):
    def setUp(self) -> None:
        super().setUp()
        self.mirror = random.Random(SEED)

    def next_code(self) -> str:
        code = new_code(self.mirror)
        self.mirror.getrandbits(64)
        return code

    async def arm(self, **extra: object) -> None:
        await self.panels.slash(OWNER, "config captcha", salon=VERIFY, role_non_verifie=UNVERIFIED, role_verifie=VERIFIED, actif=True, **extra)
        self.assertTrue(self.security.settings(GUILD).captcha_enabled)

    async def say(self, author: str, content: str, message_id: str) -> str:
        outcomes = await self.panels.pipeline.process(cast("Any", {"id": message_id, "channel_id": VERIFY, "guild_id": GUILD, "author_id": author, "content": content}))
        return outcomes[-1].status

    async def test_activation_needs_a_channel_and_a_role(self) -> None:
        reply = await self.panels.slash(OWNER, "config captcha", actif=True)
        self.assertIn(self.world.catalog.text("fr", "captcha.needs_channel"), reply.text)
        reply = await self.panels.slash(OWNER, "config captcha", salon=VERIFY, actif=True)
        self.assertIn(self.world.catalog.text("fr", "captcha.needs_role"), reply.text)
        self.assertFalse(self.security.settings(GUILD).captcha_enabled)
        reply = await self.panels.slash(OWNER, "config captcha", role_non_verifie=MANAGER)
        self.assertIsNone(self.security.settings(GUILD).captcha_unverified_role_id)

    async def test_the_challenge_is_a_png_in_the_channel_and_never_spells_the_code(self) -> None:
        await self.arm()
        await self.join(NEWCOMER)
        code = self.next_code()
        posts = self.posts_in(VERIFY)
        self.assertEqual(len(posts), 1)
        name, data, description = await payload_of(posts[0])
        self.assertTrue(data.startswith(b"\x89PNG\r\n\x1a\n"))
        for text in (posts[0].content, name, description or "", " ".join(ids_of(posts[0]))):
            self.assertNotIn(code, text.upper())
        self.assertEqual(self.guilds.members[NEWCOMER].role_ids, (UNVERIFIED,))
        self.assertIsNotNone(self.security.challenge(GUILD, NEWCOMER))

    async def test_typing_the_code_verifies_and_only_then_welcomes(self) -> None:
        self.greet_in_general()
        await self.arm()
        await self.join(NEWCOMER)
        code = self.next_code()
        self.assertEqual(self.posts_in(GENERAL), [])
        self.assertEqual(await self.say(NEWCOMER, "ZZZZZZ", "70001"), "blocked")
        self.assertIn((VERIFY, "70001"), self.guilds.deleted)
        self.assertIn(self.world.catalog.text("fr", "captcha.typed_wrong", member=f"<@{NEWCOMER}>", remaining=2), self.posts_in(VERIFY)[-1].content)
        self.assertEqual(await self.say(NEWCOMER, code.lower(), "70002"), "blocked")
        self.assertEqual(self.guilds.members[NEWCOMER].role_ids, (VERIFIED,))
        self.assertIsNone(self.security.challenge(GUILD, NEWCOMER))
        self.assertEqual(len(self.posts_in(GENERAL)), 1)
        self.assertEqual(self.security.settings(GUILD).captcha_passed, 1)
        self.assertEqual(await self.say(OTHER, "bonjour", "70003"), "ok")

    async def test_the_button_opens_a_form_that_only_its_owner_can_use(self) -> None:
        await self.arm()
        await self.join(NEWCOMER)
        code = self.next_code()
        answer, alternative = ids_of(self.posts_in(VERIFY)[0])
        stranger = await self.panels.click(OTHER, answer)
        self.assertTrue(stranger.ephemeral)
        self.assertIn(self.world.catalog.text("fr", "captcha.not_yours"), stranger.text)
        form = await self.panels.click(NEWCOMER, answer)
        self.assertEqual(form.kind, "modal")
        done = await self.panels.submit(NEWCOMER, str(form.body["custom_id"]), {"reponse": code})
        self.assertTrue(done.ephemeral)
        self.assertIn(self.world.catalog.text("fr", "captcha.passed_title"), done.text)
        self.assertEqual(self.guilds.members[NEWCOMER].role_ids, (VERIFIED,))
        self.assertTrue(alternative.endswith(NEWCOMER))

    async def test_the_accessible_question_differs_from_the_image_and_can_be_turned_off(self) -> None:
        await self.arm()
        await self.join(NEWCOMER)
        code = self.next_code()
        alternative = ids_of(self.posts_in(VERIFY)[0])[1]
        question = text_challenge(self.world.catalog, "fr", self.mirror)
        shown = await self.panels.click(NEWCOMER, alternative)
        self.assertTrue(shown.ephemeral)
        self.assertEqual(shown.uploads, [])
        self.assertIn(question.question, shown.text)
        self.assertNotIn(code, shown.text.upper())
        self.assertEqual(await self.say(NEWCOMER, code, "70010"), "blocked")
        self.assertIsNotNone(self.security.challenge(GUILD, NEWCOMER))
        self.assertEqual(await self.say(NEWCOMER, question.canonical, "70011"), "blocked")
        self.assertIsNone(self.security.challenge(GUILD, NEWCOMER))
        self.assertEqual(self.guilds.members[NEWCOMER].role_ids, (VERIFIED,))
        await self.panels.slash(OWNER, "config captcha", alternative=False)
        await self.join("1101")
        self.assertEqual(len(ids_of(self.posts_in(VERIFY)[-1])), 1)
        refused = await self.panels.click("1101", alternative.replace(NEWCOMER, "1101"))
        self.assertIn(self.world.catalog.text("fr", "captcha.alt_disabled"), refused.text)

    async def test_the_last_wrong_answer_kicks_quietly(self) -> None:
        self.greet_in_general()
        await self.arm(essais=2)
        await self.join(NEWCOMER)
        self.assertEqual(await self.say(NEWCOMER, "AAAAAA", "70020"), "blocked")
        self.assertEqual(await self.say(NEWCOMER, "BBBBBB", "70021"), "blocked")
        self.assertIn(("kick", NEWCOMER), [call[:2] for call in self.guilds.calls])
        await self.leave(NEWCOMER)
        self.assertEqual(self.posts_in(GENERAL), [])
        settings = self.security.settings(GUILD)
        self.assertEqual((settings.captcha_failed, settings.captcha_kicked), (1, 1))

    async def test_an_expired_challenge_kicks_after_two_minutes(self) -> None:
        await self.arm()
        await self.join(NEWCOMER)
        self.world.clock.advance(60)
        await self.panels.events.tick()
        self.assertIsNotNone(self.security.challenge(GUILD, NEWCOMER))
        self.world.clock.advance(61)
        await self.panels.events.tick()
        self.assertIsNone(self.security.challenge(GUILD, NEWCOMER))
        self.assertIn(("kick", NEWCOMER), [call[:2] for call in self.guilds.calls])

    async def test_leaving_drops_the_challenge(self) -> None:
        await self.arm()
        await self.join(NEWCOMER)
        await self.leave(NEWCOMER)
        self.assertIsNone(self.security.challenge(GUILD, NEWCOMER))
        self.world.clock.advance(200)
        await self.panels.events.tick()
        self.assertNotIn(("kick", NEWCOMER), [call[:2] for call in self.guilds.calls])

    async def test_setup_hides_the_channel_and_needs_only_manage_roles(self) -> None:
        await self.arm()
        home = await self.panels.slash(OWNER, "config captcha")
        done = await self.panels.click(OWNER, home.control("cp:setup")["custom_id"])
        self.assertNotIn("❌", done.text)
        self.assertTrue(self.guilds.overwrite_map[(VERIFY, GUILD)].deny & Permissions.VIEW_CHANNEL)
        self.assertTrue(self.guilds.overwrite_map[(VERIFY, UNVERIFIED)].allow & Permissions.VIEW_CHANNEL)
        self.assertTrue(self.guilds.overwrite_map[(VERIFY, "1002")].allow & Permissions.ATTACH_FILES)
        order = [call[2] for call in self.guilds.calls if call[0] == "set_overwrite" and call[1] == VERIFY]
        self.assertEqual(order, ["1002", UNVERIFIED, GUILD])


class EveryControlLeadsSomewhere(Base):
    def resolves(self, custom_id: str) -> bool:
        parts = custom_id.split(":")
        key = ":".join(parts[1:3])
        if parts[0] == "nexp":
            return key in self.panels.registry.public_route_names
        return key in self.panels.registry.route_names or key == CLOSE_ROUTE

    async def test_every_new_panel_control_has_a_route(self) -> None:
        seen: list[str] = []
        commands: list[tuple[str, dict[str, object]]] = [
            ("config automod voir", {}),
            ("config automod regle", {"regle": "mots"}),
            ("config automod regle", {"regle": "doublons"}),
            ("config automod tester", {"texte": "bonjour"}),
            ("config antiraid regler", {}),
            ("config antinuke", {}),
            ("config captcha", {}),
            ("config accueil arrivee", {"mode": "carte"}),
            ("config accueil depart", {}),
            ("config autoroles", {"action": "voir"}),
            ("config reglement", {"salon": GENERAL, "texte": "Soyez courtois.", "publier": True}),
            ("config panneaux-roles creer", {"titre": "Couleurs"}),
            ("config panneaux-roles voir", {}),
        ]
        for path, options in commands:
            self.world.clock.advance(31)
            reply = await self.panels.slash(OWNER, path, **options)
            self.assertTrue(reply.custom_ids, path)
            seen.extend(reply.custom_ids)
        home = await self.panels.slash(OWNER, "config voir")
        for section in home.option_values("cfg:open"):
            self.world.clock.advance(2)
            opened = await self.panels.click(OWNER, home.control("cfg:open")["custom_id"], [section])
            self.assertTrue(opened.custom_ids, section)
            seen.extend(opened.custom_ids)
        await self.panels.slash(OWNER, "config captcha", salon=VERIFY, role_non_verifie=UNVERIFIED, actif=True)
        await self.join(NEWCOMER)
        for post in self.world.sender.posts:
            seen.extend(ids_of(post))
        unknown = sorted({custom for custom in seen if not self.resolves(custom)})
        self.assertEqual(unknown, [])
        self.assertTrue(any(custom.startswith("nexp:cap:") for custom in seen))
        self.assertTrue(any(custom.startswith("nexp:rules:") for custom in seen))


if __name__ == "__main__":
    unittest.main()
