from __future__ import annotations

import sqlite3
from dataclasses import dataclass
from typing import cast

from .automod import RuleConfig
from .migrations import AUTOMOD_RULES
from .store import Store

SECURITY_COLUMNS: frozenset[str] = frozenset(
    {
        "raid_enabled",
        "raid_joins",
        "raid_window_secs",
        "raid_unlock_minutes",
        "account_age_days",
        "young_action",
        "quarantine_role_id",
        "nuke_enabled",
        "nuke_threshold",
        "nuke_window_secs",
        "nuke_cursor",
        "captcha_enabled",
        "captcha_channel_id",
        "captcha_unverified_role_id",
        "captcha_verified_role_id",
        "captcha_text_alt",
        "captcha_attempts",
    }
)
COUNTERS: frozenset[str] = frozenset({"captcha_passed", "captcha_failed", "captcha_kicked"})


@dataclass(frozen=True)
class SecuritySettings:
    guild_id: str
    raid_enabled: bool = False
    raid_joins: int = 10
    raid_window_secs: int = 5
    raid_unlock_minutes: int = 10
    account_age_days: int = 0
    young_action: str = "kick"
    quarantine_role_id: str | None = None
    nuke_enabled: bool = False
    nuke_threshold: int = 4
    nuke_window_secs: int = 30
    nuke_cursor: str | None = None
    captcha_enabled: bool = False
    captcha_channel_id: str | None = None
    captcha_unverified_role_id: str | None = None
    captcha_verified_role_id: str | None = None
    captcha_text_alt: bool = True
    captcha_attempts: int = 3
    captcha_passed: int = 0
    captcha_failed: int = 0
    captcha_kicked: int = 0


@dataclass(frozen=True)
class Challenge:
    guild_id: str
    user_id: str
    kind: str
    answer_digest: str
    salt: str
    expires_at: int
    attempts: int
    alt_used: bool
    channel_id: str
    message_id: str | None
    created_at: int
    question: str | None = None


@dataclass(frozen=True)
class Lockdown:
    guild_id: str
    started_at: int
    until_at: int
    channels: int


def _optional(raw: object) -> str | None:
    return None if raw is None else str(raw)


def _settings(guild_id: str, row: sqlite3.Row | None) -> SecuritySettings:
    if row is None:
        return SecuritySettings(guild_id)
    return SecuritySettings(
        guild_id,
        raid_enabled=bool(row["raid_enabled"]),
        raid_joins=int(row["raid_joins"]),
        raid_window_secs=int(row["raid_window_secs"]),
        raid_unlock_minutes=int(row["raid_unlock_minutes"]),
        account_age_days=int(row["account_age_days"]),
        young_action=str(row["young_action"]),
        quarantine_role_id=_optional(row["quarantine_role_id"]),
        nuke_enabled=bool(row["nuke_enabled"]),
        nuke_threshold=int(row["nuke_threshold"]),
        nuke_window_secs=int(row["nuke_window_secs"]),
        nuke_cursor=_optional(row["nuke_cursor"]),
        captcha_enabled=bool(row["captcha_enabled"]),
        captcha_channel_id=_optional(row["captcha_channel_id"]),
        captcha_unverified_role_id=_optional(row["captcha_unverified_role_id"]),
        captcha_verified_role_id=_optional(row["captcha_verified_role_id"]),
        captcha_text_alt=bool(row["captcha_text_alt"]),
        captcha_attempts=int(row["captcha_attempts"]),
        captcha_passed=int(row["captcha_passed"]),
        captcha_failed=int(row["captcha_failed"]),
        captcha_kicked=int(row["captcha_kicked"]),
    )


def _challenge(row: sqlite3.Row) -> Challenge:
    return Challenge(
        str(row["guild_id"]),
        str(row["user_id"]),
        str(row["kind"]),
        str(row["answer_digest"]),
        str(row["salt"]),
        int(row["expires_at"]),
        int(row["attempts"]),
        bool(row["alt_used"]),
        str(row["channel_id"]),
        cast("str | None", row["message_id"]),
        int(row["created_at"]),
        cast("str | None", row["question"]),
    )


class SecurityStore:
    def __init__(self, store: Store) -> None:
        self.store = store
        self.db = store.db

    def automod(self, guild_id: str) -> dict[str, RuleConfig]:
        rows = {str(row["rule"]): row for row in self.db.all("SELECT * FROM automod_rules WHERE guild_id = ?", (guild_id,))}
        exemptions: dict[str, tuple[set[str], set[str]]] = {rule: (set(), set()) for rule in AUTOMOD_RULES}
        for row in self.db.all("SELECT rule, kind, target_id FROM automod_exemptions WHERE guild_id = ?", (guild_id,)):
            channels, roles = exemptions[str(row["rule"])]
            (channels if row["kind"] == "channel" else roles).add(str(row["target_id"]))
        entries: dict[str, list[str]] = {rule: [] for rule in AUTOMOD_RULES}
        for row in self.db.all("SELECT rule, value FROM automod_entries WHERE guild_id = ? ORDER BY rowid", (guild_id,)):
            entries[str(row["rule"])].append(str(row["value"]))
        configs: dict[str, RuleConfig] = {}
        for rule in AUTOMOD_RULES:
            row = rows.get(rule)
            channels, roles = exemptions[rule]
            base = RuleConfig.default(rule)
            if row is not None:
                base = RuleConfig(
                    rule,
                    bool(row["enabled"]),
                    str(row["action"]),
                    int(row["timeout_secs"]),
                    int(row["limit_value"]),
                    int(row["window_secs"]),
                    int(row["percent"]),
                    bool(row["exempt_moderators"]),
                    bool(row["log"]),
                )
            configs[rule] = RuleConfig(
                rule,
                base.enabled,
                base.action,
                base.timeout_secs,
                base.limit,
                base.window,
                base.percent,
                base.exempt_moderators,
                base.log,
                frozenset(channels),
                frozenset(roles),
                tuple(entries[rule]),
            )
        return configs

    def rule(self, guild_id: str, rule: str) -> RuleConfig:
        return self.automod(guild_id)[rule]

    def enabled_rules(self, guild_id: str) -> int:
        row = self.db.one("SELECT COUNT(*) AS total FROM automod_rules WHERE guild_id = ? AND enabled = 1", (guild_id,))
        return 0 if row is None else int(row["total"])

    def save_rule(self, guild_id: str, config: RuleConfig) -> RuleConfig:
        with self.db.transaction():
            self.store.ensure_guild(guild_id)
            self.db.execute(
                "INSERT INTO automod_rules (guild_id, rule, enabled, action, timeout_secs, limit_value, window_secs, percent, exempt_moderators, log, updated_at)"
                " VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)"
                " ON CONFLICT (guild_id, rule) DO UPDATE SET enabled = excluded.enabled, action = excluded.action, timeout_secs = excluded.timeout_secs,"
                " limit_value = excluded.limit_value, window_secs = excluded.window_secs, percent = excluded.percent,"
                " exempt_moderators = excluded.exempt_moderators, log = excluded.log, updated_at = excluded.updated_at",
                (
                    guild_id,
                    config.rule,
                    int(config.enabled),
                    config.action,
                    config.timeout_secs,
                    config.limit,
                    config.window,
                    config.percent,
                    int(config.exempt_moderators),
                    int(config.log),
                    self.store.now(),
                ),
            )
            self.db.execute("DELETE FROM automod_exemptions WHERE guild_id = ? AND rule = ?", (guild_id, config.rule))
            for channel_id in sorted(config.channels):
                self.db.execute("INSERT INTO automod_exemptions (guild_id, rule, kind, target_id) VALUES (?, ?, 'channel', ?)", (guild_id, config.rule, channel_id))
            for role_id in sorted(config.roles):
                self.db.execute("INSERT INTO automod_exemptions (guild_id, rule, kind, target_id) VALUES (?, ?, 'role', ?)", (guild_id, config.rule, role_id))
            self.db.execute("DELETE FROM automod_entries WHERE guild_id = ? AND rule = ?", (guild_id, config.rule))
            for value in dict.fromkeys(config.entries):
                self.db.execute("INSERT INTO automod_entries (guild_id, rule, value) VALUES (?, ?, ?)", (guild_id, config.rule, value))
        return self.rule(guild_id, config.rule)

    def settings(self, guild_id: str) -> SecuritySettings:
        return _settings(guild_id, self.db.one("SELECT * FROM security_settings WHERE guild_id = ?", (guild_id,)))

    def update(self, guild_id: str, **values: object) -> SecuritySettings:
        unknown = set(values) - SECURITY_COLUMNS
        if unknown:
            raise ValueError(f"unknown security settings: {', '.join(sorted(unknown))}")
        with self.db.transaction():
            self.store.ensure_guild(guild_id)
            self.db.execute("INSERT INTO security_settings (guild_id, updated_at) VALUES (?, ?) ON CONFLICT (guild_id) DO NOTHING", (guild_id, self.store.now()))
            for column, value in values.items():
                stored = int(value) if isinstance(value, bool) else value
                self.db.execute(f"UPDATE security_settings SET {column} = ?, updated_at = ? WHERE guild_id = ?", (stored, self.store.now(), guild_id))
        return self.settings(guild_id)

    def bump(self, guild_id: str, counter: str) -> None:
        if counter not in COUNTERS:
            raise ValueError(f"unknown counter {counter}")
        with self.db.transaction():
            self.store.ensure_guild(guild_id)
            self.db.execute("INSERT INTO security_settings (guild_id, updated_at) VALUES (?, ?) ON CONFLICT (guild_id) DO NOTHING", (guild_id, self.store.now()))
            self.db.execute(f"UPDATE security_settings SET {counter} = {counter} + 1 WHERE guild_id = ?", (guild_id,))

    def nuke_guilds(self) -> list[SecuritySettings]:
        return [_settings(str(row["guild_id"]), row) for row in self.db.all("SELECT * FROM security_settings WHERE nuke_enabled = 1")]

    def lockdown(self, guild_id: str) -> Lockdown | None:
        row = self.db.one("SELECT * FROM raid_lockdowns WHERE guild_id = ?", (guild_id,))
        return None if row is None else Lockdown(str(row["guild_id"]), int(row["started_at"]), int(row["until_at"]), int(row["channels"]))

    def save_lockdown(self, lockdown: Lockdown) -> None:
        with self.db.transaction():
            self.store.ensure_guild(lockdown.guild_id)
            self.db.execute(
                "INSERT INTO raid_lockdowns (guild_id, started_at, until_at, channels) VALUES (?, ?, ?, ?)"
                " ON CONFLICT (guild_id) DO UPDATE SET until_at = excluded.until_at, channels = excluded.channels",
                (lockdown.guild_id, lockdown.started_at, lockdown.until_at, lockdown.channels),
            )

    def clear_lockdown(self, guild_id: str) -> None:
        self.db.execute("DELETE FROM raid_lockdowns WHERE guild_id = ?", (guild_id,))

    def due_lockdowns(self, now: int) -> list[Lockdown]:
        return [Lockdown(str(row["guild_id"]), int(row["started_at"]), int(row["until_at"]), int(row["channels"])) for row in self.db.all("SELECT * FROM raid_lockdowns WHERE until_at <= ?", (now,))]

    def trusted(self, guild_id: str) -> tuple[str, ...]:
        return tuple(str(row["user_id"]) for row in self.db.all("SELECT user_id FROM nuke_trusted WHERE guild_id = ? ORDER BY user_id", (guild_id,)))

    def set_trusted(self, guild_id: str, user_ids: list[str]) -> tuple[str, ...]:
        with self.db.transaction():
            self.store.ensure_guild(guild_id)
            self.db.execute("DELETE FROM nuke_trusted WHERE guild_id = ?", (guild_id,))
            for user_id in dict.fromkeys(user_ids):
                self.db.execute("INSERT INTO nuke_trusted (guild_id, user_id) VALUES (?, ?)", (guild_id, user_id))
        return self.trusted(guild_id)

    def challenge(self, guild_id: str, user_id: str) -> Challenge | None:
        row = self.db.one("SELECT * FROM captcha_challenges WHERE guild_id = ? AND user_id = ?", (guild_id, user_id))
        return None if row is None else _challenge(row)

    def save_challenge(self, challenge: Challenge) -> None:
        with self.db.transaction():
            self.store.ensure_guild(challenge.guild_id)
            self.db.execute(
                "INSERT INTO captcha_challenges (guild_id, user_id, kind, answer_digest, salt, expires_at, attempts, alt_used, question, channel_id, message_id, created_at)"
                " VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)"
                " ON CONFLICT (guild_id, user_id) DO UPDATE SET kind = excluded.kind, answer_digest = excluded.answer_digest, salt = excluded.salt,"
                " expires_at = excluded.expires_at, attempts = excluded.attempts, alt_used = excluded.alt_used, question = excluded.question,"
                " channel_id = excluded.channel_id, message_id = excluded.message_id",
                (
                    challenge.guild_id,
                    challenge.user_id,
                    challenge.kind,
                    challenge.answer_digest,
                    challenge.salt,
                    challenge.expires_at,
                    challenge.attempts,
                    int(challenge.alt_used),
                    challenge.question,
                    challenge.channel_id,
                    challenge.message_id,
                    challenge.created_at,
                ),
            )

    def record_attempt(self, guild_id: str, user_id: str) -> int:
        with self.db.transaction():
            self.db.execute("UPDATE captcha_challenges SET attempts = attempts + 1 WHERE guild_id = ? AND user_id = ?", (guild_id, user_id))
            row = self.db.one("SELECT attempts FROM captcha_challenges WHERE guild_id = ? AND user_id = ?", (guild_id, user_id))
        return 0 if row is None else int(row["attempts"])

    def delete_challenge(self, guild_id: str, user_id: str) -> bool:
        return self.db.execute("DELETE FROM captcha_challenges WHERE guild_id = ? AND user_id = ?", (guild_id, user_id)).rowcount > 0

    def due_challenges(self, now: int) -> list[Challenge]:
        return [_challenge(row) for row in self.db.all("SELECT * FROM captcha_challenges WHERE expires_at <= ? ORDER BY expires_at LIMIT 50", (now,))]

    def open_challenges(self, guild_id: str) -> int:
        row = self.db.one("SELECT COUNT(*) AS total FROM captcha_challenges WHERE guild_id = ?", (guild_id,))
        return 0 if row is None else int(row["total"])
