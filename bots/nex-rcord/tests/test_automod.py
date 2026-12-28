from __future__ import annotations

import dataclasses
import json
import unittest
from pathlib import Path
from typing import Any, cast
from unittest import mock

from rcord_bot.models import Message

from nex_rcord.core.automod import (
    UNDRAWN,
    AUTOMOD_RULES,
    BurstGuard,
    FloodTracker,
    InviteRef,
    RuleConfig,
    check_content,
    check_flood,
    invite_refs,
)
from nex_rcord.core.events import edit_event
from nex_rcord.core.guilds import StoredMessage
from nex_rcord.core.security_store import SecurityStore
from nex_rcord.core.translate import Translation, TranslationHub

from .slash import Panels, Reply
from .support import CATEGORY, CHIEF, GENERAL, GUILD, LOGS, MEMBER, MODERATOR, NESTED, OTHER, OWNER, PRIVATE, THREAD_PARENT, VERIFY


def rule(name: str, **changes: object) -> RuleConfig:
    return dataclasses.replace(RuleConfig.default(name), enabled=True, **changes)


def message(message_id: str, author: str, content: str, channel: str = GENERAL, thread: str | None = None) -> Message:
    data: dict[str, object] = {"id": message_id, "channel_id": channel, "guild_id": GUILD, "author_id": author, "content": content}
    if thread is not None:
        data["thread_id"] = thread
    return cast("Message", data)


class Engine(unittest.TestCase):
    def test_banned_words_resist_the_usual_bypasses(self) -> None:
        words = rule("words", entries=("connard", "con", "nul*"))
        for text in ("CONNARD", "c0nn4rd", "c.o.n.n.a.r.d", "c o n n a r d", "cooonnnard", "cönnard", "Сonnard", "connards", "un con !", "le c-o-n", "nullissime"):
            self.assertIsNotNone(check_content(words, text, None), text)
        for text in ("conseil", "annuler", "bonjour à tous", "concert"):
            self.assertIsNone(check_content(words, text, None), text)

    def test_a_banned_word_cut_by_a_sign_that_rcord_does_not_draw_is_still_caught(self) -> None:
        words = rule("words", entries=("arnaque", "vente privée"))
        for cut in ("\x0c", "\r", "\u2028", "\u2029", "\r\x0c"):
            for text in (f"une arn{cut}aque", f"arnaque{cut}bonjour", f"vente{cut}privée", f"vente pri{cut}vée"):
                self.assertIsNotNone(check_content(words, text, None), ascii(text))
        for text in ("arn aque", "arn\taque", "arn\naque", "arn\r\naque", "bonjour\rà tous"):
            self.assertIsNone(check_content(words, text, None), ascii(text))

    def test_the_undrawn_signs_are_the_ones_of_the_server(self) -> None:
        shared = json.loads((Path(__file__).parents[3] / "crates/rcord-proto/src/undrawn_vectors.json").read_text(encoding="utf-8"))
        signs = [int(sign, 16) for sign in shared["undrawn"]]
        self.assertEqual(sorted(UNDRAWN), signs)
        words = rule("words", entries=("arnaque",))
        for sign in signs:
            self.assertIsNotNone(check_content(words, f"une arn{chr(sign)}aque", None), f"{sign:04X}")

    def test_counting_rules_trigger_at_their_threshold(self) -> None:
        mentions = rule("mentions")
        self.assertIsNotNone(check_content(mentions, "<@1> <@2> <@3> <@&4> @everyone", None))
        self.assertIsNone(check_content(mentions, "<@1> <@1> <@1> <@1> <@1>", None))
        caps = rule("caps")
        self.assertIsNotNone(check_content(caps, "BONJOUR A TOUS LES AMIS", None))
        self.assertIsNone(check_content(caps, "OK SUPER", None))
        self.assertIsNone(check_content(caps, "Bonjour à tous les amis", None))
        emojis = rule("emojis")
        self.assertIsNotNone(check_content(emojis, "\U0001f600" * 8, None))
        self.assertIsNotNone(check_content(emojis, "<:a:1><:b:2><a:c:3>" + "\U0001f600" * 5, None))
        self.assertIsNone(check_content(emojis, "\U0001f468‍\U0001f469‍\U0001f467 merci", None))
        zalgo = rule("zalgo")
        self.assertIsNotNone(check_content(zalgo, "h́̂̃̄̅̆ė̈̉̊", None))
        self.assertIsNone(check_content(zalgo, "éèê café", None))

    def test_links_allow_the_instance_and_listed_domains(self) -> None:
        links = rule("links", entries=("exemple.org",))
        self.assertEqual(check_content(links, "va sur https://evil.com/x", None), check_content(links, "https://evil.com", None))
        self.assertIsNotNone(check_content(links, "www.evil.net", None))
        self.assertIsNone(check_content(links, "https://docs.exemple.org/a", None))
        self.assertIsNone(check_content(links, "https://chat.local:8080/x", "chat.local"))

    def test_invites_split_foreign_and_instance_codes(self) -> None:
        found = invite_refs("rejoins discord.gg/abc et https://chat.local/invite/XyZ et rcord://invite/Q1")
        self.assertEqual(found.foreign, 1)
        self.assertEqual(found.local, (InviteRef("chat.local", "XyZ"), InviteRef(None, "Q1")))

    def test_flood_rules_count_inside_their_window(self) -> None:
        tracker = FloodTracker()
        spam = rule("spam")
        duplicates = rule("duplicates")
        for index in range(4):
            tracker.record(GUILD, MEMBER, f"message {index}", 100.0 + index * 0.5)
        self.assertIsNone(check_flood(spam, tracker, GUILD, MEMBER, "", 102.0))
        tracker.record(GUILD, MEMBER, "message 5", 102.5)
        self.assertIsNotNone(check_flood(spam, tracker, GUILD, MEMBER, "", 102.5))
        self.assertIsNone(check_flood(spam, tracker, GUILD, MEMBER, "", 200.0))
        for moment in (300.0, 310.0, 320.0):
            tracker.record(GUILD, OWNER, "Salut !!", moment)
        self.assertIsNotNone(check_flood(duplicates, tracker, GUILD, OWNER, "SALUT !!", 320.0))
        self.assertIsNone(check_flood(duplicates, tracker, GUILD, OWNER, "autre chose", 320.0))

    def test_burst_guard_lets_one_sanction_through_per_cooldown(self) -> None:
        guard = BurstGuard(30.0)
        self.assertTrue(guard.allow((GUILD, MEMBER, "words"), 0.0))
        self.assertFalse(guard.allow((GUILD, MEMBER, "words"), 10.0))
        self.assertTrue(guard.allow((GUILD, MEMBER, "caps"), 10.0))
        self.assertTrue(guard.allow((GUILD, MEMBER, "words"), 31.0))

    def test_edit_decoder_follows_the_real_payload(self) -> None:
        decoded = edit_event({"id": "77", "channel_id": GENERAL, "guild_id": GUILD, "content": "nouveau", "edited": True})
        assert decoded is not None
        self.assertEqual((decoded.message_id, decoded.channel_id, decoded.thread_id), ("77", GENERAL, None))
        self.assertIsNone(edit_event({"id": "77", "channel_id": GENERAL, "guild_id": GUILD, "content": "x", "edited": False}))
        self.assertIsNone(edit_event({"id": "77", "channel_id": GENERAL, "content": "x"}))
        self.assertIsNone(edit_event(["pas", "un", "objet"]))
        self.assertFalse(decoded.spoiler)
        veiled = edit_event({"id": "78", "channel_id": GENERAL, "guild_id": GUILD, "content": "fin", "edited": True, "spoiler": True})
        assert veiled is not None
        self.assertTrue(veiled.spoiler)
        odd = edit_event({"id": "79", "channel_id": GENERAL, "guild_id": GUILD, "content": "fin", "edited": True, "spoiler": "oui"})
        assert odd is not None
        self.assertFalse(odd.spoiler)


class Screening(unittest.IsolatedAsyncioTestCase):
    def setUp(self) -> None:
        self.panels = Panels()
        self.world = self.panels.world
        self.security = SecurityStore(self.world.store)
        self.world.store.update_settings(GUILD, log_channel_id=LOGS)
        self.counter = 0

    def tearDown(self) -> None:
        self.panels.close()

    def enable(self, name: str, **changes: object) -> None:
        self.security.save_rule(GUILD, rule(name, **changes))

    async def say(self, author: str, content: str, channel: str = GENERAL, thread: str | None = None) -> str:
        self.counter += 1
        message_id = str(40_000 + self.counter)
        outcomes = await self.panels.pipeline.process(message(message_id, author, content, channel, thread))
        blocked = any(outcome.status == "blocked" for outcome in outcomes)
        return "blocked" if blocked else "allowed"

    async def test_a_blocked_message_is_deleted_noticed_logged_then_the_notice_goes(self) -> None:
        self.enable("words", entries=("connard",))
        self.assertEqual(await self.say(MEMBER, "quel c0nn4rd"), "blocked")
        self.assertIn((GENERAL, "40001"), self.world.guilds.deleted)
        notices = [post for post in self.world.sender.posts if post.channel_id == GENERAL]
        self.assertEqual(len(notices), 1)
        self.assertIn(f"<@{MEMBER}>", notices[0].content)
        self.assertTrue(any(post.channel_id == LOGS for post in self.world.sender.posts))
        self.assertEqual(await self.say(MEMBER, "bonjour à tous"), "allowed")
        self.world.clock.advance(30)
        await self.panels.events.tick()
        self.assertIn((GENERAL, notices[0].message_id), self.world.guilds.deleted)

    def log_text(self) -> str:
        return " ".join(str(cast("Any", embed).to_dict()) for post in self.world.sender.posts if post.channel_id == LOGS for embed in post.embeds)

    async def test_the_log_of_a_spoiler_message_shows_neither_its_text_nor_what_matched(self) -> None:
        self.enable("words", entries=("connard",))
        self.enable("links")
        veiled = cast("Message", {"id": "41001", "channel_id": GENERAL, "guild_id": GUILD, "author_id": MEMBER, "content": "le héros meurt, connard", "spoiler": True})
        outcomes = await self.panels.pipeline.process(veiled)
        self.assertTrue(any(outcome.status == "blocked" for outcome in outcomes))
        self.assertIn((GENERAL, "41001"), self.world.guilds.deleted)
        logged = self.log_text()
        self.assertIn("Masqué : message d’un salon Spoiler", logged)
        for secret in ("héros", "connard"):
            self.assertNotIn(secret, logged)
        self.world.sender.posts.clear()
        self.world.clock.advance(60)
        linked = cast("Message", {"id": "41002", "channel_id": GENERAL, "guild_id": GUILD, "author_id": OTHER, "content": "la fin sur https://fuite.example.net/fin", "spoiler": True})
        await self.panels.pipeline.process(linked)
        logged = self.log_text()
        self.assertIn("Masqué : message d’un salon Spoiler", logged)
        self.assertNotIn("fuite.example.net", logged)
        self.world.sender.posts.clear()
        self.world.clock.advance(60)
        self.assertEqual(await self.say(MEMBER, "quel connard"), "blocked")
        logged = self.log_text()
        self.assertIn("quel connard", logged)
        self.assertNotIn("Masqué", logged)

    async def test_the_text_of_an_adult_message_reaches_the_log_only_when_the_log_is_adult_too(self) -> None:
        self.enable("words", entries=("connard",))
        guilds = self.world.guilds
        for adult, shown in (((GENERAL,), False), ((GENERAL, LOGS), True), ((LOGS,), True)):
            guilds.adults_only(*adult)
            self.world.sender.posts.clear()
            self.world.clock.advance(60)
            self.assertEqual(await self.say(MEMBER, "une scène crue, connard"), "blocked")
            logged = self.log_text()
            self.assertEqual("scène crue" in logged, shown, adult)
            self.assertEqual("connard" in logged, shown, adult)
            self.assertEqual("Masqué : message d’un salon 18+" in logged, not shown, adult)

    async def test_an_edited_spoiler_message_is_logged_without_its_text(self) -> None:
        self.enable("words", entries=("connard",))
        self.assertEqual(await self.say(MEMBER, "bonjour"), "allowed")
        event = edit_event({"id": "40001", "channel_id": GENERAL, "guild_id": GUILD, "content": "le traître est un connard", "edited": True, "spoiler": True})
        assert event is not None
        await self.panels.events.message_edited(event)
        self.assertIn((GENERAL, "40001"), self.world.guilds.deleted)
        logged = self.log_text()
        self.assertIn("Masqué : message d’un salon Spoiler", logged)
        for secret in ("traître", "connard"):
            self.assertNotIn(secret, logged)

    async def test_a_burst_of_blocked_messages_brings_a_single_sanction(self) -> None:
        self.enable("words", entries=("connard",), action="warn")
        for _ in range(4):
            self.assertEqual(await self.say(MEMBER, "connard"), "blocked")
        self.assertEqual(len([entry for entry in self.world.guilds.deleted if entry[0] == GENERAL]), 4)
        self.assertEqual(self.world.store.count_cases_for(GUILD, MEMBER), 1)
        self.assertEqual(len([post for post in self.world.sender.posts if post.channel_id == GENERAL]), 1)

    async def test_channel_exemptions_cover_threads_and_category_children(self) -> None:
        self.enable("words", entries=("connard",), channels=frozenset({GENERAL, CATEGORY, THREAD_PARENT}))
        self.assertEqual(await self.say(MEMBER, "connard"), "allowed")
        self.assertEqual(await self.say(MEMBER, "connard", GENERAL, "8100"), "allowed")
        self.assertEqual(await self.say(MEMBER, "connard", NESTED), "allowed")
        self.assertEqual(await self.say(MEMBER, "connard", THREAD_PARENT, "8200"), "allowed")
        self.assertEqual(await self.say(MEMBER, "connard", PRIVATE), "blocked")

    async def test_a_message_in_a_thread_is_deleted_without_a_public_notice(self) -> None:
        self.enable("words", entries=("connard",))
        self.assertEqual(await self.say(MEMBER, "connard", THREAD_PARENT, "8300"), "blocked")
        self.assertEqual([post for post in self.world.sender.posts if post.channel_id == THREAD_PARENT], [])

    async def test_moderators_are_exempt_until_the_rule_says_otherwise(self) -> None:
        self.enable("caps")
        loud = "BONJOUR A TOUS LES AMIS"
        self.assertEqual(await self.say(MODERATOR, loud), "allowed")
        self.assertEqual(await self.say(OWNER, loud), "allowed")
        self.assertEqual(await self.say(CHIEF, loud), "allowed")
        self.enable("caps", exempt_moderators=False)
        self.assertEqual(await self.say(MODERATOR, loud), "blocked")
        self.assertEqual(await self.say(OWNER, loud), "allowed")
        self.assertEqual(await self.say(MEMBER, loud), "blocked")

    async def test_an_exempt_role_skips_the_rule(self) -> None:
        self.enable("words", entries=("connard",), roles=frozenset({"3004"}))
        self.assertEqual(await self.say("1005", "connard"), "allowed")
        self.assertEqual(await self.say(MEMBER, "connard"), "blocked")

    async def test_the_verification_channel_is_left_to_the_captcha(self) -> None:
        self.enable("words", entries=("connard",))
        self.security.update(GUILD, captcha_channel_id=VERIFY)
        self.assertEqual(await self.say(MEMBER, "connard", VERIFY), "allowed")

    async def test_an_edited_message_is_checked_again(self) -> None:
        self.enable("words", entries=("connard",))
        self.assertEqual(await self.say(MEMBER, "bonjour"), "allowed")
        event = edit_event({"id": "40001", "channel_id": GENERAL, "guild_id": GUILD, "content": "en fait connard", "edited": True})
        assert event is not None
        await self.panels.events.message_edited(event)
        self.assertIn((GENERAL, "40001"), self.world.guilds.deleted)
        self.world.guilds.stored[(GENERAL, "39000")] = StoredMessage(MEMBER, "ancien")
        unseen = edit_event({"id": "39000", "channel_id": GENERAL, "guild_id": GUILD, "content": "connard", "edited": True})
        assert unseen is not None
        await self.panels.events.message_edited(unseen)
        self.assertIn((GENERAL, "39000"), self.world.guilds.deleted)

    async def test_an_edit_by_a_moderator_stays(self) -> None:
        self.enable("words", entries=("connard",))
        self.assertEqual(await self.say(MODERATOR, "bonjour"), "allowed")
        event = edit_event({"id": "40001", "channel_id": GENERAL, "guild_id": GUILD, "content": "connard", "edited": True})
        assert event is not None
        await self.panels.events.message_edited(event)
        self.assertNotIn((GENERAL, "40001"), self.world.guilds.deleted)

    async def test_spam_and_duplicates_stop_the_flood(self) -> None:
        self.enable("duplicates")
        self.assertEqual(await self.say(MEMBER, "achetez"), "allowed")
        self.assertEqual(await self.say(MEMBER, "Achetez"), "allowed")
        self.assertEqual(await self.say(MEMBER, "ACHETEZ"), "blocked")
        self.enable("spam")
        results = [await self.say(OWNER if index % 2 else "1005", f"message {index}") for index in range(6)]
        self.assertEqual(results, ["allowed"] * 6)
        results = [await self.say("1005", f"suite {index}") for index in range(3)]
        self.assertIn("blocked", results)

    async def test_invites_to_this_server_pass_and_others_are_blocked(self) -> None:
        self.enable("invites")
        self.world.guilds.invites.update({"ICI": GUILD, "AILLEURS": "4242"})
        self.assertEqual(await self.say(MEMBER, "rejoignez rcord://invite/ICI"), "allowed")
        self.assertEqual(await self.say(MEMBER, "rejoignez rcord://invite/AILLEURS"), "blocked")
        self.assertEqual(await self.say(MEMBER, "discord.gg/abc"), "blocked")
        self.enable("invites", entries=("4242",))
        self.assertEqual(await self.say("1005", "rejoignez rcord://invite/AILLEURS"), "allowed")


class Preview(unittest.IsolatedAsyncioTestCase):
    def setUp(self) -> None:
        self.panels = Panels()
        self.world = self.panels.world
        SecurityStore(self.world.store).save_rule(GUILD, rule("links"))

    def tearDown(self) -> None:
        self.panels.close()

    async def test_the_preview_lists_every_rule_and_sends_nothing(self) -> None:
        reply = await self.panels.slash(OWNER, "config automod tester", texte="VA SUR https://evil.com MAINTENANT")
        self.assertTrue(reply.ephemeral)
        self.assertIn("evil.com", reply.text)
        self.assertIn("(règle active)", reply.text)
        self.assertIn("(règle inactive)", reply.text)
        self.assertEqual(reply.text.count("➖ "), 2)
        for name in AUTOMOD_RULES:
            self.assertIn(self.world.catalog.text("fr", f"automod.rules.{name}"), reply.text)
        self.assertEqual(self.world.sender.posts, [])
        self.assertEqual(self.world.guilds.deleted, [])
        again = await self.panels.click(OWNER, reply.control("am:test")["custom_id"])
        self.assertEqual(again.kind, "modal")

    async def open_list(self) -> Reply:
        home = await self.panels.slash(OWNER, "config automod voir")
        panel = await self.panels.click(OWNER, home.control("am:rule")["custom_id"], ["words"])
        form = await self.panels.click(OWNER, panel.control("am:list")["custom_id"])
        self.assertEqual(form.kind, "modal")
        return form

    def inputs(self, form: Reply) -> dict[str, dict[str, Any]]:
        return {str(entry["custom_id"]): entry for entry in form.body["components"]}

    async def test_a_short_list_is_edited_whole(self) -> None:
        store = SecurityStore(self.world.store)
        store.save_rule(GUILD, rule("words", entries=("zut", "flute")))
        form = await self.open_list()
        inputs = self.inputs(form)
        self.assertEqual(list(inputs), ["liste"])
        self.assertEqual(inputs["liste"]["value"], "zut" + chr(10) + "flute")
        saved = await self.panels.submit(OWNER, str(form.body["custom_id"]), {"liste": "zut, crotte" + chr(10) + "zut"})
        self.assertIn(self.world.catalog.text("fr", "automod.list_saved", count=2), saved.text)
        self.assertEqual(store.rule(GUILD, "words").entries, ("zut", "crotte"))

    async def test_a_list_too_long_for_the_form_is_edited_by_additions_and_removals_without_loss(self) -> None:
        store = SecurityStore(self.world.store)
        entries = tuple(f"mot{index:02d}" + "x" * 80 for index in range(90))
        store.save_rule(GUILD, rule("words", entries=entries))
        self.assertGreater(len(chr(10).join(entries)), 4000)
        form = await self.open_list()
        inputs = self.inputs(form)
        self.assertEqual(list(inputs), ["ajouter", "retirer"])
        self.assertEqual([entry.get("value") for entry in inputs.values()], [None, None])
        saved = await self.panels.submit(OWNER, str(form.body["custom_id"]), {"ajouter": "nouveau, " + entries[3], "retirer": entries[0] + chr(10) + entries[89]})
        self.assertIn(self.world.catalog.text("fr", "automod.list_saved", count=89), saved.text)
        kept = store.rule(GUILD, "words").entries
        self.assertEqual(kept, (*entries[1:89], "nouveau"))
        form = await self.open_list()
        full = await self.panels.submit(OWNER, str(form.body["custom_id"]), {"ajouter": chr(10).join(f"plus{index}" for index in range(12)), "retirer": ""})
        self.assertIn("100", full.text)
        self.assertEqual(store.rule(GUILD, "words").entries, kept)
        untouched = await self.panels.submit(OWNER, str(form.body["custom_id"]), {"ajouter": "", "retirer": ""})
        self.assertIn(self.world.catalog.text("fr", "automod.list_saved", count=89), untouched.text)
        self.assertEqual(store.rule(GUILD, "words").entries, kept)

    async def test_the_preview_is_refused_to_a_member(self) -> None:
        reply = await self.panels.slash(MEMBER, "config automod tester", texte="bonjour")
        self.assertTrue(reply.ephemeral)
        self.assertNotIn("evil.com", reply.text)
        self.assertEqual(self.world.sender.posts, [])


class BanPurge(unittest.IsolatedAsyncioTestCase):
    def setUp(self) -> None:
        self.panels = Panels()
        self.world = self.panels.world

    def tearDown(self) -> None:
        self.panels.close()

    def banned_with(self) -> list[str]:
        return [call[3] for call in self.world.guilds.calls if call[0] == "ban"]

    async def test_ban_keeps_messages_unless_asked(self) -> None:
        await self.panels.slash(CHIEF, "mod ban", membre=MEMBER)
        await self.panels.slash(CHIEF, "mod ban", membre="1005", supprimer_messages="7j")
        self.assertEqual(self.banned_with(), ["0", "604800"])

    async def test_softban_purges_a_day_by_default(self) -> None:
        await self.panels.slash(CHIEF, "mod softban", membre=MEMBER)
        await self.panels.slash(CHIEF, "mod softban", membre="1005", supprimer_messages="1h")
        self.assertEqual(self.banned_with(), ["86400", "3600"])

    async def test_an_unknown_window_is_refused(self) -> None:
        reply = await self.panels.slash(CHIEF, "mod ban", membre=MEMBER, supprimer_messages="2h")
        self.assertTrue(reply.ephemeral)
        self.assertIn("2h", reply.text)
        self.assertEqual(self.banned_with(), [])


class SpoilerReports(unittest.IsolatedAsyncioTestCase):
    def setUp(self) -> None:
        self.panels = Panels()
        self.world = self.panels.world
        self.world.store.update_settings(GUILD, log_channel_id=LOGS)

    def tearDown(self) -> None:
        self.panels.close()

    async def report(self, reported: dict[str, Any]) -> str:
        form = await self.panels.message_menu(OTHER, "Signaler au staff", reported)
        self.assertEqual(form.kind, "modal")
        with mock.patch.object(self.panels.bot.api, "message", mock.AsyncMock(return_value=reported)) as fetched:
            sent = await self.panels.submit(OTHER, cast("str", form.body["custom_id"]), {"raison": "Divulgâcheur"})
        fetched.assert_awaited_once_with(GENERAL, str(reported["id"]))
        self.assertTrue(sent.ephemeral)
        return " ".join(str(cast("Any", embed).to_dict()) for post in self.world.sender.posts if post.channel_id == LOGS for embed in post.embeds)

    async def test_a_report_of_a_spoiler_message_keeps_its_text_out_of_the_logs(self) -> None:
        logged = await self.report({"id": "42001", "channel_id": GENERAL, "guild_id": GUILD, "author_id": MEMBER, "content": "le héros meurt", "spoiler": True})
        self.assertIn("Masqué : message d’un salon Spoiler, à lire dans son salon", logged)
        self.assertIn("Divulgâcheur", logged)
        self.assertIn("42001", logged)
        self.assertNotIn("héros", logged)
        self.world.sender.posts.clear()
        logged = await self.report({"id": "42002", "channel_id": GENERAL, "guild_id": GUILD, "author_id": MEMBER, "content": "bonjour à tous"})
        self.assertIn("bonjour à tous", logged)
        self.assertNotIn("Masqué", logged)

    async def test_a_report_of_an_adult_message_keeps_its_text_out_of_the_logs(self) -> None:
        self.world.guilds.adults_only(GENERAL)
        logged = await self.report({"id": "42003", "channel_id": GENERAL, "guild_id": GUILD, "author_id": MEMBER, "content": "une scène crue"})
        self.assertIn("Masqué : message d’un salon 18+, à lire dans son salon", logged)
        self.assertIn("42003", logged)
        self.assertNotIn("scène crue", logged)


class SpoilerTranslation(unittest.IsolatedAsyncioTestCase):
    def setUp(self) -> None:
        self.panels = Panels()
        self.panels.world.store.update_settings(GUILD, translation_provider="libretranslate")

    def tearDown(self) -> None:
        self.panels.close()

    async def test_a_spoiler_message_is_never_sent_to_the_translator_nor_shown_translated(self) -> None:
        hub = self.panels.services.translation
        translated = Translation("the hero dies", "fr", "libretranslate")
        with mock.patch.object(TranslationHub, "available", new_callable=mock.PropertyMock, return_value=["libretranslate"]), mock.patch.object(hub, "translate", mock.AsyncMock(return_value=translated)) as translate:
            veiled = await self.panels.message_menu(OTHER, "Infos / Traduire message", {"id": "43001", "channel_id": GENERAL, "guild_id": GUILD, "author_id": MEMBER, "content": "le héros meurt", "spoiler": True})
            translate.assert_not_awaited()
            self.assertIn("Message d’un salon Spoiler", veiled.text)
            for secret in ("héros", "hero dies"):
                self.assertNotIn(secret, veiled.text)
            plain = await self.panels.message_menu(OTHER, "Infos / Traduire message", {"id": "43002", "channel_id": GENERAL, "guild_id": GUILD, "author_id": MEMBER, "content": "le héros meurt"})
            translate.assert_awaited_once()
            self.assertIn("the hero dies", plain.text)
            self.assertNotIn("Message d’un salon Spoiler", plain.text)


if __name__ == "__main__":
    unittest.main()
