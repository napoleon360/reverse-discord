from __future__ import annotations

from dataclasses import dataclass

CASE_KINDS: tuple[str, ...] = ("warn", "unwarn", "clearwarns", "timeout", "untimeout", "kick", "ban", "unban", "softban", "note")


@dataclass(frozen=True)
class Migration:
    version: int
    name: str
    statements: tuple[str, ...]


_KINDS = ", ".join(f"'{kind}'" for kind in CASE_KINDS)

MIGRATIONS: tuple[Migration, ...] = (
    Migration(
        1,
        "initial schema",
        (
            """
            CREATE TABLE guild_settings (
                guild_id TEXT PRIMARY KEY,
                prefix TEXT NOT NULL DEFAULT '%',
                locale TEXT NOT NULL DEFAULT 'fr' CHECK (locale IN ('fr', 'en')),
                log_channel_id TEXT,
                warn_expiry_days INTEGER NOT NULL DEFAULT 0 CHECK (warn_expiry_days BETWEEN 0 AND 3650),
                sanction_dm INTEGER NOT NULL DEFAULT 1 CHECK (sanction_dm IN (0, 1)),
                sanction_dm_template TEXT,
                translation_provider TEXT NOT NULL DEFAULT 'none',
                left_at INTEGER,
                created_at INTEGER NOT NULL,
                updated_at INTEGER NOT NULL
            )
            """,
            """
            CREATE TABLE moderator_roles (
                guild_id TEXT NOT NULL REFERENCES guild_settings (guild_id) ON DELETE CASCADE,
                role_id TEXT NOT NULL,
                PRIMARY KEY (guild_id, role_id)
            )
            """,
            """
            CREATE TABLE warn_thresholds (
                guild_id TEXT NOT NULL REFERENCES guild_settings (guild_id) ON DELETE CASCADE,
                warn_count INTEGER NOT NULL CHECK (warn_count > 0),
                action TEXT NOT NULL CHECK (action IN ('timeout', 'kick', 'ban')),
                duration_secs INTEGER,
                PRIMARY KEY (guild_id, warn_count)
            )
            """,
            """
            CREATE TABLE case_counters (
                guild_id TEXT PRIMARY KEY REFERENCES guild_settings (guild_id) ON DELETE CASCADE,
                last_number INTEGER NOT NULL CHECK (last_number >= 0)
            )
            """,
            f"""
            CREATE TABLE mod_cases (
                guild_id TEXT NOT NULL REFERENCES guild_settings (guild_id) ON DELETE CASCADE,
                number INTEGER NOT NULL CHECK (number > 0),
                kind TEXT NOT NULL CHECK (kind IN ({_KINDS})),
                target_id TEXT NOT NULL,
                moderator_id TEXT NOT NULL,
                reason TEXT,
                duration_secs INTEGER,
                active INTEGER NOT NULL DEFAULT 0 CHECK (active IN (0, 1)),
                automatic INTEGER NOT NULL DEFAULT 0 CHECK (automatic IN (0, 1)),
                dm_status TEXT CHECK (dm_status IN ('sent', 'failed', 'disabled')),
                related_case INTEGER,
                created_at INTEGER NOT NULL,
                updated_at INTEGER NOT NULL,
                PRIMARY KEY (guild_id, number)
            )
            """,
            "CREATE INDEX mod_cases_by_target ON mod_cases (guild_id, target_id, number DESC)",
            """
            CREATE TABLE temp_bans (
                guild_id TEXT NOT NULL REFERENCES guild_settings (guild_id) ON DELETE CASCADE,
                user_id TEXT NOT NULL,
                expires_at INTEGER NOT NULL,
                case_number INTEGER NOT NULL,
                attempts INTEGER NOT NULL DEFAULT 0,
                next_attempt_at INTEGER NOT NULL DEFAULT 0,
                PRIMARY KEY (guild_id, user_id)
            )
            """,
            "CREATE INDEX temp_bans_due ON temp_bans (expires_at)",
            """
            CREATE TABLE channel_locks (
                channel_id TEXT PRIMARY KEY,
                guild_id TEXT NOT NULL REFERENCES guild_settings (guild_id) ON DELETE CASCADE,
                had_overwrite INTEGER NOT NULL CHECK (had_overwrite IN (0, 1)),
                previous_allow INTEGER NOT NULL,
                previous_deny INTEGER NOT NULL,
                locked_by TEXT NOT NULL,
                locked_at INTEGER NOT NULL
            )
            """,
            """
            CREATE TABLE user_settings (
                user_id TEXT PRIMARY KEY,
                locale TEXT CHECK (locale IN ('fr', 'en')),
                updated_at INTEGER NOT NULL
            )
            """,
            """
            CREATE TABLE command_sync (
                application_id TEXT PRIMARY KEY,
                digest TEXT NOT NULL,
                synced_at INTEGER NOT NULL
            )
            """,
        ),
    ),
    Migration(
        2,
        "drop the prefix column, Nex answers slash commands only",
        ("ALTER TABLE guild_settings DROP COLUMN prefix",),
    ),
)

LATEST_VERSION = MIGRATIONS[-1].version
