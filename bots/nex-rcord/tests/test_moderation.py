from __future__ import annotations

import tempfile
import unittest
from pathlib import Path
from typing import cast

from rcord_bot import Permissions, RcordApiError
from rcord_bot.models import Message

from nex_rcord.core.errors import HierarchyError, InvalidArgument, NotFound
from nex_rcord.core.guilds import MemberInfo
from nex_rcord.core.parsers import parse_thresholds
from nex_rcord.cogs.moderation import BULK_MAX, CLEAR_MAX, CLEAR_PAGE, CLEAR_SCANNED_MAX, clear_matches, collect_for_clear, deletion_batches
from nex_rcord.core.backup import list_backups
from nex_rcord.core.sanctions import SOFTBAN_DEFAULT_PURGE, validate_template
from nex_rcord.core.scheduler import Scheduler

from .support import BOT, CHIEF, GUILD, HELPER_ROLE, LOGS, MEMBER, MODERATOR, OTHER, OWNER, Clock, World, quiet_logger

DAY = 86_400


class ModerationCase(unittest.IsolatedAsyncioTestCase):
    def setUp(self) -> None:
        self.world = World()
        self.world.store.update_settings(GUILD, log_channel_id=LOGS)

    def tearDown(self) -> None:
        self.world.close()

    @property
    def calls(self) -> list[tuple[str, ...]]:
        return self.world.guilds.calls


class Warnings(ModerationCase):
    async def test_warn_records_an_active_case_and_logs_it(self) -> None:
        outcome = await self.world.sanctions.warn(GUILD, MODERATOR, MEMBER, "  spam   répété ")
        self.assertEqual(outcome.case.number, 1)
        self.assertEqual(outcome.case.reason, "spam   répété")
        self.assertTrue(outcome.case.active)
        self.assertEqual(outcome.warns, 1)
        self.assertEqual(self.world.sender.sent, [(LOGS, "", 1)])
        self.assertEqual(self.world.sender.dms, [(MEMBER, "Sanction sur Café des modos : Avertissement\nRaison : spam   répété")])
        self.assertEqual((outcome.dm, outcome.case.dm_status), ("sent", "sent"))

    async def test_a_warned_member_with_closed_dms_is_still_warned(self) -> None:
        self.world.sender.closed_dms.add(MEMBER)
        outcome = await self.world.sanctions.warn(GUILD, MODERATOR, MEMBER, None)
        self.assertEqual((outcome.dm, outcome.warns, outcome.case.dm_status), ("failed", 1, "failed"))
        self.world.store.update_settings(GUILD, sanction_dm=0)
        silent = await self.world.sanctions.warn(GUILD, MODERATOR, MEMBER, None)
        self.assertEqual((silent.dm, silent.warns), ("disabled", 2))
        self.assertEqual(self.world.sender.dms, [])

    async def test_thresholds_escalate_with_the_bot_as_author(self) -> None:
        self.world.store.set_thresholds(GUILD, parse_thresholds("3:kick, 2:timeout:1h"))
        first = await self.world.sanctions.warn(GUILD, MODERATOR, MEMBER, "un")
        self.assertIsNone(first.threshold)
        second = await self.world.sanctions.warn(GUILD, MODERATOR, MEMBER, "deux")
        triggered = second.threshold
        self.assertIsNotNone(triggered)
        assert triggered is not None
        self.assertEqual(triggered.case.kind, "timeout")
        self.assertEqual(triggered.case.moderator_id, BOT)
        self.assertTrue(triggered.case.automatic)
        self.assertEqual(triggered.case.related_case, second.case.number)
        self.assertEqual(triggered.case.duration_secs, 3600)
        third = await self.world.sanctions.warn(GUILD, MODERATOR, MEMBER, "trois")
        assert third.threshold is not None
        self.assertEqual(third.threshold.case.kind, "kick")
        self.assertEqual([call[0] for call in self.calls], ["timeout", "kick"])
        self.assertIn("3", third.threshold.case.reason or "")

    async def test_a_threshold_needs_the_moderator_permission(self) -> None:
        self.world.store.set_thresholds(GUILD, parse_thresholds("1:ban"))
        outcome = await self.world.sanctions.warn(GUILD, MODERATOR, MEMBER, None)
        self.assertIsNone(outcome.threshold)
        self.assertEqual(outcome.threshold_skipped, "thresholds.moderator_lacks")
        self.assertEqual(self.calls, [])
        owner = await self.world.sanctions.warn(GUILD, OWNER, OTHER, None)
        assert owner.threshold is not None
        self.assertEqual(owner.threshold.case.kind, "ban")

    async def test_a_threshold_needs_the_bot_permission(self) -> None:
        bot_role = next(entry for entry in self.world.guilds.role_list if entry["name"] == "Nex")
        bot_role["permissions"] = Permissions.MODERATE_MEMBERS
        self.world.store.set_thresholds(GUILD, parse_thresholds("1:kick"))
        outcome = await self.world.sanctions.warn(GUILD, OWNER, MEMBER, None)
        self.assertEqual(outcome.threshold_skipped, "thresholds.bot_lacks")

    async def test_a_failing_threshold_does_not_lose_the_warn(self) -> None:
        self.world.guilds.failing.add("kick")
        self.world.store.set_thresholds(GUILD, parse_thresholds("1:kick"))
        outcome = await self.world.sanctions.warn(GUILD, MODERATOR, MEMBER, None)
        self.assertEqual(outcome.threshold_skipped, "thresholds.failed")
        self.assertEqual(self.world.store.last_case_number(GUILD), 1)

    async def test_warns_expire_after_the_configured_days(self) -> None:
        self.world.store.update_settings(GUILD, warn_expiry_days=1)
        await self.world.sanctions.warn(GUILD, MODERATOR, MEMBER, None)
        self.world.clock.advance(2 * DAY)
        again = await self.world.sanctions.warn(GUILD, MODERATOR, MEMBER, None)
        self.assertEqual(again.warns, 1)
        self.world.store.update_settings(GUILD, warn_expiry_days=0)
        self.assertEqual(len(self.world.store.active_warns(GUILD, MEMBER, 0)), 2)

    async def test_unwarn_and_clearwarns_keep_the_history(self) -> None:
        first = await self.world.sanctions.warn(GUILD, MODERATOR, MEMBER, None)
        await self.world.sanctions.warn(GUILD, MODERATOR, MEMBER, None)
        removed = await self.world.sanctions.unwarn(GUILD, MODERATOR, first.case.number, "erreur")
        self.assertEqual(removed.case.kind, "unwarn")
        self.assertEqual(removed.case.related_case, first.case.number)
        with self.assertRaises(InvalidArgument) as caught:
            await self.world.sanctions.unwarn(GUILD, MODERATOR, first.case.number, None)
        self.assertEqual(caught.exception.key, "unwarn.inactive")
        with self.assertRaises(InvalidArgument) as caught:
            await self.world.sanctions.unwarn(GUILD, MODERATOR, removed.case.number, None)
        self.assertEqual(caught.exception.key, "unwarn.not_a_warn")
        with self.assertRaises(NotFound):
            await self.world.sanctions.unwarn(GUILD, MODERATOR, 99, None)
        cleared, outcome = await self.world.sanctions.clearwarns(GUILD, MODERATOR, MEMBER, None)
        self.assertEqual(cleared, 1)
        self.assertEqual(outcome.case.kind, "clearwarns")
        self.assertEqual(self.world.store.count_cases_for(GUILD, MEMBER), 4)
        with self.assertRaises(InvalidArgument):
            await self.world.sanctions.clearwarns(GUILD, MODERATOR, MEMBER, None)


class CaseNumbers(ModerationCase):
    async def test_a_deleted_number_is_never_reused(self) -> None:
        for _ in range(3):
            await self.world.sanctions.warn(GUILD, MODERATOR, MEMBER, None)
        self.assertTrue(self.world.store.delete_case(GUILD, 3))
        self.assertIsNone(self.world.store.case(GUILD, 3))
        self.world.reopen()
        nxt = await self.world.sanctions.note(GUILD, MODERATOR, MEMBER, "toujours poli")
        self.assertEqual(nxt.case.number, 4)
        other = self.world.store.create_case("9999", "note", MEMBER, MODERATOR, "autre serveur")
        self.assertEqual(other.number, 1)

    async def test_history_is_paged_newest_first_and_notes_can_be_hidden(self) -> None:
        await self.world.sanctions.warn(GUILD, MODERATOR, MEMBER, "a")
        await self.world.sanctions.note(GUILD, MODERATOR, MEMBER, "b")
        for _ in range(5):
            await self.world.sanctions.warn(GUILD, MODERATOR, MEMBER, None)
        page = self.world.store.cases_for(GUILD, MEMBER, offset=0, limit=5)
        self.assertEqual([case.number for case in page], [7, 6, 5, 4, 3])
        self.assertEqual([case.number for case in self.world.store.cases_for(GUILD, MEMBER, offset=5, limit=5)], [2, 1])
        self.assertEqual(self.world.store.count_cases_for(GUILD, MEMBER, include_notes=False), 6)

    async def test_reason_edit_is_stored(self) -> None:
        outcome = await self.world.sanctions.warn(GUILD, MODERATOR, MEMBER, "ancienne")
        self.world.clock.advance(10)
        updated = self.world.store.update_case_reason(GUILD, outcome.case.number, "nouvelle")
        assert updated is not None
        self.assertEqual(updated.reason, "nouvelle")
        self.assertGreater(updated.updated_at, updated.created_at)


class Hierarchy(ModerationCase):
    async def test_refusals(self) -> None:
        cases = {
            CHIEF: "hierarchy.target_above_actor",
            OWNER: "hierarchy.target_owner",
            BOT: "hierarchy.target_bot",
            MODERATOR: "hierarchy.target_self",
        }
        for target, key in cases.items():
            with self.assertRaises(HierarchyError, msg=target) as caught:
                await self.world.sanctions.warn(GUILD, MODERATOR, target, None)
            self.assertEqual(caught.exception.key, key)
        with self.assertRaises(HierarchyError) as caught:
            await self.world.sanctions.kick(GUILD, OWNER, CHIEF, None)
        self.assertEqual(caught.exception.key, "hierarchy.target_above_bot")
        self.assertEqual(self.world.store.last_case_number(GUILD), 0)
        self.assertEqual(self.calls, [])

    async def test_non_members_cannot_be_warned_but_can_be_banned(self) -> None:
        with self.assertRaises(NotFound):
            await self.world.sanctions.warn(GUILD, MODERATOR, "4242", None)
        outcome = await self.world.sanctions.ban(GUILD, OWNER, "4242", "raid")
        self.assertIsNone(outcome.dm)
        with self.assertRaises(HierarchyError):
            await self.world.sanctions.ban(GUILD, MODERATOR, OWNER, None)

    async def test_timeouts_skip_administrators(self) -> None:
        helper = next(entry for entry in self.world.guilds.role_list if entry["id"] == HELPER_ROLE)
        helper["permissions"] = Permissions.ADMINISTRATOR
        with self.assertRaises(HierarchyError) as caught:
            await self.world.sanctions.timeout(GUILD, OWNER, OTHER, 600, None)
        self.assertEqual(caught.exception.key, "hierarchy.target_admin")


class DirectMessages(ModerationCase):
    async def test_dm_goes_out_before_the_kick(self) -> None:
        outcome = await self.world.sanctions.kick(GUILD, MODERATOR, MEMBER, "insultes")
        self.assertEqual(outcome.dm, "sent")
        self.assertEqual(self.world.sender.timeline[:2], [f"dm:{MEMBER}", f"kick:{MEMBER}"])
        content = self.world.sender.dms[0][1]
        self.assertEqual(content, "Sanction sur Café des modos : Expulsion\nRaison : insultes")
        self.assertEqual(outcome.case.dm_status, "sent")

    async def test_the_default_dm_gives_the_duration_of_a_timeout(self) -> None:
        await self.world.sanctions.timeout(GUILD, MODERATOR, MEMBER, 7200, None)
        self.assertEqual(self.world.sender.dms[0][1], "Sanction sur Café des modos : Exclusion temporaire\nRaison : Aucune raison donnée\nDurée : 2 h")

    async def test_a_refused_dm_never_blocks_the_sanction(self) -> None:
        self.world.sender.closed_dms.add(MEMBER)
        outcome = await self.world.sanctions.timeout(GUILD, MODERATOR, MEMBER, 600, None)
        self.assertEqual(outcome.dm, "failed")
        self.assertEqual(self.calls[0][0], "timeout")

    async def test_dm_can_be_disabled_or_templated(self) -> None:
        self.world.store.update_settings(GUILD, sanction_dm=0)
        disabled = await self.world.sanctions.kick(GUILD, MODERATOR, MEMBER, None)
        self.assertEqual(disabled.dm, "disabled")
        self.assertEqual(self.world.sender.dms, [])
        self.world.store.update_settings(GUILD, sanction_dm=1, sanction_dm_template="{membre} : {action} ({duree}) par {moderateur}")
        await self.world.sanctions.timeout(GUILD, MODERATOR, OTHER, 7200, None)
        self.assertEqual(self.world.sender.dms[-1][1], "Dominique : Exclusion temporaire (2 h) par Modo")

    async def test_personal_language_wins_for_the_dm(self) -> None:
        self.world.store.set_user_locale(MEMBER, "en")
        await self.world.sanctions.kick(GUILD, MODERATOR, MEMBER, None)
        self.assertEqual(self.world.sender.dms[0][1], "Sanction on Café des modos: Kick\nReason: No reason given")

    async def test_notes_are_never_sent(self) -> None:
        await self.world.sanctions.note(GUILD, MODERATOR, MEMBER, "surveiller")
        self.assertEqual(self.world.sender.dms, [])
        with self.assertRaises(InvalidArgument):
            await self.world.sanctions.note(GUILD, MODERATOR, MEMBER, "   ")

    def test_template_validation(self) -> None:
        self.assertEqual(validate_template(" Bonjour {membre} "), "Bonjour {membre}")
        for text, key in (("", "config.template_empty"), ("x" * 1001, "config.template_long"), ("{cas}", "config.template_unknown")):
            with self.assertRaises(InvalidArgument) as caught:
                validate_template(text)
            self.assertEqual(caught.exception.key, key)


class Timeouts(ModerationCase):
    async def test_bounds_and_untimeout(self) -> None:
        for seconds in (5, 29 * DAY):
            with self.assertRaises(InvalidArgument):
                await self.world.sanctions.timeout(GUILD, MODERATOR, MEMBER, seconds, None)
        with self.assertRaises(InvalidArgument) as caught:
            await self.world.sanctions.untimeout(GUILD, MODERATOR, MEMBER, None)
        self.assertEqual(caught.exception.key, "untimeout.not_timed_out")
        now = int(self.world.clock())
        self.world.guilds.members[MEMBER] = MemberInfo(MEMBER, "Camille", (), now + 600, False)
        outcome = await self.world.sanctions.untimeout(GUILD, MODERATOR, MEMBER, "pardon")
        self.assertEqual(outcome.case.kind, "untimeout")


class Bans(unittest.IsolatedAsyncioTestCase):
    def setUp(self) -> None:
        self.temp = tempfile.TemporaryDirectory()
        self.clock = Clock()
        self.world = World(Path(self.temp.name), self.clock)

    def tearDown(self) -> None:
        self.world.close()
        self.temp.cleanup()

    async def test_temporary_ban_is_lifted_after_a_restart(self) -> None:
        banned = await self.world.sanctions.ban(GUILD, OWNER, MEMBER, "raid", seconds=7 * DAY)
        self.assertEqual(banned.case.duration_secs, 7 * DAY)
        self.world.reopen()
        self.assertEqual(await self.world.sanctions.expire_temp_bans(), [])
        self.clock.advance(7 * DAY + 1)
        lifted = await self.world.sanctions.expire_temp_bans()
        self.assertEqual(len(lifted), 1)
        self.assertEqual(lifted[0].kind, "unban")
        self.assertEqual(lifted[0].moderator_id, BOT)
        self.assertTrue(lifted[0].automatic)
        self.assertEqual(lifted[0].related_case, banned.case.number)
        self.assertIsNone(self.world.store.temp_ban(GUILD, MEMBER))
        self.assertNotIn(MEMBER, self.world.guilds.banned)

    async def test_a_permanent_ban_cancels_the_pending_unban(self) -> None:
        await self.world.sanctions.ban(GUILD, OWNER, MEMBER, None, seconds=DAY)
        await self.world.sanctions.ban(GUILD, OWNER, MEMBER, None)
        self.assertIsNone(self.world.store.temp_ban(GUILD, MEMBER))

    async def test_failed_automatic_unban_is_retried_later(self) -> None:
        await self.world.sanctions.ban(GUILD, OWNER, MEMBER, None, seconds=3600)
        self.clock.advance(3601)
        self.world.guilds.failing.add("unban")
        original = self.world.guilds.unban

        async def refusing(guild_id: str, user_id: str, reason: str | None) -> None:
            raise RcordApiError(503, 0, "maintenance", method="DELETE", path="/fake")

        self.world.guilds.unban = refusing
        self.assertEqual(await self.world.sanctions.expire_temp_bans(), [])
        pending = self.world.store.temp_ban(GUILD, MEMBER)
        assert pending is not None
        self.assertEqual(pending.attempts, 1)
        self.world.guilds.unban = original
        self.world.guilds.failing.clear()
        self.assertEqual(await self.world.sanctions.expire_temp_bans(), [])
        self.clock.advance(61)
        self.assertEqual(len(await self.world.sanctions.expire_temp_bans()), 1)

    async def test_an_already_lifted_ban_is_forgotten(self) -> None:
        await self.world.sanctions.ban(GUILD, OWNER, MEMBER, None, seconds=3600)
        del self.world.guilds.banned[MEMBER]
        self.clock.advance(3601)
        self.assertEqual(await self.world.sanctions.expire_temp_bans(), [])
        self.assertIsNone(self.world.store.temp_ban(GUILD, MEMBER))

    async def test_manual_unban_links_the_ban_case(self) -> None:
        banned = await self.world.sanctions.ban(GUILD, OWNER, MEMBER, None, seconds=DAY)
        lifted = await self.world.sanctions.unban(GUILD, OWNER, MEMBER, "appel accepté")
        self.assertEqual(lifted.case.related_case, banned.case.number)
        with self.assertRaises(NotFound):
            await self.world.sanctions.unban(GUILD, OWNER, MEMBER, None)

    async def test_softban_purges_then_unbans(self) -> None:
        outcome = await self.world.sanctions.softban(GUILD, OWNER, MEMBER, "spam")
        self.assertEqual(outcome.case.kind, "softban")
        self.assertEqual(self.world.guilds.calls[0], ("ban", MEMBER, "spam", str(SOFTBAN_DEFAULT_PURGE)))
        self.assertEqual(self.world.guilds.calls[1][0], "unban")

    async def test_a_softban_whose_unban_fails_is_recorded_as_the_ban_it_left(self) -> None:
        self.world.guilds.failing.add("unban")
        with self.assertRaises(InvalidArgument) as caught:
            await self.world.sanctions.softban(GUILD, OWNER, MEMBER, "spam")
        self.assertEqual(caught.exception.key, "softban.unban_failed")
        self.assertEqual([call[0] for call in self.world.guilds.calls][:1], ["ban"])
        case = self.world.store.case(GUILD, 1)
        assert case is not None
        self.assertEqual((case.kind, case.target_id, case.reason), ("ban", MEMBER, "spam"))

    async def test_a_refused_timeout_sends_no_misleading_dm(self) -> None:
        self.world.guilds.failing.add("timeout")
        with self.assertRaises(RcordApiError):
            await self.world.sanctions.timeout(GUILD, MODERATOR, MEMBER, 600, None)
        self.assertEqual(self.world.sender.dms, [])
        self.assertEqual(self.world.store.last_case_number(GUILD), 0)

    async def test_ban_bounds(self) -> None:
        for seconds in (30, 400 * DAY):
            with self.assertRaises(InvalidArgument):
                await self.world.sanctions.ban(GUILD, OWNER, MEMBER, None, seconds=seconds)


class Scheduling(ModerationCase):
    async def test_tick_lifts_bans_backs_up_and_purges(self) -> None:
        world = self.world
        scheduler = Scheduler(world.store, world.sanctions, world.db.path, world.db.backups, backup_hours=6, clock=world.clock, logger=quiet_logger())
        await world.sanctions.ban(GUILD, OWNER, MEMBER, None, seconds=3600)
        world.store.ensure_guild("7777")
        world.store.mark_left("7777")
        await scheduler.tick()
        self.assertEqual(len(list_backups(world.db.backups)), 1)
        self.assertIsNotNone(world.store.temp_ban(GUILD, MEMBER))
        world.clock.advance(3601)
        await scheduler.tick()
        self.assertIsNone(world.store.temp_ban(GUILD, MEMBER))
        self.assertEqual(len(list_backups(world.db.backups)), 1)
        world.clock.advance(6 * 3600)
        await scheduler.tick()
        self.assertEqual(len(list_backups(world.db.backups)), 2)
        world.clock.advance(31 * DAY)
        await scheduler.tick()
        self.assertEqual(world.store.guild_row_count("7777"), 0)
        await scheduler.drain()


class Retention(ModerationCase):
    async def test_departed_servers_are_purged_after_thirty_days(self) -> None:
        await self.world.sanctions.warn(GUILD, MODERATOR, MEMBER, None)
        self.world.store.ensure_guild("7777")
        self.assertEqual(self.world.store.reconcile_presence(["7777"]), [GUILD])
        self.world.clock.advance(29 * DAY)
        self.assertEqual(self.world.store.purge_departed(), [])
        self.world.clock.advance(2 * DAY)
        self.assertEqual(self.world.store.purge_departed(), [GUILD])
        self.assertEqual(self.world.store.guild_row_count(GUILD), 0)
        self.assertEqual(self.world.store.guild_row_count("7777"), 1)

    async def test_returning_cancels_the_purge(self) -> None:
        self.world.store.mark_left(GUILD)
        self.world.clock.advance(10 * DAY)
        self.world.store.mark_present(GUILD)
        self.world.clock.advance(40 * DAY)
        self.assertEqual(self.world.store.purge_departed(), [])

    async def test_erasing_removes_every_row(self) -> None:
        await self.world.sanctions.ban(GUILD, OWNER, MEMBER, None, seconds=DAY)
        self.world.store.set_thresholds(GUILD, parse_thresholds("3:kick"))
        self.world.store.erase_guild(GUILD)
        self.assertEqual(self.world.store.guild_row_count(GUILD), 0)
        self.assertEqual(self.world.store.last_case_number(GUILD), 0)


class ClearBatches(unittest.TestCase):
    def test_a_hundred_messages_plus_the_command_fit_the_bulk_limit(self) -> None:
        ids = [str(1_000 + index) for index in range(101)]
        batches = deletion_batches(ids)
        self.assertEqual([len(batch) for batch in batches], [100, 1])
        self.assertEqual([entry for batch in batches for entry in batch], ids)
        self.assertEqual(deletion_batches(["1", "2", "1"]), [["1", "2"]])
        self.assertEqual(deletion_batches([]), [])
        self.assertEqual((BULK_MAX, CLEAR_PAGE, CLEAR_MAX), (100, 100, 500))


def message(number: int, author: str = MEMBER, content: str = "bonjour", **extra: object) -> Message:
    return cast(Message, {"id": str(number), "channel_id": "9", "author_id": author, "content": content, **extra})


class History:
    def __init__(self, entries: list[Message]) -> None:
        self.entries = sorted(entries, key=lambda entry: -int(entry["id"]))
        self.asked: list[str | None] = []

    async def page(self, before: str | None) -> list[Message]:
        self.asked.append(before)
        older = [entry for entry in self.entries if before is None or int(entry["id"]) < int(before)]
        return older[:CLEAR_PAGE]


class ClearSweeps(unittest.IsolatedAsyncioTestCase):
    async def test_the_sweep_pages_backwards_until_it_has_the_requested_count(self) -> None:
        history = History([message(number) for number in range(1, 351)])
        sweep = await collect_for_clear(history.page, 250, None, None, "")
        self.assertEqual(sweep.ids, [str(number) for number in range(350, 100, -1)])
        self.assertEqual(history.asked, [None, "251", "151"])
        self.assertEqual((sweep.pinned, sweep.exhausted), (0, False))
        short = await collect_for_clear(History([message(1), message(2)]).page, 50, None, None, "")
        self.assertEqual((short.ids, short.scanned, short.exhausted), (["2", "1"], 2, True))
        empty = await collect_for_clear(History([]).page, 5, None, None, "")
        self.assertEqual((empty.ids, empty.exhausted), ([], True))

    async def test_pinned_messages_are_kept_and_counted(self) -> None:
        history = History([message(1), message(2, pinned=True), message(3), message(4, OTHER, pinned=True)])
        sweep = await collect_for_clear(history.page, 10, None, None, "")
        self.assertEqual((sweep.ids, sweep.pinned), (["3", "1"], 2))
        mine = await collect_for_clear(history.page, 10, MEMBER, None, "")
        self.assertEqual((mine.ids, mine.pinned), (["3", "1"], 1))

    async def test_a_member_filter_also_takes_what_a_personal_application_wrote_for_that_member(self) -> None:
        def answer(number: int, launcher: str, personal: bool) -> Message:
            interaction = {"id": "7", "name": "note", "user_id": launcher, **({"personal": True} if personal else {})}
            return message(number, "31", author_bot=True, app={"interaction": interaction})

        entries = [message(1), answer(2, MEMBER, True), answer(3, MEMBER, False), answer(4, OTHER, True), message(5, OTHER)]
        self.assertEqual((await collect_for_clear(History(entries).page, 10, MEMBER, None, "")).ids, ["2", "1"])
        self.assertEqual((await collect_for_clear(History(entries).page, 10, OTHER, None, "")).ids, ["5", "4"])
        self.assertEqual((await collect_for_clear(History(entries).page, 10, "31", None, "")).ids, ["4", "3", "2"])

    async def test_filters_pick_bots_humans_links_files_and_text(self) -> None:
        entries = [
            message(1, content="voir https://exemple.test/page"),
            message(2, author_bot=True, content="Bip"),
            message(3, attachments=[{"id": "1", "filename": "a.png"}], content=""),
            message(4, OTHER, "PROMO gratuite www.spam.test"),
            message(5, content="rien"),
        ]
        expected: dict[str | None, list[str]] = {"robots": ["2"], "humains": ["5", "4", "3", "1"], "liens": ["4", "1"], "fichiers": ["3"], None: ["5", "4", "3", "2", "1"]}
        for kind, ids in expected.items():
            sweep = await collect_for_clear(History(entries).page, 10, None, kind, "")
            self.assertEqual(sweep.ids, ids, kind)
        self.assertEqual((await collect_for_clear(History(entries).page, 10, None, None, "promo")).ids, ["4"])
        self.assertEqual((await collect_for_clear(History(entries).page, 10, OTHER, "liens", "")).ids, ["4"])
        self.assertTrue(clear_matches(entries[0], MEMBER, "liens", "EXEMPLE"))
        self.assertFalse(clear_matches(entries[0], OTHER, None, ""))

    async def test_a_rare_match_stops_after_the_scan_budget(self) -> None:
        history = History([message(number, content="x") for number in range(1, CLEAR_SCANNED_MAX + 501)])
        sweep = await collect_for_clear(history.page, 5, None, None, "introuvable")
        self.assertEqual((sweep.ids, sweep.scanned, sweep.exhausted), ([], CLEAR_SCANNED_MAX, False))
        self.assertEqual(len(history.asked), CLEAR_SCANNED_MAX // CLEAR_PAGE)


if __name__ == "__main__":
    unittest.main()
