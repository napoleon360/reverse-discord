from __future__ import annotations

import random
import unittest
from typing import Any, cast

from nex_rcord.cogs.giveaways import GiveawaysCog
from nex_rcord.core.community import entry_weight, ticket_shares, weighted_draw
from nex_rcord.core.errors import InvalidArgument
from nex_rcord.core.giveaway_store import GiveawayStore
from nex_rcord.core.xp_store import XpStore
from tests.slash import Panels, Reply
from tests.support import BOT, CHIEF, GENERAL, GUILD, HELPER_ROLE, MEMBER, MOD_ROLE, MODERATOR, OTHER, Post, World

STEP = 3.5


def rendered(post: Post) -> str:
    return post.content + str([cast("Any", embed).to_dict() for embed in post.embeds])


def custom_ids(post: Post) -> str:
    return str([cast("Any", row).to_dict() for row in post.components])


class GiveawayDraws(unittest.TestCase):
    def setUp(self) -> None:
        self.world = World()
        self.store = GiveawayStore(self.world.store)

    def tearDown(self) -> None:
        self.world.close()

    def published(self, winners: int = 2) -> int:
        draft = self.store.create_draft(GUILD, GENERAL, CHIEF, "Clavier", winners, 3_600)
        self.store.set_bonuses(draft.giveaway_id, [(HELPER_ROLE, 3)])
        return self.store.publish(draft.giveaway_id, "9100").giveaway_id

    def test_the_weighted_draw_follows_the_weights_and_never_repeats_a_winner(self) -> None:
        rng = random.Random(7)
        wins = {"1": 0, "2": 0}
        for _ in range(2_000):
            first = weighted_draw([("1", 1), ("2", 9)], 1, rng)[0]
            wins[first] += 1
        self.assertGreater(wins["2"], wins["1"] * 5)
        everyone = weighted_draw([(str(number), number % 3 + 1) for number in range(1, 21)], 20, rng)
        self.assertEqual(len(set(everyone)), 20)
        self.assertEqual(weighted_draw([("1", 1), ("2", 9)], 5, rng, frozenset({"2"})), ["1"])

    def test_the_best_bonus_wins_and_shares_add_up(self) -> None:
        self.assertEqual(entry_weight((HELPER_ROLE, MOD_ROLE), [(HELPER_ROLE, 3), (MOD_ROLE, 5)]), 5)
        self.assertEqual(entry_weight((), [(HELPER_ROLE, 3)]), 1)
        shares = ticket_shares([("1", 1), ("2", 3)])
        self.assertEqual([(user, weight) for user, weight, _ in shares], [("2", 3), ("1", 1)])
        self.assertAlmostEqual(sum(share for _, _, share in shares), 1.0)
        self.assertAlmostEqual(shares[0][2], 0.75)

    def test_the_draw_keeps_the_weights_and_the_reroll_skips_every_previous_winner(self) -> None:
        gid = self.published(winners=1)
        for user in (MEMBER, OTHER, MODERATOR):
            self.assertTrue(self.store.enter(gid, user, 1))
        self.assertFalse(self.store.enter(gid, MEMBER, 1))
        draw = self.store.draw(gid, {MEMBER: 1, OTHER: 3, MODERATOR: 1}, random.Random(3), None)
        assert draw is not None
        self.assertEqual((draw.round, draw.entrants, len(draw.winners)), (0, 3, 1))
        self.assertIsNone(self.store.draw(gid, {MEMBER: 1}, random.Random(3), None))
        self.assertEqual(dict(self.store.entries(gid))[OTHER], 3)
        rerolled = self.store.reroll(gid, {MEMBER, OTHER, MODERATOR}, 2, random.Random(4), CHIEF)
        self.assertEqual(rerolled.round, 1)
        self.assertNotIn(draw.winners[0], rerolled.winners)
        self.assertEqual(set(rerolled.winners) | set(draw.winners), {MEMBER, OTHER, MODERATOR})
        with self.assertRaises(InvalidArgument) as caught:
            self.store.reroll(gid, {MEMBER, OTHER, MODERATOR}, 1, random.Random(5), CHIEF)
        self.assertEqual(caught.exception.key, "giveaways.nobody_left")
        self.assertEqual(self.store.pending_draws(), [(gid, 0), (gid, 1)])
        with self.assertRaises(InvalidArgument) as caught:
            self.store.enter(gid, CHIEF, 1)
        self.assertEqual(caught.exception.key, "giveaways.closed")

    def test_a_due_giveaway_is_drawn_once_even_from_a_second_connection(self) -> None:
        gid = self.published()
        self.store.enter(gid, MEMBER, 1)
        self.world.clock.advance(3_601)
        second = World(self.world.folder, self.world.clock)
        try:
            other = GiveawayStore(second.store)
            self.assertEqual([entry.giveaway_id for entry in other.due(int(self.world.clock()))], [gid])
            self.assertIsNotNone(other.draw(gid, {MEMBER: 1}, random.Random(1)))
        finally:
            second.close()
        self.assertIsNone(self.store.draw(gid, {MEMBER: 1}, random.Random(1)))
        self.assertEqual(self.store.due(int(self.world.clock())), [])

    def test_limits_hold(self) -> None:
        with self.assertRaises(InvalidArgument) as caught:
            self.store.create_draft(GUILD, GENERAL, CHIEF, "   ", 1, 3_600)
        self.assertEqual(caught.exception.key, "giveaways.bad_prize")
        with self.assertRaises(InvalidArgument) as caught:
            self.store.create_draft(GUILD, GENERAL, CHIEF, "Clavier", 1, 10)
        self.assertEqual(caught.exception.key, "giveaways.bad_duration")
        with self.assertRaises(InvalidArgument) as caught:
            self.store.create_draft(GUILD, GENERAL, CHIEF, "Clavier", 51, 3_600)
        self.assertEqual(caught.exception.key, "errors.out_of_range")
        draft = self.store.create_draft(GUILD, GENERAL, CHIEF, "Clavier", 1, 3_600)
        with self.assertRaises(InvalidArgument) as caught:
            self.store.set_bonuses(draft.giveaway_id, [(str(3_100 + index), 2) for index in range(6)])
        self.assertEqual(caught.exception.key, "giveaways.too_many_bonuses")
        with self.assertRaises(InvalidArgument) as caught:
            self.store.set_bonuses(draft.giveaway_id, [(HELPER_ROLE, 11)])
        self.assertEqual(caught.exception.key, "giveaways.bad_weight")
        with self.assertRaises(InvalidArgument) as caught:
            self.store.enter(draft.giveaway_id, MEMBER, 1)
        self.assertEqual(caught.exception.key, "giveaways.closed")


class GiveawayJourney(unittest.IsolatedAsyncioTestCase):
    async def asyncSetUp(self) -> None:
        self.panels = Panels()
        self.world = self.panels.world
        self.cog = self.cog_of(self.panels)
        self.store = GiveawayStore(self.world.store)
        self.xp = XpStore(self.world.store)

    async def asyncTearDown(self) -> None:
        self.panels.close()

    def cog_of(self, panels: Panels) -> GiveawaysCog:
        command = panels.registry.command(("giveaway", "creer"))
        assert command is not None
        return cast("GiveawaysCog", getattr(command.handler, "__self__"))

    async def slash(self, author: str, path: str, **options: object) -> Reply:
        self.world.clock.advance(STEP)
        return await self.panels.slash(author, path, **options)

    async def click(self, author: str, custom_id: str, values: list[str] | None = None) -> Reply:
        self.world.clock.advance(STEP)
        return await self.panels.click(author, custom_id, values)

    async def submit(self, author: str, custom_id: str, fields: dict[str, str]) -> Reply:
        self.world.clock.advance(STEP)
        return await self.panels.submit(author, custom_id, fields)

    async def publish(self, *, bonus: bool = False, **options: object) -> tuple[int, Post]:
        builder = await self.slash(CHIEF, "giveaway creer", prix="Clavier mécanique", duree="1h", gagnants=options.pop("gagnants", 1), salon=GENERAL, **options)
        self.assertTrue(builder.ephemeral)
        self.assertIn("Clavier mécanique", builder.text)
        if bonus:
            builder = await self.click(CHIEF, builder.control("gwa:bonus")["custom_id"], [HELPER_ROLE])
            self.assertIn(f"<@&{HELPER_ROLE}> : ×2 chances", builder.text)
            self.assertIn("Membre sans bonus : ×1", builder.text)
        published = await self.click(CHIEF, builder.control("gwa:publish")["custom_id"])
        self.assertIn(f"<#{GENERAL}>", published.text)
        post = self.world.sender.posts[-1]
        self.assertEqual(post.channel_id, GENERAL)
        gid = self.store.listing(GUILD, 0, 1)[0].giveaway_id
        self.assertIn(f"nexp:gw:join:{gid}", custom_ids(post))
        self.assertIn(f"nexp:gw:leave:{gid}", custom_ids(post))
        stored = self.store.giveaway(gid)
        assert stored is not None
        ends_at = stored.ends_at
        shown = str([cast("Any", embed).to_dict() for embed in post.embeds])
        self.assertIn(f"Fin : <t:{ends_at}:F> (<t:{ends_at}:R>)", shown)
        return gid, post

    async def test_a_member_must_meet_every_condition_and_a_bonus_role_weighs_more(self) -> None:
        now = int(self.world.clock())
        self.world.guilds.joined_at_map[MEMBER] = now - 86_400
        self.world.guilds.joined_at_map[OTHER] = now - 40 * 86_400
        gid, post = await self.publish(bonus=True, messages=5, vocal="1h", anciennete=7)
        self.assertIn("5 message(s) minimum", rendered(post))
        refused = await self.click(MEMBER, f"nexp:gw:join:{gid}")
        self.assertTrue(refused.ephemeral)
        self.assertIn("Messages : 0 sur 5", refused.text)
        self.assertIn("Temps vocal", refused.text)
        self.assertIn("Ancienneté : 1 jour(s) sur 7", refused.text)
        self.assertIsNone(self.store.entry(gid, MEMBER))
        self.xp.grant(GUILD, MEMBER, 10, messages=5, voice_seconds=3_600)
        self.xp.grant(GUILD, OTHER, 10, messages=5, voice_seconds=3_600)
        self.world.guilds.joined_at_map[MEMBER] = now - 10 * 86_400
        joined = await self.click(MEMBER, f"nexp:gw:join:{gid}")
        self.assertIn("Participation enregistrée", joined.text)
        self.assertNotIn("×2", joined.text)
        helper = await self.click(OTHER, f"nexp:gw:join:{gid}")
        self.assertIn("Vos rôles vous donnent ×2 chances.", helper.text)
        self.assertEqual((self.store.entry(gid, MEMBER), self.store.entry(gid, OTHER)), (1, 2))
        twice = await self.click(MEMBER, f"nexp:gw:join:{gid}")
        self.assertIn("Vous participez déjà", twice.text)
        robot = await self.click(BOT, f"nexp:gw:join:{gid}")
        self.assertIn("Les robots ne participent pas", robot.text)
        left = await self.click(MEMBER, f"nexp:gw:leave:{gid}")
        self.assertIn("Vous ne participez plus", left.text)
        self.assertEqual(self.store.entry_count(gid), 1)

    async def test_the_counter_is_edited_by_the_bot_at_most_every_ten_seconds_long_after_the_token_expired(self) -> None:
        gid, post = await self.publish()
        self.world.clock.advance(1_000)
        await self.click(MEMBER, f"nexp:gw:join:{gid}")
        before = len(self.world.sender.edits)
        await self.cog.sweep()
        self.assertEqual(len(self.world.sender.edits), before + 1)
        edited = self.world.sender.edits[-1]
        self.assertEqual((edited.channel_id, edited.message_id), (GENERAL, post.message_id))
        self.assertIn("'value': '1'", rendered(edited))
        await self.click(OTHER, f"nexp:gw:join:{gid}")
        await self.cog.sweep()
        self.assertEqual(len(self.world.sender.edits), before + 1)
        self.world.clock.advance(10)
        await self.cog.sweep()
        self.assertEqual(len(self.world.sender.edits), before + 2)
        self.assertIn("'value': '2'", rendered(self.world.sender.edits[-1]))

    async def test_the_draw_happens_after_a_restart_even_when_the_panel_was_deleted(self) -> None:
        gid, post = await self.publish()
        await self.click(MEMBER, f"nexp:gw:join:{gid}")
        await self.click(OTHER, f"nexp:gw:join:{gid}")
        self.world.sender.gone.add(post.message_id)
        self.world.clock.advance(3_600)
        restarted = Panels(self.world)
        cog = self.cog_of(restarted)
        await cog.sweep()
        ended = self.store.giveaway(gid)
        assert ended is not None
        self.assertEqual(ended.status, "ended")
        result = self.world.sender.posts[-1]
        self.assertEqual(result.channel_id, GENERAL)
        self.assertIn("Félicitations", result.content)
        self.assertIn("Clavier mécanique", rendered(result))
        self.assertEqual((ended.message_id, ended.message_lost), (result.message_id, False))
        winners = self.store.winners(gid, 0)
        self.assertEqual(len(winners), 1)
        self.assertIn(f"<@{winners[0]}>", result.content)
        posted = len(self.world.sender.posts)
        await cog.sweep()
        await self.cog.sweep()
        self.assertEqual(len(self.world.sender.posts), posted)
        self.assertEqual(self.store.pending_draws(), [])

    async def test_ending_early_then_rerolling_from_the_list_with_the_chance_preview(self) -> None:
        gid, post = await self.publish(bonus=True)
        await self.click(MEMBER, f"nexp:gw:join:{gid}")
        await self.click(OTHER, f"nexp:gw:join:{gid}")
        listing = await self.slash(CHIEF, "giveaway list")
        self.assertIn("Clavier mécanique", listing.text)
        detail = await self.click(CHIEF, listing.control("gwa:detail")["custom_id"], [str(gid)])
        self.assertIn("Chances actuelles", detail.text)
        self.assertIn(f"<@{OTHER}> · ×2 · 66.7 %", detail.text)
        public = await self.slash(MEMBER, "giveaway list")
        seen = await self.click(MEMBER, public.control("gwa:detail")["custom_id"], [str(gid)])
        self.assertNotIn("Chances actuelles", seen.text)
        forbidden = await self.slash(MEMBER, "giveaway end", giveaway=gid)
        self.assertNotIn("tiré(s)", forbidden.text)
        running = self.store.giveaway(gid)
        assert running is not None
        self.assertEqual(running.status, "active")
        ended = await self.slash(CHIEF, "giveaway end", giveaway=gid)
        self.assertIn("1 gagnant(s) tiré(s) parmi 2", ended.text)
        closing = self.world.sender.edits[-1]
        self.assertEqual((closing.message_id, closing.components), (post.message_id, []))
        first = self.store.winners(gid, 0)
        rerolled = await self.slash(CHIEF, "giveaway reroll", giveaway=gid)
        self.assertIn("Nouveau tirage effectué", rerolled.text)
        second = self.store.winners(gid, 1)
        self.assertEqual(set(first) | set(second), {MEMBER, OTHER})
        self.assertIn("Nouveau tirage", self.world.sender.posts[-1].content)
        empty = await self.slash(CHIEF, "giveaway reroll", giveaway=gid)
        self.assertIn("Plus aucun participant éligible", empty.text)
        closed = await self.click(MEMBER, f"nexp:gw:join:{gid}")
        self.assertIn("les participations sont closes", closed.text)

    async def test_a_draft_is_discarded_and_a_bad_channel_is_refused(self) -> None:
        wrong = await self.slash(CHIEF, "giveaway creer", prix="Clavier", duree="1h", gagnants=1)
        self.assertIn("Choisissez un salon textuel", wrong.text)
        member = await self.slash(MEMBER, "giveaway creer", prix="Clavier", duree="1h", gagnants=1, salon=GENERAL)
        self.assertNotIn("Brouillon", member.text)
        builder = await self.slash(CHIEF, "giveaway creer", prix="Clavier", duree="1h", gagnants=1, salon=GENERAL)
        self.assertIn("Brouillon de giveaway", builder.text)
        gone = await self.click(CHIEF, builder.control("gwa:discard")["custom_id"])
        self.assertIn("Brouillon supprimé", gone.text)
        self.assertEqual(self.store.listed_count(GUILD), 0)
        self.assertEqual(self.world.sender.posts, [])
