from __future__ import annotations

import logging
import sqlite3
import time
from collections.abc import Callable, Generator, Sequence
from contextlib import contextmanager
from pathlib import Path
from typing import Any

from .backup import copy_database, stamp
from .migrations import MIGRATIONS, Migration

Params = Sequence[Any]


class DatabaseError(RuntimeError):
    pass


class Database:
    def __init__(
        self,
        path: Path,
        backups: Path,
        *,
        migrations: Sequence[Migration] = MIGRATIONS,
        clock: Callable[[], float] = time.time,
        logger: logging.Logger | None = None,
    ) -> None:
        self.path = path
        self.backups = backups
        self._migrations = tuple(sorted(migrations, key=lambda migration: migration.version))
        self._clock = clock
        self._log = logger or logging.getLogger("nex.db")
        self._conn: sqlite3.Connection | None = None
        self._depth = 0
        self.migration_backup: Path | None = None

    @property
    def conn(self) -> sqlite3.Connection:
        if self._conn is None:
            raise DatabaseError("the database is not open")
        return self._conn

    @property
    def is_open(self) -> bool:
        return self._conn is not None

    @property
    def latest(self) -> int:
        return self._migrations[-1].version if self._migrations else 0

    def open(self) -> None:
        if self._conn is not None:
            return
        self.path.parent.mkdir(parents=True, exist_ok=True)
        connection = sqlite3.connect(str(self.path), isolation_level=None, timeout=30, check_same_thread=False)
        connection.row_factory = sqlite3.Row
        mode = connection.execute("PRAGMA journal_mode=WAL").fetchone()
        if mode is None or str(mode[0]).lower() != "wal":
            connection.close()
            raise DatabaseError(f"SQLite refused WAL mode for {self.path}")
        connection.execute("PRAGMA foreign_keys=ON")
        connection.execute("PRAGMA synchronous=NORMAL")
        connection.execute("PRAGMA busy_timeout=30000")
        self._conn = connection
        try:
            self.migrate()
        except BaseException:
            self.close()
            raise

    @property
    def version(self) -> int:
        row = self.conn.execute("PRAGMA user_version").fetchone()
        return 0 if row is None else int(row[0])

    def pragma(self, name: str) -> object:
        row = self.conn.execute(f"PRAGMA {name}").fetchone()
        return None if row is None else row[0]

    def migrate(self) -> list[int]:
        current = self.version
        if current > self.latest:
            raise DatabaseError(f"the database is at schema v{current}, newer than this Nex (v{self.latest}): update Nex")
        pending = [migration for migration in self._migrations if migration.version > current]
        if not pending:
            return []
        if current > 0:
            self.backups.mkdir(parents=True, exist_ok=True)
            target = self.backups / f"pre-migration-v{current}-to-v{pending[-1].version}-{stamp(self._clock())}.db"
            copy_database(self.conn, target)
            self.migration_backup = target
            self._log.info("database copied to %s before migrating", target.name)
        applied: list[int] = []
        for migration in pending:
            with self.transaction():
                for statement in migration.statements:
                    self.conn.execute(statement)
                self.conn.execute(f"PRAGMA user_version = {int(migration.version)}")
            applied.append(migration.version)
            self._log.info("database migrated to schema v%d (%s)", migration.version, migration.name)
        return applied

    @contextmanager
    def transaction(self) -> Generator[sqlite3.Connection, None, None]:
        connection = self.conn
        if self._depth == 0:
            connection.execute("BEGIN IMMEDIATE")
        else:
            connection.execute(f"SAVEPOINT nex_{self._depth}")
        self._depth += 1
        try:
            yield connection
        except BaseException:
            self._depth -= 1
            if self._depth == 0:
                connection.execute("ROLLBACK")
            else:
                connection.execute(f"ROLLBACK TO nex_{self._depth}")
                connection.execute(f"RELEASE nex_{self._depth}")
            raise
        self._depth -= 1
        if self._depth == 0:
            connection.execute("COMMIT")
        else:
            connection.execute(f"RELEASE nex_{self._depth}")

    def execute(self, sql: str, params: Params = ()) -> sqlite3.Cursor:
        return self.conn.execute(sql, tuple(params))

    def one(self, sql: str, params: Params = ()) -> sqlite3.Row | None:
        row: sqlite3.Row | None = self.conn.execute(sql, tuple(params)).fetchone()
        return row

    def all(self, sql: str, params: Params = ()) -> list[sqlite3.Row]:
        rows: list[sqlite3.Row] = self.conn.execute(sql, tuple(params)).fetchall()
        return rows

    def integrity(self) -> str:
        return str(self.pragma("integrity_check"))

    def close(self) -> None:
        connection = self._conn
        if connection is None:
            return
        try:
            connection.execute("PRAGMA optimize")
        except sqlite3.Error as error:
            self._log.warning("PRAGMA optimize failed: %s", error)
        connection.close()
        self._conn = None
        self._depth = 0
