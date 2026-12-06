from __future__ import annotations

import asyncio
import json
import logging
import re
import unittest
from pathlib import Path
from typing import Any, cast

from rcord_bot import Intents, Interaction, Permissions

from nex_rcord.app import REQUESTED_INTENTS
from nex_rcord.core.commands import COOLDOWN_MAX, COOLDOWN_MIN, GUARD_MARGIN, MEMBER_SLOTS, Command, Context, DeadlineGuard, syntax
from nex_rcord.core.errors import NexError
from nex_rcord.ui import panel_id

from .slash import CHANNEL, Panels, RecordingRest
from .support import CHIEF, GUILD, HELPER_ROLE, MEMBER, MODERATOR, OTHER, OWNER

MOD_COMMANDS = {"warn", "unwarn", "clearwarns", "timeout", "untimeout", "kick", "ban", "unban", "softban", "note", "case", "history", "clear", "lock", "unlock", "slowmode"}
CLIENT_NATIVES = Path(__file__).resolve().parents[3] / "apps" / "desktop" / "ui" / "src" / "lib" / "natives.ts"
MENUS = {"Infos membre", "Casier", "Warn rapide", "Signaler au staff", "Infos / Traduire message", "Fond de carte XP"}


def quiet() -> logging.Logger:
    logger = logging.getLogger("nex.test.commands")
    logger.disabled = True
    return logger


def leaves(spec: dict[str, Any], *path: str) -> list[dict[str, Any]]:
    options: list[dict[str, Any]] = spec.get("options", [])
    for name in path:
        options = next(option for option in options if option["name"] == name).get("options", [])
    return options


class Specs(unittest.TestCase):
    def setUp(self) -> None:
        self.panels = Panels()

    def tearDown(self) -> None:
        self.panels.close()

    def test_every_command_is_a_slash_command(self) -> None:
        specs = cast("list[dict[str, Any]]", self.panels.registry.specs())
        slash = {spec["name"]: spec for spec in specs if spec.get("type", 1) == 1}
        self.assertEqual(set(slash), {"langue", "config", "mod", "help", "xp", "eco", "boutique", "bourse", "casino", "music", "ticket", "giveaway", "evenement", "suggestion", "birthday", "fun", "team", "perso", "ping", "profil", "info", "owner", "afk", "stats", "recap", "ask", "timer", "remind", "time", "calc", "convert", "rate"})
        self.assertEqual(int(slash["owner"].get("default_member_permissions") or 0), Permissions.ADMINISTRATOR)
        self.assertIsNone(slash["perso"].get("default_member_permissions"))
        self.assertLess(len(slash), 50)
        self.assertLess(len(slash["config"].get("options", [])), 25)
        self.assertIsNone(slash["eco"].get("default_member_permissions"))
        self.assertIsNone(slash["xp"].get("default_member_permissions"))
        self.assertEqual({option["name"] for option in slash["mod"].get("options", [])}, MOD_COMMANDS)
        self.assertEqual(int(slash["config"].get("default_member_permissions") or 0), Permissions.MANAGE_GUILD)
        self.assertIsNone(slash["mod"].get("default_member_permissions"))
        menus = {spec["name"] for spec in specs if spec.get("type") in (2, 3)}
        self.assertEqual(menus, MENUS)
        for command in self.panels.registry.commands:
            self.assertTrue(COOLDOWN_MIN <= command.cooldown <= COOLDOWN_MAX)

    @unittest.skipUnless(CLIENT_NATIVES.is_file(), "the rcord client sources sit next to Nex only in the monorepo")
    def test_no_root_command_shadows_a_command_built_into_the_rcord_client(self) -> None:
        source = CLIENT_NATIVES.read_text(encoding="utf-8")
        block = source[source.index("export const NATIVE_COMMANDS"):source.index("export const NATIVE_NAMES")]
        natives = set(re.findall(r'\{ name: "([a-z]+)"', block))
        for aliases in re.findall(r"aliases: \[([^\]]*)\]", block):
            natives.update(re.findall(r'"([a-z]+)"', aliases))
        self.assertTrue({"status", "note", "password", "diagnostics", "shrug", "me", "spoiler", "mdp", "statut"} <= natives)
        specs = cast("list[dict[str, Any]]", self.panels.registry.specs())
        roots = {spec["name"] for spec in specs if spec.get("type", 1) == 1}
        self.assertEqual(roots & natives, set())

    def test_specs_fit_the_limits_of_rcord(self) -> None:
        specs = cast("list[dict[str, Any]]", self.panels.registry.specs())
        self.assertLessEqual(len(specs), 50)

        def check(node: dict[str, Any], depth: int) -> None:
            options: list[dict[str, Any]] = node.get("options", [])
            nested = [option for option in options if option.get("type") in ("subcommand", "subcommand_group")]
            if nested:
                self.assertLessEqual(len(nested), 25, node.get("name"))
                for option in nested:
                    check(option, depth + 1)
            else:
                self.assertLessEqual(len(options), 10, node.get("name"))
                for option in options:
                    self.assertLessEqual(len(option.get("choices") or []), 25, option.get("name"))

        for spec in specs:
            if spec.get("type", 1) != 1:
                continue
            check(spec, 0)
            self.assertLessEqual(len(json.dumps(spec.get("options", []), ensure_ascii=False).encode("utf-8")), 16_384, spec["name"])

    def test_warn_offers_five_member_slots(self) -> None:
        specs = cast("list[dict[str, Any]]", self.panels.registry.specs())
        warn = leaves(next(spec for spec in specs if spec["name"] == "mod"), "warn")
        slots = [option for option in warn if option["name"].startswith("membre")]
        self.assertEqual([option["name"] for option in slots], [f"membre{index}" for index in range(1, MEMBER_SLOTS + 1)])
        self.assertEqual([option.get("required", False) for option in slots], [True] + [False] * (MEMBER_SLOTS - 1))
        self.assertEqual({option["type"] for option in slots}, {"user"})

    def test_descriptions_are_present_and_short(self) -> None:
        def walk(node: object) -> None:
            if isinstance(node, dict):
                entries = cast("dict[str, object]", node)
                description = entries.get("description")
                if isinstance(description, str) and entries.get("type") not in (2, 3):
                    self.assertTrue(0 < len(description) <= 100, entries.get("name"))
                for value in entries.values():
                    walk(value)
            elif isinstance(node, list):
                for value in cast("list[object]", node):
                    walk(value)

        walk(self.panels.registry.specs())

    def test_syntax_is_written_for_slash_commands(self) -> None:
        registry = self.panels.registry
        catalog = self.panels.world.catalog

        def t(key: str, /, **values: object) -> str:
            return catalog.text("fr", key, **values)

        warn = registry.command(("mod", "warn"))
        timeout = registry.command(("mod", "timeout"))
        assert warn is not None and timeout is not None
        self.assertEqual(syntax(warn, t), "/mod warn membre1:@membre [raison:texte]")
        self.assertEqual(syntax(timeout, t), "/mod timeout membre:@membre [duree:durée] [raison:texte]")

    def test_digest_is_stable_and_follows_changes(self) -> None:
        other = Panels()
        try:
            self.assertEqual(self.panels.registry.digest(), other.registry.digest())

            async def nothing(_ctx: Any, _args: Any) -> None:
                return None

            other.registry.add(Command(("mod", "extra"), nothing))
            self.assertNotEqual(self.panels.registry.digest(), other.registry.digest())
        finally:
            other.close()

    def test_registration_refuses_collisions_and_bad_cooldowns(self) -> None:
        async def nothing(_ctx: Any, _args: Any) -> None:
            return None

        with self.assertRaises(ValueError):
            self.panels.registry.add(Command(("mod", "warn"), nothing))
        with self.assertRaises(ValueError):
            self.panels.registry.add(Command(("rapide",), nothing, cooldown=1.0))

    def test_requested_intents(self) -> None:
        for bit in (Intents.GUILDS, Intents.GUILD_MEMBERS, Intents.GUILD_MESSAGES, Intents.MESSAGE_CONTENT):
            self.assertTrue(REQUESTED_INTENTS & bit)


class SlashCommands(unittest.IsolatedAsyncioTestCase):
    def setUp(self) -> None:
        self.panels = Panels()
        self.world = self.panels.world

    def tearDown(self) -> None:
        self.panels.close()

    async def test_warn_takes_several_members_and_a_reason(self) -> None:
        reply = await self.panels.slash(MODERATOR, "mod warn", membre1=MEMBER, membre2=OTHER, membre3=MEMBER, raison=f"spam <@{CHIEF}>")
        self.assertEqual(self.world.store.last_case_number(GUILD), 2)
        first = self.world.store.case(GUILD, 1)
        assert first is not None
        self.assertEqual(first.reason, f"spam <@{CHIEF}>")
        self.assertTrue(reply.ephemeral)
        self.assertEqual(len(reply.embeds), 1)
        self.assertIn("Avertissements : 2 sur 2", reply.text)

    async def test_one_failure_among_several_members_is_listed(self) -> None:
        reply = await self.panels.slash(MODERATOR, "mod warn", membre1=MEMBER, membre2=OWNER)
        self.assertEqual(self.world.store.last_case_number(GUILD), 1)
        self.assertIn("Avertissements : 1 sur 2", reply.text)
        self.assertIn(f"<@{OWNER}> · non averti", reply.text)

    async def test_durations_accept_minutes_hours_and_days(self) -> None:
        await self.panels.slash(MODERATOR, "mod timeout", membre=MEMBER, duree="2h30", raison="flood 10m")
        self.assertEqual(self.world.guilds.calls[-1], ("timeout", MEMBER, "9000", "flood 10m"))
        reply = await self.panels.slash(MODERATOR, "mod timeout", membre=OTHER, raison="flood")
        self.assertIn("Patientez", reply.text)
        self.world.clock.advance(3)
        await self.panels.slash(MODERATOR, "mod timeout", membre=OTHER, duree="10m")
        self.assertEqual(self.world.guilds.calls[-1], ("timeout", OTHER, "600", ""))
        reply = await self.panels.slash(CHIEF, "mod ban", membre=MEMBER, duree="7d")
        self.assertEqual(self.world.guilds.calls[-1][:2], ("ban", MEMBER))
        self.assertIn("banni pour 7 j", reply.text)
        reply = await self.panels.slash(CHIEF, "mod timeout", membre=OTHER, duree="demain")
        self.assertIn("Durée « demain » invalide", reply.text)

    async def test_a_missing_permission_is_named(self) -> None:
        reply = await self.panels.slash(OTHER, "mod warn", membre1=MEMBER)
        self.assertEqual(self.world.store.last_case_number(GUILD), 0)
        fields = {field["name"]: field["value"] for field in reply.embeds[0]["fields"]}
        self.assertEqual(reply.embeds[0]["title"], "Action refusée")
        self.assertEqual(fields["Permission requise"], "Exclure temporairement")
        self.assertIn("Que faire", fields)

    async def test_moderator_roles_open_moderation_but_never_config(self) -> None:
        self.world.store.add_moderator_role(GUILD, HELPER_ROLE)
        await self.panels.slash(OTHER, "mod warn", membre1=MEMBER, raison="rappel")
        self.assertEqual(self.world.store.last_case_number(GUILD), 1)
        reply = await self.panels.slash(OTHER, "config voir")
        self.assertIn("Gérer le serveur", reply.text)

    async def test_cooldown_spares_administrators(self) -> None:
        await self.panels.slash(MODERATOR, "mod warn", membre1=MEMBER)
        reply = await self.panels.slash(MODERATOR, "mod warn", membre1=MEMBER)
        self.assertIn("Patientez", reply.text)
        self.assertEqual(self.world.store.last_case_number(GUILD), 1)
        self.world.clock.advance(3.1)
        await self.panels.slash(MODERATOR, "mod warn", membre1=MEMBER)
        self.assertEqual(self.world.store.last_case_number(GUILD), 2)
        await self.panels.slash(CHIEF, "mod note", membre=MEMBER, texte="premier")
        await self.panels.slash(CHIEF, "mod note", membre=MEMBER, texte="second")
        self.assertEqual(self.world.store.last_case_number(GUILD), 4)

    async def test_usage_and_language(self) -> None:
        reply = await self.panels.slash(MODERATOR, "mod warn")
        self.assertIn("Utilisation : `/mod warn membre1:@membre [raison:texte]`", reply.text)
        self.world.store.set_user_locale(MODERATOR, "en")
        reply = await self.panels.slash(MODERATOR, "mod warn", membre1=OWNER)
        self.assertIn("server owner", reply.text)

    async def test_history_is_free_for_oneself_only(self) -> None:
        await self.panels.slash(MODERATOR, "mod warn", membre1=MEMBER, raison="premier")
        await self.panels.slash(MODERATOR, "mod note", membre=MEMBER, texte="secret")
        reply = await self.panels.slash(MEMBER, "mod history")
        self.assertIn("premier", reply.text)
        self.assertNotIn("secret", reply.text)
        self.world.clock.advance(3)
        reply = await self.panels.slash(MEMBER, "mod history", membre=OTHER)
        self.assertIn("Exclure temporairement", reply.text)

    async def test_config_validates_thresholds(self) -> None:
        reply = await self.panels.slash(OWNER, "config moderation paliers", valeur="3:kick, 0:ban")
        self.assertIn("supérieur à zéro", reply.text)
        reply = await self.panels.slash(OWNER, "config moderation paliers", valeur="5:kick; 3:timeout:2h")
        self.assertIn("3:timeout:2h, 5:kick", reply.text)
        self.assertEqual(reply.embeds[0]["title"], "Réglage enregistré")
        self.assertEqual([entry.count for entry in self.world.store.settings(GUILD).thresholds], [3, 5])

    async def test_closed_registry_stays_silent(self) -> None:
        self.panels.registry.closed = True
        reply = await self.panels.slash(MODERATOR, "mod warn", membre1=MEMBER)
        self.assertEqual(reply.calls, [])
        self.assertEqual(self.world.store.last_case_number(GUILD), 0)


class SlowInteraction:
    def __init__(self, expires_in: float, *, refuse: bool = False) -> None:
        self.id = "4242"
        self.expires_in = expires_in
        self.state = "pending"
        self.refuse = refuse
        self.deferred_updates = 0
        self.auto_defers: list[tuple[bool, float]] = []

    async def defer_update(self) -> None:
        self.deferred_updates += 1
        if self.refuse:
            raise RuntimeError("rcord a refusé")
        self.state = "updated"

    def auto_defer(self, *, ephemeral: bool, margin: float) -> SlowInteraction:
        self.auto_defers.append((ephemeral, margin))
        return self


def guard_for(interaction: SlowInteraction, mode: str) -> DeadlineGuard:
    return DeadlineGuard(cast("Interaction", interaction), cast("Any", mode), quiet())


class DeadlineGuards(unittest.IsolatedAsyncioTestCase):
    async def test_a_slow_update_is_deferred_before_the_deadline(self) -> None:
        interaction = SlowInteraction(GUARD_MARGIN + 0.05)
        guard = guard_for(interaction, "update")
        await asyncio.sleep(0.2)
        self.assertTrue(guard.fired)
        self.assertTrue(await guard.settle())
        self.assertEqual(interaction.deferred_updates, 1)

    async def test_a_quick_update_never_defers(self) -> None:
        interaction = SlowInteraction(GUARD_MARGIN + 0.05)
        guard = guard_for(interaction, "update")
        self.assertFalse(await guard.settle())
        await asyncio.sleep(0.2)
        self.assertFalse(guard.fired)
        self.assertEqual(interaction.deferred_updates, 0)

    async def test_an_answered_interaction_is_left_alone(self) -> None:
        interaction = SlowInteraction(0.0)
        interaction.state = "replied"
        guard = guard_for(interaction, "update")
        await asyncio.sleep(0.05)
        self.assertFalse(guard.fired)
        self.assertFalse(await guard.settle())

    async def test_a_refused_deferral_lets_the_handler_answer_normally(self) -> None:
        interaction = SlowInteraction(0.0, refuse=True)
        guard = guard_for(interaction, "update")
        await asyncio.sleep(0.05)
        self.assertTrue(guard.fired)
        self.assertFalse(await guard.settle())

    async def test_replies_use_an_ephemeral_auto_defer_and_modals_nothing(self) -> None:
        replying = SlowInteraction(5.0)
        guard_for(replying, "reply")
        self.assertEqual(replying.auto_defers, [(True, GUARD_MARGIN)])
        opening = SlowInteraction(0.0)
        guard = guard_for(opening, "modal")
        await asyncio.sleep(0.05)
        self.assertEqual((opening.auto_defers, opening.deferred_updates, guard.fired), ([], 0, False))

    def test_routes_and_menus_declare_how_they_answer(self) -> None:
        panels = Panels()
        try:
            registry = panels.registry
            self.assertEqual(registry.answer_mode("case:edit"), "modal")
            self.assertEqual(registry.answer_mode("case:reason"), "update")
            self.assertEqual(registry.answer_mode("case:delete"), "update")
            self.assertEqual(registry.answer_mode("qwarn:submit"), "reply")
            self.assertEqual(registry.answer_mode("hist:page"), "update")
            self.assertEqual(registry.answer_mode("help:search"), "modal")
            self.assertEqual(registry.answer_mode("cfg:thr"), "modal")
            self.assertIsNone(registry.answer_mode("inconnu:route"))
        finally:
            panels.close()


class GuardedErrors(unittest.IsolatedAsyncioTestCase):
    async def test_an_error_after_a_deferred_update_never_overwrites_the_clicked_message(self) -> None:
        panels = Panels()
        try:
            async def slow_failure(ctx: Context, args: list[str]) -> None:
                await asyncio.sleep(0.3)
                raise NexError("errors.api_not_found")

            panels.registry.route("test:slow", slow_failure, answer="update")
            now = [0.0]
            rest = RecordingRest()
            payload: Any = {
                "id": "4343",
                "token": "jeton-interaction",
                "application_id": "1",
                "guild_id": GUILD,
                "channel_id": CHANNEL,
                "user": {"id": MODERATOR, "username": "moderatrice"},
                "data": {"type": "component", "custom_id": panel_id("test", "slow", 1, owner=MODERATOR, now=panels.world.clock())},
                "message": {"id": "9001", "channel_id": CHANNEL, "author_id": "1", "content": "fiche du cas"},
            }
            interaction = Interaction(payload, cast("Any", rest), clock=lambda: now[0])
            now[0] = interaction.deadline - GUARD_MARGIN - 0.05
            await panels.registry.handle_interaction(interaction)
            self.assertEqual([call[0] for call in rest.calls], ["POST", "POST"])
            self.assertTrue(rest.calls[0][1].endswith("/callback"))
            self.assertEqual(rest.calls[0][2], {"type": "deferred_update_message"})
            self.assertTrue(rest.calls[1][1].endswith("/followups"))
            self.assertIs(rest.calls[1][2].get("ephemeral"), True)
            self.assertIn("introuvable", rest.calls[1][2]["embeds"][0]["description"])
        finally:
            panels.close()


if __name__ == "__main__":
    unittest.main()
