from __future__ import annotations

from dataclasses import dataclass
from typing import Final, cast

from .community import Birthday
from .store import Store

SETTINGS_COLUMNS: Final = frozenset({"channel_id", "hour", "role_id", "message"})
MESSAGE_MAX: Final = 500
MESSAGE_VARIABLES: Final[tuple[str, ...]] = ("user", "age")
ROLE_ATTEMPTS_MAX: Final = 5
ROLE_RETRY: Final = 900


@dataclass(frozen=True)
class BirthdaySettings:
    guild_id: str
    channel_id: str | None = None
    hour: int = 9
    role_id: str | None = None
    message: str | None = None

    @property
    def active(self) -> bool:
        return self.channel_id is not None or self.role_id is not None


@dataclass(frozen=True)
class GrantedRole:
    guild_id: str
    user_id: str
    role_id: str
    remove_at: int
    attempts: int


class BirthdayStore:
    def __init__(self, store: Store) -> None:
        self.store = store
        self.db = store.db

    def settings(self, guild_id: str) -> BirthdaySettings:
        row = self.db.one("SELECT * FROM birthday_settings WHERE guild_id = ?", (guild_id,))
        if row is None:
            return BirthdaySettings(guild_id)
        return BirthdaySettings(guild_id, cast("str | None", row["channel_id"]), int(row["hour"]), cast("str | None", row["role_id"]), cast("str | None", row["message"]))

    def update(self, guild_id: str, **values: object) -> BirthdaySettings:
        unknown = set(values) - SETTINGS_COLUMNS
        if unknown:
            raise ValueError(f"unknown birthday_settings columns: {', '.join(sorted(unknown))}")
        columns = sorted(values)
        assignments = "".join(f"{column} = ?, " for column in columns)
        with self.db.transaction():
            self.store.ensure_guild(guild_id)
            self.db.execute("INSERT INTO birthday_settings (guild_id, updated_at) VALUES (?, ?) ON CONFLICT (guild_id) DO NOTHING", (guild_id, self.store.now()))
            self.db.execute(f"UPDATE birthday_settings SET {assignments}updated_at = ? WHERE guild_id = ?", (*[values[column] for column in columns], self.store.now(), guild_id))
        return self.settings(guild_id)

    def active_guilds(self) -> list[BirthdaySettings]:
        rows = self.db.all(
            "SELECT b.* FROM birthday_settings b JOIN guild_settings g ON g.guild_id = b.guild_id WHERE g.left_at IS NULL AND (b.channel_id IS NOT NULL OR b.role_id IS NOT NULL) ORDER BY b.guild_id"
        )
        return [BirthdaySettings(str(row["guild_id"]), cast("str | None", row["channel_id"]), int(row["hour"]), cast("str | None", row["role_id"]), cast("str | None", row["message"])) for row in rows]

    def save(self, guild_id: str, user_id: str, birthday: Birthday) -> None:
        with self.db.transaction():
            self.store.ensure_guild(guild_id)
            self.db.execute(
                "INSERT INTO birthdays (guild_id, user_id, month, day, year, updated_at) VALUES (?, ?, ?, ?, ?, ?)"
                " ON CONFLICT (guild_id, user_id) DO UPDATE SET month = excluded.month, day = excluded.day, year = excluded.year, updated_at = excluded.updated_at",
                (guild_id, user_id, birthday.month, birthday.day, birthday.year, self.store.now()),
            )

    def clear(self, guild_id: str, user_id: str) -> bool:
        return self.db.execute("DELETE FROM birthdays WHERE guild_id = ? AND user_id = ?", (guild_id, user_id)).rowcount > 0

    def get(self, guild_id: str, user_id: str) -> Birthday | None:
        row = self.db.one("SELECT day, month, year FROM birthdays WHERE guild_id = ? AND user_id = ?", (guild_id, user_id))
        return None if row is None else Birthday(int(row["day"]), int(row["month"]), None if row["year"] is None else int(row["year"]))

    def all_of(self, guild_id: str) -> list[tuple[str, Birthday]]:
        rows = self.db.all("SELECT user_id, day, month, year FROM birthdays WHERE guild_id = ? ORDER BY month, day, user_id", (guild_id,))
        return [(str(row["user_id"]), Birthday(int(row["day"]), int(row["month"]), None if row["year"] is None else int(row["year"]))) for row in rows]

    def claim_announcements(self, guild_id: str, user_ids: list[str], year: int) -> list[str]:
        claimed: list[str] = []
        with self.db.transaction():
            for user_id in user_ids:
                cursor = self.db.execute(
                    "INSERT INTO birthday_announcements (guild_id, user_id, year, announced_at) VALUES (?, ?, ?, ?) ON CONFLICT (guild_id, user_id, year) DO NOTHING",
                    (guild_id, user_id, year, self.store.now()),
                )
                if cursor.rowcount:
                    claimed.append(user_id)
        return claimed

    def announced(self, guild_id: str, user_id: str, year: int) -> bool:
        return self.db.one("SELECT 1 FROM birthday_announcements WHERE guild_id = ? AND user_id = ? AND year = ?", (guild_id, user_id, year)) is not None

    def record_role(self, guild_id: str, user_id: str, role_id: str, remove_at: int) -> None:
        now = self.store.now()
        with self.db.transaction():
            self.store.ensure_guild(guild_id)
            self.db.execute(
                "INSERT INTO birthday_roles (guild_id, user_id, role_id, granted_at, remove_at) VALUES (?, ?, ?, ?, ?)"
                " ON CONFLICT (guild_id, user_id, role_id) DO UPDATE SET remove_at = excluded.remove_at, attempts = 0",
                (guild_id, user_id, role_id, now, max(remove_at, now + 1)),
            )

    def due_roles(self, now: int) -> list[GrantedRole]:
        rows = self.db.all(
            "SELECT r.* FROM birthday_roles r JOIN guild_settings g ON g.guild_id = r.guild_id WHERE r.remove_at <= ? AND g.left_at IS NULL ORDER BY r.remove_at", (now,)
        )
        return [GrantedRole(str(row["guild_id"]), str(row["user_id"]), str(row["role_id"]), int(row["remove_at"]), int(row["attempts"])) for row in rows]

    def role_done(self, entry: GrantedRole) -> None:
        self.db.execute("DELETE FROM birthday_roles WHERE guild_id = ? AND user_id = ? AND role_id = ?", (entry.guild_id, entry.user_id, entry.role_id))

    def role_retry(self, entry: GrantedRole) -> None:
        if entry.attempts + 1 >= ROLE_ATTEMPTS_MAX:
            self.role_done(entry)
            return
        self.db.execute(
            "UPDATE birthday_roles SET attempts = attempts + 1, remove_at = ? WHERE guild_id = ? AND user_id = ? AND role_id = ?",
            (self.store.now() + ROLE_RETRY, entry.guild_id, entry.user_id, entry.role_id),
        )

    def held_roles(self, guild_id: str) -> list[GrantedRole]:
        rows = self.db.all("SELECT * FROM birthday_roles WHERE guild_id = ? ORDER BY remove_at", (guild_id,))
        return [GrantedRole(str(row["guild_id"]), str(row["user_id"]), str(row["role_id"]), int(row["remove_at"]), int(row["attempts"])) for row in rows]
