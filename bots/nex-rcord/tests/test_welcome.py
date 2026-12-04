from __future__ import annotations

import asyncio
import unittest
from typing import Any, cast

from rcord_bot import ActionRowBuilder, ForbiddenError, Permissions, RateLimitError

from nex_rcord.core.events import MemberJoin, MemberVerified, join_event, leave_event
from nex_rcord.core.guilds import MemberInfo
from nex_rcord.core.safe_fetch import fetch_public
from nex_rcord.core.security_store import SecurityStore
from nex_rcord.core.welcome import ordinal, render
from nex_rcord.core.welcome_store import WelcomeStore

from .slash import CHANNEL, PANEL_MESSAGE, Panels, Reply
from .support import BOT_ROLE, GENERAL, GUILD, HELPER_ROLE, LOGS, MEMBER, OTHER, OWNER, VERIFY, Post, World, role

RED = "3030"
BLUE = "3031"
GREEN = "3032"
HIGH = "3033"
MANAGER = "3020"
UNVERIFIED = "3010"
NEWCOMER = "1100"


def give_bot(world: World, bits: int) -> None:
    world.guilds.role_list = [role(BOT_ROLE, "Nex", 5, entry["permissions"] | bits) if entry["id"] == BOT_ROLE else entry for entry in world.guilds.role_list]


def public_ids(post: Post) -> list[str]:
    found: list[str] = []
    for row in post.components:
        data = row.to_dict() if isinstance(row, ActionRowBuilder) else dict(row)
        for component in cast("list[dict[str, Any]]", data.get("components", [])):
            if "custom_id" in component:
                found.append(str(component["custom_id"]))
    return found


class Templates(unittest.TestCase):
    def test_ordinals_follow_the_language(self) -> None:
        self.assertEqual([ordinal(number, "fr") for number in (1, 2, 21)], ["1er", "2e", "21e"])
        self.assertEqual([ordinal(number, "en") for number in (1, 2, 3, 4, 11, 12, 13, 21, 112)], ["1st", "2nd", "3rd", "4th", "11th", "12th", "13th", "21st", "112th"])

    def test_variables_are_filled_and_unknown_ones_stay(self) -> None:
        text = render("{member} · {username} · {server} · {count} · {number} · {inconnu}", member="<@1>", username="Camille", server="Café", count=3, locale="fr")
        self.assertEqual(text, "<@1> · Camille · Café · 3 · 3e · {inconnu}")

    def test_the_fetcher_refuses_private_addresses_without_connecting(self) -> None:
        self.assertIsNone(fetch_public("http://intranet.example/x.png", resolver=lambda host, port: ["192.168.1.2"]))
        self.assertIsNone(fetch_public("file:///etc/passwd"))
        self.assertIsNone(fetch_public("http://[::1]/x.png"))


class Base(unittest.IsolatedAsyncioTestCase):
    def setUp(self) -> None:
        self.panels = Panels()
        self.world = self.panels.world
        self.guilds = self.world.guilds
        self.welcome = WelcomeStore(self.world.store)
        self.world.store.update_settings(GUILD, log_channel_id=LOGS)
        self.guilds.role_list.extend([role(RED, "Rouge", 3), role(BLUE, "Bleu", 4), role(GREEN, "Vert", 3), role(HIGH, "Haut", 6), role(MANAGER, "Gestion", 3, Permissions.MANAGE_CHANNELS), role(UNVERIFIED, "Non vérifié", 2)])
        give_bot(self.world, Permissions.MANAGE_GUILD | Permissions.MANAGE_ROLES | Permissions.ATTACH_FILES)
        self.fetched: list[str] = []
        self.slept: list[float] = []
        self.panels.host.fetch = self.fetcher
        self.panels.host.sleep = self.sleeper

    def tearDown(self) -> None:
        self.panels.close()

    def fetcher(self, url: str) -> bytes | None:
        self.fetched.append(url)
        return None

    async def sleeper(self, seconds: float) -> None:
        self.slept.append(seconds)

    async def join(self, user_id: str = NEWCOMER, name: str = "nouveau", avatar: str | None = None) -> MemberJoin:
        self.guilds.members[user_id] = MemberInfo(user_id, name, (), None, False)
        event = join_event({"guild_id": GUILD, "user": {"id": user_id, "username": name, "display_name": name.title(), "avatar_url": avatar, "bot": False}})
        assert event is not None
        await self.panels.events.member_joined(event)
        return event

    async def leave(self, user_id: str = NEWCOMER) -> None:
        self.guilds.members.pop(user_id, None)
        event = leave_event({"guild_id": GUILD, "user_id": user_id})
        assert event is not None
        await self.panels.events.member_left(event)

    def posts_in(self, channel: str) -> list[Post]:
        return [post for post in self.world.sender.posts if post.channel_id == channel]

    async def slash(self, author: str, path: str, **options: object) -> Reply:
        self.world.clock.advance(31)
        return await self.panels.slash(author, path, **options)

    def roles_of(self, user_id: str) -> tuple[str, ...]:
        return self.guilds.members[user_id].role_ids


class Greetings(Base):
    async def test_a_text_welcome_and_a_farewell_follow_the_count(self) -> None:
        await self.slash(OWNER, "config accueil arrivee", salon=GENERAL, actif=True)
        await self.slash(OWNER, "config accueil depart", salon=GENERAL, actif=True, texte="Au revoir {member}, nous sommes {count}.")
        await self.join()
        welcome = self.posts_in(GENERAL)[0]
        self.assertEqual(welcome.content, f"Bienvenue <@{NEWCOMER}> sur Café des modos ! Vous êtes notre 7e membre.")
        await self.leave()
        self.assertEqual(self.posts_in(GENERAL)[1].content, "Au revoir Nouveau, nous sommes 6.")

    async def test_the_card_welcome_is_a_png_and_the_background_goes_through_the_safe_fetch(self) -> None:
        await self.slash(OWNER, "config accueil arrivee", salon=GENERAL, actif=True, mode="carte", fond="https://93.184.216.34/fond.png")
        await self.join(avatar="/api/v1/avatars/1100/a.png")
        post = self.posts_in(GENERAL)[0]
        self.assertIn(f"<@{NEWCOMER}>", post.content)
        self.assertEqual(self.fetched, ["https://93.184.216.34/fond.png"])
        self.assertEqual(len(post.files), 1)

    async def test_private_and_foreign_backgrounds_are_refused(self) -> None:
        for url in ("http://127.0.0.1/x.png", "http://10.0.0.5/fond.png", "ftp://93.184.216.34/x.png", "/api/v1/attachments/1/x.png"):
            reply = await self.slash(OWNER, "config accueil arrivee", fond=url)
            self.assertTrue(reply.ephemeral)
            self.assertIsNone(self.welcome.welcome(GUILD).join_background, url)
        await self.slash(OWNER, "config accueil arrivee", fond="/api/v1/avatars/1/a.png")
        self.assertEqual(self.welcome.welcome(GUILD).join_background, "/api/v1/avatars/1/a.png")

    async def test_the_welcome_dm_is_plain_text_and_a_closed_inbox_is_harmless(self) -> None:
        await self.slash(OWNER, "config accueil mp", actif=True, texte="Bonjour {username}, bienvenue sur {server}.")
        await self.join()
        self.assertEqual(self.world.sender.dms, [(NEWCOMER, "Bonjour Nouveau, bienvenue sur Café des modos.")])
        self.world.sender.closed_dms.add("1101")
        await self.join("1101", "autre")
        self.assertEqual(len(self.world.sender.dms), 1)

    async def test_a_card_preview_is_public_closable_and_temporary(self) -> None:
        await self.slash(OWNER, "config accueil arrivee", salon=GENERAL, mode="carte")
        home = await self.slash(OWNER, "config accueil arrivee")
        preview = await self.panels.click(OWNER, home.control("wj:preview")["custom_id"])
        method, _path, first = preview.calls[0]
        self.assertEqual(method, "POST")
        self.assertEqual(cast("dict[str, Any]", first), {"type": "deferred_channel_message", "data": {}})
        self.assertEqual(len(preview.uploads), 1)
        self.assertIn("panel:close", [":".join(custom.split(":")[1:3]) for custom in preview.custom_ids])
        self.assertEqual(self.world.sender.posts, [])
        self.world.clock.advance(601)
        await self.panels.events.tick()
        self.assertIn((CHANNEL, PANEL_MESSAGE), self.guilds.deleted)

    async def test_a_text_preview_stays_ephemeral(self) -> None:
        home = await self.slash(OWNER, "config accueil arrivee")
        preview = await self.panels.click(OWNER, home.control("wj:preview")["custom_id"])
        self.assertEqual(cast("dict[str, Any]", preview.calls[0][2]), {"type": "deferred_channel_message", "data": {"ephemeral": True}})
        self.assertEqual(preview.uploads, [])

    async def test_a_test_message_lands_in_the_channel_without_roles(self) -> None:
        await self.slash(OWNER, "config autoroles", action="ajouter", role=RED)
        await self.slash(OWNER, "config accueil arrivee", salon=GENERAL)
        reply = await self.slash(OWNER, "config accueil tester", type="arrivee")
        self.assertEqual(cast("dict[str, Any]", reply.calls[0][2]), {"type": "deferred_channel_message", "data": {"ephemeral": True}})
        self.assertEqual(len(self.posts_in(GENERAL)), 1)
        self.assertNotIn("add_role", [call[0] for call in self.guilds.calls])

    async def test_a_member_cannot_change_the_welcome(self) -> None:
        reply = await self.slash(MEMBER, "config accueil arrivee", salon=GENERAL, actif=True)
        self.assertTrue(reply.ephemeral)
        self.assertFalse(self.welcome.welcome(GUILD).join_enabled)


class Autoroles(Base):
    async def test_immediate_roles_are_given_on_join(self) -> None:
        await self.slash(OWNER, "config autoroles", action="ajouter", role=RED)
        await self.join()
        self.assertEqual(self.roles_of(NEWCOMER), (RED,))

    async def test_rcord_needs_manage_server_to_hand_out_roles(self) -> None:
        self.guilds.role_list = [role(BOT_ROLE, "Nex", 5, Permissions.MANAGE_ROLES) if entry["id"] == BOT_ROLE else entry for entry in self.guilds.role_list]
        reply = await self.slash(OWNER, "config autoroles", action="ajouter", role=RED)
        self.assertIn(self.world.catalog.text("fr", "permissions.MANAGE_GUILD"), reply.text)
        self.assertEqual(self.welcome.autoroles(GUILD), [])

    async def test_a_role_with_a_permission_nex_lacks_is_refused(self) -> None:
        self.guilds.role_list.append(role("3090", "Voix", 1, Permissions.CONNECT))
        reply = await self.slash(OWNER, "config autoroles", action="ajouter", role="3090")
        self.assertIn(self.world.catalog.text("fr", "autoroles.role_permissions_missing", role="Voix"), reply.text)
        self.assertEqual(self.welcome.autoroles(GUILD), [])

    async def test_sensitive_and_higher_roles_are_refused(self) -> None:
        for refused in (MANAGER, HIGH, GUILD, "3001"):
            reply = await self.slash(OWNER, "config autoroles", action="ajouter", role=refused)
            self.assertTrue(reply.ephemeral)
        self.assertEqual(self.welcome.autoroles(GUILD), [])

    async def test_delayed_roles_survive_a_restart(self) -> None:
        await self.slash(OWNER, "config autoroles", action="ajouter", role=RED, mode="differe", delai="10m")
        await self.join()
        self.assertEqual(self.roles_of(NEWCOMER), ())
        self.world.reopen()
        self.panels = Panels(self.world)
        self.world.clock.advance(300)
        await self.panels.events.tick()
        self.assertEqual(self.roles_of(NEWCOMER), ())
        self.world.clock.advance(301)
        await self.panels.events.tick()
        self.assertEqual(self.roles_of(NEWCOMER), (RED,))

    async def test_a_delayed_role_is_dropped_when_the_member_leaves(self) -> None:
        await self.slash(OWNER, "config autoroles", action="ajouter", role=RED, mode="differe", delai="10m")
        await self.join()
        await self.leave()
        self.assertEqual(self.welcome.pending_of(GUILD, NEWCOMER), [])

    async def test_a_delay_out_of_range_is_refused(self) -> None:
        reply = await self.slash(OWNER, "config autoroles", action="ajouter", role=RED, mode="differe", delai="30s")
        self.assertIn(self.world.catalog.text("fr", "autoroles.delay_range"), reply.text)

    async def test_captcha_roles_wait_for_the_verification(self) -> None:
        await self.slash(OWNER, "config autoroles", action="ajouter", role=RED, mode="apres-captcha")
        await self.join("1101", "sans")
        self.assertEqual(self.roles_of("1101"), (RED,))
        SecurityStore(self.world.store).update(GUILD, captcha_enabled=True, captcha_channel_id=VERIFY, captcha_unverified_role_id=UNVERIFIED)
        await self.join()
        self.assertEqual(self.roles_of(NEWCOMER), (UNVERIFIED,))
        await self.panels.events.member_verified(MemberVerified(GUILD, NEWCOMER))
        self.assertIn(RED, self.roles_of(NEWCOMER))

    async def test_the_panel_lists_roles_by_name(self) -> None:
        await self.slash(OWNER, "config autoroles", action="ajouter", role=RED)
        reply = await self.slash(OWNER, "config autoroles", action="voir")
        self.assertEqual(reply.option_values("wa:pick"), [RED])
        labels = [str(option["label"]) for option in reply.control("wa:pick")["options"]]
        self.assertEqual(labels, ["Rouge"])


class Rules(Base):
    async def publish(self) -> Post:
        await self.slash(OWNER, "config reglement", salon=GENERAL, titre="Règles", texte="Soyez courtois.\\nPas de spam.", publier=True)
        return self.posts_in(GENERAL)[-1]

    async def test_the_rules_are_posted_with_a_lasting_accept_button(self) -> None:
        post = await self.publish()
        embed = cast("Any", post.embeds[0])
        description = str(embed.to_dict()["description"] if hasattr(embed, "to_dict") else embed["description"])
        self.assertIn("Soyez courtois.\nPas de spam.", description)
        accept = public_ids(post)
        self.assertEqual(len(accept), 1)
        self.world.clock.advance(90 * 86_400)
        reply = await self.panels.click(MEMBER, accept[0])
        self.assertTrue(reply.ephemeral)
        self.assertIn(self.world.catalog.text("fr", "rules.accepted"), reply.text)

    async def test_accepting_gives_the_rules_roles_once(self) -> None:
        await self.slash(OWNER, "config autoroles", action="ajouter", role=RED, mode="apres-reglement")
        await self.join()
        self.assertEqual(self.roles_of(NEWCOMER), ())
        accept = public_ids(await self.publish())[0]
        await self.panels.click(NEWCOMER, accept)
        self.assertEqual(self.roles_of(NEWCOMER), (RED,))
        self.world.clock.advance(11)
        again = await self.panels.click(NEWCOMER, accept)
        self.assertIn(self.world.catalog.text("fr", "rules.already"), again.text)

    async def test_publishing_again_edits_the_same_message(self) -> None:
        await self.publish()
        await self.slash(OWNER, "config reglement", texte="Nouveau texte", publier=True)
        self.assertEqual(len(self.posts_in(GENERAL)), 1)
        self.assertEqual(len(self.world.sender.edits), 1)

    async def test_publishing_needs_a_text(self) -> None:
        reply = await self.slash(OWNER, "config reglement", salon=GENERAL, publier=True)
        self.assertTrue(reply.ephemeral)
        self.assertEqual(self.posts_in(GENERAL), [])


class RolePanels(Base):
    async def build(self, roles: list[str], **options: object) -> list[str]:
        created = await self.slash(OWNER, "config panneaux-roles creer", titre="Couleurs", **options)
        number = len(self.welcome.panels(GUILD))
        await self.panels.click(OWNER, created.control("wp:roles")["custom_id"], roles)
        await self.slash(OWNER, "config panneaux-roles publier", numero=number, salon=GENERAL)
        return public_ids(self.posts_in(GENERAL)[-1])

    async def click(self, user_id: str, custom_id: str, values: list[str] | None = None) -> Reply:
        self.world.clock.advance(4)
        return await self.panels.click(user_id, custom_id, values)

    async def test_buttons_toggle_roles_and_keep_working_later(self) -> None:
        red, blue = await self.build([RED, BLUE])
        self.assertTrue(red.endswith(f":{RED}"))
        await self.click(MEMBER, red)
        await self.click(MEMBER, blue)
        self.assertEqual(self.roles_of(MEMBER), (RED, BLUE))
        self.world.clock.advance(90 * 86_400)
        await self.click(MEMBER, red)
        self.assertEqual(self.roles_of(MEMBER), (BLUE,))

    async def test_single_choice_replaces_and_a_refused_add_keeps_the_old_role(self) -> None:
        red, blue = await self.build([RED, BLUE], choix_unique=True)
        await self.click(MEMBER, red)
        await self.click(MEMBER, blue)
        self.assertEqual(self.roles_of(MEMBER), (BLUE,))
        self.guilds.scripted["add_role"] = [ForbiddenError(403, 50013, "missing permissions")]
        failed = await self.click(MEMBER, red)
        self.assertTrue(failed.ephemeral)
        self.assertEqual(self.roles_of(MEMBER), (BLUE,))

    async def test_the_maximum_and_the_required_role_are_enforced(self) -> None:
        ids = await self.build([RED, BLUE, GREEN], maximum=2, role_requis=HELPER_ROLE)
        refused = await self.click(MEMBER, ids[0])
        self.assertIn(self.world.catalog.text("fr", "rolepanels.required", role=f"<@&{HELPER_ROLE}>"), refused.text)
        self.assertEqual(self.roles_of(MEMBER), ())
        for custom in ids[:2]:
            await self.click(OTHER, custom)
        full = await self.click(OTHER, ids[2])
        self.assertIn(self.world.catalog.text("fr", "rolepanels.full", count=2), full.text)
        self.assertEqual(self.roles_of(OTHER), (HELPER_ROLE, RED, BLUE))
        self.guilds.members[OTHER] = MemberInfo(OTHER, "Dominique", (RED, BLUE), None, False)
        await self.click(OTHER, ids[0])
        self.assertEqual(self.roles_of(OTHER), (BLUE,))

    async def test_a_menu_panel_toggles_what_is_picked(self) -> None:
        [picker] = await self.build([RED, BLUE], style="menu")
        await self.click(MEMBER, picker, [RED])
        self.assertEqual(self.roles_of(MEMBER), (RED,))
        await self.click(MEMBER, picker, [BLUE])
        self.assertEqual(self.roles_of(MEMBER), (RED, BLUE))
        await self.click(MEMBER, picker, [RED])
        self.assertEqual(self.roles_of(MEMBER), (BLUE,))

    async def test_sensitive_roles_never_enter_a_panel(self) -> None:
        created = await self.slash(OWNER, "config panneaux-roles creer", titre="Couleurs")
        refused = await self.panels.click(OWNER, created.control("wp:roles")["custom_id"], [RED, MANAGER])
        self.assertTrue(refused.ephemeral)
        panel = self.welcome.panel(GUILD, 1)
        assert panel is not None
        self.assertEqual(panel.roles, ())


class MassRole(Base):
    async def settle(self) -> None:
        for _ in range(200):
            await asyncio.sleep(0)
            if self.posts_in(CHANNEL):
                return

    def report(self) -> str:
        embed = cast("Any", self.posts_in(CHANNEL)[-1].embeds[0])
        data = cast("dict[str, Any]", embed.to_dict() if hasattr(embed, "to_dict") else embed)
        return str(data.get("description", ""))

    async def test_every_human_gets_the_role_and_a_rate_limit_waits(self) -> None:
        self.guilds.scripted["add_role"] = [RateLimitError(429, 20028, "slow down", 2.5)]
        reply = await self.slash(OWNER, "config role-masse", action="ajouter", role=RED)
        self.assertTrue(reply.ephemeral)
        await self.settle()
        humans = [user for user, member in self.guilds.members.items() if not member.bot]
        self.assertTrue(all(RED in self.roles_of(user) for user in humans))
        self.assertNotIn(RED, self.roles_of("1002"))
        self.assertEqual(self.slept, [2.5])
        self.assertIn(self.world.catalog.text("fr", "massrole.report", done=len(humans), skipped=0, failed=0), self.report())

    async def test_a_lost_permission_stops_the_run(self) -> None:
        self.guilds.scripted["add_role"] = [ForbiddenError(403, 50013, "missing permissions")]
        await self.slash(OWNER, "config role-masse", action="ajouter", role=RED)
        await self.settle()
        self.assertIn(self.world.catalog.text("fr", "massrole.stopped.forbidden"), self.report())
        self.assertFalse(any(RED in member.role_ids for member in self.guilds.members.values()))

    async def test_sensitive_roles_and_idle_stops_are_refused(self) -> None:
        reply = await self.slash(OWNER, "config role-masse", action="ajouter", role=MANAGER)
        self.assertTrue(reply.ephemeral)
        stop = await self.slash(OWNER, "config role-masse", action="arreter")
        self.assertIn(self.world.catalog.text("fr", "massrole.not_running"), stop.text)
        await self.settle()
        self.assertEqual(self.posts_in(CHANNEL), [])


if __name__ == "__main__":
    unittest.main()
