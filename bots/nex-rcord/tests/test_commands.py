from __future__ import annotations

import asyncio
import logging
import unittest
from typing import Any, cast

from rcord_bot import Intents, Interaction, Permissions, RcordBot
from rcord_bot.models import Message

from nex_rcord.app import REQUESTED_INTENTS
from nex_rcord.cogs import load_cogs
from nex_rcord.core.commands import COOLDOWN_MAX, COOLDOWN_MIN, GUARD_MARGIN, Command, CommandRegistry, Context, DeadlineGuard, Services
from nex_rcord.core.errors import NexError
from nex_rcord.core.host import Host
from nex_rcord.core.parsers import tokenize
from nex_rcord.core.pipeline import MessagePipeline
from nex_rcord.core.translate import TranslationHub

from .support import CHIEF, GUILD, HELPER_ROLE, MEMBER, MODERATOR, OTHER, OWNER, World

CHANNEL = "5000"
MOD_COMMANDS = {"warn", "unwarn", "clearwarns", "timeout", "untimeout", "kick", "ban", "unban", "softban", "note", "case", "history", "clear", "lock", "unlock", "slowmode"}
MENUS = {"Infos membre", "Casier", "Warn rapide", "Signaler au staff", "Infos / Traduire message"}


def quiet() -> logging.Logger:
    logger = logging.getLogger("nex.test.commands")
    logger.disabled = True
    return logger


class Harness:
    def __init__(self) -> None:
        self.world = World()
        self.services = Services(self.world.store, self.world.catalog, self.world.access, self.world.outbox, self.world.sanctions, TranslationHub(), quiet(), self.world.clock)
        self.registry = CommandRegistry(self.services)
        self.registry.ready = True
        self.bot = RcordBot("nex-test-token", "http://127.0.0.1:9", intents=REQUESTED_INTENTS, logger=quiet(), allow_insecure=True)
        self.pipeline = MessagePipeline(quiet())
        load_cogs(Host(self.services, self.registry, self.pipeline, self.bot, lambda: REQUESTED_INTENTS))
        self.counter = 0

    async def say(self, author: str, content: str) -> tuple[bool, list[str]]:
        self.counter += 1
        before = len(self.world.sender.sent)
        message: Message = {"id": str(80_000 + self.counter), "channel_id": CHANNEL, "guild_id": GUILD, "author_id": author, "content": content}
        handled = await self.registry.handle_message(message, GUILD)
        return handled, [entry[1] for entry in self.world.sender.sent[before:] if entry[0] == CHANNEL]

    def close(self) -> None:
        self.world.close()


class Specs(unittest.TestCase):
    def setUp(self) -> None:
        self.harness = Harness()

    def tearDown(self) -> None:
        self.harness.close()

    def test_every_command_is_hybrid(self) -> None:
        specs = self.harness.registry.specs()
        slash = {spec["name"]: spec for spec in specs if spec.get("type", 1) == 1}
        self.assertEqual(set(slash), {"langue", "config", "mod"})
        mod_names = {option["name"] for option in slash["mod"].get("options", [])}
        self.assertEqual(mod_names, MOD_COMMANDS)
        self.assertEqual(int(slash["config"].get("default_member_permissions") or 0), Permissions.MANAGE_GUILD)
        self.assertIsNone(slash["mod"].get("default_member_permissions"))
        menus = {spec["name"] for spec in specs if spec.get("type") in (2, 3)}
        self.assertEqual(menus, MENUS)
        registry = self.harness.registry
        for command in registry.commands:
            for spelling in (" ".join(command.path), *command.aliases):
                found, _consumed = registry.resolve(tokenize(spelling + " suite"))
                self.assertIs(found, command, spelling)
            self.assertTrue(COOLDOWN_MIN <= command.cooldown <= COOLDOWN_MAX)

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

        walk(self.harness.registry.specs())

    def test_digest_is_stable_and_follows_changes(self) -> None:
        other = Harness()
        try:
            self.assertEqual(self.harness.registry.digest(), other.registry.digest())

            async def nothing(_ctx: Any, _args: Any) -> None:
                return None

            other.registry.add(Command(("mod", "extra"), nothing, (), ("extra",)))
            self.assertNotEqual(self.harness.registry.digest(), other.registry.digest())
        finally:
            other.close()

    def test_registration_refuses_collisions_and_bad_cooldowns(self) -> None:
        async def nothing(_ctx: Any, _args: Any) -> None:
            return None

        with self.assertRaises(ValueError):
            self.harness.registry.add(Command(("autre",), nothing, (), ("warn",)))
        with self.assertRaises(ValueError):
            self.harness.registry.add(Command(("rapide",), nothing, (), ("rapide",), cooldown=1.0))

    def test_requested_intents(self) -> None:
        for bit in (Intents.GUILDS, Intents.GUILD_MEMBERS, Intents.GUILD_MESSAGES, Intents.MESSAGE_CONTENT):
            self.assertTrue(REQUESTED_INTENTS & bit)


class PrefixCommands(unittest.IsolatedAsyncioTestCase):
    def setUp(self) -> None:
        self.harness = Harness()
        self.world = self.harness.world

    def tearDown(self) -> None:
        self.harness.close()

    async def test_warn_takes_several_members_then_the_reason(self) -> None:
        handled, replies = await self.harness.say(MODERATOR, f"%warn <@{MEMBER}> <@{OTHER}> spam <@{CHIEF}>")
        self.assertTrue(handled)
        self.assertEqual(self.world.store.last_case_number(GUILD), 2)
        first = self.world.store.case(GUILD, 1)
        assert first is not None
        self.assertEqual(first.reason, f"spam <@{CHIEF}>")
        self.assertEqual(len(replies), 1)

    async def test_timeout_reads_the_duration_before_the_reason(self) -> None:
        await self.harness.say(MODERATOR, f"%timeout <@{MEMBER}> 2h30 flood 10m")
        self.assertEqual(self.world.guilds.calls[-1], ("timeout", MEMBER, "9000", "flood 10m"))
        _handled, replies = await self.harness.say(MODERATOR, f"%mute <@{OTHER}> flood")
        self.assertIn("Patientez", replies[0])
        self.world.clock.advance(3)
        await self.harness.say(MODERATOR, f"%mute <@{OTHER}> flood")
        self.assertEqual(self.world.guilds.calls[-1], ("timeout", OTHER, "3600", "flood"))

    async def test_missing_permission_is_explained(self) -> None:
        handled, replies = await self.harness.say(OTHER, f"%warn <@{MEMBER}>")
        self.assertTrue(handled)
        self.assertEqual(self.world.store.last_case_number(GUILD), 0)
        self.assertIn("Exclure temporairement.", replies[0])

    async def test_moderator_roles_open_moderation_but_never_config(self) -> None:
        self.world.store.add_moderator_role(GUILD, HELPER_ROLE)
        await self.harness.say(OTHER, f"%warn <@{MEMBER}> rappel")
        self.assertEqual(self.world.store.last_case_number(GUILD), 1)
        _handled, replies = await self.harness.say(OTHER, "%config voir")
        self.assertIn("Gérer le serveur", replies[0])

    async def test_cooldown_spares_administrators(self) -> None:
        await self.harness.say(MODERATOR, f"%warn <@{MEMBER}>")
        _handled, replies = await self.harness.say(MODERATOR, f"%warn <@{MEMBER}>")
        self.assertIn("Patientez", replies[0])
        self.assertEqual(self.world.store.last_case_number(GUILD), 1)
        self.world.clock.advance(3.1)
        await self.harness.say(MODERATOR, f"%warn <@{MEMBER}>")
        self.assertEqual(self.world.store.last_case_number(GUILD), 2)
        await self.harness.say(CHIEF, f"%note <@{MEMBER}> premier")
        await self.harness.say(CHIEF, f"%note <@{MEMBER}> second")
        self.assertEqual(self.world.store.last_case_number(GUILD), 4)

    async def test_usage_and_language(self) -> None:
        _handled, replies = await self.harness.say(MODERATOR, "%warn")
        self.assertIn("Utilisation", replies[0])
        self.assertIn("%warn <membres…> [raison]", replies[0])
        _handled, replies = await self.harness.say(MODERATOR, "%warn quelqu'un")
        self.assertIn("Utilisation", replies[0])
        self.world.store.set_user_locale(MODERATOR, "en")
        _handled, replies = await self.harness.say(MODERATOR, f"%warn <@{OWNER}>")
        self.assertIn("server owner", replies[0])

    async def test_prefix_is_per_server(self) -> None:
        self.assertEqual((await self.harness.say(MODERATOR, "!warn"))[0], False)
        self.world.store.update_settings(GUILD, prefix="!")
        self.assertEqual((await self.harness.say(MODERATOR, "%warn"))[0], False)
        self.assertEqual((await self.harness.say(MODERATOR, f"!warn <@{MEMBER}>"))[0], True)
        self.assertEqual((await self.harness.say(MODERATOR, "!inconnue"))[0], False)

    async def test_history_is_free_for_oneself_only(self) -> None:
        await self.harness.say(MODERATOR, f"%warn <@{MEMBER}> premier")
        await self.harness.say(MODERATOR, f"%note <@{MEMBER}> secret")
        before = len(self.world.sender.sent)
        await self.harness.say(MEMBER, "%casier")
        self.assertEqual(self.world.sender.sent[before][2], 1)
        self.world.clock.advance(3)
        _handled, replies = await self.harness.say(MEMBER, f"%casier <@{OTHER}>")
        self.assertIn("Exclure temporairement.", replies[0])

    async def test_config_validates_thresholds(self) -> None:
        _handled, replies = await self.harness.say(OWNER, "%config moderation paliers 3:kick, 0:ban")
        self.assertIn("supérieur à zéro", replies[0])
        _handled, replies = await self.harness.say(OWNER, "%config moderation paliers 5:kick; 3:timeout:2h")
        self.assertIn("3:timeout:2h, 5:kick", replies[0])
        self.assertEqual([entry.count for entry in self.world.store.settings(GUILD).thresholds], [3, 5])

    async def test_config_refuses_a_bad_prefix(self) -> None:
        _handled, replies = await self.harness.say(OWNER, "%config prefixe @@")
        self.assertIn("Préfixe invalide", replies[0])
        self.assertEqual(self.world.store.settings(GUILD).prefix, "%")

    async def test_closed_registry_stays_silent(self) -> None:
        self.harness.registry.closed = True
        handled, replies = await self.harness.say(MODERATOR, f"%warn <@{MEMBER}>")
        self.assertFalse(handled)
        self.assertEqual(replies, [])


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
        harness = Harness()
        try:
            registry = harness.registry
            self.assertEqual(registry.answer_mode("case:edit"), "modal")
            self.assertEqual(registry.answer_mode("case:reason"), "update")
            self.assertEqual(registry.answer_mode("case:delete"), "reply")
            self.assertEqual(registry.answer_mode("qwarn:submit"), "reply")
            self.assertEqual(registry.answer_mode("hist:page"), "update")
            self.assertIsNone(registry.answer_mode("inconnu:route"))
        finally:
            harness.close()


class RecordingRest:
    def __init__(self) -> None:
        self.calls: list[tuple[str, str, Any]] = []

    async def post(self, path: str, body: Any, **_options: Any) -> Any:
        self.calls.append(("POST", path, body))
        return {"id": "9100", "channel_id": CHANNEL, "author_id": "1", "content": ""}

    async def patch(self, path: str, body: Any, **_options: Any) -> Any:
        self.calls.append(("PATCH", path, body))
        return {"id": "9100", "channel_id": CHANNEL, "author_id": "1", "content": ""}


class GuardedErrors(unittest.IsolatedAsyncioTestCase):
    async def test_an_error_after_a_deferred_update_never_overwrites_the_clicked_message(self) -> None:
        harness = Harness()
        try:
            async def slow_failure(ctx: Context, args: list[str]) -> None:
                await asyncio.sleep(0.3)
                raise NexError("errors.api_not_found")

            harness.registry.route("test:slow", slow_failure, answer="update")
            now = [0.0]
            rest = RecordingRest()
            payload: Any = {
                "id": "4343",
                "token": "jeton-interaction",
                "application_id": "1",
                "guild_id": GUILD,
                "channel_id": CHANNEL,
                "user": {"id": MODERATOR, "username": "moderatrice"},
                "data": {"type": "component", "custom_id": "nex:test:slow:1"},
                "message": {"id": "9001", "channel_id": CHANNEL, "author_id": "1", "content": "fiche du cas"},
            }
            interaction = Interaction(payload, cast("Any", rest), clock=lambda: now[0])
            now[0] = interaction.deadline - GUARD_MARGIN - 0.05
            await harness.registry.handle_interaction(interaction)
            self.assertEqual([call[0] for call in rest.calls], ["POST", "POST"])
            self.assertTrue(rest.calls[0][1].endswith("/callback"))
            self.assertEqual(rest.calls[0][2], {"type": "deferred_update_message"})
            self.assertTrue(rest.calls[1][1].endswith("/followups"))
            self.assertIs(rest.calls[1][2].get("ephemeral"), True)
            self.assertIn("introuvable", rest.calls[1][2]["content"])
        finally:
            harness.close()


if __name__ == "__main__":
    unittest.main()
