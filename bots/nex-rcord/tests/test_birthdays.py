from __future__ import annotations

import datetime as dt
import unittest
from typing import cast

from rcord_bot import Permissions

from nex_rcord.cogs.birthdays import BirthdaysCog
from nex_rcord.core.birthday_store import BirthdayStore
from nex_rcord.core.community import Birthday, ZoneBook, parse_birthday
from nex_rcord.core.errors import InvalidArgument
from nex_rcord.core.guilds import MemberInfo
from tests.slash import Panels, Reply
from tests.support import BOT_ROLE, CHIEF, GENERAL, GUILD, MEMBER, MODERATOR, OTHER, World, role
from tests.test_events import winter_loader

STEP = 3.5
T0 = 1_800_000_000
DAY = 86_400
HOUR = 3_600
PARTY_ROLE = "3005"
TODAY = dt.date(2027, 1, 15)
BOT_BITS = Permissions.VIEW_CHANNEL | Permissions.SEND_MESSAGES | Permissions.MANAGE_ROLES | Permissions.MANAGE_GUILD


class BirthdayDates(unittest.TestCase):
    def test_impossible_dates_are_refused(self) -> None:
        self.assertEqual(parse_birthday("14/07", TODAY), Birthday(14, 7, None))
        self.assertEqual(parse_birthday(" 29.02.2000 ", TODAY), Birthday(29, 2, 2000))
        self.assertEqual(parse_birthday("29/02", TODAY), Birthday(29, 2, None))
        for raw, key in (
            ("31/04", "birthdays.impossible_date"),
            ("30/02", "birthdays.impossible_date"),
            ("29/02/2001", "birthdays.impossible_date"),
            ("00/05", "birthdays.impossible_date"),
            ("12/13", "birthdays.impossible_date"),
            ("14/07/1850", "birthdays.bad_year"),
            ("16/01/2027", "birthdays.bad_year"),
            ("14 juillet", "birthdays.bad_date"),
        ):
            with self.assertRaises(InvalidArgument) as caught:
                parse_birthday(raw, TODAY)
            self.assertEqual(caught.exception.key, key, raw)

    def test_the_29th_of_february_is_celebrated_on_the_28th_in_common_years(self) -> None:
        leap = Birthday(29, 2, 2000)
        self.assertEqual(leap.celebrated(2027), dt.date(2027, 2, 28))
        self.assertEqual(leap.celebrated(2028), dt.date(2028, 2, 29))
        self.assertEqual(leap.age_on(dt.date(2027, 2, 27)), 26)
        self.assertEqual(leap.age_on(dt.date(2027, 2, 28)), 27)
        self.assertEqual(leap.next_after(dt.date(2027, 3, 1)), dt.date(2028, 2, 29))
        self.assertIsNone(Birthday(14, 7, None).age_on(TODAY))
        self.assertEqual(Birthday(14, 7, 1995).text(), "14/07/1995")


class BirthdayStorage(unittest.TestCase):
    def setUp(self) -> None:
        self.world = World()
        self.birthdays = BirthdayStore(self.world.store)

    def tearDown(self) -> None:
        self.world.close()

    def test_an_announcement_is_claimed_once_across_connections(self) -> None:
        self.birthdays.save(GUILD, MEMBER, Birthday(16, 1, 2000))
        second = World(self.world.folder, self.world.clock)
        try:
            self.assertEqual(BirthdayStore(second.store).claim_announcements(GUILD, [MEMBER, OTHER], 2027), [MEMBER, OTHER])
        finally:
            second.close()
        self.assertEqual(self.birthdays.claim_announcements(GUILD, [MEMBER], 2027), [])
        self.assertEqual(self.birthdays.claim_announcements(GUILD, [MEMBER], 2028), [MEMBER])

    def test_a_role_removal_is_retried_then_given_up(self) -> None:
        self.birthdays.record_role(GUILD, MEMBER, PARTY_ROLE, T0 + 10)
        self.assertEqual(self.birthdays.due_roles(T0 + 5), [])
        due = self.birthdays.due_roles(T0 + 10)
        self.assertEqual([(entry.user_id, entry.attempts) for entry in due], [(MEMBER, 0)])
        for _ in range(5):
            entries = self.birthdays.held_roles(GUILD)
            if not entries:
                break
            self.birthdays.role_retry(entries[0])
        self.assertEqual(self.birthdays.held_roles(GUILD), [])


class BirthdayJourney(unittest.IsolatedAsyncioTestCase):
    async def asyncSetUp(self) -> None:
        self.panels = Panels()
        self.world = self.panels.world
        guilds = self.world.guilds
        guilds.role_list = [role(BOT_ROLE, "Nex", 5, BOT_BITS) if entry["id"] == BOT_ROLE else entry for entry in guilds.role_list]
        guilds.role_list.append(role(PARTY_ROLE, "Anniversaire", 3))
        self.cog = self.cog_of(self.panels)
        self.birthdays = BirthdayStore(self.world.store)

    async def asyncTearDown(self) -> None:
        self.panels.close()

    def cog_of(self, panels: Panels) -> BirthdaysCog:
        command = panels.registry.command(("birthday", "menu"))
        assert command is not None
        cog = cast("BirthdaysCog", getattr(command.handler, "__self__"))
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

    async def set_date(self, author: str, raw: str) -> Reply:
        menu = await self.slash(author, "birthday menu")
        self.assertTrue(menu.ephemeral)
        form = await self.click(author, menu.control("bdm:set")["custom_id"])
        self.assertEqual(form.kind, "modal")
        return await self.submit(author, form.body["custom_id"], {"date": raw})

    async def configure(self, *, with_role: bool = True) -> Reply:
        home = await self.slash(CHIEF, "config voir")
        section = await self.click(CHIEF, home.control("cfg:community")["custom_id"], ["anniversaires"])
        self.assertIn("Europe/Paris", section.text)
        section = await self.click(CHIEF, section.control("bdc:channel")["custom_id"], [GENERAL])
        self.assertIn(f"Les anniversaires sont annoncés dans <#{GENERAL}>", section.text)
        if with_role:
            section = await self.click(CHIEF, section.control("bdc:role")["custom_id"], [PARTY_ROLE])
            self.assertIn(f"<@&{PARTY_ROLE}> est donné le jour", section.text)
        form = await self.click(CHIEF, section.control("bdc:hour")["custom_id"])
        refused = await self.submit(CHIEF, form.body["custom_id"], {"heure": "24"})
        self.assertNotIn("Annonce chaque jour", refused.text)
        return await self.submit(CHIEF, form.body["custom_id"], {"heure": "9"})

    def wishes(self) -> list[str]:
        return [post.content for post in self.world.sender.posts if post.channel_id == GENERAL]

    async def test_the_wish_is_posted_at_the_hour_with_catch_up_and_the_role_lasts_one_day(self) -> None:
        wrong = await self.set_date(MEMBER, "31/04")
        self.assertIn("« 31/04 » n’existe pas dans le calendrier", wrong.text)
        saved = await self.set_date(MEMBER, "16/01/2000")
        self.assertIn("Date enregistrée : 16/01/2000", saved.text)
        self.assertIn("dans 1 jour(s)", saved.text)
        configured = await self.configure()
        self.assertIn("Annonce chaque jour à 09 h", configured.text)
        self.to(T0 + DAY - HOUR)
        await self.cog.sweep()
        self.assertEqual(self.wishes(), [])
        self.to(T0 + DAY + 6 * HOUR)
        await self.cog.sweep()
        self.assertEqual(self.wishes(), [f"🎂 Joyeux anniversaire <@{MEMBER}> (27 ans) !"])
        self.assertIn(("add_role", MEMBER, PARTY_ROLE), self.world.guilds.calls)
        held = self.birthdays.held_roles(GUILD)
        self.assertEqual([(entry.user_id, entry.remove_at) for entry in held], [(MEMBER, T0 + DAY + 15 * HOUR)])
        await self.cog.sweep()
        await self.cog_of(Panels(self.world)).sweep()
        self.assertEqual(len(self.wishes()), 1)
        self.to(T0 + DAY + 15 * HOUR)
        await self.cog.sweep()
        self.assertIn(("remove_role", MEMBER, PARTY_ROLE), self.world.guilds.calls)
        self.assertEqual(self.birthdays.held_roles(GUILD), [])
        self.assertNotIn(PARTY_ROLE, self.world.guilds.members[MEMBER].role_ids)

    async def test_a_custom_wish_fills_user_and_age_and_cannot_ping_anyone_else(self) -> None:
        await self.set_date(MEMBER, "16/01/2000")
        await self.set_date(OTHER, "16/01")
        section = await self.configure(with_role=False)
        self.assertIn("Par défaut : 🎂 Joyeux anniversaire @membre !", section.text)
        form = await self.click(CHIEF, section.control("bdc:message")["custom_id"])
        self.assertEqual(form.kind, "modal")
        for raw, needle in (("Bravo {user} et {inconnu} !", "{inconnu}"), ("Bon anniversaire !", "doit contenir {user}"), ("x" * 501 + " {user}", "500")):
            refused = await self.submit(CHIEF, form.body["custom_id"], {"message": raw})
            self.assertIn(needle, refused.text, raw)
        template = "🎉 {user} fête ses {age} ans ! @everyone @here <@&3001> <@1001> {user}"
        saved = await self.submit(CHIEF, form.body["custom_id"], {"message": template})
        self.assertIn("Message d’annonce enregistré", saved.text)
        self.assertEqual(self.birthdays.settings(GUILD).message, template)
        self.to(T0 + DAY + 6 * HOUR)
        await self.cog.sweep()
        posts = [post for post in self.world.sender.posts if post.channel_id == GENERAL]
        self.assertEqual(len(posts), 2)
        personal = next(post for post in posts if "fête ses" in post.content)
        self.assertTrue(personal.content.startswith(f"🎉 <@{MEMBER}> fête ses 27 ans !"))
        self.assertTrue(personal.content.endswith(f"<@{MEMBER}>"))
        self.assertNotIn("<@&", personal.content)
        self.assertNotIn("<@1001>", personal.content)
        self.assertIn("\\@everyone", personal.content)
        self.assertIn("\\@here", personal.content)
        self.assertNotIn("{", personal.content)
        default = next(post for post in posts if post is not personal)
        self.assertEqual(default.content, f"🎂 Joyeux anniversaire <@{OTHER}> !")
        home = await self.slash(CHIEF, "config voir")
        section = await self.click(CHIEF, home.control("cfg:community")["custom_id"], ["anniversaires"])
        self.assertIn(template, section.text)
        again = await self.click(CHIEF, section.control("bdc:message")["custom_id"])
        cleared = await self.submit(CHIEF, again.body["custom_id"], {"message": "  "})
        self.assertIn("par défaut est rétabli", cleared.text)
        self.assertIsNone(self.birthdays.settings(GUILD).message)

    async def test_a_hostile_template_is_never_evaluated_as_a_format_string(self) -> None:
        await self.set_date(MEMBER, "16/01/2000")
        section = await self.configure(with_role=False)
        form = await self.click(CHIEF, section.control("bdc:message")["custom_id"])
        template = "{user} {user.__class__} {0} {age:>9} {user!r} {user[0]} {age.real} %s %(user)s {{user}} { {USER}"
        saved = await self.submit(CHIEF, form.body["custom_id"], {"message": template})
        self.assertIn("Message d’annonce enregistré", saved.text)
        self.to(T0 + DAY + 6 * HOUR)
        await self.cog.sweep()
        posts = [post.content for post in self.world.sender.posts if post.channel_id == GENERAL]
        self.assertEqual(posts, [f"<@{MEMBER}> {{user.__class__}} {{0}} {{age:>9}} {{user!r}} {{user[0]}} {{age.real}} %s %(user)s {{<@{MEMBER}>}} {{ {{USER}}"])
        self.assertNotIn("class", posts[0].replace("__class__", ""))

    async def test_a_leap_day_birthday_is_announced_on_the_28th_without_an_age(self) -> None:
        saved = await self.set_date(OTHER, "29/02")
        self.assertIn("fêté le 28 février", saved.text)
        await self.configure(with_role=False)
        self.to(T0 + 43 * DAY + HOUR)
        await self.cog.sweep()
        self.assertEqual(self.wishes(), [])
        self.to(T0 + 44 * DAY + HOUR)
        await self.cog.sweep()
        self.assertEqual(self.wishes(), [f"🎂 Joyeux anniversaire <@{OTHER}> !"])
        self.assertFalse(any(call[0] == "add_role" for call in self.world.guilds.calls))

    async def test_a_role_moved_above_the_bot_is_not_granted_and_cannot_be_chosen(self) -> None:
        await self.set_date(MEMBER, "16/01")
        await self.configure()
        guilds = self.world.guilds
        guilds.role_list = [role(PARTY_ROLE, "Anniversaire", 9) if entry["id"] == PARTY_ROLE else entry for entry in guilds.role_list]
        self.to(T0 + DAY + HOUR)
        await self.cog.sweep()
        self.assertEqual(self.wishes(), [f"🎂 Joyeux anniversaire <@{MEMBER}> !"])
        self.assertFalse(any(call[0] == "add_role" for call in guilds.calls))
        home = await self.slash(CHIEF, "config voir")
        section = await self.click(CHIEF, home.control("cfg:community")["custom_id"], ["anniversaires"])
        refused = await self.click(CHIEF, section.control("bdc:role")["custom_id"], [PARTY_ROLE])
        self.assertNotIn("est donné le jour", refused.text)

    async def test_the_list_skips_members_who_left_and_pages_by_ten(self) -> None:
        guilds = self.world.guilds
        for index in range(12):
            user_id = str(4_100 + index)
            guilds.members[user_id] = MemberInfo(user_id, f"Membre {index}", (), None, False)
            self.birthdays.save(GUILD, user_id, Birthday(index + 1, 3, 1990 + index))
        self.birthdays.save(GUILD, MODERATOR, Birthday(17, 1, None))
        del guilds.members[MODERATOR]
        listing = await self.slash(MEMBER, "birthday liste")
        self.assertNotIn(f"<@{MODERATOR}>", listing.text)
        self.assertIn("12 anniversaire(s) enregistré(s)", listing.text)
        self.assertEqual(listing.text.count("<@41"), 10)
        self.assertIn("<@4100> · **01/03** · 37 ans", listing.text)
        following = await self.click(MEMBER, [entry for entry in listing.custom_ids if ":bdl:page:" in entry][-1])
        self.assertEqual(following.text.count("<@41"), 2)
        await self.configure(with_role=False)
        self.to(T0 + 2 * DAY + HOUR)
        await self.cog.sweep()
        self.assertEqual(self.wishes(), [])
        cleared_menu = await self.slash(MEMBER, "birthday menu")
        nothing = await self.click(MEMBER, cleared_menu.control("bdm:clear")["custom_id"])
        self.assertNotIn("Votre date d’anniversaire est retirée", nothing.text)
