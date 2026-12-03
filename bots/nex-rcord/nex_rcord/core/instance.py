from __future__ import annotations

import os
import sys
from collections.abc import Mapping
from pathlib import Path
from typing import IO, Any, cast

EXIT_DUPLICATE = 3
EXIT_CONFIG = 2


class InstanceLocked(RuntimeError):
    pass


def _try_lock(handle: IO[str]) -> bool:
    if sys.platform == "win32":
        import msvcrt

        try:
            msvcrt.locking(handle.fileno(), msvcrt.LK_NBLCK, 1)
        except OSError:
            return False
        return True
    import fcntl

    try:
        fcntl.flock(handle.fileno(), fcntl.LOCK_EX | fcntl.LOCK_NB)
    except OSError:
        return False
    return True


def _unlock(handle: IO[str]) -> None:
    if sys.platform == "win32":
        import msvcrt

        try:
            handle.seek(0)
            msvcrt.locking(handle.fileno(), msvcrt.LK_UNLCK, 1)
        except OSError:
            return
        return
    import fcntl

    fcntl.flock(handle.fileno(), fcntl.LOCK_UN)


class DataDirLock:
    def __init__(self, path: Path) -> None:
        self.path = path
        self._handle: IO[str] | None = None

    @property
    def held(self) -> bool:
        return self._handle is not None

    def acquire(self) -> None:
        if self._handle is not None:
            return
        self.path.parent.mkdir(parents=True, exist_ok=True)
        handle = open(self.path, "a+", encoding="utf-8")
        handle.seek(0)
        if not _try_lock(handle):
            try:
                handle.seek(0)
                holder = handle.read().strip()
            except OSError:
                holder = ""
            handle.close()
            detail = f" (PID {holder})" if holder.isdigit() else ""
            raise InstanceLocked(
                f"Nex est déjà lancé sur cette machine avec le dossier de données {self.path.parent}{detail}. Arrêtez l’autre copie avant d’en lancer une nouvelle."
            )
        handle.seek(0)
        handle.truncate()
        handle.write(str(os.getpid()))
        handle.flush()
        self._handle = handle

    def release(self) -> None:
        handle = self._handle
        if handle is None:
            return
        self._handle = None
        try:
            _unlock(handle)
        finally:
            handle.close()


def ready_sessions(ready: object) -> int | None:
    if not isinstance(ready, Mapping):
        return None
    application: object = cast("Mapping[str, Any]", ready).get("application")
    if not isinstance(application, Mapping):
        return None
    sessions: object = cast("Mapping[str, Any]", application).get("sessions")
    if isinstance(sessions, bool) or not isinstance(sessions, int):
        return None
    return sessions


DUPLICATE_MESSAGE = (
    "Une autre copie de Nex tourne déjà avec ce jeton (sur cette machine ou ailleurs). "
    "Nex ne se lance qu’une fois par instance rcord : arrêtez l’autre copie, ou créez votre propre robot dans le Portail Développeur "
    "si vous voulez une copie indépendante. Après une coupure réseau brutale, attendez environ deux minutes que le serveur ferme l’ancienne session."
)
