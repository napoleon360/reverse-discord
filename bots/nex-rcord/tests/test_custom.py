from __future__ import annotations

import dataclasses
import random
import unittest
from typing import cast

from rcord_bot import Intents, Permissions
from rcord_bot.models import Message

from nex_rcord.app import REQUESTED_INTENTS
from nex_rcord.core.automod import RuleConfig
from nex_rcord.core.custom import CUSTOM_MAX, EMPTY_OUTPUT, CustomStore, clean_args, normalize_keyword, normalize_name, parse_color, parse_template, render, split_trigger
from nex_rcord.core.errors import InvalidArgument
from nex_rcord.core.permissions import GRANT_ROLES
from nex_rcord.core.security_store import SecurityStore
from tests.slash import Panels, Reply
from tests.support import BOT_ROLE, CHIEF, CHIEF_ROLE, GENERAL, GUILD, HELPER_ROLE, MEMBER, OTHER, role

STEP = 3.5


def message(message_id: str, author: str, content: str, **extra: object) -> Message:
    data: dict[str, object] = {"id": message_id, "channel_id": GENERAL, "guild_id": GUILD, "author_id": author, "content": content}
    data.update(extra)
    return cast("Message", data)


class Templates(unittest.TestCase):
    def test_variables_render_without_ever_reading_the_arguments_again(self) -> None:
        template = parse_template("Salut {args} ! Dé : {random:1-6} · {choose:pile|face}")
        self.assertTrue(template.uses_args)
        rng = random.Random(4)
        output = render(template, "{random:1-999} {choose:a|b} {args}", rng)
        self.assertTrue(output.startswith("Salut {random:1-999} {choose:a|b} {args} ! Dé : "))
        self.assertIn(output.split("Dé : ")[1][0], "123456")
        self.assertTrue(output.endswith(("pile", "face")))
        self.assertEqual(render(parse_template("{args}"), "", rng), EMPTY_OUTPUT)

    def test_broadcasts_role_mentions_and_unknown_variables_are_refused(self) -> None:
        cases = {
            "Coucou @everyone": "custom.mention_blocked",
            "Coucou @HERE": "custom.mention_blocked",
            "Appel <@&3001>": "custom.mention_blocked",
            "{random:9}": "custom.random_invalid",
            "{random:1-99999999999}": "custom.random_invalid",
            "{choose:seul}": "custom.choose_invalid",
            "{choose:a||b}": "custom.choose_invalid",
            "{user}": "custom.variable_unknown",
            "{args:x}": "custom.variable_unknown",
            "   ": "custom.body_empty",
            "x" * 2_001: "custom.body_long",
            "{args}" * 26: "custom.too_many_variables",
        }
        for body, key in cases.items():
            with self.assertRaises(InvalidArgument, msg=body[:30]) as caught:
                parse_template(body)
            self.assertEqual(caught.exception.key, key, body[:30])
        self.assertEqual(len(parse_template("<@1004> merci").tokens), 1)

    def test_names_keywords_colours_and_triggers(self) -> None:
        self.assertEqual(normalize_name("Règles Serveur"), "regles-serveur")
        for raw in ("-tiret", "", "x" * 33, "a/b"):
            with self.assertRaises(InvalidArgument):
                normalize_name(raw)
        self.assertEqual(normalize_keyword(" !Regles "), "!regles")
        self.assertIsNone(normalize_keyword("   "))
        for raw, key in (("%regles", "custom.keyword_percent"), ("re%gles", "custom.keyword_percent"), ("deux mots", "custom.keyword_invalid"), ("/regles", "custom.keyword_invalid"), ("@regles", "custom.keyword_invalid"), ("x" * 33, "custom.keyword_invalid")):
            with self.assertRaises(InvalidArgument) as caught:
                normalize_keyword(raw)
            self.assertEqual(caught.exception.key, key)
        self.assertEqual(parse_color("#5865f2"), 0x5865F2)
        self.assertIsNone(parse_color(""))
        with self.assertRaises(InvalidArgument):
            parse_color("bleu")
        self.assertEqual(split_trigger("  !Regles   lisez   bien "), ("!regles", "lisez   bien"))
        self.assertIsNone(split_trigger("   "))
        self.assertEqual(clean_args("  a   b  "), "a b")
        self.assertEqual(len(clean_args("x" * 500)), 200)


class CustomStorage(unittest.TestCase):
    def setUp(self) -> None:
        self.panels = Panels()
        self.store = CustomStore(self.panels.world.store)

    def tearDown(self) -> None:
        self.panels.close()

    def test_names_and_keywords_stay_unique_and_the_count_is_capped(self) -> None:
        saved = self.store.save(GUILD, CHIEF, "regles", "!regles", "Lisez le règlement", None)
        self.assertEqual((saved.kind, saved.keyword), ("text", "!regles"))
        with self.assertRaises(InvalidArgument) as caught:
            self.store.save(GUILD, CHIEF, "regles", None, "Autre", None)
        self.assertEqual(caught.exception.key, "custom.name_taken")
        with self.assertRaises(InvalidArgument) as caught:
            self.store.save(GUILD, CHIEF, "autre", "!regles", "Autre", None)
        self.assertEqual(caught.exception.key, "custom.keyword_taken")
        renamed = self.store.save(GUILD, CHIEF, "reglement", "!regles", "Lisez-le", 0x5865F2, original="regles")
        self.assertEqual((renamed.name, renamed.kind, renamed.color), ("reglement", "embed", 0x5865F2))
        self.assertIsNone(self.store.command(GUILD, "regles"))
        assert self.store.by_keyword(GUILD, "!regles") is not None
        for index in range(CUSTOM_MAX - 1):
            self.store.save(GUILD, CHIEF, f"cmd-{index}", None, "ok", None)
        with self.assertRaises(InvalidArgument) as caught:
            self.store.save(GUILD, CHIEF, "une-de-trop", None, "ok", None)
        self.assertEqual(caught.exception.key, "custom.too_many")


class CustomJourney(unittest.IsolatedAsyncioTestCase):
    async def asyncSetUp(self) -> None:
        self.panels = Panels()
        self.world = self.panels.world
        self.store = CustomStore(self.world.store)
        self.counter = 0

    async def asyncTearDown(self) -> None:
        self.panels.close()

    def t(self, key: str, **values: object) -> str:
        return self.world.catalog.text("fr", key, **values)

    async def slash(self, author: str, path: str, **options: object) -> Reply:
        self.world.clock.advance(STEP)
        return await self.panels.slash(author, path, **options)

    async def click(self, author: str, custom_id: str, values: list[str] | None = None) -> Reply:
        self.world.clock.advance(STEP)
        return await self.panels.click(author, custom_id, values)

    async def submit(self, author: str, custom_id: str, fields: dict[str, str]) -> Reply:
        self.world.clock.advance(STEP)
        return await self.panels.submit(author, custom_id, fields)

    async def say(self, author: str, content: str, **extra: object) -> list[str]:
        self.counter += 1
        outcomes = await self.panels.pipeline.process(message(str(41_000 + self.counter), author, content, **extra))
        return [outcome.status for outcome in outcomes if outcome.stage == "custom_commands"]

    async def open_section(self) -> Reply:
        home = await self.slash(CHIEF, "config voir")
        self.assertIn("perso", home.option_values("cfg:config"))
        return await self.click(CHIEF, home.control("cfg:config")["custom_id"], ["perso"])

    async def test_every_command_up_to_the_limit_is_reachable_from_the_panel(self) -> None:
        names = [f"cmd{index:02d}" for index in range(CUSTOM_MAX)]
        for name in names:
            self.store.save(GUILD, CHIEF, name, None, f"Réponse {name}", None)
        first = await self.open_section()
        self.assertEqual(first.option_values("ccmd:pick"), names[:25])
        self.assertEqual(first.control("ccmd:at")["label"], "Page 1 sur 2")
        self.assertTrue(first.control("ccmd:new")["disabled"])
        following = [custom_id for custom_id in first.custom_ids if ":ccmd:page:" in custom_id][-1]
        self.assertTrue(following.endswith(":2"))
        second = await self.click(CHIEF, following)
        self.assertEqual(second.option_values("ccmd:pick"), names[25:])
        self.assertIn("cmd49", second.text)
        self.assertNotIn("cmd00", second.text)
        detail = await self.click(CHIEF, second.control("ccmd:pick")["custom_id"], ["cmd49"])
        self.assertIn("Réponse cmd49", detail.text)
        beyond = await self.click(CHIEF, following.rsplit(":", 1)[0] + ":9")
        self.assertEqual(beyond.option_values("ccmd:pick"), names[25:])

    async def create(self, fields: dict[str, str]) -> Reply:
        section = await self.open_section()
        form = await self.click(CHIEF, section.control("ccmd:new")["custom_id"])
        self.assertEqual(form.kind, "modal")
        return await self.submit(CHIEF, form.body["custom_id"], fields)

    async def test_the_section_explains_that_trigger_words_need_message_content(self) -> None:
        section = await self.open_section()
        self.assertIn(self.t("custom.intent_on"), section.text)
        self.assertIn("{args}", section.text)
        self.panels.host.intents = lambda: REQUESTED_INTENTS & ~Intents.MESSAGE_CONTENT
        again = await self.open_section()
        self.assertIn(self.t("custom.intent_off"), again.text)
        refused = await self.slash(MEMBER, "config voir")
        self.assertTrue(refused.ephemeral)
        self.assertNotIn(self.t("config.sections.perso"), refused.text)

    async def test_a_command_built_in_config_answers_through_perso_and_its_trigger_word(self) -> None:
        saved = await self.create({"nom": "Règles", "declencheur": "!Regles", "contenu": "Bienvenue {args} ! Lisez le règlement.", "couleur": ""})
        self.assertIn(self.t("custom.saved", name="regles"), saved.text)
        self.assertIn("`!regles`", saved.text)
        answer = await self.slash(MEMBER, "perso", nom="regles", arguments="Camille @everyone")
        self.assertFalse(answer.ephemeral)
        self.assertEqual(answer.body.get("content"), "Bienvenue Camille \\@everyone ! Lisez le règlement.")
        completed = await self.panels.autocomplete(MEMBER, "perso", "nom", "reg")
        self.assertEqual([choice["value"] for choice in completed], ["regles"])
        self.assertEqual(await self.say(MEMBER, "!REGLES Dominique"), ["consumed"])
        reply = self.world.sender.posts[-1]
        self.assertEqual((reply.channel_id, reply.content), (GENERAL, "Bienvenue Dominique ! Lisez le règlement."))
        stored = self.store.command(GUILD, "regles")
        assert stored is not None
        self.assertEqual(stored.uses, 2)
        unknown = await self.slash(MEMBER, "perso", nom="inconnue")
        self.assertIn(self.t("custom.unknown", name="inconnue"), unknown.text)

    async def test_a_trigger_in_a_spoiler_channel_answers_only_in_that_channel(self) -> None:
        self.store.save(GUILD, CHIEF, "regles", "!regles", "Lisez le règlement {args}", None)
        before = len(self.world.sender.posts)
        self.assertEqual(await self.say(MEMBER, "!regles le héros meurt", spoiler=True), ["consumed"])
        answers = self.world.sender.posts[before:]
        self.assertEqual(len(answers), 1)
        self.assertEqual((answers[0].channel_id, answers[0].content), (GENERAL, "Lisez le règlement le héros meurt"))

    async def test_bots_webhooks_automod_and_bursts_never_trigger_a_command(self) -> None:
        self.store.save(GUILD, CHIEF, "regles", "!regles", "Lisez le règlement {args}", None)
        sent = len(self.world.sender.posts)
        self.assertEqual(await self.say(MEMBER, "!regles", author_bot=True), [])
        self.assertEqual(await self.say(MEMBER, "!regles", app={"webhook_id": "88"}), [])
        SecurityStore(self.world.store).save_rule(GUILD, dataclasses.replace(RuleConfig.default("words"), enabled=True, entries=("connard",)))
        self.assertEqual(await self.say(MEMBER, "!regles connard"), [])
        notices = len(self.world.sender.posts)
        self.assertEqual(await self.say(MEMBER, "%regles"), ["ok"])
        self.assertEqual(len(self.world.sender.posts), notices)
        self.world.clock.advance(10)
        self.assertEqual(await self.say(MEMBER, "!regles"), ["consumed"])
        answered = len(self.world.sender.posts)
        self.assertEqual(await self.say(OTHER, "!regles"), ["consumed"])
        self.assertEqual(len(self.world.sender.posts), answered)
        self.world.clock.advance(6)
        self.assertEqual(await self.say(OTHER, "!regles"), ["consumed"])
        self.assertEqual(len(self.world.sender.posts), answered + 1)
        self.assertGreater(answered, sent)

    async def test_an_embed_command_tests_privately_then_toggles_a_delegable_role(self) -> None:
        guilds = self.world.guilds
        guilds.role_list = [role(BOT_ROLE, "Nex", 5, GRANT_ROLES | Permissions.MANAGE_MESSAGES | Permissions.MODERATE_MEMBERS | Permissions.KICK_MEMBERS) if entry["id"] == BOT_ROLE else entry for entry in guilds.role_list]
        saved = await self.create({"nom": "joueur", "declencheur": "", "contenu": "Vous avez rejoint les joueurs {choose:🎮|🕹️}", "couleur": "#E8590C"})
        self.assertIn(self.t("custom.kinds.embed"), saved.text)
        preview = await self.click(CHIEF, saved.control("ccmd:test")["custom_id"])
        self.assertTrue(preview.ephemeral)
        self.assertIn(self.t("custom.test_title"), preview.text)
        guilds.role_list.append(role("3010", "Vétérans", 6))
        too_high = await self.click(CHIEF, saved.control("ccmd:role")["custom_id"], ["3010"])
        self.assertIn(self.t("autoroles.above_bot", role="Vétérans"), too_high.text)
        admin = await self.click(CHIEF, saved.control("ccmd:role")["custom_id"], [CHIEF_ROLE])
        self.assertIn(self.t("permissions.auto_role_admin", role="Chefs"), admin.text)
        delegated = await self.click(CHIEF, saved.control("ccmd:role")["custom_id"], [HELPER_ROLE])
        self.assertIn(self.t("custom.role_set", role=f"<@&{HELPER_ROLE}>"), delegated.text)
        joined = await self.slash(MEMBER, "perso", nom="joueur")
        self.assertEqual(joined.body.get("content", ""), "")
        self.assertIn("Vous avez rejoint les joueurs", joined.text)
        self.assertIn(self.t("custom.role_added", role=f"<@&{HELPER_ROLE}>"), joined.text)
        self.assertIn(("add_role", MEMBER, HELPER_ROLE), guilds.calls)
        self.world.clock.advance(5)
        left = await self.slash(OTHER, "perso", nom="joueur")
        self.assertIn(self.t("custom.role_removed", role=f"<@&{HELPER_ROLE}>"), left.text)

    async def test_percent_triggers_and_blocked_mentions_are_refused_in_the_form(self) -> None:
        refused = await self.create({"nom": "promo", "declencheur": "%promo", "contenu": "Promo !", "couleur": ""})
        self.assertIn(self.t("custom.keyword_percent"), refused.text)
        ping = await self.create({"nom": "alerte", "declencheur": "", "contenu": "Alerte @here", "couleur": ""})
        self.assertIn(self.t("custom.mention_blocked"), ping.text)
        self.assertEqual(self.store.count(GUILD), 0)


if __name__ == "__main__":
    unittest.main()
