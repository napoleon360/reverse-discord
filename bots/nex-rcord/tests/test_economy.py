from __future__ import annotations

import random
import unittest
from collections import Counter
from dataclasses import replace

from rcord_bot.constants import RCORD_EPOCH_MS

from nex_rcord.core.economy import (
    AMOUNT_MAX,
    DAY,
    JOB_BY_KEY,
    JOB_LEVEL_MAX,
    WORK_EVENTS,
    WORKS_PER_LEVEL,
    job_level,
    parse_amount,
    salary_range,
    work_outcome,
    works_to_next,
)
from nex_rcord.core.economy_store import EconomyStore, Waiting
from nex_rcord.core.casino_store import CasinoStore
from nex_rcord.core.errors import InvalidArgument
from nex_rcord.core.guilds import MemberInfo
from nex_rcord.core.market_store import MarketStore
from nex_rcord.core.shop_store import Draft, ShopStore
from nex_rcord.core.store import GUILD_TABLES

from .slash import Panels, Reply
from .support import BOT, CHIEF_ROLE, GUILD, MEMBER, OTHER, OWNER, World


class Scripted(random.Random):
    def __init__(self, picks: list[int], seed: int = 7) -> None:
        super().__init__(seed)
        self.picks = list(picks)

    def randrange(self, start: int, stop: int | None = None, step: int = 1) -> int:
        if stop is None and self.picks:
            return self.picks.pop(0)
        return super().randrange(start, stop, step)


def key_of(action: object) -> str:
    try:
        if callable(action):
            action()
    except InvalidArgument as error:
        return error.key
    return ""


class Accounts(unittest.TestCase):
    def setUp(self) -> None:
        self.world = World()
        self.economy = EconomyStore(self.world.store)
        self.economy.update(GUILD, enabled=True)
        self.now = int(self.world.clock())

    def tearDown(self) -> None:
        self.world.close()

    def test_a_new_account_starts_with_the_configured_balance_and_journals_it(self) -> None:
        account = self.economy.open_account(GUILD, MEMBER, self.now)
        self.assertEqual((account.wallet, account.bank), (500, 0))
        entries, total = self.economy.history(GUILD, MEMBER, 0, 10)
        self.assertEqual(total, 1)
        self.assertEqual((entries[0].kind, entries[0].amount, entries[0].wallet), ("start", 500, 500))

    def test_balances_never_go_negative(self) -> None:
        self.economy.open_account(GUILD, MEMBER, self.now)
        self.assertEqual(key_of(lambda: self.economy.move(GUILD, MEMBER, "casino_bet", -501, self.now)), "economy.not_enough")
        self.assertEqual(key_of(lambda: self.economy.deposit(GUILD, MEMBER, 501, self.now)), "economy.not_enough")
        self.assertEqual(key_of(lambda: self.economy.withdraw(GUILD, MEMBER, 1, self.now)), "economy.bank_not_enough")
        self.assertEqual(key_of(lambda: self.economy.pay(GUILD, MEMBER, OTHER, 501, self.now)), "economy.not_enough")
        account = self.economy.account(GUILD, MEMBER)
        self.assertEqual((account.wallet, account.bank), (500, 0))
        self.assertEqual(self.economy.account(GUILD, OTHER).wallet, 0)
        with self.assertRaises(Exception):
            self.world.db.execute("UPDATE eco_accounts SET wallet = -1 WHERE guild_id = ? AND user_id = ?", (GUILD, MEMBER))

    def test_balances_are_capped_at_one_trillion(self) -> None:
        rich = self.economy.open_account(GUILD, MEMBER, self.now)
        self.economy.write(replace(rich, wallet=AMOUNT_MAX - 100, bank=AMOUNT_MAX - 10), self.now)
        daily = self.economy.daily(GUILD, MEMBER, self.now)
        self.assertEqual(daily.account.wallet, AMOUNT_MAX)
        self.assertEqual(key_of(lambda: self.economy.deposit(GUILD, MEMBER, 11, self.now)), "economy.bank_full")
        self.economy.open_account(GUILD, OTHER, self.now)
        self.assertEqual(key_of(lambda: self.economy.pay(GUILD, OTHER, MEMBER, 100, self.now)), "economy.wallet_full")
        self.assertEqual(self.economy.account(GUILD, OTHER).wallet, 500)
        self.assertEqual(key_of(lambda: parse_amount("1000000000001", 0)), "economy.amount_too_big")
        with self.assertRaises(Exception):
            self.world.db.execute("UPDATE eco_accounts SET bank = ? WHERE guild_id = ? AND user_id = ?", (AMOUNT_MAX + 1, GUILD, MEMBER))

    def test_every_money_move_is_journaled(self) -> None:
        self.economy.open_account(GUILD, MEMBER, self.now)
        self.economy.daily(GUILD, MEMBER, self.now)
        self.economy.deposit(GUILD, MEMBER, 300, self.now)
        self.economy.withdraw(GUILD, MEMBER, 100, self.now)
        self.economy.pay(GUILD, MEMBER, OTHER, 50, self.now)
        account = self.economy.account(GUILD, MEMBER)
        entries, total = self.economy.history(GUILD, MEMBER, 0, 50)
        self.assertEqual([entry.kind for entry in reversed(entries)], ["start", "daily", "deposit", "withdraw", "pay_sent"])
        self.assertEqual(total, 5)
        self.assertEqual(sum(entry.amount for entry in entries), account.wallet)
        self.assertEqual((entries[0].wallet, entries[0].bank), (account.wallet, account.bank))
        self.assertEqual(entries[0].other_id, OTHER)

    def test_payments_destroy_the_tax_and_respect_a_rolling_day(self) -> None:
        self.economy.update(GUILD, pay_tax_pct=10, pay_limit=1_000, start_balance=5_000)
        self.economy.open_account(GUILD, MEMBER, self.now)
        payment = self.economy.pay(GUILD, MEMBER, OTHER, 600, self.now)
        self.assertEqual((payment.sent, payment.received, payment.tax), (600, 540, 60))
        self.assertEqual(self.economy.account(GUILD, MEMBER).wallet + self.economy.account(GUILD, OTHER).wallet, 10_000 - 60)
        with self.assertRaises(InvalidArgument) as refused:
            self.economy.pay(GUILD, MEMBER, OTHER, 500, self.now + 3_600)
        self.assertEqual((refused.exception.key, refused.exception.values["left"]), ("economy.pay_limit", 400))
        self.economy.pay(GUILD, MEMBER, OTHER, 400, self.now + 3_600)
        self.assertEqual(key_of(lambda: self.economy.pay(GUILD, MEMBER, OTHER, 1, self.now + DAY - 1)), "economy.pay_limit")
        later = self.economy.pay(GUILD, MEMBER, OTHER, 600, self.now + DAY + 1)
        self.assertEqual(later.received, 540)
        self.assertEqual(key_of(lambda: self.economy.pay(GUILD, MEMBER, MEMBER, 10, self.now)), "economy.pay_self")
        self.assertEqual(key_of(lambda: self.economy.pay(GUILD, MEMBER, OTHER, 0, self.now)), "economy.amount_positive")

    def test_daily_waits_a_day_and_builds_a_streak(self) -> None:
        first = self.economy.daily(GUILD, MEMBER, self.now)
        self.assertEqual((first.amount, first.bonus, first.streak), (250, 0, 1))
        with self.assertRaises(Waiting) as waiting:
            self.economy.daily(GUILD, MEMBER, self.now + DAY - 60)
        self.assertEqual(waiting.exception.key, "economy.daily_wait")
        second = self.economy.daily(GUILD, MEMBER, self.now + DAY)
        self.assertEqual((second.streak, second.bonus), (2, 25))
        broken = self.economy.daily(GUILD, MEMBER, self.now + 4 * DAY)
        self.assertEqual((broken.streak, broken.bonus), (1, 0))
        self.economy.update(GUILD, streak_pct=0)
        flat = self.economy.daily(GUILD, MEMBER, self.now + 5 * DAY)
        self.assertEqual((flat.streak, flat.bonus), (2, 0))

    def test_jobs_level_up_every_ten_works_and_reset_on_change(self) -> None:
        self.assertEqual(key_of(lambda: self.economy.work(GUILD, MEMBER, self.now, random.Random(1))), "economy.job_none")
        self.economy.choose_job(GUILD, MEMBER, "serveur", self.now)
        promotions: list[int] = []
        moment = self.now
        rng = random.Random(3)
        for index in range(1, 10 * WORKS_PER_LEVEL + 5):
            moment += 3_600
            work = self.economy.work(GUILD, MEMBER, moment, rng)
            if work.promoted:
                promotions.append(index)
            self.assertGreaterEqual(work.paid, 0)
        self.assertEqual(promotions, [WORKS_PER_LEVEL * level for level in range(1, JOB_LEVEL_MAX)])
        account = self.economy.account(GUILD, MEMBER)
        self.assertEqual(account.job_level, JOB_LEVEL_MAX)
        self.assertIsNone(works_to_next(account.job_count))
        self.assertEqual(key_of(lambda: self.economy.work(GUILD, MEMBER, moment + 60, rng)), "economy.work_wait")
        self.assertEqual(key_of(lambda: self.economy.choose_job(GUILD, MEMBER, "serveur", moment)), "economy.job_same")
        changed, lost = self.economy.choose_job(GUILD, MEMBER, "livreur", moment)
        self.assertTrue(lost)
        self.assertEqual((changed.job, changed.job_level, changed.job_count), ("livreur", 1, 0))
        self.assertEqual(key_of(lambda: self.economy.choose_job(GUILD, MEMBER, "pirate", moment)), "economy.job_unknown")

    def test_salary_grows_five_percent_per_level(self) -> None:
        job = JOB_BY_KEY["boulanger"]
        self.assertEqual(salary_range(job, 1, 100), (100, 160))
        self.assertEqual(salary_range(job, 2, 100), (105, 168))
        self.assertEqual(salary_range(job, JOB_LEVEL_MAX, 100), (145, 232))
        self.assertEqual(salary_range(job, JOB_LEVEL_MAX + 5, 100), (145, 232))
        self.assertEqual(salary_range(job, 1, 200), (200, 320))
        self.assertEqual([job_level(count) for count in (0, 9, 10, 19, 20, 500)], [1, 1, 2, 2, 3, JOB_LEVEL_MAX])

    def test_mini_events_follow_their_weights_and_rules(self) -> None:
        job = JOB_BY_KEY["developpeur"]
        rng = random.Random(11)
        seen: Counter[str] = Counter()
        draws = 20_000
        for _ in range(draws):
            outcome = work_outcome(job, 3, 100, rng)
            seen[outcome.event] += 1
            base = outcome.base
            if outcome.event == "normal":
                self.assertEqual(outcome.extra, 0)
            elif outcome.event == "tip":
                self.assertTrue(base * 10 // 100 <= outcome.extra <= base * 30 // 100)
            elif outcome.event == "bonus":
                self.assertEqual(outcome.extra, base // 2)
            elif outcome.event == "double":
                self.assertEqual(outcome.total, base * 2)
            elif outcome.event == "bad_day":
                self.assertEqual(outcome.extra, -(base // 2))
            else:
                self.assertTrue(-(base * 40 // 100) <= outcome.extra <= -(base * 20 // 100))
            self.assertGreaterEqual(outcome.total, 0)
        for event, weight in WORK_EVENTS:
            self.assertAlmostEqual(seen[event] / draws, weight / 100, delta=0.02)

    def test_crime_can_fine_and_jail_and_jail_blocks_work(self) -> None:
        self.economy.choose_job(GUILD, MEMBER, "serveur", self.now)
        caught = self.economy.crime(GUILD, MEMBER, self.now, Scripted([0]))
        self.assertFalse(caught.success)
        self.assertEqual(caught.amount, 500 * 15 // 100)
        self.assertEqual(caught.account.wallet, 500 - 75)
        self.assertEqual(caught.account.jailed_until, self.now + 600)
        self.assertEqual(key_of(lambda: self.economy.work(GUILD, MEMBER, self.now + 60, random.Random(2))), "economy.jailed")
        self.assertEqual(key_of(lambda: self.economy.crime(GUILD, MEMBER, self.now + 700, Scripted([99]))), "economy.crime_wait")
        won = self.economy.crime(GUILD, MEMBER, self.now + 7_200, Scripted([99]))
        self.assertTrue(won.success)
        self.assertTrue(300 <= won.amount <= 900)

    def test_robbery_needs_a_target_with_cash(self) -> None:
        self.economy.update(GUILD, start_balance=50)
        self.economy.open_account(GUILD, OTHER, self.now)
        self.assertEqual(key_of(lambda: self.economy.rob(GUILD, MEMBER, OTHER, self.now, Scripted([0]))), "economy.rob_poor")
        self.assertEqual(key_of(lambda: self.economy.rob(GUILD, MEMBER, MEMBER, self.now, Scripted([0]))), "economy.rob_self")
        self.economy.update(GUILD, start_balance=1_000)
        self.economy.open_account(GUILD, OWNER, self.now)
        robbery = self.economy.rob(GUILD, MEMBER, OWNER, self.now, Scripted([0]))
        self.assertTrue(robbery.success)
        self.assertTrue(1 <= robbery.amount <= 300)
        self.assertEqual(self.economy.account(GUILD, OWNER).wallet, 1_000 - robbery.amount)
        self.assertEqual(self.economy.account(GUILD, MEMBER).wallet, 1_000 + robbery.amount)

    def test_erasing_a_server_removes_every_economy_row(self) -> None:
        shop = ShopStore(self.economy)
        market = MarketStore(self.economy)
        casino = CasinoStore(self.economy)
        self.economy.daily(GUILD, MEMBER, self.now)
        item = shop.add(GUILD, Draft(name="Badge", category="", kind="item", price=10), self.now)
        shop.buy(GUILD, MEMBER, item.number, self.now)
        vip = shop.add(GUILD, Draft(name="VIP", category="", kind="temp_role", price=10, role_id="3050", duration_secs=3_600), self.now)
        shop.buy(GUILD, MEMBER, vip.number, self.now)
        market.ensure(GUILD, self.now, random.Random(3))
        market.buy(GUILD, MEMBER, "NEX", self.now, budget=50)
        casino.instant(GUILD, MEMBER, 10, "machine", lambda: (0, None), self.now)
        casino.open(GUILD, MEMBER, "roulette", 10, {}, "5000", self.now, self.now + 120)
        tables = ("eco_settings", "eco_accounts", "eco_transactions", "shop_items", "shop_inventory", "temp_roles", "market_assets", "market_history", "market_holdings", "casino_stats", "casino_games")
        for table in tables:
            self.assertIn(table, GUILD_TABLES)
            row = self.world.db.one(f"SELECT COUNT(*) AS total FROM {table} WHERE guild_id = ?", (GUILD,))
            assert row is not None
            self.assertGreater(int(row["total"]), 0, table)
        self.world.store.erase_guild(GUILD)
        self.assertEqual(self.world.store.guild_row_count(GUILD), 0)

    def test_amounts_accept_words_and_suffixes(self) -> None:
        self.assertEqual(parse_amount("2k", 0), 2_000)
        self.assertEqual(parse_amount("1,5k", 0), 1_500)
        self.assertEqual(parse_amount("1.25m", 0), 1_250_000)
        self.assertEqual(parse_amount("1 500", 0), 1_500)
        self.assertEqual(parse_amount("tout", 777), 777)
        self.assertEqual(parse_amount("moitié", 777), 388)
        self.assertEqual(parse_amount("half", 10), 5)
        for wrong in ("abc", "1.5", "-3", "", "2kk"):
            self.assertEqual(key_of(lambda wrong=wrong: parse_amount(wrong, 10)), "economy.amount_invalid", wrong)
        self.assertEqual(key_of(lambda: parse_amount("0", 10)), "economy.amount_positive")


class EconomyCommands(unittest.IsolatedAsyncioTestCase):
    def setUp(self) -> None:
        self.panels = Panels()
        self.world = self.panels.world
        self.bank = self.panels.host.economy()
        self.economy = self.bank.economy

    def tearDown(self) -> None:
        self.panels.close()

    def text(self, key: str, **values: object) -> str:
        return self.world.catalog.text("fr", key, **values)

    def young_member(self) -> str:
        identifier = str(((int(self.world.clock() * 1000) - RCORD_EPOCH_MS) << 22) | 1)
        self.world.guilds.members[identifier] = MemberInfo(identifier, "Nouveau", (), None, False)
        return identifier

    async def test_everything_refuses_while_the_economy_is_off(self) -> None:
        reply = await self.panels.slash(MEMBER, "eco daily")
        self.assertTrue(reply.ephemeral)
        self.assertIn(self.text("economy.disabled"), reply.text)
        self.assertIn(self.text("hints.economy.disabled"), reply.text)
        self.assertEqual(self.economy.accounts(GUILD), [])

    async def test_daily_then_work_after_choosing_a_job(self) -> None:
        self.economy.update(GUILD, enabled=True)
        daily = await self.panels.slash(MEMBER, "eco daily")
        self.assertFalse(daily.ephemeral)
        self.assertIn(self.text("economy.daily_got", amount="250 \U0001FA99"), daily.text)
        self.assertEqual(self.economy.account(GUILD, MEMBER).wallet, 750)
        again = await self.panels.slash(MEMBER, "eco daily")
        self.assertTrue(again.ephemeral)
        self.assertEqual(self.economy.account(GUILD, MEMBER).wallet, 750)
        jobless = await self.panels.slash(MEMBER, "eco work")
        self.assertIn(self.text("economy.job_none"), jobless.text)
        self.assertIn(self.text("hints.economy.job_none"), jobless.text)
        home = await self.panels.slash(MEMBER, "eco metier")
        preview = await self.panels.click(MEMBER, home.control("ecoj:pick")["custom_id"], ["boulanger"])
        self.assertIn(self.text("economy.job_blurb.boulanger"), preview.text)
        self.assertIsNone(self.economy.account(GUILD, MEMBER).job)
        taken = await self.panels.click(MEMBER, preview.control("ecoj:take")["custom_id"])
        self.assertIn(self.text("economy.job_taken", job="🥖 " + self.text("economy.jobs.boulanger")), taken.text)
        self.world.clock.advance(10)
        work = await self.panels.slash(MEMBER, "eco work")
        self.assertFalse(work.ephemeral)
        self.assertIn(self.text("economy.jobs.boulanger"), work.text)
        account = self.economy.account(GUILD, MEMBER)
        self.assertGreater(account.wallet, 750)
        self.assertEqual(account.job_count, 1)

    async def test_payments_refuse_bots_young_accounts_and_exempt_admins(self) -> None:
        self.economy.update(GUILD, enabled=True, pay_min_age_days=7)
        to_bot = await self.panels.slash(MEMBER, "eco pay", membre=BOT, montant="10")
        self.assertIn(self.text("economy.no_bots"), to_bot.text)
        to_self = await self.panels.slash(OTHER, "eco pay", membre=OTHER, montant="10")
        self.assertIn(self.text("economy.pay_self"), to_self.text)
        young = self.young_member()
        refused = await self.panels.slash(young, "eco pay", membre=MEMBER, montant="10")
        self.assertIn(self.text("economy.pay_too_young", days=7), refused.text)
        self.assertEqual(self.economy.account(GUILD, MEMBER).wallet, 0)
        self.world.guilds.members[young] = MemberInfo(young, "Nouveau", (CHIEF_ROLE,), None, False)
        self.world.clock.advance(6)
        paid = await self.panels.slash(young, "eco pay", membre=MEMBER, montant="moitié")
        self.assertFalse(paid.ephemeral)
        self.assertEqual(self.economy.account(GUILD, MEMBER).wallet, 500 + 250)
        self.assertEqual(self.economy.account(GUILD, young).wallet, 250)

    async def test_profile_buttons_deposit_and_withdraw(self) -> None:
        self.economy.update(GUILD, enabled=True)
        profile = await self.panels.slash(MEMBER, "eco profil")
        self.assertIn(self.text("economy.profile_title", member="Camille"), profile.text)
        deposited = await self.panels.click(MEMBER, control(profile, "ecop", "all", "dep"))
        self.assertIn(self.text("economy.deposited", amount="500 🪙"), deposited.text)
        account = self.economy.account(GUILD, MEMBER)
        self.assertEqual((account.wallet, account.bank), (0, 500))
        form = await self.panels.click(MEMBER, control(deposited, "ecop", "form", "wd"))
        self.assertEqual(form.kind, "modal")
        save = str(form.body["custom_id"])
        withdrawn = await self.panels.submit(MEMBER, save, {"montant": "120"})
        self.assertIn(self.text("economy.withdrawn", amount="120 🪙"), withdrawn.text)
        account = self.economy.account(GUILD, MEMBER)
        self.assertEqual((account.wallet, account.bank), (120, 380))
        wrong = await self.panels.submit(MEMBER, save, {"montant": "beaucoup"})
        self.assertTrue(wrong.ephemeral)
        self.assertIn(self.text("economy.amount_invalid", value="beaucoup"), wrong.text)
        too_much = await self.panels.submit(MEMBER, save, {"montant": "1000"})
        self.assertIn(self.text("economy.bank_not_enough", missing="620 🪙"), too_much.text)

    async def test_history_pages_and_leaderboard(self) -> None:
        self.economy.update(GUILD, enabled=True)
        for step in range(12):
            self.economy.move(GUILD, MEMBER, "item_money", step + 1, int(self.world.clock()) + step)
        self.economy.open_account(GUILD, OTHER, int(self.world.clock()))
        first = await self.panels.slash(MEMBER, "eco historique")
        self.assertIn(self.text("economy.kinds.item_money"), first.text)
        self.assertIn(self.text("economy.history_footer", count=13), first.text)
        second = await self.panels.slash(OTHER, "eco historique", page=2)
        self.assertIn(self.text("economy.kinds.start"), second.text)
        board = await self.panels.slash(OTHER, "eco classement")
        self.assertLess(board.text.index(f"<@{MEMBER}>"), board.text.index(f"<@{OTHER}>"))
        self.assertIn(self.text("economy.board_you", rank=2, count=2), board.text)

    async def test_admin_panel_edits_in_place_and_is_reachable_from_config(self) -> None:
        refused = await self.panels.slash(MEMBER, "eco admin")
        self.assertTrue(refused.ephemeral)
        self.assertNotIn("ecoa", " ".join(refused.custom_ids))
        home = await self.panels.slash(OWNER, "config voir")
        section = await self.panels.click(OWNER, home.control("cfg:open")["custom_id"], ["economie"])
        self.assertIn(self.text("economy.admin_title"), section.text)
        self.assertEqual(section.option_values("ecoa:nav"), ["resume", "general", "revenus", "virements", "casino", "boutique", "bourse"])
        general = await self.panels.click(OWNER, section.control("ecoa:nav")["custom_id"], ["general"])
        toggled = await self.panels.click(OWNER, control(general, "ecoa", "toggle", "enabled"))
        self.assertEqual(toggled.kind, "update_message")
        self.assertIn(self.text("economy.toggled.enabled_on"), toggled.text)
        self.assertTrue(self.economy.settings(GUILD).enabled)
        income = await self.panels.click(OWNER, toggled.control("ecoa:nav")["custom_id"], ["revenus"])
        daily_form = await self.panels.click(OWNER, control(income, "ecoa", "form", "daily"))
        self.assertEqual(daily_form.kind, "modal")
        fields = {str(entry["custom_id"]): str(entry.get("value", "")) for entry in daily_form.components}
        self.assertEqual(fields, {"daily_amount": "250", "streak_pct": "10", "work_pct": "100", "work_cooldown": "1h"})
        fields["daily_amount"] = "400"
        fields["work_cooldown"] = "30m"
        saved = await self.panels.submit(OWNER, str(daily_form.body["custom_id"]), fields)
        self.assertIn(self.text("economy.settings_saved"), saved.text)
        settings = self.economy.settings(GUILD)
        self.assertEqual((settings.daily_amount, settings.work_cooldown), (400, 1_800))
        crime_form = await self.panels.click(OWNER, control(saved, "ecoa", "form", "crime"))
        crime = {"crime_min": "900", "crime_max": "100", "crime_fail_pct": "50", "crime_cooldown": "2h", "fine_pct": "15"}
        disorder = await self.panels.submit(OWNER, str(crime_form.body["custom_id"]), crime)
        self.assertIn(self.text("economy.range_order", low=self.text("economy.fields.crime_min"), high=self.text("economy.fields.crime_max")), disorder.text)
        self.assertEqual(self.economy.settings(GUILD).crime_min, 300)
        crime["crime_max"] = "5000"
        crime["fine_pct"] = "101"
        out_of_range = await self.panels.submit(OWNER, str(crime_form.body["custom_id"]), crime)
        self.assertTrue(out_of_range.ephemeral)
        self.assertEqual(self.economy.settings(GUILD).crime_max, 900)
        summary = await self.panels.slash(OWNER, "config voir")
        fields_text = summary.text
        self.assertIn(self.text("economy.summary", currency="🪙", items=0, casino=self.text("config.enabled")), fields_text)


def control(reply: Reply, group: str, action: str, argument: str) -> str:
    for custom_id in reply.custom_ids:
        parts = custom_id.split(":")
        if parts[1:3] == [group, action] and parts[4:5] == [argument]:
            return custom_id
    raise AssertionError(f"no control {group}:{action}:{argument} in {reply.custom_ids}")


if __name__ == "__main__":
    unittest.main()
