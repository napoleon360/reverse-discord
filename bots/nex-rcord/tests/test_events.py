from __future__ import annotations

import datetime as dt
import unittest
import zoneinfo
from typing import Any, cast

from nex_rcord.cogs.events import REMINDERS_PER_SWEEP, EventsCog
from nex_rcord.core.community import ZoneBook, parse_moment
from nex_rcord.core.community_store import CommunityStore
from nex_rcord.core.errors import InvalidArgument
from nex_rcord.core.event_store import EventStore
from nex_rcord.core.events import MemberLeave
from tests.slash import Panels, Reply
from tests.support import CHIEF, GENERAL, GUILD, MEMBER, MODERATOR, OTHER, OWNER, Post, World

STEP = 3.5
START = 1_800_471_600
WINTER_PARIS = dt.timezone(dt.timedelta(hours=1))


def winter_loader(name: str) -> dt.tzinfo:
    zones = {"Europe/Paris": WINTER_PARIS, "America/Montreal": dt.timezone(dt.timedelta(hours=-5))}
    if name not in zones:
        raise zoneinfo.ZoneInfoNotFoundError(name)
    return zones[name]


def missing_loader(name: str) -> dt.tzinfo:
    raise zoneinfo.ZoneInfoNotFoundError(name)


def custom_ids(post: Post) -> str:
    return str([cast("Any", row).to_dict() for row in post.components])


def rendered(post: Post) -> str:
    return post.content + str([cast("Any", embed).to_dict() for embed in post.embeds])


class Moments(unittest.TestCase):
    def test_a_local_date_is_read_in_the_server_zone(self) -> None:
        book = ZoneBook(winter_loader)
        name, paris = book.resolve(" Europe/Paris ")
        self.assertEqual(name, "Europe/Paris")
        self.assertEqual(parse_moment("20/01/2027 20:00", paris), START)
        self.assertEqual(parse_moment(" 20/01/2027 20h00 ", paris), START)
        fixed, offset = book.resolve("utc+2")
        self.assertEqual(fixed, "UTC+02:00")
        self.assertEqual(parse_moment("20/01/2027 20:00", offset), START - 3_600)
        self.assertEqual(book.resolve("UTC")[0], "UTC")
        for raw, key in (("2027-01-20 20:00", "community.bad_moment"), ("31/04/2027 10:00", "community.impossible_moment"), ("20/01/2027 25:00", "community.impossible_moment")):
            with self.assertRaises(InvalidArgument) as caught:
                parse_moment(raw, paris)
            self.assertEqual(caught.exception.key, key, raw)
        for raw in ("Mars/Olympus", "Paris", "../etc/passwd", "UTC+15:00", "x" * 65):
            with self.assertRaises(InvalidArgument) as caught:
                book.resolve(raw)
            self.assertEqual(caught.exception.key, "community.zone_unknown", raw)

    def test_without_the_iana_database_only_fixed_offsets_remain(self) -> None:
        book = ZoneBook(missing_loader)
        self.assertFalse(book.database)
        with self.assertRaises(InvalidArgument) as caught:
            book.resolve("Europe/Paris")
        self.assertEqual(caught.exception.key, "community.zone_no_database")
        self.assertEqual(book.resolve("UTC-05:00")[0], "UTC-05:00")
        self.assertEqual(book.effective("Europe/Paris"), (dt.timezone.utc, False))

    @unittest.skipUnless(ZoneBook().database, "the IANA time zone database is not installed")
    def test_daylight_saving_with_the_real_database(self) -> None:
        _, paris = ZoneBook().resolve("Europe/Paris")
        with self.assertRaises(InvalidArgument) as caught:
            parse_moment("28/03/2027 02:30", paris)
        self.assertEqual(caught.exception.key, "community.skipped_moment")
        summer = parse_moment("15/07/2027 20:30", paris)
        self.assertEqual(dt.datetime.fromtimestamp(summer, dt.timezone.utc).hour, 18)
        self.assertEqual(parse_moment("20/01/2027 20:00", paris), START)


class EventSeats(unittest.TestCase):
    def setUp(self) -> None:
        self.world = World()
        self.events = EventStore(self.world.store)

    def tearDown(self) -> None:
        self.world.close()

    def create(self, capacity: int | None = 2) -> int:
        return self.events.create(GUILD, GENERAL, CHIEF, "Soirée jeux", START, "Europe/Paris", capacity=capacity).event_id

    def test_the_waiting_list_keeps_its_order_and_promotes_on_departure(self) -> None:
        eid = self.create()
        self.assertEqual(self.events.respond(eid, MEMBER, "going").status, "going")
        self.assertEqual(self.events.respond(eid, OTHER, "going").status, "going")
        first = self.events.respond(eid, MODERATOR, "going")
        second = self.events.respond(eid, CHIEF, "going")
        self.assertEqual((first.status, first.position, second.position), ("waiting", 1, 2))
        freed = self.events.respond(eid, MEMBER, "maybe")
        self.assertEqual((freed.status, freed.previous, freed.promoted), ("maybe", "going", (MODERATOR,)))
        waiting = self.events.rsvp(eid, CHIEF)
        assert waiting is not None
        self.assertEqual(waiting.status, "waiting")
        self.assertEqual(self.events.respond(eid, CHIEF, "going").status, None)
        self.assertIsNone(self.events.rsvp(eid, CHIEF))
        changed = self.events.forget_member(GUILD, OTHER)
        self.assertEqual([(event.event_id, promoted) for event, promoted in changed], [(eid, [])])
        tally = self.events.tally(eid)
        self.assertEqual((tally.going, tally.maybe, tally.waiting), (1, 1, 0))
        self.assertEqual(self.events.respond(eid, MEMBER, "maybe").status, None)

    def test_limits_and_closed_answers(self) -> None:
        now = int(self.world.clock())
        for kwargs, key in (
            ({"starts_at": now - 1}, "events.in_the_past"),
            ({"starts_at": now + 400 * 86_400}, "events.too_far"),
            ({"title": " "}, "events.bad_title"),
            ({"capacity": 0}, "errors.out_of_range"),
        ):
            values: dict[str, Any] = {"title": "Soirée", "starts_at": START, "capacity": None, **kwargs}
            with self.assertRaises(InvalidArgument) as caught:
                self.events.create(GUILD, GENERAL, CHIEF, values["title"], values["starts_at"], "UTC", capacity=values["capacity"])
            self.assertEqual(caught.exception.key, key)
        eid = self.create()
        with self.assertRaises(InvalidArgument) as caught:
            self.events.respond(eid, MEMBER, "peut-etre")
        self.assertEqual(caught.exception.key, "errors.bad_choice")
        self.events.respond(eid, MEMBER, "going")
        self.events.respond(eid, OTHER, "declined")
        self.assertEqual([entry.user_id for entry in self.events.cancel(eid, "Salle prise")], [MEMBER])
        with self.assertRaises(InvalidArgument) as caught:
            self.events.respond(eid, MEMBER, "going")
        self.assertEqual(caught.exception.key, "events.closed")
        with self.assertRaises(InvalidArgument) as caught:
            self.events.cancel(eid, None)
        self.assertEqual(caught.exception.key, "events.not_scheduled")

    def test_a_reminder_is_claimed_once_across_connections(self) -> None:
        eid = self.create(None)
        self.events.respond(eid, MEMBER, "going")
        self.events.respond(eid, OTHER, "maybe")
        self.events.respond(eid, MODERATOR, "declined")
        self.assertEqual(self.events.due_reminders(START - 7_200), [])
        due = self.events.due_reminders(START - 3_600)
        self.assertEqual([(entry.user_id, entry.kind) for entry in due], [(MEMBER, 60), (OTHER, 60)])
        second = World(self.world.folder, self.world.clock)
        try:
            other = EventStore(second.store)
            self.assertTrue(other.claim_reminder(due[0]))
        finally:
            second.close()
        self.assertFalse(self.events.claim_reminder(due[0]))
        self.assertTrue(self.events.claim_reminder(due[1]))
        self.assertEqual(self.events.due_reminders(START - 3_000), [])
        self.assertEqual([(entry.user_id, entry.kind) for entry in self.events.due_reminders(START - 600)], [(MEMBER, 10), (OTHER, 10)])


class EventJourney(unittest.IsolatedAsyncioTestCase):
    async def asyncSetUp(self) -> None:
        self.panels = Panels()
        self.world = self.panels.world
        self.cog = self.cog_of(self.panels)
        self.events = EventStore(self.world.store)

    async def asyncTearDown(self) -> None:
        self.panels.close()

    def cog_of(self, panels: Panels) -> EventsCog:
        command = panels.registry.command(("evenement", "creer"))
        assert command is not None
        cog = cast("EventsCog", getattr(command.handler, "__self__"))
        cog.zones = ZoneBook(winter_loader)
        return cog

    async def slash(self, author: str, path: str, **options: object) -> Reply:
        self.world.clock.advance(STEP)
        return await self.panels.slash(author, path, **options)

    async def click(self, author: str, custom_id: str, values: list[str] | None = None) -> Reply:
        self.world.clock.advance(STEP)
        return await self.panels.click(author, custom_id, values)

    async def submit(self, author: str, custom_id: str, fields: dict[str, str]) -> Reply:
        self.world.clock.advance(STEP)
        return await self.panels.submit(author, custom_id, fields)

    def to(self, moment: int) -> None:
        self.world.clock.advance(moment - self.world.clock())

    async def create(self, **options: object) -> tuple[int, Post]:
        reply = await self.slash(CHIEF, "evenement creer", titre="Soirée jeux", date="20/01/2027 20:00", salon=GENERAL, **options)
        self.assertTrue(reply.ephemeral)
        self.assertIn("Événement publié", reply.text)
        self.assertIn("20/01/2027 20:00 (Europe/Paris)", reply.text)
        post = self.world.sender.posts[-1]
        self.assertEqual(post.channel_id, GENERAL)
        event = self.events.upcoming(GUILD, 0, 1)[0]
        self.assertEqual((event.starts_at, event.message_id), (START, post.message_id))
        self.assertIn(f"<t:{START}:F>", rendered(post))
        self.assertIn(f"<t:{START}:R>", rendered(post))
        self.assertNotIn("(Europe/Paris)", rendered(post))
        for choice in ("going", "maybe", "declined"):
            self.assertIn(f"nexp:ev:rsvp:{event.event_id}:{choice}", custom_ids(post))
        return event.event_id, post

    async def answer(self, author: str, eid: int, choice: str) -> Reply:
        return await self.click(author, f"nexp:ev:rsvp:{eid}:{choice}")

    async def test_a_full_event_fills_a_waiting_list_and_promotes_by_text_dm(self) -> None:
        eid, post = await self.create(places=1)
        first = await self.answer(MEMBER, eid, "going")
        self.assertTrue(first.ephemeral)
        self.assertIn("Réponse enregistrée : Présent", first.text)
        self.assertIn("Complet : vous êtes n°1 sur la liste d’attente", (await self.answer(OTHER, eid, "going")).text)
        self.assertIn("n°2", (await self.answer(MODERATOR, eid, "going")).text)
        self.assertIn("Peut-être", (await self.answer(OWNER, eid, "maybe")).text)
        self.assertEqual(self.world.sender.dms, [])
        freed = await self.answer(MEMBER, eid, "declined")
        self.assertIn("Absent", freed.text)
        promoted = self.events.rsvp(eid, OTHER)
        assert promoted is not None
        self.assertEqual(promoted.status, "going")
        self.assertEqual([user for user, _ in self.world.sender.dms], [OTHER])
        self.assertIn("Une place s’est libérée", self.world.sender.dms[0][1])
        self.assertIn("Soirée jeux", self.world.sender.dms[0][1])
        await self.cog.member_left(MemberLeave(GUILD, OTHER))
        self.assertEqual([user for user, _ in self.world.sender.dms], [OTHER, MODERATOR])
        self.world.clock.advance(5)
        edits = len(self.world.sender.edits)
        await self.cog.sweep()
        self.assertEqual(len(self.world.sender.edits), edits + 1)
        refreshed = self.world.sender.edits[-1]
        self.assertEqual(refreshed.message_id, post.message_id)
        self.assertIn("Présent (1/1)", custom_ids(refreshed).replace("\\u2019", "’"))

    async def test_reminders_go_out_once_an_hour_and_ten_minutes_before_even_after_a_restart(self) -> None:
        eid, _ = await self.create()
        await self.answer(MEMBER, eid, "going")
        await self.answer(OTHER, eid, "maybe")
        await self.answer(MODERATOR, eid, "declined")
        self.to(START - 3_600)
        await self.cog.sweep()
        self.assertEqual(sorted(user for user, _ in self.world.sender.dms), [MEMBER, OTHER])
        self.assertTrue(all(text.startswith("Rappel : « Soirée jeux »") for _, text in self.world.sender.dms))
        await self.cog.sweep()
        restarted = self.cog_of(Panels(self.world))
        await restarted.sweep()
        self.assertEqual(len(self.world.sender.dms), 2)
        self.to(START - 600)
        await restarted.sweep()
        await self.cog.sweep()
        self.assertEqual(len(self.world.sender.dms), 4)
        self.to(START + 1)
        await self.cog.sweep()
        started = self.events.event(eid)
        assert started is not None
        self.assertEqual(started.status, "started")
        self.assertIn("L’événement a commencé", rendered(self.world.sender.edits[-1]))
        late = await self.answer(OWNER, eid, "going")
        self.assertIn("Les réponses à cet événement sont closes", late.text)

    async def test_a_crowded_event_spreads_its_reminders_over_several_sweeps(self) -> None:
        eid, _ = await self.create()
        crowd = [str(1100 + index) for index in range(REMINDERS_PER_SWEEP * 2 + 3)]
        for user in crowd:
            self.events.respond(eid, user, "going")
        self.to(START - 3_600)
        await self.cog.sweep()
        self.assertEqual(len(self.world.sender.dms), REMINDERS_PER_SWEEP)
        await self.cog.sweep()
        self.assertEqual(len(self.world.sender.dms), REMINDERS_PER_SWEEP * 2)
        await self.cog.sweep()
        await self.cog.sweep()
        self.assertEqual(sorted(user for user, _ in self.world.sender.dms), sorted(crowd))

    async def test_cancelling_notifies_by_text_dm_and_closes_the_panel(self) -> None:
        eid, post = await self.create(places=1)
        await self.answer(MEMBER, eid, "going")
        await self.answer(OTHER, eid, "going")
        await self.answer(MODERATOR, eid, "maybe")
        await self.answer(OWNER, eid, "declined")
        self.world.sender.closed_dms.add(MODERATOR)
        stranger = await self.slash(MEMBER, "evenement annuler", evenement=eid, raison="Je préfère pas")
        self.assertNotIn("Événement annulé", stranger.text)
        reply = await self.slash(CHIEF, "evenement annuler", evenement=eid, raison="Salle indisponible")
        self.assertIn("2 inscrit(s) sur 3 prévenu(s)", reply.text)
        self.assertEqual(sorted(user for user, _ in self.world.sender.dms), [MEMBER, OTHER])
        self.assertTrue(all("Salle indisponible" in text for _, text in self.world.sender.dms))
        closing = self.world.sender.edits[-1]
        self.assertEqual(closing.message_id, post.message_id)
        self.assertIn("Événement annulé. Raison : Salle indisponible", rendered(closing))
        self.assertIn("closes", (await self.answer(MEMBER, eid, "going")).text)

    async def test_the_organizer_sees_who_answered_and_members_do_not(self) -> None:
        eid, _ = await self.create()
        await self.answer(MEMBER, eid, "going")
        await self.answer(OTHER, eid, "maybe")
        listing = await self.slash(CHIEF, "evenement liste")
        self.assertIn("Soirée jeux", listing.text)
        detail = await self.click(CHIEF, listing.control("eva:detail")["custom_id"], [str(eid)])
        self.assertIn("Résumé des participants", detail.text)
        self.assertIn(f"<@{MEMBER}>", detail.text)
        mine = await self.slash(MEMBER, "evenement liste")
        seen = await self.click(MEMBER, mine.control("eva:detail")["custom_id"], [str(eid)])
        self.assertNotIn("Résumé des participants", seen.text)
        self.assertIn("Votre réponse", seen.text)
        refused = await self.slash(MEMBER, "evenement creer", titre="Moi aussi", date="20/01/2027 20:00", salon=GENERAL)
        self.assertNotIn("Événement publié", refused.text)
        past = await self.slash(CHIEF, "evenement creer", titre="Hier", date="01/01/2020 20:00", salon=GENERAL)
        self.assertIn("Cette date est déjà passée", past.text)
        empty = await self.slash(CHIEF, "evenement annuler", evenement=999)
        self.assertIn("Événement introuvable", empty.text)

    async def test_the_time_zone_is_set_from_the_section_and_a_missing_database_is_reported(self) -> None:
        home = await self.slash(CHIEF, "config voir")
        section = await self.click(CHIEF, home.control("cfg:community")["custom_id"], ["evenements"])
        self.assertIn("Europe/Paris", section.text)
        form = await self.click(CHIEF, section.control("evc:tz")["custom_id"])
        self.assertEqual(form.kind, "modal")
        unknown = await self.submit(CHIEF, form.body["custom_id"], {"fuseau": "Mars/Olympus"})
        self.assertIn("Fuseau « Mars/Olympus » inconnu", unknown.text)
        saved = await self.submit(CHIEF, form.body["custom_id"], {"fuseau": "America/Montreal"})
        self.assertIn("Fuseau horaire : America/Montreal", saved.text)
        self.assertEqual(CommunityStore(self.world.store).settings(GUILD).timezone, "America/Montreal")
        reply = await self.slash(CHIEF, "evenement creer", titre="Québec", date="20/01/2027 20:00", salon=GENERAL)
        self.assertIn("20/01/2027 20:00 (America/Montreal)", reply.text)
        self.assertEqual(self.events.upcoming(GUILD, 0, 1)[0].starts_at, START + 6 * 3_600)
        self.cog.zones = ZoneBook(missing_loader)
        blocked = await self.slash(CHIEF, "evenement creer", titre="Sans base", date="21/01/2027 20:00", salon=GENERAL)
        self.assertIn("inutilisable ici", blocked.text)
        warned = await self.click(CHIEF, home.control("cfg:community")["custom_id"], ["evenements"])
        self.assertIn("La base des fuseaux IANA est absente", warned.text)
        self.assertIn("UTC appliqué", warned.text)

    async def test_an_english_server_gets_english_panels_while_a_french_member_reads_french(self) -> None:
        self.world.store.update_settings(GUILD, locale="en")
        self.world.store.set_user_locale(MEMBER, "fr")
        reply = await self.slash(CHIEF, "evenement creer", titre="Game night", date="20/01/2027 20:00", salon=GENERAL, places=1)
        self.assertIn("Event published", reply.text)
        post = self.world.sender.posts[-1]
        labels = str([cast("Any", row).to_dict() for row in post.components])
        self.assertIn("Going (0/1)", labels)
        self.assertIn("Not going", labels)
        self.assertIn("Answer with the buttons below.", rendered(post))
        eid = self.events.upcoming(GUILD, 0, 1)[0].event_id
        french = await self.answer(MEMBER, eid, "going")
        self.assertIn("Réponse enregistrée : Présent", french.text)
        english = await self.answer(OTHER, eid, "going")
        self.assertIn("Full: you are #1 on the waiting list", english.text)
