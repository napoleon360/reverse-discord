from __future__ import annotations

import hashlib
import io
import json
import shutil
import sqlite3
import tempfile
import unittest
from contextlib import redirect_stdout
from pathlib import Path

from nex_rcord import migrate_echo
from nex_rcord.core.db import Database
from nex_rcord.migrate_echo import ECHO_REMOVED_AT, EXIT_OK, EXIT_SOURCE, SourceError, earlier_copies, migrate, open_source

from .support import Clock, quiet_logger

NOW = 1_800_000_000
TODAY = NOW // 86_400
ECHO_SCHEMA = (
    "CREATE TABLE users (id INTEGER PRIMARY KEY)",
    "CREATE TABLE user_afk (user_id INTEGER PRIMARY KEY, reason TEXT NOT NULL DEFAULT '', since INTEGER NOT NULL, previous_status TEXT, until INTEGER, absence_id INTEGER NOT NULL DEFAULT 0, missed INTEGER NOT NULL DEFAULT 0)",
    "CREATE TABLE user_afk_mentions (user_id INTEGER NOT NULL, message_id INTEGER NOT NULL, absence_id INTEGER NOT NULL, guild_id INTEGER, channel_id INTEGER, dm_id INTEGER, author_id INTEGER NOT NULL, created_at INTEGER NOT NULL, closed_at INTEGER, PRIMARY KEY (user_id, message_id)) WITHOUT ROWID",
    "CREATE TABLE user_voice_stats (user_id INTEGER NOT NULL, day INTEGER NOT NULL, seconds INTEGER NOT NULL DEFAULT 0, PRIMARY KEY (user_id, day)) WITHOUT ROWID",
)

RCORD_MIGRATIONS = Path(__file__).resolve().parents[3] / "crates" / "rcord-db" / "migrations"


def rcord_database(path: Path, last: int) -> None:
    connection = sqlite3.connect(str(path))
    try:
        connection.execute("CREATE TABLE _sqlx_migrations (version BIGINT PRIMARY KEY, description TEXT NOT NULL, installed_on TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP, success BOOLEAN NOT NULL, checksum BLOB NOT NULL, execution_time BIGINT NOT NULL)")
        for script in sorted(RCORD_MIGRATIONS.glob("*.sql")):
            version = int(script.name.split("_", 1)[0])
            if version > last:
                continue
            connection.executescript(script.read_text(encoding="utf-8"))
            connection.execute("INSERT INTO _sqlx_migrations (version, description, success, checksum, execution_time) VALUES (?, ?, 1, x'00', 0)", (version, script.stem))
        connection.commit()
    finally:
        connection.close()


def digest(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


class MigrateEcho(unittest.TestCase):
    def setUp(self) -> None:
        self._temp = tempfile.TemporaryDirectory()
        self.folder = Path(self._temp.name)
        self.source = self.folder / "rcord.db"
        self.data = self.folder / "nex"
        self.clock = Clock(float(NOW))
        connection = sqlite3.connect(str(self.source))
        try:
            for statement in ECHO_SCHEMA:
                connection.execute(statement)
            connection.executemany(
                "INSERT INTO user_afk (user_id, reason, since, until, absence_id) VALUES (?, ?, ?, ?, ?)",
                [
                    (1004, "Au  cinéma", NOW - 600, None, 900_000_000_000_001),
                    (1005, "Rentré", NOW - 7_200, NOW - 60, 900_000_000_000_002),
                    (1006, "Réunion", NOW - 300, NOW + 3_600, 900_000_000_000_003),
                ],
            )
            connection.executemany(
                "INSERT INTO user_afk_mentions (user_id, message_id, absence_id, guild_id, channel_id, dm_id, author_id, created_at, closed_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
                [
                    (1004, 7001, 900_000_000_000_001, 1000, 2001, None, 1005, NOW - 500, None),
                    (1004, 7002, 900_000_000_000_001, None, None, 6000, 1005, NOW - 400, None),
                    (1004, 7003, 800_000_000_000_000, 1000, 2001, None, 1005, NOW - 90_000, NOW - 80_000),
                    (1006, 7004, 900_000_000_000_003, 1000, 2002, None, 1004, NOW - 200, None),
                ],
            )
            connection.executemany(
                "INSERT INTO user_voice_stats (user_id, day, seconds) VALUES (?, ?, ?)",
                [(1004, TODAY, 1_200), (1004, TODAY - 1, 90_000), (1004, TODAY - 40, 600), (1005, TODAY - 2, 0)],
            )
            connection.commit()
        finally:
            connection.close()

    def tearDown(self) -> None:
        self._temp.cleanup()

    def run_import(self, source: Path | None = None) -> migrate_echo.Report:
        return migrate(source or self.source, self.data, self.clock, quiet_logger())

    def nex(self) -> sqlite3.Connection:
        connection = sqlite3.connect(str(self.data / "nex.db"))
        connection.row_factory = sqlite3.Row
        return connection

    def test_absences_mentions_and_voice_days_are_copied_then_never_again(self) -> None:
        before = digest(self.source)
        first = self.run_import()
        self.assertEqual((first.absences, first.mentions, first.voice_days, first.expired, first.already), (2, 2, 2, 1, 0))
        self.assertEqual(digest(self.source), before)
        connection = self.nex()
        try:
            absences = {str(row["user_id"]): (row["reason"], row["until"], row["absence_id"]) for row in connection.execute("SELECT * FROM afk_status")}
            self.assertEqual(absences, {"1004": ("Au cinéma", None, 900_000_000_000_001), "1006": ("Réunion", NOW + 3_600, 900_000_000_000_003)})
            mentions = sorted((str(row["user_id"]), str(row["message_id"]), str(row["guild_id"])) for row in connection.execute("SELECT * FROM afk_mentions"))
            self.assertEqual(mentions, [("1004", "7001", "1000"), ("1006", "7004", "1000")])
            voice = sorted((str(row["user_id"]), int(row["day"]), int(row["seconds"])) for row in connection.execute("SELECT * FROM echo_voice_days"))
            self.assertEqual(voice, [("1004", TODAY - 1, 86_400), ("1004", TODAY, 1_200)])
            connection.execute("DELETE FROM afk_status WHERE user_id = '1004'")
            connection.commit()
        finally:
            connection.close()
        second = self.run_import()
        self.assertEqual((second.absences, second.mentions, second.voice_days, second.expired), (0, 0, 0, 0))
        self.assertEqual(second.already, first.absences + first.expired + first.voice_days)
        connection = self.nex()
        try:
            self.assertEqual([str(row["user_id"]) for row in connection.execute("SELECT user_id FROM afk_status")], ["1006"])
            self.assertEqual(connection.execute("SELECT COUNT(*) FROM echo_voice_days").fetchone()[0], 2)
        finally:
            connection.close()

    def test_days_already_counted_by_nex_are_not_added_twice(self) -> None:
        self.data.mkdir(parents=True)
        db = Database(self.data / "nex.db", self.data / "backups", clock=self.clock, logger=quiet_logger())
        db.open()
        try:
            db.execute("INSERT INTO guild_settings (guild_id, created_at, updated_at) VALUES ('1000', 0, 0)")
            db.execute("INSERT INTO voice_seconds (guild_id, user_id, slot, seconds) VALUES ('1000', '1004', ?, 300)", (TODAY * 86_400 // 900 + 4,))
        finally:
            db.close()
        report = self.run_import()
        self.assertEqual((report.voice_days, report.counted), (1, 1))
        connection = self.nex()
        try:
            self.assertEqual([int(row[0]) for row in connection.execute("SELECT day FROM echo_voice_days")], [TODAY - 1])
        finally:
            connection.close()
        again = self.run_import()
        self.assertEqual((again.voice_days, again.counted), (0, 0))

    def test_a_backup_is_taken_before_the_import(self) -> None:
        report = self.run_import()
        assert report.backup is not None
        self.assertTrue(report.backup.is_file())
        copy = sqlite3.connect(str(report.backup))
        try:
            self.assertEqual(copy.execute("SELECT COUNT(*) FROM afk_status").fetchone()[0], 0)
        finally:
            copy.close()

    def test_a_live_database_in_wal_mode_is_read_with_its_open_writer(self) -> None:
        writer = sqlite3.connect(str(self.source))
        try:
            self.assertEqual(writer.execute("PRAGMA journal_mode = WAL").fetchone()[0], "wal")
            writer.execute("PRAGMA wal_autocheckpoint = 0")
            writer.execute("INSERT INTO user_afk (user_id, reason, since, until, absence_id) VALUES (1007, 'En réunion', ?, NULL, 900000000000000007)", (NOW - 60,))
            writer.commit()
            self.assertTrue(Path(f"{self.source}-wal").is_file())
            report = self.run_import()
            self.assertEqual(report.absences, 3)
            writer.execute("UPDATE user_afk SET reason = 'Toujours là' WHERE user_id = 1007")
            writer.commit()
        finally:
            writer.close()
        connection = self.nex()
        try:
            self.assertEqual(connection.execute("SELECT reason FROM afk_status WHERE user_id = '1007'").fetchone()[0], "En réunion")
        finally:
            connection.close()

    def test_a_backup_of_rcord_db_is_accepted(self) -> None:
        saved = self.folder / "rcord-avant-j51d-2.db"
        shutil.copyfile(self.source, saved)
        report = self.run_import(saved)
        self.assertEqual(report.absences, 2)
        self.assertEqual(self.run_import().absences, 0)

    def test_an_open_absence_in_nex_is_kept(self) -> None:
        self.data.mkdir(parents=True)
        db = Database(self.data / "nex.db", self.data / "backups", clock=self.clock, logger=quiet_logger())
        db.open()
        try:
            db.execute("INSERT INTO afk_status (user_id, reason, since, until, absence_id) VALUES ('1004', 'Déjà absent dans Nex', ?, NULL, ?)", (NOW - 60, NOW - 60))
        finally:
            db.close()
        report = self.run_import()
        self.assertEqual((report.absences, report.kept), (1, 1))
        connection = self.nex()
        try:
            self.assertEqual(connection.execute("SELECT reason FROM afk_status WHERE user_id = '1004'").fetchone()[0], "Déjà absent dans Nex")
        finally:
            connection.close()

    def test_the_source_is_opened_read_only_and_checked(self) -> None:
        connection = open_source(self.source)
        try:
            with self.assertRaises(sqlite3.OperationalError):
                connection.execute("DELETE FROM user_afk")
        finally:
            connection.close()
        with self.assertRaises(SourceError):
            open_source(self.folder / "absent.db")
        other = self.folder / "autre.db"
        sqlite3.connect(str(other)).close()
        with self.assertRaises(SourceError):
            open_source(other)

    def test_the_command_line_reports_in_french(self) -> None:
        output = io.StringIO()
        with redirect_stdout(output):
            code = migrate_echo.main(["--source", str(self.source), "--data-dir", str(self.data)])
        self.assertEqual(code, EXIT_OK)
        self.assertIn("Absences en cours copiées :", output.getvalue())
        self.assertIn("Sauvegarde de nex.db prise avant l'import", output.getvalue())
        refused = io.StringIO()
        with redirect_stdout(refused):
            code = migrate_echo.main(["--source", str(self.folder / "absent.db"), "--data-dir", str(self.data)])
        self.assertEqual(code, EXIT_SOURCE)
        self.assertIn("Fichier introuvable", refused.getvalue())


@unittest.skipUnless(RCORD_MIGRATIONS.is_dir(), "the rcord-db migrations are read from the repository")
class MigrateEchoAfterRemoval(unittest.TestCase):
    def setUp(self) -> None:
        self._temp = tempfile.TemporaryDirectory()
        self.folder = Path(self._temp.name)
        self.instance = self.folder / "rcord-data"
        self.backups = self.instance / "backups"
        self.backups.mkdir(parents=True)
        self.data = self.folder / "nex"
        self.clock = Clock(float(NOW))
        self.before = self.folder / "rcord-0049.db"
        rcord_database(self.before, ECHO_REMOVED_AT - 1)
        connection = sqlite3.connect(str(self.before))
        try:
            connection.execute("INSERT INTO users (id, username, password_hash, presence_status) VALUES (1004, 'alice', 'hash', 'idle')")
            connection.execute("INSERT INTO user_afk (user_id, reason, since, previous_status, until, absence_id) VALUES (1004, 'Déjeuner', ?, 'online', ?, 31)", (NOW - 600, NOW + 3_600))
            connection.execute("INSERT INTO user_voice_stats (user_id, day, seconds) VALUES (1004, ?, 900)", (TODAY - 1,))
            connection.commit()
        finally:
            connection.close()

    def tearDown(self) -> None:
        self._temp.cleanup()

    def cli_backup(self, stamp: str, version: int) -> Path:
        folder = self.backups / f"rcord-{stamp}"
        folder.mkdir()
        shutil.copyfile(self.before, folder / "rcord.db")
        (folder / "manifest.json").write_text(json.dumps({"created_at": NOW, "schema_version": version, "files": 0, "database_bytes": 1}), encoding="utf-8")
        return folder

    def migrated(self) -> Path:
        database = self.instance / "rcord.db"
        shutil.copyfile(self.before, database)
        connection = sqlite3.connect(str(database))
        try:
            for script in sorted(RCORD_MIGRATIONS.glob("*.sql")):
                version = int(script.name.split("_", 1)[0])
                if version >= ECHO_REMOVED_AT:
                    connection.executescript(script.read_text(encoding="utf-8"))
                    connection.execute("INSERT INTO _sqlx_migrations (version, description, success, checksum, execution_time) VALUES (?, ?, 1, x'00', 0)", (version, script.stem))
            connection.commit()
            self.assertEqual(connection.execute("SELECT presence_status FROM users WHERE id = 1004").fetchone()[0], "online")
        finally:
            connection.close()
        return database

    def test_the_folder_written_by_rcord_cli_admin_backup_is_read(self) -> None:
        folder = self.cli_backup("20261205-120000000", ECHO_REMOVED_AT - 1)
        report = migrate(folder, self.data, self.clock, quiet_logger())
        self.assertEqual((report.absences, report.voice_days), (1, 1))
        self.assertEqual(migrate(folder / "rcord.db", self.data, self.clock, quiet_logger()).already, 2)

    def test_a_database_past_0050_points_to_the_copies_taken_before(self) -> None:
        database = self.migrated()
        with self.assertRaises(SourceError) as refused:
            open_source(database)
        self.assertIn("Aucune copie trouvée", str(refused.exception))
        self.assertIn("rcord-cli admin backup", str(refused.exception))
        automatic = self.backups / "pre-migration-0049-to-0050-1796493473000.db"
        shutil.copyfile(self.before, automatic)
        self.cli_backup("20261205-110000000", ECHO_REMOVED_AT - 1)
        self.cli_backup("20261206-090000000", ECHO_REMOVED_AT)
        (self.backups / "pre-migration-0050-to-0051-1796493473000.db").write_bytes(b"")
        copies = earlier_copies(database)
        self.assertEqual(sorted(path.name for path in copies), sorted([automatic.name, "rcord-20261205-110000000"]))
        with self.assertRaises(SourceError) as pointed:
            open_source(database)
        self.assertIn(f"{ECHO_REMOVED_AT:04d}", str(pointed.exception))
        self.assertIn(str(automatic), str(pointed.exception))
        report = migrate(automatic, self.data, self.clock, quiet_logger())
        self.assertEqual(report.absences, 1)

    def test_the_command_line_names_the_copy_to_use(self) -> None:
        database = self.migrated()
        automatic = self.backups / "pre-migration-0049-to-0050-1796493473000.db"
        shutil.copyfile(self.before, automatic)
        output = io.StringIO()
        with redirect_stdout(output):
            code = migrate_echo.main(["--source", str(database), "--data-dir", str(self.data)])
        self.assertEqual(code, EXIT_SOURCE)
        self.assertIn(str(automatic), output.getvalue())
        self.assertFalse((self.data / "nex.db").exists())
