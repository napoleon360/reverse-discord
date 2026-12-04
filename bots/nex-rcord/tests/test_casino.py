from __future__ import annotations

import random
import unittest
from typing import Any, cast

from rcord_bot.builders import EmbedBuilder

from nex_rcord.cogs.casino import DUEL_SECONDS, RACE_DELAY_MAX, RACE_DELAY_MIN, ROULETTE_SECONDS
from nex_rcord.core.casino import (
    HORSES,
    NUMBER_PAYOUT,
    RACE_STEPS,
    Blackjack,
    hand_value,
    parse_roulette_bet,
    plan_race,
    roulette_color,
    roulette_multiplier,
    slot_expectation,
    slot_multiplier,
)
from nex_rcord.core.casino_store import Result, Stale
from nex_rcord.core.errors import InvalidArgument

from .slash import CHANNEL, Panels, Reply
from .support import BOT, GUILD, MEMBER, OTHER, OWNER

BLACKJACK_BUTTONS = ("bj:hit", "bj:stand", "bj:double")


def pending_seed() -> int:
    return next(seed for seed in range(1_000) if not Blackjack.deal(random.Random(seed)).done)


def embed_of(embed: object) -> dict[str, Any]:
    if isinstance(embed, EmbedBuilder):
        return cast("dict[str, Any]", embed.to_dict())
    return cast("dict[str, Any]", embed)


def footers(reply: Reply) -> list[str]:
    return [str(cast("dict[str, Any]", embed.get("footer") or {}).get("text", "")) for embed in reply.embeds]


class Rules(unittest.TestCase):
    def test_blackjack_counts_aces_and_pays_three_to_two(self) -> None:
        self.assertEqual(hand_value(["A♠", "K♥"]), 21)
        self.assertEqual(hand_value(["A♠", "A♦", "9♣"]), 21)
        self.assertEqual(hand_value(["K♠", "Q♥", "5♦"]), 25)
        self.assertEqual(hand_value(["10♠", "A♥"]), 21)
        game = Blackjack.deal(random.Random(pending_seed()))
        self.assertFalse(game.done)
        state = game.to_state()
        self.assertEqual(Blackjack.from_state(state).to_state(), state)
        game.stand()
        self.assertTrue(game.done)
        self.assertGreaterEqual(hand_value(game.dealer), 17)
        self.assertIn(game.payout(100), (0, 100, 200, 250))

    def test_roulette_and_slots_keep_a_house_edge(self) -> None:
        self.assertEqual(roulette_multiplier("rouge", 0), 0)
        self.assertEqual(roulette_multiplier("rouge", 1), 2)
        self.assertEqual(roulette_multiplier("noir", 1), 0)
        self.assertEqual(roulette_multiplier("manque", 18), 2)
        self.assertEqual(roulette_multiplier("passe", 18), 0)
        self.assertEqual(roulette_multiplier("17", 17), NUMBER_PAYOUT)
        self.assertEqual(roulette_color(0), "vert")
        self.assertEqual(parse_roulette_bet(" Rouge "), "rouge")
        self.assertEqual(parse_roulette_bet("07"), "7")
        with self.assertRaises(InvalidArgument):
            parse_roulette_bet("37")
        self.assertLess(slot_expectation(), 1.0)
        self.assertGreater(slot_expectation(), 0.8)
        self.assertEqual(slot_multiplier(("\U0001F352", "\U0001F352", "\U0001F34B")), 2)

    def test_races_have_bounded_frames(self) -> None:
        for seed in range(50):
            race = plan_race(random.Random(seed))
            self.assertEqual(len(race.frames), RACE_STEPS)
            self.assertTrue(0 <= race.winner < len(HORSES))
            final = race.frames[-1]
            self.assertEqual(final.index(max(final)), race.winner)
            self.assertEqual(final.count(max(final)), 1)


class Casino(unittest.IsolatedAsyncioTestCase):
    def setUp(self) -> None:
        self.panels = Panels()
        self.world = self.panels.world
        self.bank = self.panels.host.economy()
        self.casino = self.bank.casino
        self.economy = self.bank.economy
        self.economy.update(GUILD, enabled=True)
        self.delays: list[float] = []

    def tearDown(self) -> None:
        self.panels.close()

    def text(self, key: str, **values: object) -> str:
        return self.world.catalog.text("fr", key, **values)

    def wallet(self, user_id: str) -> int:
        return self.economy.account(GUILD, user_id).wallet

    def games(self) -> int:
        row = self.world.db.one("SELECT COUNT(*) AS total FROM casino_games WHERE guild_id = ?", (GUILD,))
        return 0 if row is None else int(row["total"])

    def control(self, reply: Reply, action: str, argument: str | None = None) -> str:
        for custom_id in reply.custom_ids:
            parts = custom_id.split(":")
            if ":".join(parts[1:3]) == action and (argument is None or parts[-1] == argument):
                return custom_id
        raise AssertionError(f"no {action} in {reply.custom_ids}")

    async def test_the_stake_is_taken_before_the_game_and_a_double_click_counts_once(self) -> None:
        self.panels.host.randomness = random.Random(pending_seed())
        reply = await self.panels.slash(MEMBER, "casino blackjack", mise=100)
        self.assertFalse(reply.ephemeral)
        self.assertEqual(self.wallet(MEMBER), 400)
        self.assertEqual(self.games(), 1)
        self.assertEqual([":".join(custom.split(":")[1:3]) for custom in reply.custom_ids], list(BLACKJACK_BUTTONS))
        stand = self.control(reply, "bj:stand")
        intruder = await self.panels.click(OTHER, stand)
        self.assertIn(self.text("panels.not_yours", owner=f"<@{MEMBER}>"), intruder.text)
        first = await self.panels.click(MEMBER, stand)
        self.assertEqual(first.kind, "update_message")
        self.assertEqual(first.custom_ids, [])
        after = self.wallet(MEMBER)
        self.assertIn(after, (400, 500, 600))
        second = await self.panels.click(MEMBER, stand)
        self.assertTrue(second.ephemeral)
        self.assertIn(self.text("casino.already_played"), second.text)
        stale = await self.panels.click(MEMBER, self.control(reply, "bj:hit"))
        self.assertIn(self.text("casino.already_played"), stale.text)
        self.assertEqual(self.wallet(MEMBER), after)
        self.assertEqual(self.games(), 0)
        self.assertEqual(self.casino.stats(GUILD, MEMBER).played, 1)

    async def test_doubling_takes_a_second_stake(self) -> None:
        seed = next(seed for seed in range(1_000) if (deal := Blackjack.deal(random.Random(seed))) and not deal.done and deal.can_double())
        self.panels.host.randomness = random.Random(seed)
        reply = await self.panels.slash(MEMBER, "casino blackjack", mise=100)
        doubled = await self.panels.click(MEMBER, self.control(reply, "bj:double"))
        self.assertEqual(doubled.custom_ids, [])
        stats = self.casino.stats(GUILD, MEMBER)
        self.assertEqual((stats.played, stats.wagered), (1, 200))
        self.assertEqual(self.wallet(MEMBER), 300 + stats.returned)

    async def test_an_abandoned_blackjack_is_stood_by_the_sweeper(self) -> None:
        self.panels.host.randomness = random.Random(pending_seed())
        await self.panels.slash(MEMBER, "casino blackjack", mise=100)
        self.world.clock.advance(301)
        await self.panels.events.tick()
        self.assertEqual(self.games(), 0)
        self.assertEqual(self.casino.stats(GUILD, MEMBER).played, 1)
        edit = self.world.sender.edits[-1]
        self.assertIn(self.text("casino.bj_expired"), str(embed_of(edit.embeds[0])))

    async def test_stake_limits_and_the_casino_switch(self) -> None:
        low = await self.panels.slash(MEMBER, "casino machine", mise=5)
        self.assertIn(self.text("casino.stake_range", minimum="10 \U0001FA99", maximum="100 000 \U0001FA99"), low.text)
        self.assertEqual(self.wallet(MEMBER), 0)
        broke = await self.panels.slash(OTHER, "casino machine", mise=600)
        self.assertIn(self.text("economy.not_enough", missing="100 \U0001FA99"), broke.text)
        self.assertEqual(self.wallet(OTHER), 0)
        self.economy.update(GUILD, casino_enabled=False)
        self.world.clock.advance(4)
        closed = await self.panels.slash(MEMBER, "casino machine", mise=50)
        self.assertIn(self.text("casino.disabled"), closed.text)
        self.assertIn(self.text("hints.casino.disabled"), closed.text)
        bot = await self.panels.slash(BOT, "casino menu")
        self.assertTrue(bot.ephemeral)

    async def test_every_casino_embed_carries_the_responsible_gaming_footer(self) -> None:
        footer = self.text("casino.footer")
        self.panels.host.randomness = random.Random(pending_seed())
        self.panels.host.sleep = self.fake_sleep
        replies = [
            await self.panels.slash(MEMBER, "casino menu"),
            await self.panels.slash(MEMBER, "casino blackjack", mise=10),
            await self.panels.slash(MEMBER, "casino roulette", mise=10),
            await self.panels.slash(MEMBER, "casino machine", mise=10),
            await self.panels.slash(MEMBER, "casino pile-ou-face", mise=10, cote="face"),
            await self.panels.slash(MEMBER, "casino course", mise=10, cheval=2),
            await self.panels.slash(MEMBER, "casino stats"),
        ]
        for reply in replies:
            self.assertTrue(reply.embeds, reply.text)
            self.assertEqual(footers(reply), [footer] * len(reply.embeds), reply.text)
        roulette = replies[2]
        resolved = await self.panels.click(MEMBER, self.control(roulette, "rl:bet", "rouge"))
        self.assertEqual(footers(resolved), [footer])
        self.assertEqual(self.games(), 1)
        self.world.clock.advance(301)
        await self.panels.events.tick()
        for edit in self.world.sender.edits:
            self.assertEqual([embed_of(embed).get("footer", {}).get("text") for embed in edit.embeds], [footer])

    async def test_the_hub_opens_a_form_and_plays_from_it(self) -> None:
        hub = await self.panels.slash(MEMBER, "casino menu")
        self.assertEqual([custom.split(":")[-1] for custom in hub.custom_ids if ":cmenu:form:" in custom], ["blackjack", "roulette", "machine", "pile-ou-face", "course"])
        form = await self.panels.click(MEMBER, self.control(hub, "cmenu:form", "pile-ou-face"))
        self.assertEqual(form.kind, "modal")
        played = await self.panels.submit(MEMBER, str(form.body["custom_id"]), {"mise": "50", "cote": "pile"})
        self.assertFalse(played.ephemeral)
        self.assertIn(self.wallet(MEMBER), (450, 550))
        wrong = await self.panels.submit(MEMBER, str(form.body["custom_id"]), {"mise": "beaucoup", "cote": "pile"})
        self.assertIn(self.text("casino.stake_invalid"), wrong.text)

    async def test_an_unanswered_roulette_is_refunded(self) -> None:
        reply = await self.panels.slash(MEMBER, "casino roulette", mise=100)
        self.assertEqual(self.wallet(MEMBER), 400)
        number = await self.panels.click(MEMBER, self.control(reply, "rl:numform"))
        self.assertEqual(number.kind, "modal")
        refused = await self.panels.submit(MEMBER, str(number.body["custom_id"]), {"numero": "rouge"})
        self.assertIn(self.text("casino.roulette_bet_invalid", bet="rouge"), refused.text)
        self.world.clock.advance(ROULETTE_SECONDS + 1)
        await self.panels.events.tick()
        self.assertEqual(self.wallet(MEMBER), 500)
        self.assertEqual(self.games(), 0)
        self.assertIn(self.text("casino.roulette_expired", amount="100 \U0001FA99"), str(embed_of(self.world.sender.edits[-1].embeds[0])))
        late = await self.panels.click(MEMBER, self.control(reply, "rl:bet", "noir"))
        self.assertIn(self.text("casino.already_played"), late.text)
        self.assertEqual(self.wallet(MEMBER), 500)

    async def test_a_duel_is_all_or_nothing_and_refunded_when_unanswered(self) -> None:
        self.economy.open_account(GUILD, OTHER, int(self.world.clock()))
        invite = await self.panels.slash(MEMBER, "casino pile-ou-face", mise=200, adversaire=OTHER)
        self.assertFalse(invite.ephemeral)
        self.assertEqual(invite.body.get("content"), f"<@{OTHER}>")
        self.assertEqual(self.wallet(MEMBER), 300)
        stranger = await self.panels.click(OWNER, self.control(invite, "duel:accept"))
        self.assertIn(self.text("casino.duel_not_invited"), stranger.text)
        accepted = await self.panels.click(OTHER, self.control(invite, "duel:accept"))
        self.assertEqual(accepted.custom_ids, [])
        self.assertEqual(self.wallet(MEMBER) + self.wallet(OTHER), 1_000)
        self.assertIn(sorted((self.wallet(MEMBER), self.wallet(OTHER))), ([300, 700],))
        self.world.clock.advance(4)
        twice = await self.panels.click(OTHER, self.control(invite, "duel:accept"))
        self.assertIn(self.text("casino.already_played"), twice.text)
        self.assertEqual(self.wallet(MEMBER) + self.wallet(OTHER), 1_000)
        before = self.wallet(MEMBER)
        self.world.clock.advance(4)
        unanswered = await self.panels.slash(MEMBER, "casino pile-ou-face", mise=100, adversaire=OTHER)
        self.assertEqual(self.wallet(MEMBER), before - 100)
        self.world.clock.advance(DUEL_SECONDS + 1)
        await self.panels.events.tick()
        self.assertEqual(self.wallet(MEMBER), before)
        self.assertEqual(self.games(), 0)
        self.assertIn(self.text("casino.duel_expired", challenger=f"<@{MEMBER}>", opponent=f"<@{OTHER}>"), str(embed_of(self.world.sender.edits[-1].embeds[0])))
        late = await self.panels.click(OTHER, self.control(unanswered, "duel:accept"))
        self.assertIn(self.text("casino.already_played"), late.text)
        self.world.clock.advance(4)
        third = await self.panels.slash(MEMBER, "casino pile-ou-face", mise=100, adversaire=OTHER)
        declined = await self.panels.click(OTHER, self.control(third, "duel:refuse"))
        self.assertIn(self.text("casino.duel_refused", challenger=f"<@{MEMBER}>", opponent=f"<@{OTHER}>"), declined.text)
        self.assertEqual(self.wallet(MEMBER), before)
        self_duel = await self.panels.slash(OTHER, "casino pile-ou-face", mise=100, adversaire=OTHER)
        self.assertIn(self.text("casino.duel_self"), self_duel.text)

    async def fake_sleep(self, seconds: float) -> None:
        self.delays.append(seconds)

    async def test_a_race_edits_a_bounded_number_of_frames(self) -> None:
        busy: list[Reply] = []

        async def sleep(seconds: float) -> None:
            self.delays.append(seconds)
            if len(self.delays) == 1:
                self.assertTrue(self.casino.race_running(GUILD, CHANNEL))
                self.assertEqual(self.wallet(MEMBER), 400)
                busy.append(await self.panels.slash(OTHER, "casino course", mise=10, cheval=1))

        self.panels.host.sleep = sleep
        race = await self.panels.slash(MEMBER, "casino course", mise=100, cheval=3)
        self.assertEqual(len(self.delays), RACE_STEPS)
        self.assertTrue(all(RACE_DELAY_MIN <= delay <= RACE_DELAY_MAX for delay in self.delays))
        self.assertLessEqual(sum(self.delays), 6 * RACE_DELAY_MAX)
        callbacks = [call for call in race.calls if call[0] == "POST"]
        edits = [call for call in race.calls if call[0] == "PATCH"]
        self.assertEqual((len(callbacks), len(edits)), (1, RACE_STEPS))
        self.assertLessEqual(len(race.calls), 20)
        self.assertIn(self.text("casino.race_busy"), busy[0].text)
        self.assertEqual(self.wallet(OTHER), 0)
        self.assertEqual(self.games(), 0)
        self.assertIn(self.wallet(MEMBER), (400, 900))
        self.assertEqual(self.casino.stats(GUILD, MEMBER).played, 1)
        last = cast("dict[str, Any]", edits[-1][2])
        self.assertIn("\U0001F3C1", str(last.get("embeds")))

    async def test_a_race_left_by_a_restart_is_settled_by_the_sweeper(self) -> None:
        now = int(self.world.clock())
        game, _ = self.casino.open(GUILD, MEMBER, "race", 100, {"horse": 2, "winner": 1}, CHANNEL, now, now + 90)
        self.assertEqual(self.wallet(MEMBER), 400)
        self.world.clock.advance(91)
        await self.panels.events.tick()
        self.assertEqual(self.wallet(MEMBER), 900)
        self.assertIsNone(self.casino.game(GUILD, game.game_id))
        with self.assertRaises(Stale):
            self.casino.settle(game, [Result(MEMBER, 100, 500)], now)

    async def test_stats_track_games_and_net_result(self) -> None:
        self.panels.host.randomness = random.Random(1)
        for _ in range(3):
            self.world.clock.advance(4)
            await self.panels.slash(MEMBER, "casino machine", mise=10)
        stats = self.casino.stats(GUILD, MEMBER)
        self.assertEqual((stats.played, stats.wagered), (3, 30))
        self.assertEqual(self.wallet(MEMBER), 500 - 30 + stats.returned)
        reply = await self.panels.slash(OTHER, "casino stats", membre=MEMBER)
        self.assertIn(self.text("casino.stats_of", member=f"<@{MEMBER}>"), reply.text)


if __name__ == "__main__":
    unittest.main()
