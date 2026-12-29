from __future__ import annotations

import unittest
from collections.abc import Awaitable, Callable
from typing import Any, cast

from rcord_bot import ForbiddenError, Permissions, RcordApiError
from rcord_bot.files import AttachmentBuilder
from rcord_bot.models import Message

from nex_rcord.cogs.tickets import TicketsCog
from nex_rcord.core.errors import InvalidArgument
from nex_rcord.core.guilds import ChannelInfo, HistoryEmbed, HistoryMessage, history_message
from nex_rcord.core.i18n import Catalog
from nex_rcord.core.music_store import MusicStore, SavedTrack
from nex_rcord.core.ticket_store import CATEGORIES_MAX, REOPEN_SECONDS, TicketStore
from nex_rcord.core.transcript import TranscriptEmbed, TranscriptMessage, TranscriptMeta, render_transcript
from tests.slash import Panels, Reply
from tests.support import BOT, BOT_ROLE, CHIEF, GENERAL, GUILD, HELPER_ROLE, LOGS, MEMBER, MODERATOR, OTHER, Post, World, role

STEP = 3.5
TICKET_CHANNEL = "2101"
BOT_BITS = Permissions.VIEW_CHANNEL | Permissions.SEND_MESSAGES | Permissions.ATTACH_FILES | Permissions.MANAGE_CHANNELS | Permissions.MANAGE_ROLES
DECOY = "<script>alert('x')</script> & \"quotes\" <img src=x onerror=alert(1)>"


def chat(channel: str, author: str, content: str = "bonjour") -> Message:
    return cast("Message", {"id": "88", "channel_id": channel, "guild_id": GUILD, "author_id": author, "content": content})


class TicketStorage(unittest.TestCase):
    def setUp(self) -> None:
        self.world = World()
        self.tickets = TicketStore(self.world.store)

    def tearDown(self) -> None:
        self.world.close()

    def test_erasing_a_server_removes_its_music_and_ticket_rows(self) -> None:
        music = MusicStore(self.world.store)
        music.update(GUILD, volume=120, dj_role_id=HELPER_ROLE)
        playlist = music.create_playlist(GUILD, MEMBER, "Soirée")
        music.add_tracks(GUILD, MEMBER, playlist.playlist_id, [SavedTrack("station", "lofi", "Lofi calme")])
        music.toggle_like(GUILD, MEMBER, SavedTrack("station", "pluie", "Pluie"))
        self.tickets.update(GUILD, log_channel_id=LOGS)
        help_desk = self.tickets.add_category(GUILD, "Assistance")
        self.tickets.set_questions(GUILD, help_desk.category_id, ["Votre pseudo ?"])
        ticket = self.tickets.reserve(help_desk, MEMBER)
        self.tickets.attach(ticket.ticket_id, TICKET_CHANNEL)
        self.tickets.activate(ticket.ticket_id, [("Votre pseudo ?", "Camille")])
        self.assertGreaterEqual(self.world.store.guild_row_count(GUILD), 9)
        self.world.store.erase_guild(GUILD)
        self.assertEqual(self.world.store.guild_row_count(GUILD), 0)
        self.assertIsNone(self.tickets.ticket(ticket.ticket_id))
        self.assertEqual(music.settings(GUILD).volume, 100)

    def test_numbers_come_from_one_counter_shared_by_every_connection(self) -> None:
        help_desk = self.tickets.add_category(GUILD, "Assistance")
        reports = self.tickets.add_category(GUILD, "Signalements")
        second = World(self.world.folder, self.world.clock)
        try:
            other_store = TicketStore(second.store)
            first = self.tickets.reserve(help_desk, MEMBER)
            parallel = other_store.reserve(help_desk, OTHER)
            third = self.tickets.reserve(reports, MEMBER)
        finally:
            second.close()
        self.assertEqual([first.number, parallel.number, third.number], [1, 2, 3])
        self.assertEqual((first.label, first.channel_name), ("#0001", "ticket-0001"))

    def test_one_open_ticket_per_member_and_category(self) -> None:
        help_desk = self.tickets.add_category(GUILD, "Assistance")
        ticket = self.tickets.reserve(help_desk, MEMBER)
        with self.assertRaises(InvalidArgument) as caught:
            self.tickets.reserve(help_desk, MEMBER)
        self.assertEqual(caught.exception.key, "tickets.already_opening")
        self.tickets.attach(ticket.ticket_id, TICKET_CHANNEL)
        self.tickets.activate(ticket.ticket_id)
        with self.assertRaises(InvalidArgument) as caught:
            self.tickets.reserve(help_desk, MEMBER)
        self.assertEqual((caught.exception.key, caught.exception.values["channel"]), ("tickets.already_open", f"<#{TICKET_CHANNEL}>"))
        self.assertIsNotNone(self.tickets.close(ticket.ticket_id, MEMBER, None))
        again = self.tickets.reserve(help_desk, MEMBER)
        self.assertEqual(again.number, 2)
        with self.assertRaises(InvalidArgument) as caught:
            self.tickets.reopen(ticket.ticket_id)
        self.assertEqual(caught.exception.key, "tickets.reopen_conflict")

    def test_claim_and_first_response_happen_once(self) -> None:
        help_desk = self.tickets.add_category(GUILD, "Assistance")
        ticket = self.tickets.reserve(help_desk, MEMBER)
        self.tickets.attach(ticket.ticket_id, TICKET_CHANNEL)
        self.tickets.activate(ticket.ticket_id)
        self.assertIsNotNone(self.tickets.claim(ticket.ticket_id, OTHER))
        self.assertIsNone(self.tickets.claim(ticket.ticket_id, CHIEF))
        self.assertIsNone(self.tickets.unclaim(ticket.ticket_id, CHIEF))
        self.assertIsNotNone(self.tickets.unclaim(ticket.ticket_id, None))
        self.assertIsNone(self.tickets.first_response(TICKET_CHANNEL, MEMBER))
        self.world.clock.advance(90)
        answered = self.tickets.first_response(TICKET_CHANNEL, OTHER)
        assert answered is not None
        self.assertEqual((answered.first_responder_id, (answered.first_response_at or 0) - answered.created_at), (OTHER, 90))
        self.assertIsNone(self.tickets.first_response(TICKET_CHANNEL, CHIEF))
        self.assertIsNone(self.tickets.awaiting_response(TICKET_CHANNEL))

    def test_deletion_waits_for_the_transcript_and_the_reopen_window(self) -> None:
        help_desk = self.tickets.add_category(GUILD, "Assistance")
        ticket = self.tickets.reserve(help_desk, MEMBER)
        self.tickets.attach(ticket.ticket_id, TICKET_CHANNEL)
        self.tickets.activate(ticket.ticket_id)
        closed = self.tickets.close(ticket.ticket_id, OTHER, "Réglé")
        assert closed is not None
        self.assertEqual(closed.delete_at, (closed.closed_at or 0) + REOPEN_SECONDS)
        self.world.clock.advance(REOPEN_SECONDS + 1)
        self.assertEqual([entry.ticket_id for entry in self.tickets.due(int(self.world.clock()))], [ticket.ticket_id])
        self.assertFalse(self.tickets.claim_deletion(ticket.ticket_id))
        self.assertIsNone(self.tickets.reopen(ticket.ticket_id))
        self.tickets.mark_transcript(ticket.ticket_id)
        self.assertTrue(self.tickets.claim_deletion(ticket.ticket_id))
        self.assertFalse(self.tickets.claim_deletion(ticket.ticket_id))
        self.tickets.restore_deleting(ticket.ticket_id, 300)
        restored = self.tickets.ticket(ticket.ticket_id)
        assert restored is not None
        self.assertEqual((restored.status, restored.attempts), ("closed", 1))

    def test_category_limits_hold(self) -> None:
        for index in range(CATEGORIES_MAX):
            self.tickets.add_category(GUILD, f"Catégorie {index}")
        with self.assertRaises(InvalidArgument) as caught:
            self.tickets.add_category(GUILD, "Une de trop")
        self.assertEqual(caught.exception.key, "tickets.categories_full")
        first = self.tickets.categories(GUILD)[0]
        with self.assertRaises(InvalidArgument):
            self.tickets.set_questions(GUILD, first.category_id, ["a", "b", "c", "d", "e", "f"])
        with self.assertRaises(InvalidArgument):
            self.tickets.set_questions(GUILD, first.category_id, ["x" * 46])
        with self.assertRaises(InvalidArgument):
            self.tickets.add_category(GUILD, "catégorie 0")
        saved = self.tickets.set_questions(GUILD, first.category_id, ["  Votre   pseudo ? ", "", "Le souci"])
        self.assertEqual(saved.questions, ("Votre pseudo ?", "Le souci"))


class Transcripts(unittest.TestCase):
    def test_the_html_is_standalone_and_escapes_everything(self) -> None:
        catalog = Catalog.load()

        def t(key: str, **values: object) -> str:
            return catalog.text("fr", key, **values)

        meta = TranscriptMeta("Serveur <b>", "#0007", "Aide \"x\"", "Camille <i>", 1_800_000_000, 1_800_000_600, "Modo", DECOY, None, None, "fr")
        messages = [
            TranscriptMessage("1", MEMBER, "Camille</span><script>", False, 1_800_000_000, DECOY, (), ("photo<1>.png",), True),
            TranscriptMessage("2", BOT, "Nex", True, 1_800_000_010, "", (TranscriptEmbed("<h1>titre</h1>", DECOY, (("<b>nom</b>", "<i>valeur</i>"),)),)),
        ]
        document = render_transcript(meta, messages, t).decode("utf-8")
        self.assertTrue(document.startswith("<!DOCTYPE html>"))
        self.assertIn("Content-Security-Policy", document)
        self.assertIn("default-src 'none'", document)
        for raw in ("<script", "<img", "<h1>titre", "<b>nom", "<i>valeur", "<b>\"", "Serveur <b>", "</span><script>", "photo<1>"):
            self.assertNotIn(raw, document, raw)
        self.assertIn("&lt;script&gt;alert(&#x27;x&#x27;)&lt;/script&gt;", document)
        self.assertIn("photo&lt;1&gt;.png", document)
        self.assertIn("ROBOT", document)
        self.assertIn("(modifié)", document)
        self.assertNotIn("http", document.split("<style>")[1].split("</style>")[0])
        empty = render_transcript(meta, [], t).decode("utf-8")
        self.assertIn("Aucun message dans ce ticket.", empty)

    def test_a_spoiler_message_stays_folded_with_its_embeds_and_files(self) -> None:
        catalog = Catalog.load()

        def t(key: str, **values: object) -> str:
            return catalog.text("fr", key, **values)

        meta = TranscriptMeta("Serveur", "#0008", "Aide", "Camille", 1_800_000_000, 1_800_000_600, "Modo", None, None, None, "fr")
        veiled = TranscriptMessage("1", MEMBER, "Camille", False, 1_800_000_000, "le héros meurt", (TranscriptEmbed("fin", "tout le monde", ()),), ("finale.png",), spoiler=True)
        plain = TranscriptMessage("2", OTHER, "Modo", False, 1_800_000_010, "Nous regardons.")
        document = render_transcript(meta, [veiled, plain], t).decode("utf-8")
        opened = document.index("<details><summary>Spoiler : afficher le message</summary>")
        closed = document.index("</details>")
        for secret in ("le héros meurt", "tout le monde", "finale.png"):
            self.assertTrue(opened < document.index(secret) < closed, secret)
        self.assertGreater(document.index("Nous regardons."), closed)
        self.assertEqual(document.count("<details>"), 1)
        decoded = history_message({"id": "9", "author_id": MEMBER, "content": "fin", "spoiler": True})
        self.assertTrue(decoded.spoiler)
        self.assertFalse(history_message({"id": "9", "author_id": MEMBER, "content": "fin"}).spoiler)
        self.assertFalse(history_message({"id": "9", "author_id": MEMBER, "content": "fin", "spoiler": "oui"}).spoiler)

    def test_a_file_marked_spoiler_keeps_its_name_folded_in_a_plain_message(self) -> None:
        catalog = Catalog.load()

        def t(key: str, **values: object) -> str:
            return catalog.text("fr", key, **values)

        forwarded = history_message(
            {
                "id": "9",
                "author_id": MEMBER,
                "content": "",
                "attachments": [{"filename": "mort-du-heros.png", "spoiler": True}, {"filename": "plan.png"}, {"filename": "fin.txt", "spoiler": "oui"}],
            }
        )
        self.assertFalse(forwarded.spoiler)
        self.assertEqual(forwarded.attachments, ("plan.png", "fin.txt"))
        self.assertEqual(forwarded.veiled_files, ("mort-du-heros.png",))
        meta = TranscriptMeta("Serveur", "#0009", "Aide", "Camille", 1_800_000_000, 1_800_000_600, "Modo", None, None, None, "fr")
        carrier = TranscriptMessage("1", MEMBER, "Camille", False, 1_800_000_000, "", attachments=forwarded.attachments, veiled_files=forwarded.veiled_files)
        folded = TranscriptMessage("2", OTHER, "Modo", False, 1_800_000_010, "la fin", attachments=(), spoiler=True, veiled_files=("revelation.png",))
        document = render_transcript(meta, [carrier, folded], t).decode("utf-8")
        opened = document.index("<details><summary>📎 Spoiler : afficher le fichier</summary>")
        self.assertTrue(opened < document.index("mort-du-heros.png") < document.index("</details>", opened))
        self.assertLess(document.index("plan.png"), opened)
        message_fold = document.index("<details><summary>Spoiler : afficher le message</summary>")
        self.assertTrue(message_fold < document.index("revelation.png") < document.index("</details>", message_fold))
        self.assertEqual(document.count("Spoiler : afficher le fichier"), 1)


class TicketJourney(unittest.IsolatedAsyncioTestCase):
    async def asyncSetUp(self) -> None:
        self.panels = Panels()
        self.world = self.panels.world
        guilds = self.world.guilds
        guilds.role_list = [role(BOT_ROLE, "Nex", 5, BOT_BITS) if entry["id"] == BOT_ROLE else entry for entry in guilds.role_list]
        command = self.panels.registry.command(("ticket", "setup"))
        assert command is not None
        self.cog = cast("TicketsCog", getattr(command.handler, "__self__"))
        self.tickets = TicketStore(self.world.store)
        original = guilds.set_overwrite
        timeline = self.world.sender.timeline

        async def traced(channel_id: str, target_id: str, kind: Any, allow: int, deny: int, reason: str | None) -> None:
            timeline.append(f"overwrite:{channel_id}:{target_id}")
            await original(channel_id, target_id, kind, allow, deny, reason)

        setattr(guilds, "set_overwrite", cast("Callable[..., Awaitable[None]]", traced))

    async def asyncTearDown(self) -> None:
        self.panels.close()

    async def slash(self, author: str, path: str, **options: object) -> Reply:
        self.world.clock.advance(STEP)
        return await self.panels.slash(author, path, **options)

    async def click(self, author: str, custom_id: str, values: list[str] | None = None) -> Reply:
        self.world.clock.advance(STEP)
        return await self.panels.click(author, custom_id, values)

    async def submit(self, author: str, custom_id: str, fields: dict[str, str]) -> Reply:
        self.world.clock.advance(STEP)
        return await self.panels.submit(author, custom_id, fields)

    async def configure(self, *, logs: bool = True, questions: bool = True) -> int:
        home = await self.slash(CHIEF, "ticket setup")
        form = await self.click(CHIEF, home.control("tka:add")["custom_id"])
        self.assertEqual(form.kind, "modal")
        page = await self.submit(CHIEF, form.body["custom_id"], {"nom": "Assistance", "emoji": "🛠️", "description": "Un souci avec votre compte"})
        self.assertIn("Assistance", page.text)
        category = self.tickets.categories(GUILD)[0]
        if questions:
            asked = await self.click(CHIEF, page.control("tka:questions")["custom_id"])
            page = await self.submit(CHIEF, asked.body["custom_id"], {"q0": "Votre pseudo ?", "q1": "Décrivez le souci", "q2": "", "q3": "", "q4": ""})
            self.assertIn("2 question", page.text)
        page = await self.click(CHIEF, page.control("tka:staff")["custom_id"], [HELPER_ROLE])
        self.assertIn(f"<@&{HELPER_ROLE}>", page.text)
        home = await self.click(CHIEF, page.control("tka:home")["custom_id"])
        if logs:
            home = await self.click(CHIEF, home.control("tka:logs")["custom_id"], [LOGS])
            self.assertIn(f"<#{LOGS}>", home.text)
        published = await self.click(CHIEF, home.control("tka:publish")["custom_id"], [GENERAL])
        self.assertIn(f"<#{GENERAL}>", published.text)
        panel = self.world.sender.posts[-1]
        self.assertEqual(panel.channel_id, GENERAL)
        rows = [cast("Any", row).to_dict() for row in panel.components]
        self.assertIn(f"nexp:tk:open:{category.category_id}", str(rows))
        return category.category_id

    async def open_ticket(self, category_id: int, author: str = MEMBER) -> Reply:
        form = await self.click(author, f"nexp:tk:open:{category_id}")
        self.assertEqual(form.kind, "modal")
        self.assertIn(f"nexp:tk:form:{category_id}", form.body["custom_id"])
        return await self.submit(author, form.body["custom_id"], {"r0": "Camille", "r1": DECOY})

    def posts_in(self, channel: str) -> list[Post]:
        return [post for post in self.world.sender.posts if post.channel_id == channel]

    async def test_a_member_opens_a_private_ticket_through_the_panel_and_the_form(self) -> None:
        category_id = await self.configure()
        opened = await self.open_ticket(category_id)
        self.assertTrue(opened.ephemeral)
        self.assertIn(f"<#{TICKET_CHANNEL}>", opened.text)
        self.assertIn(("create_channel", TICKET_CHANNEL, "ticket-0001", ""), self.world.guilds.calls)
        timeline = [entry for entry in self.world.sender.timeline if TICKET_CHANNEL in entry]
        self.assertEqual(
            timeline,
            [f"overwrite:{TICKET_CHANNEL}:{BOT}", f"overwrite:{TICKET_CHANNEL}:{HELPER_ROLE}", f"overwrite:{TICKET_CHANNEL}:{MEMBER}", f"overwrite:{TICKET_CHANNEL}:{GUILD}", f"send:{TICKET_CHANNEL}"],
        )
        everyone = self.world.guilds.overwrite_map[(TICKET_CHANNEL, GUILD)]
        self.assertEqual((everyone.allow, everyone.deny), (0, Permissions.VIEW_CHANNEL))
        welcome = self.posts_in(TICKET_CHANNEL)[0]
        self.assertIn(f"<@{MEMBER}>", welcome.content)
        self.assertIn(f"<@&{HELPER_ROLE}>", welcome.content)
        rendered = str([cast("Any", embed).to_dict() for embed in welcome.embeds])
        self.assertIn("Votre pseudo ?", rendered)
        self.assertIn("Camille", rendered)
        ticket = self.tickets.by_channel(TICKET_CHANNEL)
        assert ticket is not None
        self.assertEqual(ticket.status, "open")
        twice = await self.click(MEMBER, f"nexp:tk:open:{category_id}")
        self.assertIn(f"<#{TICKET_CHANNEL}>", twice.text)
        self.assertEqual(len([call for call in self.world.guilds.calls if call[0] == "create_channel"]), 1)

    async def test_claiming_and_first_response_are_tracked(self) -> None:
        category_id = await self.configure()
        await self.open_ticket(category_id)
        ticket = self.tickets.by_channel(TICKET_CHANNEL)
        assert ticket is not None
        refused = await self.click(MEMBER, f"nexp:tk:claim:{ticket.ticket_id}")
        self.assertIn("Seul le staff", refused.text)
        claimed = await self.click(OTHER, f"nexp:tk:claim:{ticket.ticket_id}")
        self.assertIn(f"nexp:tk:unclaim:{ticket.ticket_id}", str(claimed.custom_ids))
        self.assertIn("Votre pseudo ?", claimed.text)
        self.assertIn("Camille", claimed.text)
        self.assertIn(f"<@{OTHER}>", claimed.text)
        taken = await self.click(CHIEF, f"nexp:tk:claim:{ticket.ticket_id}")
        self.assertIn(f"<@{OTHER}>", taken.text)
        await self.panels.pipeline.process(chat(TICKET_CHANNEL, MEMBER))
        await self.panels.pipeline.process(chat(TICKET_CHANNEL, MODERATOR))
        current = self.tickets.ticket(ticket.ticket_id)
        assert current is not None
        self.assertIsNone(current.first_response_at)
        self.world.clock.advance(120)
        await self.panels.pipeline.process(chat(TICKET_CHANNEL, OTHER))
        answered = self.tickets.ticket(ticket.ticket_id)
        assert answered is not None
        self.assertEqual(answered.first_responder_id, OTHER)
        stats = await self.slash(CHIEF, "ticket stats", periode="tout")
        self.assertIn("Ouverts : 1", stats.text)
        self.assertIn(f"<@{OTHER}> · 1 réponse", stats.text)
        self.assertIn("Assistance", stats.text)
        hidden = await self.slash(MEMBER, "ticket stats")
        self.assertNotIn("Ouverts", hidden.text)

    async def test_closing_sends_the_html_transcript_to_the_logs_and_a_text_only_dm(self) -> None:
        category_id = await self.configure()
        await self.open_ticket(category_id)
        ticket = self.tickets.by_channel(TICKET_CHANNEL)
        assert ticket is not None
        self.world.guilds.histories[TICKET_CHANNEL] = [
            HistoryMessage("900", BOT, True, "", (HistoryEmbed("Ticket #0001", "Bonjour", (("Votre pseudo ?", "Camille"),)),)),
            HistoryMessage("901", MEMBER, False, DECOY, (), ("capture<1>.png",)),
            HistoryMessage("902", OTHER, False, "Nous regardons.", (), (), True),
        ]
        stranger = await self.click(MODERATOR, f"nexp:tk:close:{ticket.ticket_id}")
        self.assertIn("auteur du ticket", stranger.text)
        form = await self.click(MEMBER, f"nexp:tk:close:{ticket.ticket_id}")
        self.assertEqual(form.kind, "modal")
        closed = await self.submit(MEMBER, form.body["custom_id"], {"raison": "Réglé, merci"})
        self.assertTrue(closed.ephemeral)
        locked = self.world.guilds.overwrite_map[(TICKET_CHANNEL, MEMBER)]
        self.assertEqual((locked.allow, locked.deny), (Permissions.VIEW_CHANNEL, Permissions.SEND_MESSAGES | Permissions.ATTACH_FILES))
        notice = self.posts_in(TICKET_CHANNEL)[-1]
        self.assertIn(f"nexp:tk:reopen:{ticket.ticket_id}", str([cast("Any", row).to_dict() for row in notice.components]))
        log = self.posts_in(LOGS)[-1]
        self.assertEqual(len(log.files), 1)
        prepared = await AttachmentBuilder.of(log.files[0]).prepare()
        self.assertEqual(prepared.name, "transcript-ticket-0001.html")
        document = prepared.data.decode("utf-8")
        self.assertIn("Nous regardons.", document)
        self.assertIn("Votre pseudo ?", document)
        self.assertIn("capture&lt;1&gt;.png", document)
        self.assertNotIn("<script", document)
        self.assertNotIn("<img", document)
        self.assertIn("Réglé, merci", document)
        self.assertEqual(len(self.world.sender.dms), 1)
        user, text = self.world.sender.dms[0]
        self.assertEqual(user, MEMBER)
        self.assertIn("#0001", text)
        self.assertIn("Réglé, merci", text)
        self.assertIn("vous ne pouvez pas y répondre", text)
        stored = self.tickets.ticket(ticket.ticket_id)
        assert stored is not None
        self.assertTrue(stored.transcript_sent)
        self.assertEqual(stored.status, "closed")

    async def close_adult_ticket(self, *adult: str) -> tuple[Post, str]:
        category_id = await self.configure(questions=False)
        await self.click(MEMBER, f"nexp:tk:open:{category_id}")
        ticket = self.tickets.by_channel(TICKET_CHANNEL)
        assert ticket is not None
        for channel_id in (TICKET_CHANNEL, LOGS):
            if all(entry.channel_id != channel_id for entry in self.world.guilds.channel_list):
                self.world.guilds.channel_list.append(ChannelInfo(channel_id, "salon", "text", None))
        self.world.guilds.adults_only(*adult)
        self.world.guilds.histories[TICKET_CHANNEL] = [HistoryMessage("901", MEMBER, False, "propos réservés aux adultes")]
        form = await self.click(MEMBER, f"nexp:tk:close:{ticket.ticket_id}")
        await self.submit(MEMBER, form.body["custom_id"], {"raison": "Fini"})
        stored = self.tickets.ticket(ticket.ticket_id)
        assert stored is not None
        self.assertTrue(stored.transcript_sent)
        log = self.posts_in(LOGS)[-1]
        return log, str([cast("Any", embed).to_dict() for embed in log.embeds])

    async def test_the_transcript_of_an_adult_ticket_stays_out_of_an_ordinary_log(self) -> None:
        log, shown = await self.close_adult_ticket(TICKET_CHANNEL)
        self.assertEqual(len(log.files), 0)
        self.assertIn("salon 18+", shown)
        self.assertIn("Fini", shown)
        self.assertNotIn("propos réservés", shown)

    async def test_the_transcript_of_an_adult_ticket_reaches_an_adult_log(self) -> None:
        log, shown = await self.close_adult_ticket(TICKET_CHANNEL, LOGS)
        self.assertEqual(len(log.files), 1)
        self.assertNotIn("salon 18+", shown)

    async def test_reopen_cancels_the_deletion_which_otherwise_survives_a_restart(self) -> None:
        category_id = await self.configure(questions=False)
        quick = await self.click(MEMBER, f"nexp:tk:open:{category_id}")
        self.assertIn(f"<#{TICKET_CHANNEL}>", quick.text)
        ticket = self.tickets.by_channel(TICKET_CHANNEL)
        assert ticket is not None
        form = await self.click(OTHER, f"nexp:tk:close:{ticket.ticket_id}")
        await self.submit(OTHER, form.body["custom_id"], {"raison": ""})
        refused = await self.click(MEMBER, f"nexp:tk:reopen:{ticket.ticket_id}")
        self.assertTrue(refused.ephemeral)
        self.assertIn(self.world.catalog.text("fr", "tickets.staff_only"), refused.text)
        reopened = await self.click(OTHER, f"nexp:tk:reopen:{ticket.ticket_id}")
        self.assertIn("Rouvert", reopened.text)
        unlocked = self.world.guilds.overwrite_map[(TICKET_CHANNEL, MEMBER)]
        self.assertEqual(unlocked.deny, 0)
        self.world.clock.advance(REOPEN_SECONDS + 5)
        await self.cog.sweep()
        self.assertNotIn(("delete_channel", TICKET_CHANNEL), self.world.guilds.calls)
        form = await self.click(OTHER, f"nexp:tk:close:{ticket.ticket_id}")
        await self.submit(OTHER, form.body["custom_id"], {"raison": "Terminé"})
        self.world.clock.advance(60)
        await self.cog.sweep()
        self.assertNotIn(("delete_channel", TICKET_CHANNEL), self.world.guilds.calls)
        restarted = World(self.world.folder, self.world.clock)
        rebooted = Panels(restarted)
        try:
            command = rebooted.registry.command(("ticket", "setup"))
            assert command is not None
            fresh = cast("TicketsCog", getattr(command.handler, "__self__"))
            self.world.clock.advance(REOPEN_SECONDS)
            late = await self.click(OTHER, f"nexp:tk:reopen:{ticket.ticket_id}")
            self.assertIn("délai de réouverture est passé", late.text)
            await fresh.sweep()
            self.assertIn(("delete_channel", TICKET_CHANNEL), restarted.guilds.calls)
            gone = TicketStore(restarted.store).ticket(ticket.ticket_id)
            assert gone is not None
            self.assertEqual(gone.status, "deleted")
        finally:
            restarted.close()

    async def test_a_channel_is_kept_until_its_transcript_is_delivered(self) -> None:
        category_id = await self.configure(logs=False, questions=False)
        home = await self.slash(CHIEF, "ticket setup")
        self.assertIn("Aucun salon de journaux", home.text)
        await self.click(MEMBER, f"nexp:tk:open:{category_id}")
        ticket = self.tickets.by_channel(TICKET_CHANNEL)
        assert ticket is not None
        form = await self.click(MEMBER, f"nexp:tk:close:{ticket.ticket_id}")
        await self.submit(MEMBER, form.body["custom_id"], {"raison": ""})
        self.assertEqual(self.tickets.pending_transcripts(GUILD), 1)
        self.assertEqual(len(self.world.sender.dms), 1)
        self.world.clock.advance(REOPEN_SECONDS + 1)
        await self.cog.sweep()
        self.assertNotIn(("delete_channel", TICKET_CHANNEL), self.world.guilds.calls)
        warned = await self.slash(CHIEF, "ticket setup")
        self.assertIn("1 transcript", warned.text)
        self.tickets.update(GUILD, log_channel_id=LOGS)
        self.world.clock.advance(301)
        await self.cog.sweep()
        self.assertIn(("delete_channel", TICKET_CHANNEL), self.world.guilds.calls)
        self.assertEqual(len(self.posts_in(LOGS)[-1].files), 1)
        self.assertEqual(self.tickets.pending_transcripts(GUILD), 0)

    async def test_a_ticket_closed_during_an_outage_keeps_its_channel_until_its_transcript_leaves(self) -> None:
        category_id = await self.configure(questions=False)
        await self.click(MEMBER, f"nexp:tk:open:{category_id}")
        ticket = self.tickets.by_channel(TICKET_CHANNEL)
        assert ticket is not None
        self.world.guilds.histories[TICKET_CHANNEL] = [HistoryMessage("902", OTHER, False, "Nous regardons.")]
        form = await self.click(MEMBER, f"nexp:tk:close:{ticket.ticket_id}")
        self.world.guilds.scripted["channels"] = [RcordApiError(503, None, "unavailable", method="GET", path="/fake") for _ in range(2)]
        closed = await self.submit(MEMBER, form.body["custom_id"], {"raison": ""})
        self.assertTrue(closed.ephemeral)
        self.assertEqual(self.tickets.pending_transcripts(GUILD), 1)
        self.world.clock.advance(REOPEN_SECONDS + 1)
        await self.cog.sweep()
        self.assertEqual(self.posts_in(LOGS), [])
        self.assertNotIn(("delete_channel", TICKET_CHANNEL), self.world.guilds.calls)
        self.world.clock.advance(301)
        await self.cog.sweep()
        prepared = await AttachmentBuilder.of(self.posts_in(LOGS)[-1].files[0]).prepare()
        self.assertIn("Nous regardons.", prepared.data.decode("utf-8"))
        self.assertIn(("delete_channel", TICKET_CHANNEL), self.world.guilds.calls)
        self.assertEqual(self.tickets.pending_transcripts(GUILD), 0)

    async def test_a_failed_opening_removes_the_channel_and_frees_the_slot(self) -> None:
        category_id = await self.configure(questions=False)
        self.world.guilds.scripted["set_overwrite"] = [ForbiddenError(403, 50013, "missing permissions", method="PUT", path="/fake")]
        failed = await self.click(MEMBER, f"nexp:tk:open:{category_id}")
        self.assertIn("n'a pas pu être créé", failed.text)
        self.assertIn(("delete_channel", TICKET_CHANNEL), self.world.guilds.calls)
        self.assertIsNone(self.tickets.open_for(GUILD, category_id, MEMBER))
        retried = await self.click(MEMBER, f"nexp:tk:open:{category_id}")
        self.assertIn("#0002", retried.text)

    async def test_a_channel_deleted_by_hand_frees_the_member(self) -> None:
        category_id = await self.configure(questions=False)
        await self.click(MEMBER, f"nexp:tk:open:{category_id}")
        first = self.tickets.by_channel(TICKET_CHANNEL)
        assert first is not None
        guilds = self.world.guilds
        guilds.channel_list = [entry for entry in guilds.channel_list if entry.channel_id != TICKET_CHANNEL]
        again = await self.click(MEMBER, f"nexp:tk:open:{category_id}")
        self.assertIn("#0002", again.text)
        retired = self.tickets.ticket(first.ticket_id)
        assert retired is not None
        self.assertEqual(retired.status, "deleted")
        second = self.tickets.open_for(GUILD, category_id, MEMBER)
        assert second is not None
        form = await self.click(MEMBER, f"nexp:tk:close:{second.ticket_id}")
        self.world.guilds.failing.add("history")
        self.tickets.update(GUILD, log_channel_id=None)
        await self.submit(MEMBER, form.body["custom_id"], {"raison": ""})
        self.assertEqual(self.tickets.pending_transcripts(GUILD), 1)
        self.tickets.update(GUILD, log_channel_id=LOGS)
        self.world.clock.advance(REOPEN_SECONDS + 1)
        await self.cog.sweep()
        lost = self.tickets.ticket(second.ticket_id)
        assert lost is not None
        self.assertEqual(lost.status, "deleted")
        self.assertEqual(self.tickets.pending_transcripts(GUILD), 0)

    async def test_missing_bot_permissions_stop_before_any_channel(self) -> None:
        category_id = await self.configure(questions=False)
        guilds = self.world.guilds
        guilds.role_list = [role(BOT_ROLE, "Nex", 5, BOT_BITS & ~Permissions.MANAGE_ROLES) if entry["id"] == BOT_ROLE else entry for entry in guilds.role_list]
        refused = await self.click(MEMBER, f"nexp:tk:open:{category_id}")
        self.assertIn("Gérer les permissions", refused.text)
        self.assertNotIn("create_channel", [call[0] for call in guilds.calls])
        home = await self.slash(CHIEF, "ticket setup")
        self.assertIn("Gérer les salons", home.text)

    async def test_only_managers_configure_tickets(self) -> None:
        refused = await self.slash(MEMBER, "ticket setup")
        self.assertIn("Gérer le serveur", refused.text)
        category_id = await self.configure(questions=False)
        disabled = await self.click(CHIEF, (await self.slash(CHIEF, "ticket setup")).control("tka:open")["custom_id"], [str(category_id)])
        toggled = await self.click(CHIEF, disabled.control("tka:toggle")["custom_id"])
        self.assertIn("désactivée", toggled.text)
        closed = await self.click(MEMBER, f"nexp:tk:open:{category_id}")
        self.assertIn("n'est plus ouverte", closed.text)
        refreshed = self.world.sender.edits[-1]
        self.assertEqual(refreshed.channel_id, GENERAL)


if __name__ == "__main__":
    unittest.main()
