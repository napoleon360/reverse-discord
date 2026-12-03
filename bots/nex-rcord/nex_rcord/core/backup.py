from __future__ import annotations

import calendar
import os
import re
import sqlite3
import time
from dataclasses import dataclass
from pathlib import Path

KEEP_DAYS = 7
_NAME = re.compile(r"nex-(\d{8}-\d{6})\.db")


class BackupError(RuntimeError):
    pass


@dataclass(frozen=True)
class BackupFile:
    path: Path
    taken_at: float


def stamp(now: float) -> str:
    return time.strftime("%Y%m%d-%H%M%S", time.gmtime(now))


def _taken_at(name: str) -> float | None:
    matched = _NAME.fullmatch(name)
    if matched is None:
        return None
    return float(calendar.timegm(time.strptime(matched.group(1), "%Y%m%d-%H%M%S")))


def list_backups(folder: Path) -> list[BackupFile]:
    if not folder.is_dir():
        return []
    found: list[BackupFile] = []
    for entry in folder.iterdir():
        taken = _taken_at(entry.name)
        if taken is not None and entry.is_file():
            found.append(BackupFile(entry, taken))
    return sorted(found, key=lambda backup: backup.taken_at)


def copy_database(source: sqlite3.Connection, target: Path) -> None:
    part = target.with_name(target.name + ".part")
    if part.exists():
        part.unlink()
    destination = sqlite3.connect(str(part))
    try:
        source.backup(destination)
        verdict = destination.execute("PRAGMA integrity_check").fetchone()
        if verdict is None or verdict[0] != "ok":
            raise BackupError(f"integrity_check failed on {part.name}: {verdict!r}")
    except BaseException:
        destination.close()
        part.unlink(missing_ok=True)
        raise
    destination.close()
    os.replace(part, target)


def hot_backup(database: Path, folder: Path, now: float) -> Path:
    folder.mkdir(parents=True, exist_ok=True)
    target = folder / f"nex-{stamp(now)}.db"
    source = sqlite3.connect(str(database), timeout=30)
    try:
        copy_database(source, target)
    finally:
        source.close()
    return target


def rotate(folder: Path, now: float, keep_days: int = KEEP_DAYS) -> list[Path]:
    backups = list_backups(folder)
    if not backups:
        return []
    newest = backups[-1]
    horizon = now - keep_days * 86_400
    removed: list[Path] = []
    for backup in backups:
        if backup is newest or backup.taken_at >= horizon:
            continue
        backup.path.unlink(missing_ok=True)
        removed.append(backup.path)
    return removed


def last_backup_at(folder: Path) -> float | None:
    backups = list_backups(folder)
    return backups[-1].taken_at if backups else None
