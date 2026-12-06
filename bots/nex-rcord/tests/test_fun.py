from __future__ import annotations

import dataclasses
import unittest
from typing import Any, cast

from nex_rcord.cogs.fun import DUEL_SECONDS, POLL_GAP, outcome, split_choices
from nex_rcord.core.automod import RuleConfig
from nex_rcord.core.errors import InvalidArgument
from nex_rcord.core.fun_store import ANSWERS_MAX, DURATION_MIN, PollStore, split_answers
from nex_rcord.core.security_store import SecurityStore
from tests.slash import CHANNEL, PANEL_MESSAGE, Panels, Reply
from tests.support import BOT, CHIEF, GUILD, MEMBER, MODERATOR, OTHER, Post

STEP = 3.5


def rendered(post: Post) -> str:
    return post.content + str([cast("Any", embed).to_dict() for embed in post.embeds])


def component_ids(post: Post) -> list[str]:
    found: list[str] = []
    for row in post.components:
        for entry in cast("dict[str, Any]", cast("Any", row).to_dict())["components"]:
            found.append(str(entry["custom_id"]))
    return found


class PollRules(unittest.TestCase):
    def test_answers_split_on_lines_semicolons_and_bars(self) -> None:
        self.assertEqual(split_answers("Oui ; Non | Peut-être\nJamais"), ["Oui", "Non", "Peut-être", "Jamais"])
        for raw, key in (("Seule", "fun.poll_answers_count"), (";".join(str(index) for index in range(ANSWERS_MAX + 1)), "fun.poll_answers_count"), ("Oui;oui", "fun.poll_answers_twice"), ("Oui;" + "x" * 56, "fun.poll_answer_long")):
            with self.assertRaises(InvalidArgument) as caught:
                split_answers(raw)
            self.assertEqual(caught.exception.key, key)

    def test_choices_and_rock_paper_scissors_rules(self) -> None:
        self.assertEqual(split_choices("pizza, sushi ,  tacos"), ["pizza", "sushi", "tacos"])
        self.assertEqual(split_choices("un, deux | trois"), ["un, deux", "trois"])
        self.assertEqual(outcome("pierre", "ciseaux"), 1)
        self.assertEqual(outcome("ciseaux", "pierre"), -1)
        self.assertEqual(outcome("feuille", "feuille"), 0)


class FunCommands(unittest.IsolatedAsyncioTestCase):
    async def asyncSetUp(self) -> None:
        self.panels = Panels()
        self.world = self.panels.world
        self.polls = PollStore(self.world.store)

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

    async def test_small_games_answer_in_public(self) -> None:
        ball = await self.slash(MEMBER, "fun 8ball", question="Vais-je gagner ?")
        self.assertFalse(ball.ephemeral)
        self.assertIn("Vais-je gagner ?", ball.text)
        self.assertTrue(any(self.t(f"fun.ball.{index}") in ball.text for index in range(12)))
        choice = await self.slash(MEMBER, "fun choix", options="pizza | sushi | tacos")
        self.assertTrue(any(f"**{food}**" in choice.text for food in ("pizza", "sushi", "tacos")))
        lonely = await self.slash(MEMBER, "fun choix", options="pizza")
        self.assertTrue(lonely.ephemeral)
        self.assertIn(self.t("fun.choose_count", low=2, high=25), lonely.text)
        coin = await self.slash(MEMBER, "fun piece")
        self.assertTrue(self.t("fun.coin.heads") in coin.text or self.t("fun.coin.tails") in coin.text)
        dice = await self.slash(MEMBER, "fun de", faces=6, nombre=3)
        self.assertIn(self.t("fun.dice_text", count=3, faces=6, rolls="", total="").split(" :")[0], dice.text)
        number = await self.slash(MEMBER, "fun nombre", min=10, max=1)
        self.assertIn(self.t("fun.number_text", low=1, high=10, value="").split("**")[0], number.text)

    async def test_a_hug_mentions_only_its_target(self) -> None:
        hug = await self.slash(MEMBER, "fun calin", membre=OTHER)
        self.assertEqual(hug.body.get("content"), f"<@{OTHER}>")
        self.assertIn(f"<@{MEMBER}>", hug.text)
        self.world.clock.advance(5)
        alone = await self.slash(MEMBER, "fun calin", membre=MEMBER)
        self.assertEqual(alone.body.get("content", ""), "")
        self.assertIn(self.t("fun.hug_self", author=f"<@{MEMBER}>"), alone.text)

    async def test_automod_rules_also_screen_fun_texts(self) -> None:
        SecurityStore(self.world.store).save_rule(GUILD, dataclasses.replace(RuleConfig.default("words"), enabled=True, entries=("connard",)))
        blocked = await self.slash(MEMBER, "fun 8ball", question="suis-je un connard ?")
        self.assertTrue(blocked.ephemeral)
        self.assertIn(self.t("automod.rules.words"), blocked.text)
        refused = await self.slash(MEMBER, "fun sondage", question="Qui est le plus connard ?", reponses="moi;toi")
        self.assertTrue(refused.ephemeral)
        self.assertEqual(self.world.sender.posts, [])

    async def publish(self, author: str = CHIEF, answers: str = "Oui;Non;Peut-être") -> tuple[int, Post]:
        reply = await self.slash(author, "fun sondage", question="Pizza ce soir ?", reponses=answers, duree="2h")
        self.assertTrue(reply.ephemeral)
        self.assertIn(self.t("fun.poll_published_title"), reply.text)
        post = self.world.sender.posts[-1]
        self.assertEqual(post.channel_id, CHANNEL)
        poll = self.polls.due(int(self.world.clock()) + 10 * 86_400, 10)[-1]
        self.assertEqual(poll.message_id, post.message_id)
        return poll.poll_id, post

    async def test_a_poll_is_a_channel_message_with_one_changeable_vote_per_member(self) -> None:
        poll_id, post = await self.publish()
        self.assertEqual(component_ids(post), [f"nexp:poll:vote:{poll_id}:0", f"nexp:poll:vote:{poll_id}:1", f"nexp:poll:vote:{poll_id}:2", f"nexp:poll:voters:{poll_id}", f"nexp:poll:close:{poll_id}"])
        added = await self.click(MEMBER, f"nexp:poll:vote:{poll_id}:0")
        self.assertTrue(added.ephemeral)
        self.assertIn(self.t("fun.vote_added"), added.text)
        await self.click(OTHER, f"nexp:poll:vote:{poll_id}:0")
        changed = await self.click(MEMBER, f"nexp:poll:vote:{poll_id}:2")
        self.assertIn(self.t("fun.vote_changed"), changed.text)
        poll = self.polls.poll(poll_id)
        assert poll is not None
        self.assertEqual(self.polls.counts(poll), [1, 0, 1])
        removed = await self.click(OTHER, f"nexp:poll:vote:{poll_id}:0")
        self.assertIn(self.t("fun.vote_removed"), removed.text)
        self.assertEqual(self.polls.counts(poll), [0, 0, 1])
        edits = len(self.world.sender.edits)
        self.world.clock.advance(POLL_GAP)
        await self.panels.events.tick()
        self.assertEqual(len(self.world.sender.edits), edits + 1)
        live = self.world.sender.edits[-1]
        self.assertEqual(live.message_id, post.message_id)
        self.assertIn(self.t("fun.poll_share", percent=100, count=1), rendered(live))

    async def test_a_multiple_choice_poll_keeps_every_answer_of_a_member(self) -> None:
        question = "Quels soirs êtes-vous libres pour la soirée jeux de société du mois prochain ? " * 3
        reply = await self.slash(CHIEF, "fun sondage", question=question, reponses="Lundi;Mardi;Jeudi", duree="2h", multiple=True)
        self.assertIn(self.t("fun.poll_published_title"), reply.text)
        post = self.world.sender.posts[-1]
        poll = self.polls.due(int(self.world.clock()) + 10 * 86_400, 10)[-1]
        self.assertTrue(poll.multiple)
        self.assertIn(" ".join(question.split()), rendered(post))
        self.assertIn(self.t("fun.poll_footer_multiple"), rendered(post))
        poll_id = poll.poll_id
        first = await self.click(MEMBER, f"nexp:poll:vote:{poll_id}:0")
        self.assertIn(self.t("fun.vote_added"), first.text)
        second = await self.click(MEMBER, f"nexp:poll:vote:{poll_id}:2")
        self.assertIn(self.t("fun.vote_added"), second.text)
        self.assertIn("**Lundi**, **Jeudi**", second.text)
        await self.click(OTHER, f"nexp:poll:vote:{poll_id}:2")
        self.assertEqual(self.polls.counts(poll), [1, 0, 2])
        self.assertEqual(self.polls.voters(poll_id), 2)
        self.assertEqual(self.polls.choices_of(poll_id, MEMBER), [0, 2])
        removed = await self.click(MEMBER, f"nexp:poll:vote:{poll_id}:0")
        self.assertIn(self.t("fun.vote_removed"), removed.text)
        self.assertIn("**Jeudi**", removed.text)
        self.assertEqual(self.polls.counts(poll), [0, 0, 2])
        self.world.clock.advance(POLL_GAP)
        await self.panels.events.tick()
        live = rendered(self.world.sender.edits[-1])
        self.assertIn(self.t("fun.poll_meta_multiple", author=f"<@{CHIEF}>", voters=2, total=2), live)
        self.assertIn(self.t("fun.poll_share", percent=100, count=2), live)
        voters = await self.click(OTHER, f"nexp:poll:voters:{poll_id}")
        self.assertTrue(voters.ephemeral)
        self.assertIn(f"<@{MEMBER}>, <@{OTHER}>", voters.text)
        self.assertIn(self.t("fun.poll_voters_none"), voters.text)
        last = await self.click(MEMBER, f"nexp:poll:vote:{poll_id}:2")
        self.assertIn(self.t("fun.vote_removed_text"), last.text)
        self.assertEqual(self.polls.voters(poll_id), 1)

    async def test_only_the_author_or_the_staff_close_a_poll_and_votes_stop(self) -> None:
        poll_id, _ = await self.publish()
        refused = await self.click(MEMBER, f"nexp:poll:close:{poll_id}")
        self.assertTrue(refused.ephemeral)
        closed = await self.click(CHIEF, f"nexp:poll:close:{poll_id}")
        self.assertEqual(closed.kind, "update_message")
        self.assertIn(self.t("fun.poll_ended"), closed.text)
        self.assertEqual(closed.custom_ids, [f"nexp:poll:voters:{poll_id}"])
        late = await self.click(MEMBER, f"nexp:poll:vote:{poll_id}:1")
        self.assertIn(self.t("fun.poll_closed"), late.text)

    async def test_a_poll_closes_itself_when_its_time_is_up(self) -> None:
        poll_id, post = await self.publish(answers="Oui;Non")
        self.world.clock.advance(2 * 3_600 + 1)
        await self.panels.events.tick()
        final = self.world.sender.edits[-1]
        self.assertEqual(final.message_id, post.message_id)
        self.assertIn(self.t("fun.poll_ended"), rendered(final))
        self.assertEqual(component_ids(final), [f"nexp:poll:voters:{poll_id}"])
        poll = self.polls.poll(poll_id)
        assert poll is not None
        self.assertFalse(poll.open)

    async def test_poll_limits_are_explained(self) -> None:
        short = await self.slash(CHIEF, "fun sondage", question="Pizza ?", reponses="Oui;Non", duree="5m")
        self.assertTrue(short.ephemeral)
        self.assertIn(self.t("fun.poll_duration"), short.text)
        self.assertGreater(DURATION_MIN, 300)
        single = await self.slash(CHIEF, "fun sondage", question="Pizza ?", reponses="Oui")
        self.assertIn(self.t("fun.poll_answers_count", low=2, high=10), single.text)
        self.assertEqual(self.world.sender.posts, [])

    async def test_solo_rock_paper_scissors_against_nex(self) -> None:
        direct = await self.slash(MEMBER, "fun pfc", coup="pierre")
        self.assertIn(self.t("fun.moves.pierre"), direct.text)
        self.assertTrue(any(self.t(key) in direct.text for key in ("fun.solo_win", "fun.solo_lose", "fun.solo_draw")))
        self.world.clock.advance(5)
        against_bot = await self.slash(MEMBER, "fun pfc", adversaire=BOT)
        self.assertEqual(len(against_bot.custom_ids), 3)
        played = await self.click(MEMBER, against_bot.custom_ids[1])
        self.assertEqual(played.kind, "update_message")
        self.assertIn(self.t("fun.moves.feuille"), played.text)
        self.assertEqual(played.custom_ids, [])

    async def start_duel(self) -> str:
        invite = await self.slash(MEMBER, "fun pfc", adversaire=OTHER)
        self.assertFalse(invite.ephemeral)
        self.assertEqual(invite.body.get("content"), f"<@{OTHER}>")
        accept = invite.custom_ids[0]
        self.assertTrue(accept.startswith("nexp:pfc:accept:"))
        return accept.split(":")[3]

    async def test_a_duel_keeps_both_moves_secret_until_the_result(self) -> None:
        key = await self.start_duel()
        stranger = await self.click(MODERATOR, f"nexp:pfc:accept:{key}")
        self.assertIn(self.t("fun.duel_not_invited"), stranger.text)
        accepted = await self.click(OTHER, f"nexp:pfc:accept:{key}")
        self.assertEqual(accepted.kind, "update_message")
        self.assertEqual(accepted.custom_ids, [f"nexp:pfc:play:{key}:pierre", f"nexp:pfc:play:{key}:feuille", f"nexp:pfc:play:{key}:ciseaux"])
        mine = await self.click(MEMBER, f"nexp:pfc:play:{key}:pierre")
        self.assertTrue(mine.ephemeral)
        self.assertIn(self.t("fun.moves.pierre"), mine.text)
        middle = rendered(self.world.sender.edits[-1])
        self.assertIn(self.t("fun.duel_played", player=f"<@{MEMBER}>"), middle)
        self.assertNotIn(f"✊ {self.t('fun.moves.pierre')}", middle)
        twice = await self.click(MEMBER, f"nexp:pfc:play:{key}:feuille")
        self.assertIn(self.t("fun.duel_already_played"), twice.text)
        await self.click(OTHER, f"nexp:pfc:play:{key}:ciseaux")
        final = self.world.sender.edits[-1]
        self.assertEqual(final.message_id, PANEL_MESSAGE)
        self.assertIn(self.t("fun.duel_winner", winner=f"<@{MEMBER}>"), rendered(final))
        self.assertEqual(final.components, [])

    async def test_a_duel_can_be_refused_cancelled_or_left_to_expire(self) -> None:
        key = await self.start_duel()
        refused = await self.click(OTHER, f"nexp:pfc:refuse:{key}")
        self.assertIn(self.t("fun.duel_refused", challenger=f"<@{MEMBER}>", opponent=f"<@{OTHER}>"), refused.text)
        key = await self.start_duel()
        cancelled = await self.click(MEMBER, f"nexp:pfc:refuse:{key}")
        self.assertIn(self.t("fun.duel_cancelled", challenger=f"<@{MEMBER}>", opponent=f"<@{OTHER}>"), cancelled.text)
        key = await self.start_duel()
        self.world.clock.advance(DUEL_SECONDS + 1)
        await self.panels.events.tick()
        self.assertIn(self.t("fun.duel_expired"), rendered(self.world.sender.edits[-1]))
        late = await self.click(OTHER, f"nexp:pfc:accept:{key}")
        self.assertIn(self.t("fun.duel_expired"), late.text)
        himself = await self.slash(MEMBER, "fun pfc", adversaire=MEMBER)
        self.assertIn(self.t("fun.duel_self"), himself.text)


if __name__ == "__main__":
    unittest.main()
