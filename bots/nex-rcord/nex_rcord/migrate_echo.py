from __future__ import annotations

import argparse
import json
import logging
import os
import re
import sqlite3
import sys
import time
from collections.abc import Callable, Mapping, Sequence
from dataclasses import dataclass
from pathlib import Path
from typing import Final, cast

from .core.backup import hot_backup
from .core.companion import AFK_REASON_MAX, SLOT_SECONDS
from .core.companion_store import KEEP_DAYS, CompanionStore
from .core.config import merged_environment
from .core.db import Database, DatabaseError
from .core.store import Store

SOURCE: Final = "echo"
EXIT_OK: Final = 0
EXIT_SOURCE: Final = 2
EXIT_TARGET: Final = 3
DAY: Final = 86_400
ECHO_TABLES: Final = frozenset({"user_afk", "user_afk_mentions", "user_voice_stats"})
ECHO_REMOVED_AT: Final = 50
DATABASE_FILE: Final = "rcord.db"
MANIFEST_FILE: Final = "manifest.json"
BACKUP_FOLDER: Final = "backups"
PRE_MIGRATION: Final = re.compile(r"^pre-migration-(\d{4})-to-(\d{4})-\d+\.db$")
SHOWN_COPIES: Final = 3


class SourceError(Exception):
    pass


@dataclass
class Report:
    absences: int = 0
    mentions: int = 0
    voice_days: int = 0
    already: int = 0
    expired: int = 0
    kept: int = 0
    counted: int = 0
    backup: Path | None = None

    def lines(self) -> list[str]:
        written = [
            f"Absences en cours copiées : {self.absences}",
            f"Mentions de salon copiées : {self.mentions}",
            f"Jours de temps vocal copiés : {self.voice_days}",
            f"Lignes déjà importées lors d'un passage précédent : {self.already}",
            f"Absences terminées, non copiées : {self.expired}",
            f"Absences déjà ouvertes dans Nex, gardées telles quelles : {self.kept}",
            f"Jours de temps vocal déjà comptés par Nex, non copiés : {self.counted}",
            "Non copiés : minuteurs et taux de change (gardés par le navigateur de chaque appareil), réglages de l'IA (restent dans l'instance, Nex les lit par l'API), nombre de messages (Nex compte à partir de son arrivée).",
        ]
        if self.backup is not None:
            written.append(f"Sauvegarde de nex.db prise avant l'import : {self.backup}")
        return written


def source_file(path: Path) -> Path:
    if path.is_dir():
        inner = path / DATABASE_FILE
        if not inner.is_file():
            raise SourceError(f"Ce dossier ne contient pas de {DATABASE_FILE} : {path}")
        return inner
    if not path.is_file():
        raise SourceError(f"Fichier introuvable : {path}")
    return path


def manifest_version(folder: Path) -> int | None:
    try:
        loaded: object = json.loads((folder / MANIFEST_FILE).read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return None
    if not isinstance(loaded, dict):
        return None
    version = cast("dict[str, object]", loaded).get("schema_version")
    return version if isinstance(version, int) and not isinstance(version, bool) else None


def earlier_copies(database: Path) -> list[Path]:
    folder = database.parent / BACKUP_FOLDER
    found: list[tuple[float, Path]] = []
    try:
        entries = list(folder.iterdir())
    except OSError:
        return []
    for entry in entries:
        try:
            matched = PRE_MIGRATION.match(entry.name)
            if matched is not None and entry.is_file() and int(matched.group(1)) < ECHO_REMOVED_AT <= int(matched.group(2)):
                found.append((entry.stat().st_mtime, entry))
                continue
            version = manifest_version(entry) if entry.is_dir() and (entry / DATABASE_FILE).is_file() else None
            if version is not None and version < ECHO_REMOVED_AT:
                found.append((entry.stat().st_mtime, entry))
        except OSError:
            continue
    return [path for _, path in sorted(found, reverse=True)]


def schema_version(connection: sqlite3.Connection, tables: set[str]) -> int | None:
    if "_sqlx_migrations" not in tables:
        return None
    row = connection.execute("SELECT MAX(version) FROM _sqlx_migrations").fetchone()
    return None if row is None or row[0] is None else int(row[0])


def already_migrated(database: Path, version: int) -> str:
    copies = earlier_copies(database)
    head = f"Cette base rcord est au schéma {version:04d} : depuis la migration {ECHO_REMOVED_AT:04d}, les tables d'Echo n'y sont plus. Indiquez la copie prise avant la mise à jour."
    if not copies:
        return f"{head} Aucune copie trouvée dans {database.parent / BACKUP_FOLDER} : utilisez la sauvegarde faite avec « rcord-cli admin backup » avant la mise à jour."
    listed = " ; ".join(str(path) for path in copies[:SHOWN_COPIES])
    return f"{head} Copies trouvées, la plus récente d'abord : {listed}"


def open_source(path: Path) -> sqlite3.Connection:
    database = source_file(path)
    try:
        connection = sqlite3.connect(f"{database.resolve().as_uri()}?mode=ro", uri=True, timeout=30)
        connection.row_factory = sqlite3.Row
        tables = _tables(connection)
        version = schema_version(connection, tables)
    except sqlite3.DatabaseError as error:
        raise SourceError(f"Ce fichier n'est pas une base SQLite lisible : {error}") from error
    if not tables & ECHO_TABLES:
        connection.close()
        if version is not None and version >= ECHO_REMOVED_AT:
            raise SourceError(already_migrated(database, version))
        raise SourceError("Ce fichier n'est pas une base rcord contenant les données d'Echo (tables user_afk ou user_voice_stats absentes).")
    return connection


def _tables(source: sqlite3.Connection) -> set[str]:
    return {str(row[0]) for row in source.execute("SELECT name FROM sqlite_master WHERE type = 'table'")}


def _columns(source: sqlite3.Connection, table: str) -> set[str]:
    return {str(row[1]) for row in source.execute(f"PRAGMA table_info({table})")}


def _absences(source: sqlite3.Connection) -> list[sqlite3.Row]:
    if "user_afk" not in _tables(source):
        return []
    columns = _columns(source, "user_afk")
    until = "until" if "until" in columns else "NULL"
    absence = "absence_id" if "absence_id" in columns else "since"
    return source.execute(f"SELECT user_id, reason, since, {until} AS until, {absence} AS absence_id FROM user_afk ORDER BY user_id").fetchall()


def _mentions(source: sqlite3.Connection, user_id: object, absence_id: object) -> list[sqlite3.Row]:
    if "user_afk_mentions" not in _tables(source):
        return []
    return source.execute(
        "SELECT message_id, guild_id, channel_id, author_id, created_at FROM user_afk_mentions WHERE user_id = ? AND absence_id = ? AND guild_id IS NOT NULL AND closed_at IS NULL ORDER BY message_id",
        (user_id, absence_id),
    ).fetchall()


def _voice(source: sqlite3.Connection, first_day: int) -> list[sqlite3.Row]:
    if "user_voice_stats" not in _tables(source):
        return []
    return source.execute("SELECT user_id, day, seconds FROM user_voice_stats WHERE day >= ? AND seconds > 0 ORDER BY user_id, day", (first_day,)).fetchall()


def first_counted_days(db: Database) -> dict[str, int]:
    rows = db.all("SELECT user_id, MIN(slot) AS first FROM voice_seconds GROUP BY user_id")
    return {str(row["user_id"]): int(row["first"]) * SLOT_SECONDS // DAY for row in rows}


def import_echo(source: sqlite3.Connection, store: Store) -> Report:
    report = Report()
    companion = CompanionStore(store)
    db = store.db
    now = store.now()
    counted_from = first_counted_days(db)
    with db.transaction():
        for row in _absences(source):
            user_id = str(row["user_id"])
            absence_id = int(row["absence_id"])
            item = f"afk:{user_id}:{absence_id}"
            if companion.imported(SOURCE, item):
                report.already += 1
                continue
            companion.mark_imported(SOURCE, item)
            since = int(row["since"])
            until = None if row["until"] is None else int(row["until"])
            if until is not None and (until <= now or until <= since):
                report.expired += 1
                continue
            if companion.absence(user_id) is not None:
                report.kept += 1
                continue
            reason = " ".join(str(row["reason"] or "").split())[:AFK_REASON_MAX]
            db.execute("INSERT INTO afk_status (user_id, reason, since, until, absence_id) VALUES (?, ?, ?, ?, ?)", (user_id, reason, since, until, absence_id))
            report.absences += 1
            for mention in _mentions(source, row["user_id"], row["absence_id"]):
                if companion.add_mention(user_id, absence_id, str(mention["guild_id"]), str(mention["channel_id"]), str(mention["message_id"]), str(mention["author_id"]), int(mention["created_at"])):
                    report.mentions += 1
        for row in _voice(source, now // DAY - KEEP_DAYS):
            user_id, day = str(row["user_id"]), int(row["day"])
            item = f"voice:{user_id}:{day}"
            if companion.imported(SOURCE, item):
                report.already += 1
                continue
            companion.mark_imported(SOURCE, item)
            first = counted_from.get(user_id)
            if first is not None and day >= first:
                report.counted += 1
                continue
            db.execute("INSERT INTO echo_voice_days (user_id, day, seconds) VALUES (?, ?, ?) ON CONFLICT (user_id, day) DO NOTHING", (user_id, day, min(DAY, int(row["seconds"]))))
            report.voice_days += 1
    return report


def migrate(source_path: Path, data_dir: Path, clock: Callable[[], float] = time.time, logger: logging.Logger | None = None) -> Report:
    log = logger or logging.getLogger("nex.migrate_echo")
    source = open_source(source_path)
    try:
        data_dir.mkdir(parents=True, exist_ok=True)
        database = data_dir / "nex.db"
        backups = data_dir / "backups"
        db = Database(database, backups, clock=clock, logger=log)
        db.open()
        try:
            backup = hot_backup(database, backups, clock())
            report = import_echo(source, Store(db, clock))
            report.backup = backup
            return report
        finally:
            db.close()
    finally:
        source.close()


def parse(argv: Sequence[str], environ: Mapping[str, str], cwd: Path) -> argparse.Namespace:
    parser = argparse.ArgumentParser(prog="python -m nex_rcord migrate-echo", description="Copie dans Nex les absences, mentions et temps vocal laissés par Echo dans rcord.db.")
    parser.add_argument("--source", required=True, type=Path, help="rcord.db d'avant la migration 0050, copie backups/pre-migration-*.db ou dossier de « rcord-cli admin backup », ouvert en lecture seule")
    parser.add_argument("--data-dir", type=Path, default=None, help="dossier de données de Nex (NEX_DATA_DIR, sinon ./data)")
    arguments = parser.parse_args(list(argv))
    if arguments.data_dir is None:
        configured = environ.get("NEX_DATA_DIR", "").strip()
        arguments.data_dir = Path(configured) if configured else cwd / "data"
    if not arguments.data_dir.is_absolute():
        arguments.data_dir = cwd / arguments.data_dir
    return arguments


def say(text: str) -> None:
    sys.stdout.write(text + "\n")
    sys.stdout.flush()


def main(argv: Sequence[str]) -> int:
    cwd = Path.cwd()
    arguments = parse(argv, merged_environment(os.environ, cwd), cwd)
    source: Path = arguments.source
    data_dir: Path = arguments.data_dir
    try:
        report = migrate(source, data_dir)
    except SourceError as error:
        say(f"Import refusé : {error}")
        return EXIT_SOURCE
    except (DatabaseError, sqlite3.Error, OSError) as error:
        say(f"Import impossible dans {data_dir} : {error}")
        return EXIT_TARGET
    say(f"Import des données d'Echo depuis {source} vers {data_dir / 'nex.db'} :")
    for line in report.lines():
        say(f"- {line}")
    return EXIT_OK
