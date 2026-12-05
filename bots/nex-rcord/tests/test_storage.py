from __future__ import annotations

import logging
import sqlite3
import tempfile
import unittest
from pathlib import Path

from nex_rcord.core.backup import copy_database, hot_backup, last_backup_at, list_backups, rotate, stamp
from nex_rcord.core.db import Database, DatabaseError
from nex_rcord.core.migrations import LATEST_VERSION, MIGRATIONS, Migration

from nex_rcord.core.birthday_store import BirthdayStore
from nex_rcord.core.community import Birthday
from nex_rcord.core.community_store import CommunityStore
from nex_rcord.core.companion import split_seconds
from nex_rcord.core.companion_store import USER_TABLES, CompanionStore
from nex_rcord.core.custom import CustomStore
from nex_rcord.core.event_store import EventStore
from nex_rcord.core.fun_store import PollStore
from nex_rcord.core.giveaway_store import GiveawayStore
from nex_rcord.core.stats import StatsStore
from nex_rcord.core.store import GUILD_TABLES
from nex_rcord.core.suggestion_store import SuggestionStore
from nex_rcord.core.tempvoice_store import TempVoiceStore
from nex_rcord.core.themes import ThemeStore

from .support import CHIEF, GENERAL, GUILD, MEMBER, OTHER, Clock, World

DAY = 86_400


def quiet() -> logging.Logger:
    logger = logging.getLogger("nex.test.storage")
    logger.disabled = True
    return logger


class Migrations(unittest.TestCase):
    def setUp(self) -> None:
        self.temp = tempfile.TemporaryDirectory()
        self.folder = Path(self.temp.name)
        self.clock = Clock()

    def tearDown(self) -> None:
        self.temp.cleanup()

    def database(self, migrations: tuple[Migration, ...] = MIGRATIONS) -> Database:
        return Database(self.folder / "nex.db", self.folder / "backups", migrations=migrations, clock=self.clock, logger=quiet())

    def test_fresh_database_has_the_right_pragmas(self) -> None:
        db = self.database()
        db.open()
        try:
            self.assertEqual(db.version, LATEST_VERSION)
            self.assertEqual(str(db.pragma("journal_mode")).lower(), "wal")
            self.assertEqual(db.pragma("foreign_keys"), 1)
            self.assertEqual(db.pragma("synchronous"), 1)
            self.assertEqual(db.integrity(), "ok")
            self.assertIsNone(db.migration_backup)
        finally:
            db.close()

    def test_upgrade_copies_the_database_first(self) -> None:
        first = self.database()
        first.open()
        first.execute("INSERT INTO guild_settings (guild_id, created_at, updated_at) VALUES (?, 0, 0)", (GUILD,))
        first.close()
        extra = Migration(LATEST_VERSION + 1, "test column", ("ALTER TABLE guild_settings ADD COLUMN test_flag INTEGER NOT NULL DEFAULT 0",))
        upgraded = self.database(MIGRATIONS + (extra,))
        upgraded.open()
        try:
            self.assertEqual(upgraded.version, LATEST_VERSION + 1)
            backup = upgraded.migration_backup
            self.assertIsNotNone(backup)
            assert backup is not None
            self.assertTrue(backup.name.startswith(f"pre-migration-v{LATEST_VERSION}-to-v{LATEST_VERSION + 1}-"))
            copy = sqlite3.connect(str(backup))
            try:
                self.assertEqual(copy.execute("PRAGMA user_version").fetchone()[0], LATEST_VERSION)
                self.assertEqual(copy.execute("SELECT guild_id FROM guild_settings").fetchone()[0], GUILD)
            finally:
                copy.close()
        finally:
            upgraded.close()

    def test_version_two_drops_the_old_column_and_keeps_every_row(self) -> None:
        self.assertGreaterEqual(sqlite3.sqlite_version_info, (3, 35, 0))
        first = self.database(MIGRATIONS[:1])
        first.open()
        first.execute("INSERT INTO guild_settings (guild_id, locale, warn_expiry_days, created_at, updated_at) VALUES (?, 'en', 30, 0, 0)", (GUILD,))
        first.execute("INSERT INTO moderator_roles (guild_id, role_id) VALUES (?, '3001')", (GUILD,))
        first.execute("INSERT INTO warn_thresholds (guild_id, warn_count, action) VALUES (?, 3, 'kick')", (GUILD,))
        first.execute("INSERT INTO mod_cases (guild_id, number, kind, target_id, moderator_id, created_at, updated_at) VALUES (?, 1, 'warn', '1004', '1003', 0, 0)", (GUILD,))
        first.close()
        upgraded = self.database(MIGRATIONS[:2])
        upgraded.open()
        try:
            self.assertEqual(upgraded.version, 2)
            backup = upgraded.migration_backup
            assert backup is not None
            self.assertTrue(backup.name.startswith("pre-migration-v1-to-v2-"))
            columns = [row["name"] for row in upgraded.all("PRAGMA table_info(guild_settings)")]
            self.assertEqual(
                columns,
                ["guild_id", "locale", "log_channel_id", "warn_expiry_days", "sanction_dm", "sanction_dm_template", "translation_provider", "left_at", "created_at", "updated_at"],
            )
            settings = upgraded.one("SELECT locale, warn_expiry_days FROM guild_settings WHERE guild_id = ?", (GUILD,))
            assert settings is not None
            self.assertEqual((settings["locale"], settings["warn_expiry_days"]), ("en", 30))
            for table in ("moderator_roles", "warn_thresholds", "mod_cases"):
                counted = upgraded.one(f"SELECT COUNT(*) AS total FROM {table} WHERE guild_id = ?", (GUILD,))
                assert counted is not None
                self.assertEqual(counted["total"], 1, table)
            self.assertEqual(upgraded.integrity(), "ok")
            self.assertEqual(upgraded.all("PRAGMA foreign_key_check"), [])
        finally:
            upgraded.close()

    def test_version_three_backs_up_then_adds_security_and_welcome_tables(self) -> None:
        second = self.database(MIGRATIONS[:2])
        second.open()
        second.execute("INSERT INTO guild_settings (guild_id, created_at, updated_at) VALUES (?, 0, 0)", (GUILD,))
        second.execute("INSERT INTO channel_locks (channel_id, guild_id, had_overwrite, previous_allow, previous_deny, locked_by, locked_at) VALUES ('2001', ?, 0, 0, 0, '1003', 0)", (GUILD,))
        second.close()
        upgraded = self.database(MIGRATIONS[:3])
        upgraded.open()
        try:
            self.assertEqual(upgraded.version, 3)
            backup = upgraded.migration_backup
            assert backup is not None
            self.assertTrue(backup.name.startswith("pre-migration-v2-to-v3-"))
            self.assertTrue(backup.exists())
            copy = sqlite3.connect(str(backup))
            try:
                self.assertEqual(copy.execute("PRAGMA user_version").fetchone()[0], 2)
            finally:
                copy.close()
            tables = {row["name"] for row in upgraded.all("SELECT name FROM sqlite_master WHERE type = 'table'")}
            for table in ("automod_rules", "automod_exemptions", "automod_entries", "security_settings", "raid_lockdowns", "nuke_trusted", "captcha_challenges", "welcome_settings", "autoroles", "pending_autoroles", "rules_settings", "role_panels", "role_panel_entries", "role_panel_counters"):
                self.assertIn(table, tables)
            lock = upgraded.one("SELECT origin FROM channel_locks WHERE channel_id = '2001'")
            assert lock is not None
            self.assertEqual(lock["origin"], "manual")
            self.assertEqual(upgraded.integrity(), "ok")
            self.assertEqual(upgraded.all("PRAGMA foreign_key_check"), [])
        finally:
            upgraded.close()

    def test_version_four_backs_up_then_adds_the_levels_tables(self) -> None:
        third = self.database(MIGRATIONS[:3])
        third.open()
        third.execute("INSERT INTO guild_settings (guild_id, created_at, updated_at) VALUES (?, 0, 0)", (GUILD,))
        third.execute("INSERT INTO autoroles (guild_id, role_id, mode, delay_secs) VALUES (?, '3001', 'immediate', 0)", (GUILD,))
        third.close()
        upgraded = self.database(MIGRATIONS[:4])
        upgraded.open()
        try:
            self.assertEqual(upgraded.version, 4)
            backup = upgraded.migration_backup
            assert backup is not None
            self.assertTrue(backup.name.startswith("pre-migration-v3-to-v4-"))
            copy = sqlite3.connect(str(backup))
            try:
                self.assertEqual(copy.execute("PRAGMA user_version").fetchone()[0], 3)
            finally:
                copy.close()
            tables = {row["name"] for row in upgraded.all("SELECT name FROM sqlite_master WHERE type = 'table'")}
            for table in ("xp_settings", "xp_profiles", "xp_multipliers", "xp_exclusions", "xp_rewards", "xp_backgrounds"):
                self.assertIn(table, tables)
            kept = upgraded.one("SELECT COUNT(*) AS total FROM autoroles WHERE guild_id = ?", (GUILD,))
            assert kept is not None
            self.assertEqual(kept["total"], 1)
            upgraded.execute("INSERT INTO xp_profiles (guild_id, user_id, total_xp, level, updated_at) VALUES (?, '1004', 900, 2, 0)", (GUILD,))
            with self.assertRaises(sqlite3.IntegrityError):
                upgraded.execute("INSERT INTO xp_profiles (guild_id, user_id, total_xp, level, updated_at) VALUES (?, '1005', -1, 0, 0)", (GUILD,))
            with self.assertRaises(sqlite3.IntegrityError):
                upgraded.execute("INSERT INTO xp_settings (guild_id, gain_min, gain_max, updated_at) VALUES (?, 30, 10, 0)", (GUILD,))
            self.assertEqual(upgraded.integrity(), "ok")
            self.assertEqual(upgraded.all("PRAGMA foreign_key_check"), [])
        finally:
            upgraded.close()

    def test_version_five_backs_up_then_adds_the_economy_tables(self) -> None:
        fourth = self.database(MIGRATIONS[:4])
        fourth.open()
        fourth.execute("INSERT INTO guild_settings (guild_id, created_at, updated_at) VALUES (?, 0, 0)", (GUILD,))
        fourth.execute("INSERT INTO xp_profiles (guild_id, user_id, total_xp, level, updated_at) VALUES (?, '1004', 900, 2, 0)", (GUILD,))
        fourth.close()
        upgraded = self.database(MIGRATIONS[:5])
        upgraded.open()
        try:
            self.assertEqual(upgraded.version, 5)
            backup = upgraded.migration_backup
            assert backup is not None
            self.assertTrue(backup.name.startswith("pre-migration-v4-to-v5-"))
            copy = sqlite3.connect(str(backup))
            try:
                self.assertEqual(copy.execute("PRAGMA user_version").fetchone()[0], 4)
                self.assertEqual(copy.execute("SELECT total_xp FROM xp_profiles").fetchone()[0], 900)
            finally:
                copy.close()
            tables = {row["name"] for row in upgraded.all("SELECT name FROM sqlite_master WHERE type = 'table'")}
            for table in ("eco_settings", "eco_accounts", "eco_transactions", "shop_items", "shop_inventory", "temp_roles", "market_assets", "market_history", "market_holdings", "casino_stats", "casino_games"):
                self.assertIn(table, tables)
            kept = upgraded.one("SELECT total_xp FROM xp_profiles WHERE guild_id = ?", (GUILD,))
            assert kept is not None
            self.assertEqual(kept["total_xp"], 900)
            upgraded.execute("INSERT INTO eco_accounts (guild_id, user_id, wallet, bank, created_at, updated_at) VALUES (?, '1004', 10, 1000000000000, 0, 0)", (GUILD,))
            with self.assertRaises(sqlite3.IntegrityError):
                upgraded.execute("INSERT INTO eco_accounts (guild_id, user_id, wallet, created_at, updated_at) VALUES (?, '1005', -1, 0, 0)", (GUILD,))
            with self.assertRaises(sqlite3.IntegrityError):
                upgraded.execute("INSERT INTO eco_accounts (guild_id, user_id, bank, created_at, updated_at) VALUES (?, '1006', 1000000000001, 0, 0)", (GUILD,))
            with self.assertRaises(sqlite3.IntegrityError):
                upgraded.execute("INSERT INTO eco_settings (guild_id, bet_min, bet_max, updated_at) VALUES (?, 500, 100, 0)", (GUILD,))
            with self.assertRaises(sqlite3.IntegrityError):
                upgraded.execute(
                    "INSERT INTO shop_items (guild_id, number, name, name_key, category, kind, price, created_at, updated_at) VALUES (?, 1, 'VIP', 'vip', 'divers', 'temp_role', 10, 0, 0)",
                    (GUILD,),
                )
            self.assertEqual(upgraded.integrity(), "ok")
            self.assertEqual(upgraded.all("PRAGMA foreign_key_check"), [])
        finally:
            upgraded.close()

    def test_version_six_backs_up_then_adds_the_music_and_ticket_tables(self) -> None:
        fifth = self.database(MIGRATIONS[:5])
        fifth.open()
        fifth.execute("INSERT INTO guild_settings (guild_id, created_at, updated_at) VALUES (?, 0, 0)", (GUILD,))
        fifth.execute("INSERT INTO eco_accounts (guild_id, user_id, wallet, bank, created_at, updated_at) VALUES (?, '1004', 75, 0, 0, 0)", (GUILD,))
        fifth.close()
        upgraded = self.database(MIGRATIONS[:6])
        upgraded.open()
        try:
            self.assertEqual(upgraded.version, 6)
            backup = upgraded.migration_backup
            assert backup is not None
            self.assertTrue(backup.name.startswith("pre-migration-v5-to-v6-"))
            copy = sqlite3.connect(str(backup))
            try:
                self.assertEqual(copy.execute("PRAGMA user_version").fetchone()[0], 5)
                self.assertEqual(copy.execute("SELECT wallet FROM eco_accounts").fetchone()[0], 75)
            finally:
                copy.close()
            tables = {row["name"] for row in upgraded.all("SELECT name FROM sqlite_master WHERE type = 'table'")}
            for table in ("music_settings", "music_playlists", "music_tracks", "music_likes", "ticket_settings", "ticket_categories", "ticket_questions", "ticket_counters", "tickets"):
                self.assertIn(table, tables)
            kept = upgraded.one("SELECT wallet FROM eco_accounts WHERE guild_id = ?", (GUILD,))
            assert kept is not None
            self.assertEqual(kept["wallet"], 75)
            upgraded.execute("INSERT INTO music_settings (guild_id, volume, updated_at) VALUES (?, 200, 0)", (GUILD,))
            with self.assertRaises(sqlite3.IntegrityError):
                upgraded.execute("UPDATE music_settings SET volume = 201 WHERE guild_id = ?", (GUILD,))
            with self.assertRaises(sqlite3.IntegrityError):
                upgraded.execute("UPDATE music_settings SET idle_secs = 5 WHERE guild_id = ?", (GUILD,))
            upgraded.execute("INSERT INTO ticket_categories (guild_id, name, name_key, created_at, updated_at) VALUES (?, 'Aide', 'aide', 0, 0)", (GUILD,))
            category = upgraded.one("SELECT category_id FROM ticket_categories")
            assert category is not None
            ticket = "INSERT INTO tickets (guild_id, number, category_id, category_name, opener_id, status, created_at) VALUES (?, ?, ?, 'Aide', '1004', 'open', 0)"
            upgraded.execute(ticket, (GUILD, 1, category["category_id"]))
            with self.assertRaises(sqlite3.IntegrityError):
                upgraded.execute(ticket, (GUILD, 2, category["category_id"]))
            with self.assertRaises(sqlite3.IntegrityError):
                upgraded.execute(ticket.replace("'open'", "'closed'"), (GUILD, 3, category["category_id"]))
            with self.assertRaises(sqlite3.IntegrityError):
                upgraded.execute("INSERT INTO ticket_questions (guild_id, category_id, position, label) VALUES (?, ?, 5, 'Sixième')", (GUILD, category["category_id"]))
            self.assertEqual(upgraded.integrity(), "ok")
            self.assertEqual(upgraded.all("PRAGMA foreign_key_check"), [])
        finally:
            upgraded.close()

    def test_version_seven_backs_up_then_adds_the_community_tables(self) -> None:
        sixth = self.database(MIGRATIONS[:6])
        sixth.open()
        sixth.execute("INSERT INTO guild_settings (guild_id, created_at, updated_at) VALUES (?, 0, 0)", (GUILD,))
        sixth.execute("INSERT INTO ticket_counters (guild_id, last_number) VALUES (?, 41)", (GUILD,))
        sixth.close()
        upgraded = self.database(MIGRATIONS[:7])
        upgraded.open()
        try:
            self.assertEqual(upgraded.version, 7)
            backup = upgraded.migration_backup
            assert backup is not None
            self.assertTrue(backup.name.startswith("pre-migration-v6-to-v7-"))
            copy = sqlite3.connect(str(backup))
            try:
                self.assertEqual(copy.execute("PRAGMA user_version").fetchone()[0], 6)
                self.assertEqual(copy.execute("SELECT last_number FROM ticket_counters").fetchone()[0], 41)
            finally:
                copy.close()
            tables = {row["name"] for row in upgraded.all("SELECT name FROM sqlite_master WHERE type = 'table'")}
            for table in ("community_settings", "giveaways", "giveaway_entries", "giveaway_draws", "events", "event_rsvps", "event_reminders", "suggestions", "suggestion_votes", "birthdays", "birthday_roles", "tempvoice_settings", "tempvoice_hubs", "tempvoice_channels"):
                self.assertIn(table, tables)
            kept = upgraded.one("SELECT last_number FROM ticket_counters WHERE guild_id = ?", (GUILD,))
            assert kept is not None
            self.assertEqual(kept["last_number"], 41)
            birthday = "INSERT INTO birthdays (guild_id, user_id, month, day, year, updated_at) VALUES (?, ?, ?, ?, ?, 0)"
            upgraded.execute(birthday, (GUILD, "1004", 2, 29, 2000))
            for user, month, day, year in (("1005", 4, 31, None), ("1006", 2, 30, None), ("1007", 2, 29, 2001), ("1008", 13, 1, None)):
                with self.assertRaises(sqlite3.IntegrityError):
                    upgraded.execute(birthday, (GUILD, user, month, day, year))
            upgraded.execute("INSERT INTO events (guild_id, channel_id, organizer_id, title, starts_at, timezone, capacity, status, created_at, updated_at) VALUES (?, '2001', '1006', 'Soirée', 10, 'UTC', 2, 'scheduled', 0, 0)", (GUILD,))
            event = upgraded.one("SELECT event_id FROM events")
            assert event is not None
            rsvp = "INSERT INTO event_rsvps (guild_id, event_id, user_id, status, queue, updated_at) VALUES (?, ?, ?, ?, ?, 0)"
            upgraded.execute(rsvp, (GUILD, event["event_id"], "1004", "waiting", 1))
            with self.assertRaises(sqlite3.IntegrityError):
                upgraded.execute(rsvp, (GUILD, event["event_id"], "1005", "waiting", 1))
            with self.assertRaises(sqlite3.IntegrityError):
                upgraded.execute(rsvp, (GUILD, event["event_id"], "1006", "going", 2))
            with self.assertRaises(sqlite3.IntegrityError):
                upgraded.execute("INSERT INTO tempvoice_channels (guild_id, hub_id, owner_id, status, created_at, updated_at) VALUES (?, '2010', '1004', 'active', 0, 0)", (GUILD,))
            upgraded.execute("INSERT INTO tempvoice_channels (guild_id, hub_id, owner_id, status, created_at, updated_at) VALUES (?, '2010', '1004', 'creating', 0, 0)", (GUILD,))
            with self.assertRaises(sqlite3.IntegrityError):
                upgraded.execute("INSERT INTO tempvoice_channels (guild_id, hub_id, owner_id, status, created_at, updated_at) VALUES (?, '2010', '1004', 'creating', 0, 0)", (GUILD,))
            self.assertEqual(upgraded.integrity(), "ok")
            self.assertEqual(upgraded.all("PRAGMA foreign_key_check"), [])
        finally:
            upgraded.close()

    def test_version_eight_backs_up_then_adds_fun_custom_theme_and_stats_tables(self) -> None:
        seventh = self.database(MIGRATIONS[:7])
        seventh.open()
        seventh.execute("INSERT INTO guild_settings (guild_id, created_at, updated_at) VALUES (?, 0, 0)", (GUILD,))
        seventh.execute("INSERT INTO birthdays (guild_id, user_id, month, day, year, updated_at) VALUES (?, '1004', 1, 16, NULL, 0)", (GUILD,))
        seventh.close()
        upgraded = self.database(MIGRATIONS[:8])
        upgraded.open()
        try:
            self.assertEqual(upgraded.version, 8)
            backup = upgraded.migration_backup
            assert backup is not None
            self.assertTrue(backup.name.startswith("pre-migration-v7-to-v8-"))
            copy = sqlite3.connect(str(backup))
            try:
                self.assertEqual(copy.execute("PRAGMA user_version").fetchone()[0], 7)
                self.assertEqual(copy.execute("SELECT day FROM birthdays").fetchone()[0], 16)
            finally:
                copy.close()
            tables = {row["name"] for row in upgraded.all("SELECT name FROM sqlite_master WHERE type = 'table'")}
            for table in V8_TABLES:
                self.assertIn(table, tables)
            kept = upgraded.one("SELECT day FROM birthdays WHERE guild_id = ?", (GUILD,))
            assert kept is not None
            self.assertEqual(kept["day"], 16)
            custom = "INSERT INTO custom_commands (guild_id, name, keyword, kind, body, color, author_id, uses, created_at, updated_at) VALUES (?, ?, ?, ?, 'Bonjour', ?, '1006', 0, 0, 0)"
            upgraded.execute(custom, (GUILD, "regles", "!regles", "text", None))
            for name, keyword, kind, color in (("pourcent", "%regles", "text", None), ("majuscule", "!Regles", "text", None), ("double", "!regles", "text", None), ("Nom", None, "text", None), ("embed", None, "embed", None), ("espace", "a b", "text", None)):
                with self.assertRaises(sqlite3.IntegrityError, msg=name):
                    upgraded.execute(custom, (GUILD, name, keyword, kind, color))
            upgraded.execute(custom, (GUILD, "carte", None, "embed", 0x5865F2))
            poll = "INSERT INTO fun_polls (guild_id, channel_id, author_id, question, answers, answer_count, status, created_at, ends_at) VALUES (?, '2001', '1006', 'Pizza ?', '[\"oui\", \"non\"]', ?, 'open', 10, ?)"
            upgraded.execute(poll, (GUILD, 2, 20))
            for count, ends in ((1, 20), (11, 20), (2, 10)):
                with self.assertRaises(sqlite3.IntegrityError):
                    upgraded.execute(poll, (GUILD, count, ends))
            created = upgraded.one("SELECT poll_id FROM fun_polls")
            assert created is not None
            vote = "INSERT INTO fun_poll_votes (guild_id, poll_id, user_id, choice, voted_at) VALUES (?, ?, ?, ?, 0)"
            upgraded.execute(vote, (GUILD, created["poll_id"], "1004", 1))
            with self.assertRaises(sqlite3.IntegrityError):
                upgraded.execute(vote, (GUILD, created["poll_id"], "1004", 0))
            with self.assertRaises(sqlite3.IntegrityError):
                upgraded.execute(vote, (GUILD, created["poll_id"], "1005", 10))
            deployment = "INSERT INTO theme_deployments (guild_id, theme, actor_id, status, created, skipped, failed, started_at) VALUES (?, 'gaming', '1006', ?, 0, 0, 0, 0)"
            upgraded.execute(deployment, (GUILD, "running"))
            with self.assertRaises(sqlite3.IntegrityError):
                upgraded.execute(deployment, (GUILD, "running"))
            with self.assertRaises(sqlite3.IntegrityError):
                upgraded.execute("INSERT INTO theme_deployments (guild_id, theme, actor_id, status, created, skipped, failed, started_at) VALUES (?, 'inconnu', '1006', 'done', 0, 0, 0, 0)", (GUILD,))
            stat = "INSERT INTO stats_channels (channel_id, guild_id, kind, goal, created_at) VALUES (?, ?, ?, ?, 0)"
            upgraded.execute(stat, ("2100", GUILD, "goal", 200))
            for channel, kind, goal in (("2101", "members", 10), ("2102", "goal", None), ("2103", "online", None), ("2104", "goal", 200)):
                with self.assertRaises(sqlite3.IntegrityError, msg=kind):
                    upgraded.execute(stat, (channel, GUILD, kind, goal))
            self.assertEqual(upgraded.integrity(), "ok")
            self.assertEqual(upgraded.all("PRAGMA foreign_key_check"), [])
        finally:
            upgraded.close()

    def test_version_nine_backs_up_then_adds_the_companion_tables(self) -> None:
        eighth = self.database(MIGRATIONS[:8])
        eighth.open()
        eighth.execute("INSERT INTO guild_settings (guild_id, created_at, updated_at) VALUES (?, 0, 0)", (GUILD,))
        eighth.execute("INSERT INTO custom_commands (guild_id, name, keyword, kind, body, color, author_id, uses, created_at, updated_at) VALUES (?, 'regles', '!regles', 'text', 'Bonjour', NULL, '1006', 0, 0, 0)", (GUILD,))
        eighth.close()
        upgraded = self.database(MIGRATIONS[:9])
        upgraded.open()
        try:
            self.assertEqual(upgraded.version, 9)
            backup = upgraded.migration_backup
            assert backup is not None
            self.assertTrue(backup.name.startswith("pre-migration-v8-to-v9-"))
            copy = sqlite3.connect(str(backup))
            try:
                self.assertEqual(copy.execute("PRAGMA user_version").fetchone()[0], 8)
                self.assertEqual(copy.execute("SELECT name FROM custom_commands").fetchone()[0], "regles")
            finally:
                copy.close()
            tables = {row["name"] for row in upgraded.all("SELECT name FROM sqlite_master WHERE type = 'table'")}
            for table in (*V9_GUILD_TABLES, *USER_TABLES, "echo_imports"):
                self.assertIn(table, tables)
            kept = upgraded.one("SELECT body FROM custom_commands WHERE guild_id = ?", (GUILD,))
            assert kept is not None
            self.assertEqual(kept["body"], "Bonjour")
            timer = "INSERT INTO companion_timers (user_id, guild_id, channel_id, kind, label, duration, ends_at, remaining, phase, cycles, rest, created_at) VALUES ('1004', ?, ?, ?, ?, ?, ?, ?, ?, 1, 0, 0)"
            upgraded.execute(timer, (GUILD, "2001", "timer", "Thé", 300, 300, None, None))
            upgraded.execute(timer, (None, None, "pomodoro", "Pomodoro", 1500, None, 600, "work"))
            for label, guild, channel, kind, duration, ends, remaining, phase in (
                ("Thé", None, None, "timer", 300, 300, None, None),
                ("court", None, None, "timer", 4, 4, None, None),
                ("long", None, None, "timer", 86_401, 10, None, None),
                ("les deux", None, None, "timer", 60, 60, 60, None),
                ("aucun", None, None, "timer", 60, None, None, None),
                ("salon seul", None, "2001", "timer", 60, 60, None, None),
                ("phase", None, None, "timer", 60, 60, None, "work"),
                ("sans phase", None, None, "pomodoro", 60, 60, None, None),
            ):
                with self.assertRaises(sqlite3.IntegrityError, msg=label):
                    upgraded.execute(timer, (guild, channel, kind, label, duration, ends, remaining, phase))
            with self.assertRaises(sqlite3.IntegrityError):
                upgraded.execute("INSERT INTO exchange_rates (user_id, base, quote, rate, updated_at) VALUES ('1004', 'EUR', 'EUR', 1, 0)")
            with self.assertRaises(sqlite3.IntegrityError):
                upgraded.execute("INSERT INTO exchange_rates (user_id, base, quote, rate, updated_at) VALUES ('1004', 'EUR', 'USD', 0, 0)")
            with self.assertRaises(sqlite3.IntegrityError):
                upgraded.execute("INSERT INTO companion_settings (guild_id, notice_seconds, updated_at) VALUES (?, 4, 0)", (GUILD,))
            with self.assertRaises(sqlite3.IntegrityError):
                upgraded.execute("INSERT INTO voice_seconds (guild_id, user_id, slot, seconds) VALUES (?, '1004', 1, 901)", (GUILD,))
            self.assertEqual(upgraded.integrity(), "ok")
            self.assertEqual(upgraded.all("PRAGMA foreign_key_check"), [])
        finally:
            upgraded.close()

    def test_a_failed_migration_leaves_the_schema_untouched(self) -> None:
        initial = self.database()
        initial.open()
        initial.close()
        broken = Migration(LATEST_VERSION + 1, "broken", ("CREATE TABLE extra (id INTEGER)", "THIS IS NOT SQL"))
        db = self.database(MIGRATIONS + (broken,))
        with self.assertRaises(sqlite3.Error):
            db.open()
        db.close()
        check = self.database()
        check.open()
        try:
            self.assertEqual(check.version, LATEST_VERSION)
            self.assertIsNone(check.one("SELECT name FROM sqlite_master WHERE name = 'extra'"))
        finally:
            check.close()

    def test_a_newer_schema_is_refused(self) -> None:
        db = self.database()
        db.open()
        db.execute(f"PRAGMA user_version = {LATEST_VERSION + 5}")
        db.close()
        with self.assertRaises(DatabaseError):
            self.database().open()

    def test_nested_transactions_roll_back_only_their_part(self) -> None:
        db = self.database()
        db.open()
        try:
            with db.transaction():
                db.execute("INSERT INTO user_settings (user_id, locale, updated_at) VALUES ('1', 'fr', 0)")
                with self.assertRaises(RuntimeError):
                    with db.transaction():
                        db.execute("INSERT INTO user_settings (user_id, locale, updated_at) VALUES ('2', 'en', 0)")
                        raise RuntimeError("inner failure")
            self.assertEqual([row[0] for row in db.all("SELECT user_id FROM user_settings")], ["1"])
        finally:
            db.close()


class Backups(unittest.TestCase):
    def setUp(self) -> None:
        self.temp = tempfile.TemporaryDirectory()
        self.folder = Path(self.temp.name)
        self.db = Database(self.folder / "nex.db", self.folder / "backups", logger=quiet())
        self.db.open()
        self.db.execute("INSERT INTO user_settings (user_id, locale, updated_at) VALUES ('1', 'en', 0)")

    def tearDown(self) -> None:
        self.db.close()
        self.temp.cleanup()

    def test_hot_backup_is_atomic_and_verified(self) -> None:
        now = 1_800_000_000.0
        target = hot_backup(self.db.path, self.db.backups, now)
        self.assertEqual(target.name, f"nex-{stamp(now)}.db")
        self.assertFalse(target.with_name(target.name + ".part").exists())
        copy = sqlite3.connect(str(target))
        try:
            self.assertEqual(copy.execute("PRAGMA integrity_check").fetchone()[0], "ok")
            self.assertEqual(copy.execute("SELECT locale FROM user_settings").fetchone()[0], "en")
        finally:
            copy.close()
        self.assertEqual(last_backup_at(self.db.backups), now)

    def test_a_failed_copy_leaves_no_part_file(self) -> None:
        target = self.folder / "backups" / "nex-20300101-000000.db"
        target.parent.mkdir(parents=True, exist_ok=True)
        closed = sqlite3.connect(":memory:")
        closed.close()
        with self.assertRaises(sqlite3.Error):
            copy_database(closed, target)
        self.assertEqual(list(target.parent.iterdir()), [])

    def test_rotation_keeps_seven_days_and_always_the_newest(self) -> None:
        now = 1_800_000_000.0
        for age in (0, 3, 6, 8, 20):
            hot_backup(self.db.path, self.db.backups, now - age * DAY)
        (self.db.backups / "autre-fichier.txt").write_text("garder", encoding="utf-8")
        removed = rotate(self.db.backups, now)
        self.assertEqual(len(removed), 2)
        self.assertEqual(len(list_backups(self.db.backups)), 3)
        self.assertTrue((self.db.backups / "autre-fichier.txt").exists())
        removed = rotate(self.db.backups, now + 30 * DAY)
        remaining = list_backups(self.db.backups)
        self.assertEqual(len(removed), 2)
        self.assertEqual(len(remaining), 1)
        self.assertEqual(remaining[0].taken_at, now)


if __name__ == "__main__":
    unittest.main()


COMMUNITY_TABLES = (
    "community_settings",
    "giveaways",
    "giveaway_bonuses",
    "giveaway_entries",
    "giveaway_draws",
    "giveaway_winners",
    "events",
    "event_rsvps",
    "event_reminders",
    "suggestion_settings",
    "suggestion_counters",
    "suggestions",
    "suggestion_votes",
    "birthday_settings",
    "birthdays",
    "birthday_announcements",
    "birthday_roles",
    "tempvoice_settings",
    "tempvoice_hubs",
    "tempvoice_channels",
)


V8_TABLES = ("fun_polls", "fun_poll_votes", "custom_commands", "theme_deployments", "guild_themes", "stats_settings", "stats_channels")


class CommunityErasure(unittest.TestCase):
    def setUp(self) -> None:
        self.world = World()

    def tearDown(self) -> None:
        self.world.close()

    def test_every_community_table_cascades_from_the_guild_row(self) -> None:
        for table in COMMUNITY_TABLES:
            self.assertIn(table, GUILD_TABLES)
            links = self.world.db.all(f"PRAGMA foreign_key_list({table})")
            self.assertTrue(any(str(link["table"]) == "guild_settings" and str(link["from"]) == "guild_id" and str(link["on_delete"]) == "CASCADE" for link in links), table)

    def test_erasing_the_guild_empties_the_community_rows(self) -> None:
        store = self.world.store
        now = store.now()
        CommunityStore(store).update(GUILD, timezone="UTC")
        giveaways = GiveawayStore(store)
        draft = giveaways.create_draft(GUILD, GENERAL, CHIEF, "Clavier", 1, 3_600)
        giveaways.set_bonuses(draft.giveaway_id, [("3001", 2)])
        giveaways.publish(draft.giveaway_id, "9001")
        giveaways.enter(draft.giveaway_id, MEMBER, 2)
        events = EventStore(store)
        event = events.create(GUILD, GENERAL, CHIEF, "Soirée jeux", now + 86_400, "UTC", capacity=1)
        events.respond(event.event_id, MEMBER, "going")
        suggestions = SuggestionStore(store)
        suggestions.update(GUILD, channel_id=GENERAL)
        idea = suggestions.create(GUILD, MEMBER, GENERAL, "Une soirée jeux chaque vendredi")
        suggestions.attach(idea.suggestion_id, "9002")
        suggestions.vote(idea.suggestion_id, OTHER, 1)
        birthdays = BirthdayStore(store)
        birthdays.update(GUILD, channel_id=GENERAL)
        birthdays.save(GUILD, MEMBER, Birthday(16, 1, 2000))
        birthdays.record_role(GUILD, MEMBER, "3005", now + 86_400)
        voices = TempVoiceStore(store)
        voices.update(GUILD, user_limit=4)
        voices.set_hubs(GUILD, ["2010"])
        voices.reserve(GUILD, "2010", MEMBER, 4)
        filled = [table for table in COMMUNITY_TABLES if self.count(table) > 0]
        self.assertGreaterEqual(len(filled), 15, filled)
        store.erase_guild(GUILD)
        self.assertEqual({table: self.count(table) for table in COMMUNITY_TABLES if self.count(table)}, {})
        self.assertEqual(store.guild_row_count(GUILD), 0)

    def count(self, table: str) -> int:
        row = self.world.db.one(f"SELECT COUNT(*) AS total FROM {table} WHERE guild_id = ?", (GUILD,))
        return 0 if row is None else int(row["total"])


class FunToolsErasure(unittest.TestCase):
    def setUp(self) -> None:
        self.world = World()

    def tearDown(self) -> None:
        self.world.close()

    def fill(self) -> None:
        store = self.world.store
        polls = PollStore(store)
        poll = polls.create(GUILD, GENERAL, CHIEF, "Pizza ce soir ?", ["Oui", "Non"], 3_600)
        polls.attach(poll.poll_id, "9100")
        polls.vote(poll.poll_id, MEMBER, 0)
        CustomStore(store).save(GUILD, CHIEF, "regles", "!regles", "Lisez le règlement {args}", None)
        themes = ThemeStore(store)
        deployment = themes.claim(GUILD, "communaute", CHIEF)
        themes.finish(deployment.deployment_id, "done", 3, 1, 0)
        stats = StatsStore(store)
        stats.set_category(GUILD, "2200")
        stats.add(GUILD, "2201", "members", None, "👥 • Membres : 6", 6)

    def test_every_new_table_cascades_from_the_guild_row(self) -> None:
        for table in V8_TABLES:
            self.assertIn(table, GUILD_TABLES)
            links = self.world.db.all(f"PRAGMA foreign_key_list({table})")
            self.assertTrue(any(str(link["table"]) == "guild_settings" and str(link["from"]) == "guild_id" and str(link["on_delete"]) == "CASCADE" for link in links), table)

    def test_erasing_the_guild_empties_the_new_rows(self) -> None:
        self.fill()
        self.assertEqual([table for table in V8_TABLES if self.count(table) == 0], [])
        self.world.store.erase_guild(GUILD)
        self.assertEqual({table: self.count(table) for table in V8_TABLES if self.count(table)}, {})
        self.assertEqual(self.world.store.guild_row_count(GUILD), 0)

    def test_the_thirty_day_purge_reaches_the_new_rows(self) -> None:
        self.fill()
        self.world.store.mark_left(GUILD)
        self.world.clock.advance(29 * DAY)
        self.assertEqual(self.world.store.purge_departed(), [])
        self.assertGreater(self.count("custom_commands"), 0)
        self.world.clock.advance(2 * DAY)
        self.assertEqual(self.world.store.purge_departed(), [GUILD])
        self.assertEqual({table: self.count(table) for table in V8_TABLES if self.count(table)}, {})

    def count(self, table: str) -> int:
        row = self.world.db.one(f"SELECT COUNT(*) AS total FROM {table} WHERE guild_id = ?", (GUILD,))
        return 0 if row is None else int(row["total"])


V9_GUILD_TABLES = ("companion_settings", "afk_mentions", "activity_counts", "voice_seconds", "companion_timers", "companion_reminders")


class CompanionErasure(unittest.TestCase):
    def setUp(self) -> None:
        self.world = World()
        self.companion = CompanionStore(self.world.store)

    def tearDown(self) -> None:
        self.world.close()

    def fill(self, user_id: str = MEMBER) -> None:
        companion = self.companion
        now = companion.now()
        companion.update(GUILD, notice_seconds=45)
        absence = companion.start_absence(user_id, "Réunion", None)
        companion.add_mention(user_id, absence.absence_id, GUILD, GENERAL, "9300", OTHER)
        companion.count_message(GUILD, GENERAL, user_id, now)
        companion.add_voice(GUILD, user_id, split_seconds(now - 120, now))
        companion.set_zone(user_id, "Europe/Paris")
        companion.set_rate(user_id, "EUR", "USD", 1.08)
        companion.start_timer(user_id, GUILD, GENERAL, "timer", "Thé", 300)
        companion.start_timer(user_id, None, None, "timer", "Pâtes", 600)
        companion.add_reminder(user_id, GUILD, GENERAL, "Appeler Léa", now + 3_600)
        companion.add_reminder(user_id, None, None, "Boire de l'eau", now + 600)
        self.world.db.execute("INSERT INTO echo_voice_days (user_id, day, seconds) VALUES (?, ?, 600)", (user_id, int(now) // DAY))

    def test_every_guild_table_cascades_from_the_guild_row(self) -> None:
        for table in V9_GUILD_TABLES:
            self.assertIn(table, GUILD_TABLES)
            links = self.world.db.all(f"PRAGMA foreign_key_list({table})")
            self.assertTrue(any(str(link["table"]) == "guild_settings" and str(link["from"]) == "guild_id" and str(link["on_delete"]) == "CASCADE" for link in links), table)

    def test_erasing_the_guild_keeps_only_personal_rows(self) -> None:
        self.fill()
        self.assertEqual([table for table in V9_GUILD_TABLES if self.count(table) == 0], [])
        self.world.store.erase_guild(GUILD)
        self.assertEqual({table: self.count(table) for table in V9_GUILD_TABLES if self.count(table)}, {})
        self.assertEqual(self.world.store.guild_row_count(GUILD), 0)
        self.assertEqual([timer.label for timer in self.companion.timers(MEMBER)], ["Pâtes"])
        self.assertEqual([entry.body for entry in self.companion.reminders(MEMBER)], ["Boire de l'eau"])
        self.assertEqual(self.companion.zone(MEMBER), "Europe/Paris")

    def test_the_thirty_day_purge_reaches_the_guild_rows(self) -> None:
        self.fill()
        self.world.store.mark_left(GUILD)
        self.world.clock.advance(29 * DAY)
        self.assertEqual(self.world.store.purge_departed(), [])
        self.assertGreater(self.count("activity_counts"), 0)
        self.world.clock.advance(2 * DAY)
        self.assertEqual(self.world.store.purge_departed(), [GUILD])
        self.assertEqual({table: self.count(table) for table in V9_GUILD_TABLES if self.count(table)}, {})

    def test_personal_erasure_removes_every_companion_row_of_one_person_only(self) -> None:
        self.fill(MEMBER)
        self.fill(OTHER)
        self.assertGreaterEqual(self.companion.user_row_count(MEMBER), 10)
        removed = self.companion.erase_user(MEMBER)
        self.assertGreaterEqual(removed, 10)
        self.assertEqual(self.companion.user_row_count(MEMBER), 0)
        for table in USER_TABLES:
            row = self.world.db.one(f"SELECT COUNT(*) AS total FROM {table} WHERE user_id = ?", (MEMBER,))
            self.assertEqual(0 if row is None else int(row["total"]), 0, table)
        self.assertGreaterEqual(self.companion.user_row_count(OTHER), 10)

    def test_retention_drops_old_activity_and_stale_absences(self) -> None:
        self.fill()
        self.world.clock.advance(31 * DAY)
        self.companion.purge()
        self.assertIsNone(self.companion.absence(MEMBER))
        self.assertGreater(self.count("activity_counts"), 0)
        self.world.clock.advance(5 * DAY)
        self.companion.purge()
        self.assertEqual(self.count("activity_counts"), 0)
        self.assertEqual(self.count("voice_seconds"), 0)
        self.assertEqual(self.count("afk_mentions"), 0)
        row = self.world.db.one("SELECT COUNT(*) AS total FROM echo_voice_days")
        self.assertEqual(0 if row is None else int(row["total"]), 0)
        self.assertEqual(self.companion.zone(MEMBER), "Europe/Paris")
        self.assertEqual(len(self.companion.rates(MEMBER)), 1)

    def count(self, table: str) -> int:
        row = self.world.db.one(f"SELECT COUNT(*) AS total FROM {table} WHERE guild_id = ?", (GUILD,))
        return 0 if row is None else int(row["total"])
