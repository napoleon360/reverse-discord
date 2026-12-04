from __future__ import annotations

from dataclasses import dataclass

CASE_KINDS: tuple[str, ...] = ("warn", "unwarn", "clearwarns", "timeout", "untimeout", "kick", "ban", "unban", "softban", "note")
AUTOMOD_RULES: tuple[str, ...] = ("spam", "duplicates", "mentions", "caps", "emojis", "zalgo", "invites", "links", "words")


@dataclass(frozen=True)
class Migration:
    version: int
    name: str
    statements: tuple[str, ...]


_KINDS = ", ".join(f"'{kind}'" for kind in CASE_KINDS)
_RULES = ", ".join(f"'{rule}'" for rule in AUTOMOD_RULES)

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
    Migration(
        3,
        "security, captcha, welcome, autoroles, rules and role panels",
        (
            "ALTER TABLE channel_locks ADD COLUMN origin TEXT NOT NULL DEFAULT 'manual' CHECK (origin IN ('manual', 'raid'))",
            f"""
            CREATE TABLE automod_rules (
                guild_id TEXT NOT NULL REFERENCES guild_settings (guild_id) ON DELETE CASCADE,
                rule TEXT NOT NULL CHECK (rule IN ({_RULES})),
                enabled INTEGER NOT NULL DEFAULT 0 CHECK (enabled IN (0, 1)),
                action TEXT NOT NULL DEFAULT 'delete' CHECK (action IN ('delete', 'warn', 'timeout', 'kick')),
                timeout_secs INTEGER NOT NULL DEFAULT 600 CHECK (timeout_secs BETWEEN 60 AND 2419200),
                limit_value INTEGER NOT NULL CHECK (limit_value BETWEEN 1 AND 100),
                window_secs INTEGER NOT NULL CHECK (window_secs BETWEEN 1 AND 3600),
                percent INTEGER NOT NULL DEFAULT 70 CHECK (percent BETWEEN 10 AND 100),
                exempt_moderators INTEGER NOT NULL DEFAULT 1 CHECK (exempt_moderators IN (0, 1)),
                log INTEGER NOT NULL DEFAULT 1 CHECK (log IN (0, 1)),
                updated_at INTEGER NOT NULL,
                PRIMARY KEY (guild_id, rule)
            )
            """,
            f"""
            CREATE TABLE automod_exemptions (
                guild_id TEXT NOT NULL REFERENCES guild_settings (guild_id) ON DELETE CASCADE,
                rule TEXT NOT NULL CHECK (rule IN ({_RULES})),
                kind TEXT NOT NULL CHECK (kind IN ('channel', 'role')),
                target_id TEXT NOT NULL,
                PRIMARY KEY (guild_id, rule, kind, target_id)
            )
            """,
            """
            CREATE TABLE automod_entries (
                guild_id TEXT NOT NULL REFERENCES guild_settings (guild_id) ON DELETE CASCADE,
                rule TEXT NOT NULL CHECK (rule IN ('invites', 'links', 'words')),
                value TEXT NOT NULL CHECK (length(value) BETWEEN 1 AND 100),
                PRIMARY KEY (guild_id, rule, value)
            )
            """,
            """
            CREATE TABLE security_settings (
                guild_id TEXT PRIMARY KEY REFERENCES guild_settings (guild_id) ON DELETE CASCADE,
                raid_enabled INTEGER NOT NULL DEFAULT 0 CHECK (raid_enabled IN (0, 1)),
                raid_joins INTEGER NOT NULL DEFAULT 10 CHECK (raid_joins BETWEEN 2 AND 100),
                raid_window_secs INTEGER NOT NULL DEFAULT 5 CHECK (raid_window_secs BETWEEN 1 AND 300),
                raid_unlock_minutes INTEGER NOT NULL DEFAULT 10 CHECK (raid_unlock_minutes BETWEEN 1 AND 1440),
                account_age_days INTEGER NOT NULL DEFAULT 0 CHECK (account_age_days BETWEEN 0 AND 365),
                young_action TEXT NOT NULL DEFAULT 'kick' CHECK (young_action IN ('kick', 'quarantine')),
                quarantine_role_id TEXT,
                nuke_enabled INTEGER NOT NULL DEFAULT 0 CHECK (nuke_enabled IN (0, 1)),
                nuke_threshold INTEGER NOT NULL DEFAULT 4 CHECK (nuke_threshold BETWEEN 2 AND 50),
                nuke_window_secs INTEGER NOT NULL DEFAULT 30 CHECK (nuke_window_secs BETWEEN 5 AND 600),
                nuke_cursor TEXT,
                captcha_enabled INTEGER NOT NULL DEFAULT 0 CHECK (captcha_enabled IN (0, 1)),
                captcha_channel_id TEXT,
                captcha_unverified_role_id TEXT,
                captcha_verified_role_id TEXT,
                captcha_text_alt INTEGER NOT NULL DEFAULT 1 CHECK (captcha_text_alt IN (0, 1)),
                captcha_attempts INTEGER NOT NULL DEFAULT 3 CHECK (captcha_attempts BETWEEN 1 AND 10),
                captcha_passed INTEGER NOT NULL DEFAULT 0 CHECK (captcha_passed >= 0),
                captcha_failed INTEGER NOT NULL DEFAULT 0 CHECK (captcha_failed >= 0),
                captcha_kicked INTEGER NOT NULL DEFAULT 0 CHECK (captcha_kicked >= 0),
                updated_at INTEGER NOT NULL
            )
            """,
            """
            CREATE TABLE raid_lockdowns (
                guild_id TEXT PRIMARY KEY REFERENCES guild_settings (guild_id) ON DELETE CASCADE,
                started_at INTEGER NOT NULL,
                until_at INTEGER NOT NULL,
                channels INTEGER NOT NULL CHECK (channels >= 0)
            )
            """,
            """
            CREATE TABLE nuke_trusted (
                guild_id TEXT NOT NULL REFERENCES guild_settings (guild_id) ON DELETE CASCADE,
                user_id TEXT NOT NULL,
                PRIMARY KEY (guild_id, user_id)
            )
            """,
            """
            CREATE TABLE captcha_challenges (
                guild_id TEXT NOT NULL REFERENCES guild_settings (guild_id) ON DELETE CASCADE,
                user_id TEXT NOT NULL,
                kind TEXT NOT NULL CHECK (kind IN ('image', 'text')),
                answer_digest TEXT NOT NULL,
                salt TEXT NOT NULL,
                expires_at INTEGER NOT NULL,
                attempts INTEGER NOT NULL DEFAULT 0 CHECK (attempts >= 0),
                alt_used INTEGER NOT NULL DEFAULT 0 CHECK (alt_used IN (0, 1)),
                question TEXT,
                channel_id TEXT NOT NULL,
                message_id TEXT,
                created_at INTEGER NOT NULL,
                PRIMARY KEY (guild_id, user_id)
            )
            """,
            "CREATE INDEX captcha_challenges_due ON captcha_challenges (expires_at)",
            """
            CREATE TABLE welcome_settings (
                guild_id TEXT PRIMARY KEY REFERENCES guild_settings (guild_id) ON DELETE CASCADE,
                join_enabled INTEGER NOT NULL DEFAULT 0 CHECK (join_enabled IN (0, 1)),
                join_channel_id TEXT,
                join_mode TEXT NOT NULL DEFAULT 'text' CHECK (join_mode IN ('text', 'embed', 'card')),
                join_text TEXT,
                join_background TEXT,
                leave_enabled INTEGER NOT NULL DEFAULT 0 CHECK (leave_enabled IN (0, 1)),
                leave_channel_id TEXT,
                leave_mode TEXT NOT NULL DEFAULT 'text' CHECK (leave_mode IN ('text', 'embed', 'card')),
                leave_text TEXT,
                leave_background TEXT,
                dm_enabled INTEGER NOT NULL DEFAULT 0 CHECK (dm_enabled IN (0, 1)),
                dm_text TEXT,
                updated_at INTEGER NOT NULL
            )
            """,
            """
            CREATE TABLE autoroles (
                guild_id TEXT NOT NULL REFERENCES guild_settings (guild_id) ON DELETE CASCADE,
                role_id TEXT NOT NULL,
                mode TEXT NOT NULL CHECK (mode IN ('immediate', 'delayed', 'captcha', 'rules')),
                delay_secs INTEGER NOT NULL DEFAULT 0 CHECK (delay_secs = 0 OR delay_secs BETWEEN 60 AND 604800),
                PRIMARY KEY (guild_id, role_id)
            )
            """,
            """
            CREATE TABLE pending_autoroles (
                guild_id TEXT NOT NULL REFERENCES guild_settings (guild_id) ON DELETE CASCADE,
                user_id TEXT NOT NULL,
                role_id TEXT NOT NULL,
                due_at INTEGER NOT NULL,
                PRIMARY KEY (guild_id, user_id, role_id)
            )
            """,
            "CREATE INDEX pending_autoroles_due ON pending_autoroles (due_at)",
            """
            CREATE TABLE rules_settings (
                guild_id TEXT PRIMARY KEY REFERENCES guild_settings (guild_id) ON DELETE CASCADE,
                channel_id TEXT,
                message_id TEXT,
                title TEXT,
                body TEXT,
                updated_at INTEGER NOT NULL
            )
            """,
            """
            CREATE TABLE role_panels (
                guild_id TEXT NOT NULL REFERENCES guild_settings (guild_id) ON DELETE CASCADE,
                number INTEGER NOT NULL CHECK (number > 0),
                title TEXT NOT NULL,
                description TEXT,
                style TEXT NOT NULL DEFAULT 'buttons' CHECK (style IN ('buttons', 'menu')),
                single_mode INTEGER NOT NULL DEFAULT 0 CHECK (single_mode IN (0, 1)),
                max_roles INTEGER NOT NULL DEFAULT 0 CHECK (max_roles BETWEEN 0 AND 25),
                required_role_id TEXT,
                channel_id TEXT,
                message_id TEXT,
                created_at INTEGER NOT NULL,
                updated_at INTEGER NOT NULL,
                PRIMARY KEY (guild_id, number)
            )
            """,
            """
            CREATE TABLE role_panel_entries (
                guild_id TEXT NOT NULL,
                number INTEGER NOT NULL,
                role_id TEXT NOT NULL,
                position INTEGER NOT NULL,
                PRIMARY KEY (guild_id, number, role_id),
                FOREIGN KEY (guild_id, number) REFERENCES role_panels (guild_id, number) ON DELETE CASCADE
            )
            """,
            """
            CREATE TABLE role_panel_counters (
                guild_id TEXT PRIMARY KEY REFERENCES guild_settings (guild_id) ON DELETE CASCADE,
                last_number INTEGER NOT NULL CHECK (last_number >= 0)
            )
            """,
        ),
    ),
    Migration(
        4,
        "levels, voice xp, rank cards and leaderboards",
        (
            """
            CREATE TABLE xp_settings (
                guild_id TEXT PRIMARY KEY REFERENCES guild_settings (guild_id) ON DELETE CASCADE,
                enabled INTEGER NOT NULL DEFAULT 0 CHECK (enabled IN (0, 1)),
                formula TEXT NOT NULL DEFAULT 'linear' CHECK (formula IN ('linear', 'exponential')),
                base INTEGER NOT NULL DEFAULT 300 CHECK (base BETWEEN 10 AND 100000),
                factor_pct INTEGER NOT NULL DEFAULT 110 CHECK (factor_pct BETWEEN 100 AND 200),
                gain_min INTEGER NOT NULL DEFAULT 15 CHECK (gain_min BETWEEN 1 AND 1000),
                gain_max INTEGER NOT NULL DEFAULT 25 CHECK (gain_max BETWEEN 1 AND 1000),
                cooldown_secs INTEGER NOT NULL DEFAULT 60 CHECK (cooldown_secs BETWEEN 5 AND 3600),
                voice_enabled INTEGER NOT NULL DEFAULT 1 CHECK (voice_enabled IN (0, 1)),
                voice_xp INTEGER NOT NULL DEFAULT 10 CHECK (voice_xp BETWEEN 1 AND 1000),
                antifarm INTEGER NOT NULL DEFAULT 1 CHECK (antifarm IN (0, 1)),
                announce_mode TEXT NOT NULL DEFAULT 'current' CHECK (announce_mode IN ('off', 'current', 'channel', 'dm')),
                announce_channel_id TEXT,
                announce_style TEXT NOT NULL DEFAULT 'text' CHECK (announce_style IN ('text', 'embed')),
                announce_text TEXT CHECK (announce_text IS NULL OR length(announce_text) BETWEEN 1 AND 1000),
                reward_mode TEXT NOT NULL DEFAULT 'stack' CHECK (reward_mode IN ('stack', 'replace')),
                rewards_dirty INTEGER NOT NULL DEFAULT 0 CHECK (rewards_dirty IN (0, 1)),
                booster_role_id TEXT,
                board_channel_id TEXT,
                board_message_id TEXT,
                board_digest TEXT,
                board_edited_at INTEGER NOT NULL DEFAULT 0,
                updated_at INTEGER NOT NULL,
                CHECK (gain_min <= gain_max)
            )
            """,
            """
            CREATE TABLE xp_profiles (
                guild_id TEXT NOT NULL REFERENCES guild_settings (guild_id) ON DELETE CASCADE,
                user_id TEXT NOT NULL,
                total_xp INTEGER NOT NULL DEFAULT 0 CHECK (total_xp BETWEEN 0 AND 1000000000000),
                level INTEGER NOT NULL DEFAULT 0 CHECK (level BETWEEN 0 AND 1000),
                messages INTEGER NOT NULL DEFAULT 0 CHECK (messages >= 0),
                voice_seconds INTEGER NOT NULL DEFAULT 0 CHECK (voice_seconds >= 0),
                week_key INTEGER NOT NULL DEFAULT 0,
                week_xp INTEGER NOT NULL DEFAULT 0 CHECK (week_xp >= 0),
                week_messages INTEGER NOT NULL DEFAULT 0 CHECK (week_messages >= 0),
                week_voice INTEGER NOT NULL DEFAULT 0 CHECK (week_voice >= 0),
                month_key INTEGER NOT NULL DEFAULT 0,
                month_xp INTEGER NOT NULL DEFAULT 0 CHECK (month_xp >= 0),
                month_messages INTEGER NOT NULL DEFAULT 0 CHECK (month_messages >= 0),
                month_voice INTEGER NOT NULL DEFAULT 0 CHECK (month_voice >= 0),
                left_at INTEGER,
                updated_at INTEGER NOT NULL,
                PRIMARY KEY (guild_id, user_id)
            )
            """,
            "CREATE INDEX xp_profiles_by_total ON xp_profiles (guild_id, total_xp DESC)",
            """
            CREATE TABLE xp_multipliers (
                guild_id TEXT NOT NULL REFERENCES guild_settings (guild_id) ON DELETE CASCADE,
                kind TEXT NOT NULL CHECK (kind IN ('role', 'channel', 'booster')),
                target_id TEXT NOT NULL,
                percent INTEGER NOT NULL CHECK (percent BETWEEN 10 AND 500),
                PRIMARY KEY (guild_id, kind, target_id)
            )
            """,
            """
            CREATE TABLE xp_exclusions (
                guild_id TEXT NOT NULL REFERENCES guild_settings (guild_id) ON DELETE CASCADE,
                kind TEXT NOT NULL CHECK (kind IN ('role', 'channel')),
                target_id TEXT NOT NULL,
                PRIMARY KEY (guild_id, kind, target_id)
            )
            """,
            """
            CREATE TABLE xp_rewards (
                guild_id TEXT NOT NULL REFERENCES guild_settings (guild_id) ON DELETE CASCADE,
                level INTEGER NOT NULL CHECK (level BETWEEN 1 AND 1000),
                role_id TEXT NOT NULL,
                PRIMARY KEY (guild_id, level),
                UNIQUE (guild_id, role_id)
            )
            """,
            """
            CREATE TABLE xp_backgrounds (
                guild_id TEXT NOT NULL REFERENCES guild_settings (guild_id) ON DELETE CASCADE,
                user_id TEXT NOT NULL,
                kind TEXT NOT NULL CHECK (kind IN ('color', 'url', 'image')),
                value TEXT NOT NULL CHECK (length(value) BETWEEN 1 AND 400),
                image BLOB,
                updated_at INTEGER NOT NULL,
                PRIMARY KEY (guild_id, user_id),
                CHECK ((kind = 'image') = (image IS NOT NULL))
            )
            """,
        ),
    ),
)

LATEST_VERSION = MIGRATIONS[-1].version
