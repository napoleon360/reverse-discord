from __future__ import annotations

import sqlite3
from collections.abc import Callable, Sequence
from dataclasses import dataclass
from typing import Final, Literal, cast

from rcord_bot.models import Role

from .errors import InvalidArgument
from .guilds import ChannelInfo
from .parsers import fold
from .store import Store

ItemKind = Literal["role", "category", "text", "voice"]
ChannelKind = Literal["text", "voice"]
HISTORY_SHOWN: Final = 5


@dataclass(frozen=True)
class ThemeRole:
    key: str
    color: int
    hoist: bool = False


@dataclass(frozen=True)
class ThemeChannel:
    key: str
    kind: ChannelKind = "text"
    read_only: bool = False


@dataclass(frozen=True)
class ThemeCategory:
    key: str
    channels: tuple[ThemeChannel, ...]


@dataclass(frozen=True)
class Theme:
    key: str
    emoji: str
    roles: tuple[ThemeRole, ...]
    categories: tuple[ThemeCategory, ...]
    staff: str

    @property
    def size(self) -> int:
        return len(self.roles) + sum(1 + len(category.channels) for category in self.categories)


_WELCOME = ThemeCategory("accueil", (ThemeChannel("bienvenue", read_only=True), ThemeChannel("reglement", read_only=True), ThemeChannel("annonces", read_only=True)))

THEMES: Final[dict[str, Theme]] = {
    "communaute": Theme(
        "communaute",
        "🏡",
        (ThemeRole("moderation", 0xE67E22, True), ThemeRole("animation", 0x9B59B6, True), ThemeRole("actif", 0x2ECC71), ThemeRole("nouveau", 0x95A5A6)),
        (
            _WELCOME,
            ThemeCategory("discussions", (ThemeChannel("general"), ThemeChannel("presentations"), ThemeChannel("medias"), ThemeChannel("idees"))),
            ThemeCategory("vocaux", (ThemeChannel("vocal", "voice"), ThemeChannel("detente", "voice"))),
        ),
        "moderation",
    ),
    "gaming": Theme(
        "gaming",
        "🎮",
        (ThemeRole("moderation", 0xE67E22, True), ThemeRole("streamer", 0x9146FF, True), ThemeRole("joueur", 0x3498DB), ThemeRole("tournois", 0xF1C40F)),
        (
            _WELCOME,
            ThemeCategory("jeux", (ThemeChannel("discussion_jeux"), ThemeChannel("groupe"), ThemeChannel("clips"), ThemeChannel("salon_tournois"))),
            ThemeCategory("vocaux", (ThemeChannel("partie_1", "voice"), ThemeChannel("partie_2", "voice"), ThemeChannel("detente", "voice"))),
        ),
        "moderation",
    ),
    "etudes": Theme(
        "etudes",
        "📚",
        (ThemeRole("mentor", 0x1ABC9C, True), ThemeRole("developpeur", 0x3498DB), ThemeRole("etudiant", 0x2ECC71)),
        (
            _WELCOME,
            ThemeCategory("entraide", (ThemeChannel("questions"), ThemeChannel("ressources"), ThemeChannel("projets"), ThemeChannel("relecture_code"))),
            ThemeCategory("vocaux", (ThemeChannel("salle_etude", "voice"), ThemeChannel("binome", "voice"))),
        ),
        "mentor",
    ),
}


def fold_name(text: str) -> str:
    return "".join(char for char in fold(text) if char.isalnum())


@dataclass(frozen=True)
class PlannedItem:
    kind: ItemKind
    key: str
    name: str
    category: str | None
    existing_id: str | None
    read_only: bool = False

    @property
    def exists(self) -> bool:
        return self.existing_id is not None


@dataclass(frozen=True)
class Plan:
    theme: Theme
    items: tuple[PlannedItem, ...]

    @property
    def to_create(self) -> list[PlannedItem]:
        return [item for item in self.items if not item.exists]

    @property
    def existing(self) -> list[PlannedItem]:
        return [item for item in self.items if item.exists]


Namer = Callable[[str, str], str]


def plan_theme(theme: Theme, namer: Namer, roles: Sequence[Role], channels: Sequence[ChannelInfo]) -> Plan:
    role_ids = {fold_name(entry["name"]): entry["id"] for entry in roles}
    channel_ids: dict[tuple[str, str], str] = {}
    for channel in channels:
        kind = channel.kind if channel.kind in ("category", "voice") else "text"
        channel_ids.setdefault((kind, fold_name(channel.name)), channel.channel_id)
    items: list[PlannedItem] = []
    for entry in theme.roles:
        name = namer("roles", entry.key)
        items.append(PlannedItem("role", entry.key, name, None, role_ids.get(fold_name(name))))
    for category in theme.categories:
        name = namer("categories", category.key)
        items.append(PlannedItem("category", category.key, name, None, channel_ids.get(("category", fold_name(name)))))
        for channel in category.channels:
            label = namer("channels", channel.key)
            items.append(PlannedItem(channel.kind, channel.key, label, category.key, channel_ids.get((channel.kind, fold_name(label))), channel.read_only))
    return Plan(theme, tuple(items))


@dataclass(frozen=True)
class Deployment:
    deployment_id: int
    guild_id: str
    theme: str
    actor_id: str
    status: str
    created: int
    skipped: int
    failed: int
    started_at: int
    finished_at: int | None


def _deployment(row: sqlite3.Row) -> Deployment:
    return Deployment(
        int(row["deployment_id"]),
        str(row["guild_id"]),
        str(row["theme"]),
        str(row["actor_id"]),
        str(row["status"]),
        int(row["created"]),
        int(row["skipped"]),
        int(row["failed"]),
        int(row["started_at"]),
        cast("int | None", row["finished_at"]),
    )


class ThemeStore:
    def __init__(self, store: Store) -> None:
        self.store = store
        self.db = store.db

    def claim(self, guild_id: str, theme: str, actor_id: str) -> Deployment:
        if theme not in THEMES:
            raise InvalidArgument("themes.unknown")
        with self.db.transaction():
            self.store.ensure_guild(guild_id)
            running = self.db.one("SELECT deployment_id FROM theme_deployments WHERE guild_id = ? AND status = 'running'", (guild_id,))
            if running is not None:
                raise InvalidArgument("themes.already_running")
            cursor = self.db.execute(
                "INSERT INTO theme_deployments (guild_id, theme, actor_id, status, started_at) VALUES (?, ?, ?, 'running', ?)",
                (guild_id, theme, actor_id, self.store.now()),
            )
        claimed = self.deployment(int(cursor.lastrowid or 0))
        assert claimed is not None
        return claimed

    def deployment(self, deployment_id: int) -> Deployment | None:
        row = self.db.one("SELECT * FROM theme_deployments WHERE deployment_id = ?", (deployment_id,))
        return None if row is None else _deployment(row)

    def running(self, guild_id: str) -> Deployment | None:
        row = self.db.one("SELECT * FROM theme_deployments WHERE guild_id = ? AND status = 'running'", (guild_id,))
        return None if row is None else _deployment(row)

    def finish(self, deployment_id: int, status: str, created: int, skipped: int, failed: int) -> Deployment:
        now = self.store.now()
        with self.db.transaction():
            self.db.execute(
                "UPDATE theme_deployments SET status = ?, created = ?, skipped = ?, failed = ?, finished_at = ? WHERE deployment_id = ? AND status = 'running'",
                (status, created, skipped, failed, now, deployment_id),
            )
            done = self.deployment(deployment_id)
            assert done is not None
            if status == "done":
                self.db.execute(
                    "INSERT INTO guild_themes (guild_id, theme, deployment_id, applied_by, applied_at) VALUES (?, ?, ?, ?, ?) ON CONFLICT (guild_id) DO UPDATE SET theme = excluded.theme, deployment_id = excluded.deployment_id, applied_by = excluded.applied_by, applied_at = excluded.applied_at",
                    (done.guild_id, done.theme, deployment_id, done.actor_id, now),
                )
        return done

    def interrupt_stale(self) -> int:
        return self.db.execute("UPDATE theme_deployments SET status = 'interrupted', finished_at = ? WHERE status = 'running'", (self.store.now(),)).rowcount

    def active(self, guild_id: str) -> tuple[str, int] | None:
        row = self.db.one("SELECT theme, applied_at FROM guild_themes WHERE guild_id = ?", (guild_id,))
        return None if row is None else (str(row["theme"]), int(row["applied_at"]))

    def history(self, guild_id: str, limit: int = HISTORY_SHOWN) -> list[Deployment]:
        rows = self.db.all("SELECT * FROM theme_deployments WHERE guild_id = ? ORDER BY deployment_id DESC LIMIT ?", (guild_id, limit))
        return [_deployment(row) for row in rows]
