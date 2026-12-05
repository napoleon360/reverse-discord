from __future__ import annotations

import unittest
from typing import Any, cast

from nex_rcord.core.errors import InvalidArgument
from nex_rcord.core.suggestion_store import SUGGEST_GAP, SuggestionStore
from tests.slash import Panels, Reply
from tests.support import CHIEF, GENERAL, GUILD, HELPER_ROLE, MEMBER, MODERATOR, OTHER, OWNER, Post, World

STEP = 3.5
IDEA = "Ajouter un salon pour partager nos playlists du vendredi"


def rendered(post: Post) -> str:
    return post.content + str([cast("Any", embed).to_dict() for embed in post.embeds])


class SuggestionVotes(unittest.TestCase):
    def setUp(self) -> None:
        self.world = World()
        self.suggestions = SuggestionStore(self.world.store)

    def tearDown(self) -> None:
        self.world.close()

    def posted(self, author: str, content: str = IDEA) -> int:
        created = self.suggestions.create(GUILD, author, GENERAL, content)
        self.suggestions.attach(created.suggestion_id, str(9500 + created.number))
        self.world.clock.advance(SUGGEST_GAP)
        return created.suggestion_id

    def test_one_vote_per_member_that_can_change_or_be_withdrawn(self) -> None:
        sid = self.posted(MEMBER)
        self.assertEqual(self.suggestions.vote(sid, OTHER, 1), 1)
        self.assertEqual(self.suggestions.vote(sid, MODERATOR, -1), -1)
        self.assertEqual(self.suggestions.vote(sid, CHIEF, 1), 1)
        current = self.suggestions.suggestion(sid)
        assert current is not None
        self.assertEqual((current.up, current.down, current.score), (2, 1, 1))
        self.assertEqual(self.suggestions.vote(sid, OTHER, -1), -1)
        self.assertIsNone(self.suggestions.vote(sid, CHIEF, 1))
        changed = self.suggestions.suggestion(sid)
        assert changed is not None
        self.assertEqual((changed.up, changed.down, changed.score), (0, 2, -2))
        self.assertIsNone(self.suggestions.my_vote(sid, CHIEF))
        self.suggestions.set_status(sid, "review", None, CHIEF)
        self.assertEqual(self.suggestions.vote(sid, CHIEF, 1), 1)
        self.suggestions.set_status(sid, "refused", "Hors sujet", CHIEF)
        with self.assertRaises(InvalidArgument) as caught:
            self.suggestions.vote(sid, MEMBER, 1)
        self.assertEqual(caught.exception.key, "suggestions.vote_closed")

    def test_numbers_rate_limit_and_length(self) -> None:
        with self.assertRaises(InvalidArgument) as caught:
            self.suggestions.create(GUILD, MEMBER, GENERAL, "court")
        self.assertEqual(caught.exception.key, "suggestions.bad_length")
        with self.assertRaises(InvalidArgument) as caught:
            self.suggestions.create(GUILD, MEMBER, GENERAL, "x" * 1_001)
        self.assertEqual(caught.exception.key, "suggestions.bad_length")
        first = self.suggestions.create(GUILD, MEMBER, GENERAL, IDEA)
        with self.assertRaises(InvalidArgument) as caught:
            self.suggestions.create(GUILD, MEMBER, GENERAL, IDEA)
        self.assertEqual(caught.exception.key, "suggestions.too_fast")
        self.suggestions.discard(first)
        again = self.suggestions.create(GUILD, OTHER, GENERAL, IDEA)
        self.assertEqual(again.number, 1)

    def test_the_ranking_sorts_by_score_and_filters_by_status_and_author(self) -> None:
        low = self.posted(MEMBER, "Une idée qui ne plaît pas à grand monde")
        high = self.posted(OTHER, "Une idée que tout le monde attend depuis longtemps")
        middle = self.posted(MEMBER, "Une idée qui plaît à une seule personne")
        for voter in (MEMBER, MODERATOR, CHIEF):
            self.suggestions.vote(high, voter, 1)
        self.suggestions.vote(middle, CHIEF, 1)
        self.suggestions.vote(low, CHIEF, -1)
        self.assertEqual([entry.suggestion_id for entry in self.suggestions.top(GUILD, None, None, 0, 10)], [high, middle, low])
        self.suggestions.set_status(middle, "accepted", None, CHIEF)
        self.assertEqual([entry.suggestion_id for entry in self.suggestions.top(GUILD, "accepted", None, 0, 10)], [middle])
        self.assertEqual([entry.suggestion_id for entry in self.suggestions.top(GUILD, None, MEMBER, 0, 10)], [middle, low])
        self.assertEqual(self.suggestions.count(GUILD, "pending", MEMBER), 1)


class SuggestionJourney(unittest.IsolatedAsyncioTestCase):
    async def asyncSetUp(self) -> None:
        self.panels = Panels()
        self.world = self.panels.world
        self.suggestions = SuggestionStore(self.world.store)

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

    async def configure(self) -> Reply:
        home = await self.slash(CHIEF, "config voir")
        section = await self.click(CHIEF, home.control("cfg:community")["custom_id"], ["suggestions"])
        self.assertIn("/suggestion creer est désactivé", section.text)
        section = await self.click(CHIEF, section.control("sgc:channel")["custom_id"], [GENERAL])
        self.assertIn(f"Les suggestions sont publiées dans <#{GENERAL}>", section.text)
        return section

    async def submit_idea(self, author: str = MEMBER, text: str = IDEA) -> tuple[int, Post]:
        reply = await self.slash(author, "suggestion creer", texte=text)
        self.assertTrue(reply.ephemeral)
        self.assertIn("Suggestion publiée", reply.text)
        post = self.world.sender.posts[-1]
        self.assertEqual(post.channel_id, GENERAL)
        sid = self.suggestions.top(GUILD, None, author, 0, 1)[0].suggestion_id
        stored = self.suggestions.suggestion(sid)
        assert stored is not None
        self.assertEqual(stored.message_id, post.message_id)
        return sid, post

    async def test_without_a_channel_the_command_explains_where_to_set_it(self) -> None:
        reply = await self.slash(MEMBER, "suggestion creer", texte=IDEA)
        self.assertIn("Aucun salon de suggestions n’est réglé", reply.text)
        self.assertEqual(self.world.sender.posts, [])

    async def test_members_vote_on_the_card_and_the_buttons_show_the_counts(self) -> None:
        await self.configure()
        sid, post = await self.submit_idea()
        self.assertIn(f"nexp:sg:vote:{sid}:up", str([cast("Any", row).to_dict() for row in post.components]))
        voted = await self.click(OTHER, f"nexp:sg:vote:{sid}:up")
        self.assertEqual(voted.kind, "update_message")
        self.assertEqual([entry.get("label") for entry in voted.components if entry.get("type") == "button"][:2], ["1", "0"])
        await self.click(MODERATOR, f"nexp:sg:vote:{sid}:down")
        switched = await self.click(OTHER, f"nexp:sg:vote:{sid}:down")
        self.assertEqual([entry.get("label") for entry in switched.components if entry.get("type") == "button"][:2], ["0", "2"])
        withdrawn = await self.click(OTHER, f"nexp:sg:vote:{sid}:down")
        self.assertEqual([entry.get("label") for entry in withdrawn.components if entry.get("type") == "button"][:2], ["0", "1"])
        self.assertIn("-1", withdrawn.text)

    async def test_the_staff_changes_the_status_with_a_reason_and_the_author_gets_a_text_dm(self) -> None:
        await self.configure()
        sid, post = await self.submit_idea()
        await self.click(OTHER, f"nexp:sg:vote:{sid}:up")
        refused = await self.click(MEMBER, f"nexp:sg:staff:{sid}")
        self.assertNotIn("Traiter la suggestion", refused.text)
        staff = await self.click(CHIEF, f"nexp:sg:staff:{sid}")
        self.assertTrue(staff.ephemeral)
        self.assertIn("Traiter la suggestion n°1", staff.text)
        self.assertEqual(staff.option_values("sgs:status"), ["pending", "review", "accepted", "refused", "implemented"])
        form = await self.click(CHIEF, staff.control("sgs:status")["custom_id"], ["accepted"])
        self.assertEqual(form.kind, "modal")
        saved = await self.submit(CHIEF, form.body["custom_id"], {"raison": "Prévu pour la semaine prochaine"})
        self.assertIn("Statut « Acceptée » enregistré", saved.text)
        self.assertIn("L’auteur a été prévenu en MP", saved.text)
        card = self.world.sender.edits[-1]
        self.assertEqual(card.message_id, post.message_id)
        self.assertIn("Acceptée", rendered(card))
        self.assertIn("Prévu pour la semaine prochaine", rendered(card))
        self.assertEqual([user for user, _ in self.world.sender.dms], [MEMBER])
        dm = self.world.sender.dms[0][1]
        self.assertIn("n°1", dm)
        self.assertIn("« Acceptée »", dm)
        self.assertIn("Prévu pour la semaine prochaine", dm)
        closed = await self.click(OTHER, f"nexp:sg:vote:{sid}:down")
        self.assertIn("les votes sont clos", closed.text)

    async def test_a_staff_role_and_silenced_dms(self) -> None:
        section = await self.configure()
        section = await self.click(CHIEF, section.control("sgc:role")["custom_id"], [HELPER_ROLE])
        self.assertIn(f"<@&{HELPER_ROLE}>", section.text)
        section = await self.click(CHIEF, section.control("sgc:dm")["custom_id"])
        self.assertIn("Les auteurs ne sont plus prévenus", section.text)
        sid, _ = await self.submit_idea()
        staff = await self.click(OTHER, f"nexp:sg:staff:{sid}")
        form = await self.click(OTHER, staff.control("sgs:status")["custom_id"], ["refused"])
        saved = await self.submit(OTHER, form.body["custom_id"], {"raison": ""})
        self.assertIn("Statut « Refusée » enregistré", saved.text)
        self.assertIn("n’a pas été prévenu", saved.text)
        self.assertEqual(self.world.sender.dms, [])

    async def test_the_ranking_filters_by_status_and_shows_only_my_suggestions(self) -> None:
        await self.configure()
        mine, _ = await self.submit_idea(MEMBER, "Organiser un tournoi d’échecs chaque mois")
        theirs, _ = await self.submit_idea(OTHER, "Créer un salon dédié aux photos de chats")
        for voter in (MODERATOR, CHIEF, OWNER):
            await self.click(voter, f"nexp:sg:vote:{theirs}:up")
        await self.click(CHIEF, f"nexp:sg:vote:{mine}:up")
        ranking = await self.slash(MEMBER, "suggestion top")
        self.assertLess(ranking.text.index("photos de chats"), ranking.text.index("tournoi d’échecs"))
        only_mine = await self.slash(MEMBER, "suggestion top", miennes=True)
        self.assertIn("tournoi d’échecs", only_mine.text)
        self.assertNotIn("photos de chats", only_mine.text)
        self.assertIn("Vos suggestions", only_mine.text)
        accepted = await self.slash(MEMBER, "suggestion top", statut="acceptee")
        self.assertIn("Aucune suggestion ne correspond", accepted.text)
        too_fast = await self.slash(MEMBER, "suggestion creer", texte="Encore une idée tout de suite après")
        self.assertIn("Patientez encore", too_fast.text)
