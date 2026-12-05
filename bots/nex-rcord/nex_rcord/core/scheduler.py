from __future__ import annotations

import asyncio
import logging
import time
from collections.abc import Callable
from pathlib import Path

from .backup import hot_backup, last_backup_at, rotate
from .sanctions import Sanctions
from .store import RETENTION_DAYS, Store

TICK_SECONDS = 30.0
PURGE_EVERY = 86_400


class Scheduler:
    def __init__(
        self,
        store: Store,
        sanctions: Sanctions,
        database: Path,
        backups: Path,
        *,
        backup_hours: int = 24,
        clock: Callable[[], float] = time.time,
        logger: logging.Logger | None = None,
    ) -> None:
        self.store = store
        self.sanctions = sanctions
        self.database = database
        self.backups = backups
        self.backup_every = backup_hours * 3_600
        self._clock = clock
        self._log = logger or logging.getLogger("nex.scheduler")
        self._backup: asyncio.Task[Path] | None = None
        self._last_purge = 0.0
        self.last_backup: float | None = last_backup_at(backups)

    async def tick(self) -> None:
        now = self._clock()
        try:
            lifted = await self.sanctions.expire_temp_bans()
            if lifted:
                self._log.info("%d temporary ban(s) lifted", len(lifted))
        except Exception:
            self._log.exception("lifting temporary bans failed")
        if self.last_backup is None or now - self.last_backup >= self.backup_every:
            try:
                await self.backup()
            except Exception:
                self._log.exception("the scheduled backup failed")
        if now - self._last_purge >= PURGE_EVERY:
            self._last_purge = now
            try:
                purged = self.store.purge_departed(RETENTION_DAYS)
                if purged:
                    self._log.info("data of %d server(s) left more than %d days ago erased", len(purged), RETENTION_DAYS)
            except Exception:
                self._log.exception("purging departed servers failed")

    async def backup(self) -> Path:
        running = self._backup
        if running is not None and not running.done():
            return await asyncio.shield(running)
        now = self._clock()
        task = asyncio.get_running_loop().create_task(asyncio.to_thread(hot_backup, self.database, self.backups, now))
        self._backup = task
        try:
            written = await asyncio.shield(task)
        finally:
            if task.done():
                self._backup = None
        removed = rotate(self.backups, now)
        self.last_backup = now
        self._log.info("backup written to %s, %d old backup(s) removed", written.name, len(removed))
        return written

    async def drain(self) -> None:
        task = self._backup
        if task is not None and not task.done():
            self._log.info("waiting for the running backup to finish")
            try:
                await task
            except Exception:
                self._log.exception("the running backup failed while stopping")

    async def run(self, stop: asyncio.Event) -> None:
        while not stop.is_set():
            await self.tick()
            try:
                await asyncio.wait_for(stop.wait(), TICK_SECONDS)
            except asyncio.TimeoutError:
                continue
