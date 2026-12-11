from __future__ import annotations

import unittest

from rcord_bot import ALL_PERMISSIONS, Permissions

from nex_rcord.core.errors import HierarchyError, InvalidArgument
from nex_rcord.core.mentions import AllowedMentions, neutralize, role_tokens
from nex_rcord.core.permissions import (
    SAFE_PERMISSIONS,
    Standing,
    assert_auto_assignable,
    assert_can_sanction,
    auto_assign_problem,
    guild_permissions,
    hierarchy_problem,
    holds,
    missing,
    names_of,
    sensitive_bits,
    top_position,
)

from .support import BOT, BOT_ROLE, CHIEF, CHIEF_ROLE, GUILD, HELPER_ROLE, MEMBER, MOD_ROLE, MODERATOR, OTHER, OWNER, FakeGuilds, role


class Mentions(unittest.TestCase):
    def test_roles_are_blocked_by_default(self) -> None:
        text = neutralize("Alerte <@&3001> et <@1004>", AllowedMentions.default(), {"3001": "Modérateurs"})
        self.assertEqual(text, "Alerte \\@Modérateurs et <@1004>")

    def test_everyone_and_here_are_escaped(self) -> None:
        self.assertEqual(neutralize("@everyone @here", AllowedMentions.default()), "\\@everyone \\@here")
        self.assertEqual(neutralize("\\@everyone", AllowedMentions.default()), "\\@everyone")
        self.assertEqual(neutralize("courriel a@b.fr", AllowedMentions.default()), "courriel a\\@b.fr")

    def test_nobody_turns_users_into_names(self) -> None:
        self.assertEqual(neutralize("<@1004> et <@!1005>", AllowedMentions.nobody(), user_names={"1004": "Camille"}), "\\@Camille et \\@membre")

    def test_explicit_allowances(self) -> None:
        allowed = AllowedMentions.only_users("1004").with_roles("3001")
        self.assertEqual(neutralize("<@1004> <@1005> <@&3001>", allowed), "<@1004> \\@membre <@&3001>")
        self.assertEqual(neutralize("@everyone", AllowedMentions(everyone=True)), "@everyone")
        self.assertEqual(role_tokens("<@&1> <@&2> <@3>"), ["1", "2"])


class Bits(unittest.TestCase):
    def test_administrator_holds_everything(self) -> None:
        self.assertTrue(holds(Permissions.ADMINISTRATOR, Permissions.BAN_MEMBERS))
        self.assertFalse(holds(Permissions.KICK_MEMBERS, Permissions.BAN_MEMBERS))
        self.assertEqual(missing(Permissions.KICK_MEMBERS, Permissions.KICK_MEMBERS | Permissions.BAN_MEMBERS), Permissions.BAN_MEMBERS)
        self.assertEqual(names_of(Permissions.BAN_MEMBERS | Permissions.KICK_MEMBERS), ["KICK_MEMBERS", "BAN_MEMBERS"])

    def test_sensitivity_is_fail_closed(self) -> None:
        self.assertEqual(sensitive_bits(SAFE_PERMISSIONS), 0)
        self.assertEqual(sensitive_bits(1 << 60), 1 << 60)
        self.assertNotEqual(sensitive_bits(Permissions.MANAGE_ROLES), 0)

    def test_auto_assignment_refuses_dangerous_roles(self) -> None:
        self.assertIsNone(auto_assign_problem(role("9", "Membre", 1, Permissions.SEND_MESSAGES | Permissions.STREAM), GUILD))
        self.assertIsNone(auto_assign_problem(role("9", "Voix", 1, Permissions.SPEAK | Permissions.USE_SOUNDBOARD), GUILD))
        self.assertEqual(auto_assign_problem(role(GUILD, "@everyone", 0), GUILD), "permissions.auto_role_everyone")
        self.assertEqual(auto_assign_problem(role("9", "Admin", 1, Permissions.ADMINISTRATOR), GUILD), "permissions.auto_role_admin")
        self.assertEqual(auto_assign_problem(role("9", "Modo", 1, Permissions.KICK_MEMBERS), GUILD), "permissions.auto_role_sensitive")
        with self.assertRaises(InvalidArgument):
            assert_auto_assignable(role("9", "Webhooks", 1, Permissions.MANAGE_WEBHOOKS), GUILD)


class Hierarchy(unittest.TestCase):
    def setUp(self) -> None:
        self.roles = FakeGuilds().role_list

    def standing(self, user: str, *roles: str) -> Standing:
        return Standing.of(user, roles, OWNER)

    def test_permissions_add_up_from_roles(self) -> None:
        self.assertEqual(guild_permissions(self.standing(MODERATOR, MOD_ROLE), self.roles, GUILD) & Permissions.KICK_MEMBERS, Permissions.KICK_MEMBERS)
        self.assertEqual(guild_permissions(self.standing(CHIEF, CHIEF_ROLE), self.roles, GUILD), ALL_PERMISSIONS)
        self.assertEqual(guild_permissions(self.standing(OWNER), self.roles, GUILD), ALL_PERMISSIONS)

    def test_refusals_in_order(self) -> None:
        bot = self.standing(BOT, BOT_ROLE)
        moderator = self.standing(MODERATOR, MOD_ROLE)
        self.assertEqual(hierarchy_problem(moderator, bot, bot, self.roles, GUILD), "hierarchy.target_bot")
        self.assertEqual(hierarchy_problem(moderator, moderator, bot, self.roles, GUILD), "hierarchy.target_self")
        self.assertEqual(hierarchy_problem(moderator, self.standing(OWNER), bot, self.roles, GUILD), "hierarchy.target_owner")
        self.assertEqual(hierarchy_problem(self.standing(OTHER, HELPER_ROLE), moderator, bot, self.roles, GUILD), "hierarchy.target_above_actor")
        self.assertEqual(hierarchy_problem(self.standing(OWNER), self.standing(CHIEF, CHIEF_ROLE), bot, self.roles, GUILD), "hierarchy.target_above_bot")
        self.assertIsNone(hierarchy_problem(moderator, self.standing(MEMBER), bot, self.roles, GUILD))

    def test_equal_rank_is_refused(self) -> None:
        peer = self.standing(OTHER, MOD_ROLE)
        with self.assertRaises(HierarchyError) as caught:
            assert_can_sanction(self.standing(MODERATOR, MOD_ROLE), peer, self.standing(BOT, BOT_ROLE), self.roles, GUILD)
        self.assertEqual(caught.exception.key, "hierarchy.target_above_actor")

    def test_a_role_at_position_zero_outranks_no_role(self) -> None:
        roles = [role(GUILD, "@everyone", 0), role("9", "Nouveau rôle", 0, Permissions.MODERATE_MEMBERS), role("8", "Robot", 0)]
        actor = Standing.of(MODERATOR, ("9",), OWNER)
        bot = Standing.of(BOT, ("8",), OWNER)
        self.assertIsNone(hierarchy_problem(actor, Standing.of(MEMBER, (), OWNER), bot, roles, GUILD))
        self.assertEqual(hierarchy_problem(actor, Standing.of(OTHER, ("9",), OWNER), bot, roles, GUILD), "hierarchy.target_above_actor")
        self.assertEqual(top_position((), roles, GUILD), -1)

    def test_owner_bypasses_actor_rank_but_not_bot_rank(self) -> None:
        bot = self.standing(BOT, BOT_ROLE)
        self.assertIsNone(hierarchy_problem(self.standing(OWNER), self.standing(MODERATOR, MOD_ROLE), bot, self.roles, GUILD))


if __name__ == "__main__":
    unittest.main()
