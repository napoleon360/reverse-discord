from __future__ import annotations

from dataclasses import dataclass

CASE_KINDS: tuple[str, ...] = ("warn", "unwarn", "clearwarns", "timeout", "untimeout", "kick", "ban", "unban", "softban", "note")
AUTOMOD_RULES: tuple[str, ...] = ("spam", "duplicates", "mentions", "caps", "emojis", "zalgo", "invites", "links", "words")
ECONOMY_JOBS: tuple[str, ...] = ("serveur", "livreur", "boulanger", "artiste", "mecanicien", "infirmier", "pompier", "developpeur")
TRANSACTION_KINDS: tuple[str, ...] = (
    "start",
    "daily",
    "work",
    "crime",
    "crime_fine",
    "rob",
    "robbed",
    "rob_fine",
    "pay_sent",
    "pay_received",
    "deposit",
    "withdraw",
    "shop_buy",
    "shop_refund",
    "item_money",
    "market_buy",
    "market_sell",
    "casino_bet",
    "casino_win",
    "casino_refund",
)
SHOP_KINDS: tuple[str, ...] = ("item", "role", "temp_role", "xp", "money", "jail")
MARKET_SYMBOLS: tuple[str, ...] = ("BTC", "ETH", "DOGE", "SOL", "XRP", "ADA", "NEX", "GOLD", "OIL")
CASINO_GAMES: tuple[str, ...] = ("blackjack", "roulette", "duel", "race")
TRACK_KINDS: tuple[str, ...] = ("station", "file", "url")
TICKET_STATUSES: tuple[str, ...] = ("opening", "open", "closed", "deleted")
GIVEAWAY_STATUSES: tuple[str, ...] = ("draft", "active", "ended", "cancelled")
EVENT_STATUSES: tuple[str, ...] = ("scheduled", "started", "cancelled")
RSVP_STATUSES: tuple[str, ...] = ("going", "maybe", "declined", "waiting")
SUGGESTION_STATUSES: tuple[str, ...] = ("pending", "review", "accepted", "refused", "implemented")
TEMPVOICE_STATUSES: tuple[str, ...] = ("creating", "active")
POLL_STATUSES: tuple[str, ...] = ("open", "closed")
CUSTOM_KINDS: tuple[str, ...] = ("text", "embed")
THEME_KEYS: tuple[str, ...] = ("communaute", "gaming", "etudes")
DEPLOYMENT_STATUSES: tuple[str, ...] = ("running", "done", "failed", "interrupted")
STAT_KINDS: tuple[str, ...] = ("members", "humans", "bots", "voice", "goal")
STAT_KINDS_V10: tuple[str, ...] = ("members", "humans", "online", "bots", "voice", "goal")
TIMER_KINDS: tuple[str, ...] = ("timer", "pomodoro")
POMODORO_PHASES: tuple[str, ...] = ("work", "rest")


@dataclass(frozen=True)
class Migration:
    version: int
    name: str
    statements: tuple[str, ...]


def _listed(values: tuple[str, ...]) -> str:
    return ", ".join(f"'{value}'" for value in values)


_KINDS = _listed(CASE_KINDS)
_RULES = _listed(AUTOMOD_RULES)
_JOBS = _listed(ECONOMY_JOBS)
_TRANSACTIONS = _listed(TRANSACTION_KINDS)
_SHOP = _listed(SHOP_KINDS)
_SYMBOLS = _listed(MARKET_SYMBOLS)
_GAMES = _listed(CASINO_GAMES)
_TRACKS_V6 = _listed(("station", "file", "url"))
_TRACKS_V10 = _listed(("station", "file", "url", "web"))
_TICKETS = _listed(TICKET_STATUSES)
_GIVEAWAYS = _listed(GIVEAWAY_STATUSES)
_EVENTS = _listed(EVENT_STATUSES)
_RSVPS = _listed(RSVP_STATUSES)
_SUGGESTIONS = _listed(SUGGESTION_STATUSES)
_TEMPVOICE = _listed(TEMPVOICE_STATUSES)
_POLLS = _listed(POLL_STATUSES)
_CUSTOM = _listed(CUSTOM_KINDS)
_THEMES = _listed(THEME_KEYS)
_DEPLOYMENTS = _listed(DEPLOYMENT_STATUSES)
_STATS = _listed(STAT_KINDS)
_STATS_V10 = _listed(STAT_KINDS_V10)
_TIMERS = _listed(TIMER_KINDS)
_PHASES = _listed(POMODORO_PHASES)
_OPTIONAL_GUILD = "guild_id TEXT REFERENCES guild_settings (guild_id) ON DELETE CASCADE"
_GUILD = "guild_id TEXT NOT NULL REFERENCES guild_settings (guild_id) ON DELETE CASCADE"


def _flag(column: str, default: int = 0) -> str:
    return f"{column} INTEGER NOT NULL DEFAULT {default} CHECK ({column} IN (0, 1))"

_AMOUNT = "1000000000000"
_DELAY = "BETWEEN 30 AND 604800"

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
    Migration(
        5,
        "economy, shop, temporary roles, stock market and casino",
        (
            f"""
            CREATE TABLE eco_settings (
                guild_id TEXT PRIMARY KEY REFERENCES guild_settings (guild_id) ON DELETE CASCADE,
                enabled INTEGER NOT NULL DEFAULT 0 CHECK (enabled IN (0, 1)),
                currency TEXT NOT NULL DEFAULT '🪙' CHECK (length(currency) BETWEEN 1 AND 16),
                start_balance INTEGER NOT NULL DEFAULT 500 CHECK (start_balance BETWEEN 0 AND 1000000000),
                daily_amount INTEGER NOT NULL DEFAULT 250 CHECK (daily_amount BETWEEN 1 AND 1000000000),
                streak_pct INTEGER NOT NULL DEFAULT 10 CHECK (streak_pct BETWEEN 0 AND 100),
                work_cooldown INTEGER NOT NULL DEFAULT 3600 CHECK (work_cooldown {_DELAY}),
                work_pct INTEGER NOT NULL DEFAULT 100 CHECK (work_pct BETWEEN 10 AND 1000),
                crime_cooldown INTEGER NOT NULL DEFAULT 7200 CHECK (crime_cooldown {_DELAY}),
                crime_min INTEGER NOT NULL DEFAULT 300 CHECK (crime_min BETWEEN 1 AND 1000000000),
                crime_max INTEGER NOT NULL DEFAULT 900 CHECK (crime_max BETWEEN 1 AND 1000000000),
                crime_fail_pct INTEGER NOT NULL DEFAULT 50 CHECK (crime_fail_pct BETWEEN 5 AND 95),
                fine_pct INTEGER NOT NULL DEFAULT 15 CHECK (fine_pct BETWEEN 1 AND 90),
                jail_minutes INTEGER NOT NULL DEFAULT 10 CHECK (jail_minutes BETWEEN 0 AND 1440),
                rob_cooldown INTEGER NOT NULL DEFAULT 14400 CHECK (rob_cooldown {_DELAY}),
                rob_success_pct INTEGER NOT NULL DEFAULT 40 CHECK (rob_success_pct BETWEEN 5 AND 95),
                rob_max_pct INTEGER NOT NULL DEFAULT 30 CHECK (rob_max_pct BETWEEN 1 AND 90),
                pay_tax_pct INTEGER NOT NULL DEFAULT 0 CHECK (pay_tax_pct BETWEEN 0 AND 50),
                pay_limit INTEGER NOT NULL DEFAULT 0 CHECK (pay_limit BETWEEN 0 AND {_AMOUNT}),
                pay_min_age_days INTEGER NOT NULL DEFAULT 0 CHECK (pay_min_age_days BETWEEN 0 AND 365),
                casino_enabled INTEGER NOT NULL DEFAULT 1 CHECK (casino_enabled IN (0, 1)),
                bet_min INTEGER NOT NULL DEFAULT 10 CHECK (bet_min BETWEEN 1 AND {_AMOUNT}),
                bet_max INTEGER NOT NULL DEFAULT 100000 CHECK (bet_max BETWEEN 1 AND {_AMOUNT}),
                market_enabled INTEGER NOT NULL DEFAULT 1 CHECK (market_enabled IN (0, 1)),
                market_tick_at INTEGER NOT NULL DEFAULT 0,
                market_event TEXT CHECK (market_event IS NULL OR market_event IN ('crash', 'surge', 'calm')),
                market_event_symbol TEXT,
                market_event_at INTEGER NOT NULL DEFAULT 0,
                updated_at INTEGER NOT NULL,
                CHECK (crime_min <= crime_max),
                CHECK (bet_min <= bet_max)
            )
            """,
            f"""
            CREATE TABLE eco_accounts (
                guild_id TEXT NOT NULL REFERENCES guild_settings (guild_id) ON DELETE CASCADE,
                user_id TEXT NOT NULL,
                wallet INTEGER NOT NULL DEFAULT 0 CHECK (wallet BETWEEN 0 AND {_AMOUNT}),
                bank INTEGER NOT NULL DEFAULT 0 CHECK (bank BETWEEN 0 AND {_AMOUNT}),
                job TEXT CHECK (job IS NULL OR job IN ({_JOBS})),
                job_level INTEGER NOT NULL DEFAULT 1 CHECK (job_level BETWEEN 1 AND 10),
                job_count INTEGER NOT NULL DEFAULT 0 CHECK (job_count >= 0),
                jailed_until INTEGER NOT NULL DEFAULT 0 CHECK (jailed_until >= 0),
                daily_at INTEGER NOT NULL DEFAULT 0 CHECK (daily_at >= 0),
                daily_streak INTEGER NOT NULL DEFAULT 0 CHECK (daily_streak >= 0),
                work_at INTEGER NOT NULL DEFAULT 0 CHECK (work_at >= 0),
                crime_at INTEGER NOT NULL DEFAULT 0 CHECK (crime_at >= 0),
                rob_at INTEGER NOT NULL DEFAULT 0 CHECK (rob_at >= 0),
                created_at INTEGER NOT NULL,
                updated_at INTEGER NOT NULL,
                PRIMARY KEY (guild_id, user_id)
            )
            """,
            f"""
            CREATE TABLE eco_transactions (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                guild_id TEXT NOT NULL REFERENCES guild_settings (guild_id) ON DELETE CASCADE,
                user_id TEXT NOT NULL,
                kind TEXT NOT NULL CHECK (kind IN ({_TRANSACTIONS})),
                amount INTEGER NOT NULL CHECK (amount BETWEEN -{_AMOUNT} AND {_AMOUNT}),
                wallet INTEGER NOT NULL CHECK (wallet BETWEEN 0 AND {_AMOUNT}),
                bank INTEGER NOT NULL CHECK (bank BETWEEN 0 AND {_AMOUNT}),
                other_id TEXT,
                detail TEXT CHECK (detail IS NULL OR length(detail) <= 200),
                created_at INTEGER NOT NULL
            )
            """,
            "CREATE INDEX eco_transactions_by_user ON eco_transactions (guild_id, user_id, id DESC)",
            "CREATE INDEX eco_transactions_by_time ON eco_transactions (created_at)",
            f"""
            CREATE TABLE shop_items (
                guild_id TEXT NOT NULL REFERENCES guild_settings (guild_id) ON DELETE CASCADE,
                number INTEGER NOT NULL CHECK (number > 0),
                name TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 50),
                name_key TEXT NOT NULL,
                description TEXT CHECK (description IS NULL OR length(description) <= 200),
                category TEXT NOT NULL CHECK (length(category) BETWEEN 1 AND 30),
                kind TEXT NOT NULL CHECK (kind IN ({_SHOP})),
                price INTEGER NOT NULL CHECK (price BETWEEN 1 AND {_AMOUNT}),
                stock INTEGER CHECK (stock IS NULL OR stock BETWEEN 0 AND 1000000),
                role_id TEXT,
                duration_secs INTEGER CHECK (duration_secs IS NULL OR duration_secs BETWEEN 60 AND 31536000),
                value_min INTEGER CHECK (value_min IS NULL OR value_min BETWEEN 1 AND 1000000000),
                value_max INTEGER CHECK (value_max IS NULL OR value_max BETWEEN 1 AND 1000000000),
                enabled INTEGER NOT NULL DEFAULT 1 CHECK (enabled IN (0, 1)),
                sold INTEGER NOT NULL DEFAULT 0 CHECK (sold >= 0),
                created_at INTEGER NOT NULL,
                updated_at INTEGER NOT NULL,
                PRIMARY KEY (guild_id, number),
                UNIQUE (guild_id, name_key),
                CHECK ((kind IN ('role', 'temp_role')) = (role_id IS NOT NULL)),
                CHECK ((kind = 'temp_role') = (duration_secs IS NOT NULL)),
                CHECK ((kind IN ('xp', 'money')) = (value_min IS NOT NULL AND value_max IS NOT NULL)),
                CHECK (value_min IS NULL OR value_min <= value_max)
            )
            """,
            """
            CREATE TABLE shop_inventory (
                guild_id TEXT NOT NULL,
                user_id TEXT NOT NULL,
                number INTEGER NOT NULL,
                quantity INTEGER NOT NULL CHECK (quantity BETWEEN 1 AND 1000000),
                updated_at INTEGER NOT NULL,
                PRIMARY KEY (guild_id, user_id, number),
                FOREIGN KEY (guild_id, number) REFERENCES shop_items (guild_id, number) ON DELETE CASCADE
            )
            """,
            """
            CREATE TABLE temp_roles (
                guild_id TEXT NOT NULL REFERENCES guild_settings (guild_id) ON DELETE CASCADE,
                user_id TEXT NOT NULL,
                role_id TEXT NOT NULL,
                expires_at INTEGER NOT NULL,
                attempts INTEGER NOT NULL DEFAULT 0 CHECK (attempts >= 0),
                next_attempt_at INTEGER NOT NULL DEFAULT 0,
                PRIMARY KEY (guild_id, user_id, role_id)
            )
            """,
            "CREATE INDEX temp_roles_due ON temp_roles (expires_at)",
            f"""
            CREATE TABLE market_assets (
                guild_id TEXT NOT NULL REFERENCES guild_settings (guild_id) ON DELETE CASCADE,
                symbol TEXT NOT NULL CHECK (symbol IN ({_SYMBOLS})),
                price INTEGER NOT NULL CHECK (price BETWEEN 1 AND 100000000000),
                previous INTEGER NOT NULL CHECK (previous BETWEEN 1 AND 100000000000),
                seq INTEGER NOT NULL CHECK (seq >= 0),
                updated_at INTEGER NOT NULL,
                PRIMARY KEY (guild_id, symbol)
            )
            """,
            """
            CREATE TABLE market_history (
                guild_id TEXT NOT NULL,
                symbol TEXT NOT NULL,
                seq INTEGER NOT NULL CHECK (seq >= 0),
                price INTEGER NOT NULL CHECK (price BETWEEN 1 AND 100000000000),
                at INTEGER NOT NULL,
                PRIMARY KEY (guild_id, symbol, seq),
                FOREIGN KEY (guild_id, symbol) REFERENCES market_assets (guild_id, symbol) ON DELETE CASCADE
            )
            """,
            f"""
            CREATE TABLE market_holdings (
                guild_id TEXT NOT NULL REFERENCES guild_settings (guild_id) ON DELETE CASCADE,
                user_id TEXT NOT NULL,
                symbol TEXT NOT NULL CHECK (symbol IN ({_SYMBOLS})),
                quantity INTEGER NOT NULL CHECK (quantity BETWEEN 1 AND 1000000000000000000),
                invested INTEGER NOT NULL CHECK (invested BETWEEN 0 AND {_AMOUNT}),
                updated_at INTEGER NOT NULL,
                PRIMARY KEY (guild_id, user_id, symbol)
            )
            """,
            """
            CREATE TABLE casino_stats (
                guild_id TEXT NOT NULL REFERENCES guild_settings (guild_id) ON DELETE CASCADE,
                user_id TEXT NOT NULL,
                played INTEGER NOT NULL DEFAULT 0 CHECK (played >= 0),
                won INTEGER NOT NULL DEFAULT 0 CHECK (won >= 0 AND won <= played),
                wagered INTEGER NOT NULL DEFAULT 0 CHECK (wagered >= 0),
                returned INTEGER NOT NULL DEFAULT 0 CHECK (returned >= 0),
                biggest INTEGER NOT NULL DEFAULT 0 CHECK (biggest >= 0),
                updated_at INTEGER NOT NULL,
                PRIMARY KEY (guild_id, user_id)
            )
            """,
            f"""
            CREATE TABLE casino_games (
                guild_id TEXT NOT NULL REFERENCES guild_settings (guild_id) ON DELETE CASCADE,
                game_id TEXT NOT NULL,
                kind TEXT NOT NULL CHECK (kind IN ({_GAMES})),
                user_id TEXT NOT NULL,
                opponent_id TEXT,
                stake INTEGER NOT NULL CHECK (stake BETWEEN 1 AND {_AMOUNT}),
                pot INTEGER NOT NULL CHECK (pot BETWEEN 0 AND 3000000000000),
                state TEXT NOT NULL CHECK (length(state) <= 4000),
                version INTEGER NOT NULL DEFAULT 0 CHECK (version >= 0),
                channel_id TEXT NOT NULL,
                message_id TEXT,
                created_at INTEGER NOT NULL,
                expires_at INTEGER NOT NULL,
                PRIMARY KEY (guild_id, game_id)
            )
            """,
            "CREATE INDEX casino_games_due ON casino_games (expires_at)",
        ),
    ),
    Migration(
        6,
        "music and tickets",
        (
            """
            CREATE TABLE music_settings (
                guild_id TEXT PRIMARY KEY REFERENCES guild_settings (guild_id) ON DELETE CASCADE,
                volume INTEGER NOT NULL DEFAULT 50 CHECK (volume BETWEEN 0 AND 200),
                dj_role_id TEXT,
                idle_secs INTEGER NOT NULL DEFAULT 180 CHECK (idle_secs BETWEEN 30 AND 3600),
                updated_at INTEGER NOT NULL
            )
            """,
            """
            CREATE TABLE music_playlists (
                playlist_id INTEGER PRIMARY KEY AUTOINCREMENT,
                guild_id TEXT NOT NULL REFERENCES guild_settings (guild_id) ON DELETE CASCADE,
                user_id TEXT NOT NULL,
                name TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 32),
                name_key TEXT NOT NULL CHECK (length(name_key) BETWEEN 1 AND 32),
                created_at INTEGER NOT NULL,
                UNIQUE (guild_id, user_id, name_key)
            )
            """,
            f"""
            CREATE TABLE music_tracks (
                guild_id TEXT NOT NULL REFERENCES guild_settings (guild_id) ON DELETE CASCADE,
                playlist_id INTEGER NOT NULL REFERENCES music_playlists (playlist_id) ON DELETE CASCADE,
                position INTEGER NOT NULL CHECK (position BETWEEN 0 AND 99),
                kind TEXT NOT NULL CHECK (kind IN ({_TRACKS_V6})),
                ref TEXT NOT NULL CHECK (length(ref) BETWEEN 1 AND 512),
                title TEXT NOT NULL CHECK (length(title) BETWEEN 1 AND 100),
                added_at INTEGER NOT NULL,
                PRIMARY KEY (playlist_id, position)
            )
            """,
            f"""
            CREATE TABLE music_likes (
                guild_id TEXT NOT NULL REFERENCES guild_settings (guild_id) ON DELETE CASCADE,
                user_id TEXT NOT NULL,
                kind TEXT NOT NULL CHECK (kind IN ({_TRACKS_V6})),
                ref TEXT NOT NULL CHECK (length(ref) BETWEEN 1 AND 512),
                title TEXT NOT NULL CHECK (length(title) BETWEEN 1 AND 100),
                liked_at INTEGER NOT NULL,
                PRIMARY KEY (guild_id, user_id, kind, ref)
            )
            """,
            """
            CREATE TABLE ticket_settings (
                guild_id TEXT PRIMARY KEY REFERENCES guild_settings (guild_id) ON DELETE CASCADE,
                log_channel_id TEXT,
                panel_channel_id TEXT,
                panel_message_id TEXT,
                updated_at INTEGER NOT NULL
            )
            """,
            """
            CREATE TABLE ticket_categories (
                category_id INTEGER PRIMARY KEY AUTOINCREMENT,
                guild_id TEXT NOT NULL REFERENCES guild_settings (guild_id) ON DELETE CASCADE,
                name TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 40),
                name_key TEXT NOT NULL CHECK (length(name_key) BETWEEN 1 AND 40),
                emoji TEXT CHECK (emoji IS NULL OR length(emoji) BETWEEN 1 AND 32),
                description TEXT CHECK (description IS NULL OR length(description) BETWEEN 1 AND 100),
                staff_role_id TEXT,
                parent_id TEXT,
                enabled INTEGER NOT NULL DEFAULT 1 CHECK (enabled IN (0, 1)),
                created_at INTEGER NOT NULL,
                updated_at INTEGER NOT NULL,
                UNIQUE (guild_id, name_key)
            )
            """,
            """
            CREATE TABLE ticket_questions (
                guild_id TEXT NOT NULL REFERENCES guild_settings (guild_id) ON DELETE CASCADE,
                category_id INTEGER NOT NULL REFERENCES ticket_categories (category_id) ON DELETE CASCADE,
                position INTEGER NOT NULL CHECK (position BETWEEN 0 AND 4),
                label TEXT NOT NULL CHECK (length(label) BETWEEN 1 AND 45),
                PRIMARY KEY (category_id, position)
            )
            """,
            """
            CREATE TABLE ticket_counters (
                guild_id TEXT PRIMARY KEY REFERENCES guild_settings (guild_id) ON DELETE CASCADE,
                last_number INTEGER NOT NULL DEFAULT 0 CHECK (last_number BETWEEN 0 AND 999999)
            )
            """,
            f"""
            CREATE TABLE tickets (
                ticket_id INTEGER PRIMARY KEY AUTOINCREMENT,
                guild_id TEXT NOT NULL REFERENCES guild_settings (guild_id) ON DELETE CASCADE,
                number INTEGER NOT NULL CHECK (number BETWEEN 1 AND 999999),
                category_id INTEGER REFERENCES ticket_categories (category_id) ON DELETE SET NULL,
                category_name TEXT NOT NULL CHECK (length(category_name) BETWEEN 1 AND 40),
                opener_id TEXT NOT NULL,
                channel_id TEXT,
                status TEXT NOT NULL CHECK (status IN ({_TICKETS})),
                claimed_by TEXT,
                claimed_at INTEGER,
                first_response_at INTEGER,
                first_responder_id TEXT,
                created_at INTEGER NOT NULL,
                closed_at INTEGER,
                closed_by TEXT,
                close_reason TEXT CHECK (close_reason IS NULL OR length(close_reason) BETWEEN 1 AND 300),
                transcript_sent INTEGER NOT NULL DEFAULT 0 CHECK (transcript_sent IN (0, 1)),
                delete_at INTEGER,
                attempts INTEGER NOT NULL DEFAULT 0 CHECK (attempts >= 0),
                notice_message_id TEXT,
                answers TEXT NOT NULL DEFAULT '[]' CHECK (length(answers) <= 12000),
                UNIQUE (guild_id, number),
                CHECK (status <> 'closed' OR (closed_at IS NOT NULL AND delete_at IS NOT NULL)),
                CHECK (first_response_at IS NULL OR first_responder_id IS NOT NULL)
            )
            """,
            "CREATE UNIQUE INDEX tickets_one_open ON tickets (guild_id, category_id, opener_id) WHERE status IN ('opening', 'open')",
            "CREATE INDEX tickets_channel ON tickets (channel_id)",
            "CREATE INDEX tickets_due ON tickets (status, delete_at)",
        ),
    ),
    Migration(
        7,
        "giveaways, events, suggestions, birthdays and temporary voice",
        (
            """
            CREATE TABLE community_settings (
                guild_id TEXT PRIMARY KEY REFERENCES guild_settings (guild_id) ON DELETE CASCADE,
                timezone TEXT NOT NULL DEFAULT 'Europe/Paris' CHECK (length(timezone) BETWEEN 1 AND 64),
                giveaway_role_id TEXT,
                organizer_role_id TEXT,
                updated_at INTEGER NOT NULL
            )
            """,
            f"""
            CREATE TABLE giveaways (
                giveaway_id INTEGER PRIMARY KEY AUTOINCREMENT,
                {_GUILD},
                channel_id TEXT NOT NULL,
                message_id TEXT,
                host_id TEXT NOT NULL,
                prize TEXT NOT NULL CHECK (length(prize) BETWEEN 1 AND 200),
                winners INTEGER NOT NULL CHECK (winners BETWEEN 1 AND 50),
                duration_secs INTEGER NOT NULL CHECK (duration_secs BETWEEN 60 AND 5184000),
                ends_at INTEGER NOT NULL,
                status TEXT NOT NULL CHECK (status IN ({_GIVEAWAYS})),
                min_level INTEGER NOT NULL DEFAULT 0 CHECK (min_level BETWEEN 0 AND 1000),
                min_voice_secs INTEGER NOT NULL DEFAULT 0 CHECK (min_voice_secs BETWEEN 0 AND 315360000),
                min_messages INTEGER NOT NULL DEFAULT 0 CHECK (min_messages BETWEEN 0 AND 10000000),
                min_days INTEGER NOT NULL DEFAULT 0 CHECK (min_days BETWEEN 0 AND 3650),
                required_role_id TEXT,
                {_flag('message_lost')},
                created_at INTEGER NOT NULL,
                updated_at INTEGER NOT NULL,
                ended_at INTEGER,
                CHECK (status <> 'ended' OR ended_at IS NOT NULL),
                CHECK (status <> 'active' OR message_id IS NOT NULL OR message_lost = 1)
            )
            """,
            "CREATE INDEX giveaways_due ON giveaways (status, ends_at)",
            "CREATE INDEX giveaways_message ON giveaways (message_id)",
            f"""
            CREATE TABLE giveaway_bonuses (
                {_GUILD},
                giveaway_id INTEGER NOT NULL REFERENCES giveaways (giveaway_id) ON DELETE CASCADE,
                role_id TEXT NOT NULL,
                weight INTEGER NOT NULL CHECK (weight BETWEEN 2 AND 10),
                PRIMARY KEY (giveaway_id, role_id)
            )
            """,
            f"""
            CREATE TABLE giveaway_entries (
                {_GUILD},
                giveaway_id INTEGER NOT NULL REFERENCES giveaways (giveaway_id) ON DELETE CASCADE,
                user_id TEXT NOT NULL,
                weight INTEGER NOT NULL DEFAULT 1 CHECK (weight BETWEEN 1 AND 10),
                entered_at INTEGER NOT NULL,
                PRIMARY KEY (giveaway_id, user_id)
            )
            """,
            f"""
            CREATE TABLE giveaway_draws (
                {_GUILD},
                giveaway_id INTEGER NOT NULL REFERENCES giveaways (giveaway_id) ON DELETE CASCADE,
                round INTEGER NOT NULL CHECK (round BETWEEN 0 AND 1000),
                requested_by TEXT,
                drawn_at INTEGER NOT NULL,
                {_flag('announced')},
                PRIMARY KEY (giveaway_id, round)
            )
            """,
            "CREATE INDEX giveaway_draws_pending ON giveaway_draws (announced, drawn_at)",
            f"""
            CREATE TABLE giveaway_winners (
                {_GUILD},
                giveaway_id INTEGER NOT NULL REFERENCES giveaways (giveaway_id) ON DELETE CASCADE,
                user_id TEXT NOT NULL,
                round INTEGER NOT NULL CHECK (round BETWEEN 0 AND 1000),
                weight INTEGER NOT NULL CHECK (weight BETWEEN 1 AND 10),
                PRIMARY KEY (giveaway_id, user_id),
                FOREIGN KEY (giveaway_id, round) REFERENCES giveaway_draws (giveaway_id, round) ON DELETE CASCADE
            )
            """,
            f"""
            CREATE TABLE events (
                event_id INTEGER PRIMARY KEY AUTOINCREMENT,
                {_GUILD},
                channel_id TEXT NOT NULL,
                message_id TEXT,
                organizer_id TEXT NOT NULL,
                title TEXT NOT NULL CHECK (length(title) BETWEEN 1 AND 100),
                description TEXT CHECK (description IS NULL OR length(description) BETWEEN 1 AND 1000),
                location TEXT CHECK (location IS NULL OR length(location) BETWEEN 1 AND 100),
                starts_at INTEGER NOT NULL,
                timezone TEXT NOT NULL CHECK (length(timezone) BETWEEN 1 AND 64),
                capacity INTEGER CHECK (capacity IS NULL OR capacity BETWEEN 1 AND 1000),
                status TEXT NOT NULL CHECK (status IN ({_EVENTS})),
                cancel_reason TEXT CHECK (cancel_reason IS NULL OR length(cancel_reason) BETWEEN 1 AND 300),
                queue_seq INTEGER NOT NULL DEFAULT 0 CHECK (queue_seq >= 0),
                created_at INTEGER NOT NULL,
                updated_at INTEGER NOT NULL
            )
            """,
            "CREATE INDEX events_due ON events (status, starts_at)",
            f"""
            CREATE TABLE event_rsvps (
                {_GUILD},
                event_id INTEGER NOT NULL REFERENCES events (event_id) ON DELETE CASCADE,
                user_id TEXT NOT NULL,
                status TEXT NOT NULL CHECK (status IN ({_RSVPS})),
                queue INTEGER,
                updated_at INTEGER NOT NULL,
                PRIMARY KEY (event_id, user_id),
                CHECK ((status = 'waiting') = (queue IS NOT NULL))
            )
            """,
            "CREATE UNIQUE INDEX event_rsvps_queue ON event_rsvps (event_id, queue) WHERE queue IS NOT NULL",
            f"""
            CREATE TABLE event_reminders (
                {_GUILD},
                event_id INTEGER NOT NULL REFERENCES events (event_id) ON DELETE CASCADE,
                user_id TEXT NOT NULL,
                kind INTEGER NOT NULL CHECK (kind IN (60, 10)),
                sent_at INTEGER NOT NULL,
                PRIMARY KEY (event_id, user_id, kind)
            )
            """,
            f"""
            CREATE TABLE suggestion_settings (
                guild_id TEXT PRIMARY KEY REFERENCES guild_settings (guild_id) ON DELETE CASCADE,
                channel_id TEXT,
                staff_role_id TEXT,
                {_flag('dm_author', 1)},
                updated_at INTEGER NOT NULL
            )
            """,
            """
            CREATE TABLE suggestion_counters (
                guild_id TEXT PRIMARY KEY REFERENCES guild_settings (guild_id) ON DELETE CASCADE,
                last_number INTEGER NOT NULL DEFAULT 0 CHECK (last_number BETWEEN 0 AND 999999)
            )
            """,
            f"""
            CREATE TABLE suggestions (
                suggestion_id INTEGER PRIMARY KEY AUTOINCREMENT,
                {_GUILD},
                number INTEGER NOT NULL CHECK (number BETWEEN 1 AND 999999),
                author_id TEXT NOT NULL,
                channel_id TEXT NOT NULL,
                message_id TEXT,
                content TEXT NOT NULL CHECK (length(content) BETWEEN 10 AND 1000),
                status TEXT NOT NULL DEFAULT 'pending' CHECK (status IN ({_SUGGESTIONS})),
                reason TEXT CHECK (reason IS NULL OR length(reason) BETWEEN 1 AND 300),
                staff_id TEXT,
                created_at INTEGER NOT NULL,
                updated_at INTEGER NOT NULL,
                UNIQUE (guild_id, number)
            )
            """,
            "CREATE INDEX suggestions_by_status ON suggestions (guild_id, status)",
            f"""
            CREATE TABLE suggestion_votes (
                {_GUILD},
                suggestion_id INTEGER NOT NULL REFERENCES suggestions (suggestion_id) ON DELETE CASCADE,
                user_id TEXT NOT NULL,
                value INTEGER NOT NULL CHECK (value IN (-1, 1)),
                voted_at INTEGER NOT NULL,
                PRIMARY KEY (suggestion_id, user_id)
            )
            """,
            """
            CREATE TABLE birthday_settings (
                guild_id TEXT PRIMARY KEY REFERENCES guild_settings (guild_id) ON DELETE CASCADE,
                channel_id TEXT,
                hour INTEGER NOT NULL DEFAULT 9 CHECK (hour BETWEEN 0 AND 23),
                role_id TEXT,
                updated_at INTEGER NOT NULL
            )
            """,
            f"""
            CREATE TABLE birthdays (
                {_GUILD},
                user_id TEXT NOT NULL,
                month INTEGER NOT NULL CHECK (month BETWEEN 1 AND 12),
                day INTEGER NOT NULL CHECK (day BETWEEN 1 AND CASE month WHEN 2 THEN 29 WHEN 4 THEN 30 WHEN 6 THEN 30 WHEN 9 THEN 30 WHEN 11 THEN 30 ELSE 31 END),
                year INTEGER CHECK (year IS NULL OR year BETWEEN 1900 AND 2100),
                updated_at INTEGER NOT NULL,
                PRIMARY KEY (guild_id, user_id),
                CHECK (year IS NULL OR month <> 2 OR day <> 29 OR (year % 4 = 0 AND (year % 100 <> 0 OR year % 400 = 0)))
            )
            """,
            f"""
            CREATE TABLE birthday_announcements (
                {_GUILD},
                user_id TEXT NOT NULL,
                year INTEGER NOT NULL CHECK (year BETWEEN 1900 AND 2200),
                announced_at INTEGER NOT NULL,
                PRIMARY KEY (guild_id, user_id, year)
            )
            """,
            f"""
            CREATE TABLE birthday_roles (
                {_GUILD},
                user_id TEXT NOT NULL,
                role_id TEXT NOT NULL,
                granted_at INTEGER NOT NULL,
                remove_at INTEGER NOT NULL,
                attempts INTEGER NOT NULL DEFAULT 0 CHECK (attempts >= 0),
                PRIMARY KEY (guild_id, user_id, role_id),
                CHECK (remove_at > granted_at)
            )
            """,
            "CREATE INDEX birthday_roles_due ON birthday_roles (remove_at)",
            f"""
            CREATE TABLE tempvoice_settings (
                guild_id TEXT PRIMARY KEY REFERENCES guild_settings (guild_id) ON DELETE CASCADE,
                name_template TEXT NOT NULL DEFAULT 'Salon de {{user}}' CHECK (length(name_template) BETWEEN 1 AND 100),
                user_limit INTEGER NOT NULL DEFAULT 0 CHECK (user_limit BETWEEN 0 AND 99),
                {_flag('private_text')},
                category_id TEXT,
                updated_at INTEGER NOT NULL
            )
            """,
            f"""
            CREATE TABLE tempvoice_hubs (
                {_GUILD},
                channel_id TEXT NOT NULL,
                created_at INTEGER NOT NULL,
                PRIMARY KEY (guild_id, channel_id)
            )
            """,
            f"""
            CREATE TABLE tempvoice_channels (
                temp_id INTEGER PRIMARY KEY AUTOINCREMENT,
                {_GUILD},
                hub_id TEXT NOT NULL,
                owner_id TEXT NOT NULL,
                channel_id TEXT UNIQUE,
                text_channel_id TEXT UNIQUE,
                panel_channel_id TEXT,
                panel_message_id TEXT,
                status TEXT NOT NULL CHECK (status IN ({_TEMPVOICE})),
                user_limit INTEGER NOT NULL DEFAULT 0 CHECK (user_limit BETWEEN 0 AND 99),
                {_flag('locked')},
                {_flag('hidden')},
                {_flag('muted')},
                created_at INTEGER NOT NULL,
                updated_at INTEGER NOT NULL,
                CHECK (status <> 'active' OR channel_id IS NOT NULL)
            )
            """,
            "CREATE UNIQUE INDEX tempvoice_one_per_owner ON tempvoice_channels (guild_id, owner_id)",
        ),
    ),
    Migration(
        8,
        "polls, custom commands, server themes and statistics channels",
        (
            f"""
            CREATE TABLE fun_polls (
                poll_id INTEGER PRIMARY KEY AUTOINCREMENT,
                {_GUILD},
                channel_id TEXT NOT NULL,
                message_id TEXT UNIQUE,
                author_id TEXT NOT NULL,
                question TEXT NOT NULL CHECK (length(question) BETWEEN 1 AND 300),
                answers TEXT NOT NULL CHECK (length(answers) BETWEEN 2 AND 1200),
                answer_count INTEGER NOT NULL CHECK (answer_count BETWEEN 2 AND 10),
                status TEXT NOT NULL CHECK (status IN ({_POLLS})),
                created_at INTEGER NOT NULL,
                ends_at INTEGER NOT NULL,
                closed_at INTEGER,
                CHECK (ends_at > created_at),
                CHECK (status = 'open' OR closed_at IS NOT NULL)
            )
            """,
            "CREATE INDEX fun_polls_due ON fun_polls (status, ends_at)",
            f"""
            CREATE TABLE fun_poll_votes (
                {_GUILD},
                poll_id INTEGER NOT NULL REFERENCES fun_polls (poll_id) ON DELETE CASCADE,
                user_id TEXT NOT NULL,
                choice INTEGER NOT NULL CHECK (choice BETWEEN 0 AND 9),
                voted_at INTEGER NOT NULL,
                PRIMARY KEY (poll_id, user_id)
            )
            """,
            f"""
            CREATE TABLE custom_commands (
                {_GUILD},
                name TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 32 AND name = lower(name)),
                keyword TEXT CHECK (keyword IS NULL OR (length(keyword) BETWEEN 1 AND 32 AND keyword = lower(keyword) AND instr(keyword, '%') = 0 AND instr(keyword, ' ') = 0)),
                kind TEXT NOT NULL CHECK (kind IN ({_CUSTOM})),
                body TEXT NOT NULL CHECK (length(body) BETWEEN 1 AND 2000),
                color INTEGER CHECK (color IS NULL OR color BETWEEN 0 AND 16777215),
                role_id TEXT,
                author_id TEXT NOT NULL,
                uses INTEGER NOT NULL DEFAULT 0 CHECK (uses >= 0),
                created_at INTEGER NOT NULL,
                updated_at INTEGER NOT NULL,
                PRIMARY KEY (guild_id, name),
                CHECK (kind = 'text' OR color IS NOT NULL)
            )
            """,
            "CREATE UNIQUE INDEX custom_commands_keyword ON custom_commands (guild_id, keyword) WHERE keyword IS NOT NULL",
            f"""
            CREATE TABLE theme_deployments (
                deployment_id INTEGER PRIMARY KEY AUTOINCREMENT,
                {_GUILD},
                theme TEXT NOT NULL CHECK (theme IN ({_THEMES})),
                actor_id TEXT NOT NULL,
                status TEXT NOT NULL CHECK (status IN ({_DEPLOYMENTS})),
                created INTEGER NOT NULL DEFAULT 0 CHECK (created >= 0),
                skipped INTEGER NOT NULL DEFAULT 0 CHECK (skipped >= 0),
                failed INTEGER NOT NULL DEFAULT 0 CHECK (failed >= 0),
                started_at INTEGER NOT NULL,
                finished_at INTEGER,
                CHECK (status = 'running' OR finished_at IS NOT NULL)
            )
            """,
            "CREATE UNIQUE INDEX theme_one_running ON theme_deployments (guild_id) WHERE status = 'running'",
            f"""
            CREATE TABLE guild_themes (
                guild_id TEXT PRIMARY KEY REFERENCES guild_settings (guild_id) ON DELETE CASCADE,
                theme TEXT NOT NULL CHECK (theme IN ({_THEMES})),
                deployment_id INTEGER REFERENCES theme_deployments (deployment_id) ON DELETE SET NULL,
                applied_by TEXT NOT NULL,
                applied_at INTEGER NOT NULL
            )
            """,
            """
            CREATE TABLE stats_settings (
                guild_id TEXT PRIMARY KEY REFERENCES guild_settings (guild_id) ON DELETE CASCADE,
                category_id TEXT,
                updated_at INTEGER NOT NULL
            )
            """,
            f"""
            CREATE TABLE stats_channels (
                channel_id TEXT PRIMARY KEY,
                {_GUILD},
                kind TEXT NOT NULL CHECK (kind IN ({_STATS})),
                goal INTEGER CHECK (goal IS NULL OR goal BETWEEN 1 AND 10000000),
                last_value INTEGER,
                last_name TEXT,
                renamed_at INTEGER,
                created_at INTEGER NOT NULL,
                CHECK (kind = 'goal' OR goal IS NULL),
                CHECK (kind <> 'goal' OR goal IS NOT NULL)
            )
            """,
            "CREATE UNIQUE INDEX stats_one_per_kind ON stats_channels (guild_id, kind)",
        ),
    ),
    Migration(
        9,
        "companion: absences, activity, voice time, timers, reminders, zones and rates",
        (
            f"""
            CREATE TABLE companion_settings (
                guild_id TEXT PRIMARY KEY REFERENCES guild_settings (guild_id) ON DELETE CASCADE,
                {_flag("afk_notices", 1)},
                notice_seconds INTEGER NOT NULL DEFAULT 30 CHECK (notice_seconds BETWEEN 5 AND 300),
                {_flag("activity", 1)},
                {_flag("channel_alerts", 1)},
                updated_at INTEGER NOT NULL
            )
            """,
            """
            CREATE TABLE afk_status (
                user_id TEXT PRIMARY KEY,
                reason TEXT NOT NULL DEFAULT '' CHECK (length(reason) <= 120),
                since INTEGER NOT NULL,
                until INTEGER CHECK (until IS NULL OR until > since),
                absence_id INTEGER NOT NULL
            )
            """,
            f"""
            CREATE TABLE afk_mentions (
                user_id TEXT NOT NULL,
                message_id TEXT NOT NULL,
                {_GUILD},
                channel_id TEXT NOT NULL,
                author_id TEXT NOT NULL,
                absence_id INTEGER NOT NULL,
                created_at INTEGER NOT NULL,
                PRIMARY KEY (user_id, message_id)
            )
            """,
            "CREATE INDEX afk_mentions_absence ON afk_mentions (user_id, absence_id, created_at)",
            f"""
            CREATE TABLE activity_counts (
                {_GUILD},
                channel_id TEXT NOT NULL,
                user_id TEXT NOT NULL,
                slot INTEGER NOT NULL,
                messages INTEGER NOT NULL DEFAULT 0 CHECK (messages >= 0),
                PRIMARY KEY (guild_id, channel_id, user_id, slot)
            ) WITHOUT ROWID
            """,
            "CREATE INDEX activity_counts_user ON activity_counts (user_id, slot)",
            f"""
            CREATE TABLE voice_seconds (
                {_GUILD},
                user_id TEXT NOT NULL,
                slot INTEGER NOT NULL,
                seconds INTEGER NOT NULL DEFAULT 0 CHECK (seconds BETWEEN 0 AND 900),
                PRIMARY KEY (guild_id, user_id, slot)
            ) WITHOUT ROWID
            """,
            "CREATE INDEX voice_seconds_user ON voice_seconds (user_id, slot)",
            """
            CREATE TABLE echo_voice_days (
                user_id TEXT NOT NULL,
                day INTEGER NOT NULL,
                seconds INTEGER NOT NULL CHECK (seconds BETWEEN 0 AND 86400),
                PRIMARY KEY (user_id, day)
            ) WITHOUT ROWID
            """,
            """
            CREATE TABLE companion_prefs (
                user_id TEXT PRIMARY KEY,
                zone TEXT CHECK (zone IS NULL OR length(zone) BETWEEN 1 AND 64),
                updated_at INTEGER NOT NULL
            )
            """,
            """
            CREATE TABLE exchange_rates (
                user_id TEXT NOT NULL,
                base TEXT NOT NULL CHECK (length(base) = 3),
                quote TEXT NOT NULL CHECK (length(quote) = 3 AND quote <> base),
                rate REAL NOT NULL CHECK (rate > 0),
                updated_at INTEGER NOT NULL,
                PRIMARY KEY (user_id, base, quote)
            )
            """,
            f"""
            CREATE TABLE companion_timers (
                timer_id INTEGER PRIMARY KEY AUTOINCREMENT,
                user_id TEXT NOT NULL,
                {_OPTIONAL_GUILD},
                channel_id TEXT,
                kind TEXT NOT NULL CHECK (kind IN ({_TIMERS})),
                label TEXT NOT NULL CHECK (length(label) BETWEEN 1 AND 80),
                duration INTEGER NOT NULL CHECK (duration BETWEEN 5 AND 86400),
                ends_at INTEGER,
                remaining INTEGER CHECK (remaining IS NULL OR remaining > 0),
                phase TEXT CHECK (phase IS NULL OR phase IN ({_PHASES})),
                cycle INTEGER NOT NULL DEFAULT 1 CHECK (cycle >= 1),
                cycles INTEGER NOT NULL DEFAULT 1 CHECK (cycles BETWEEN 1 AND 12),
                rest INTEGER NOT NULL DEFAULT 0 CHECK (rest BETWEEN 0 AND 1800),
                created_at INTEGER NOT NULL,
                CHECK ((ends_at IS NULL) <> (remaining IS NULL)),
                CHECK (channel_id IS NULL OR guild_id IS NOT NULL),
                CHECK ((kind = 'pomodoro') = (phase IS NOT NULL))
            )
            """,
            "CREATE INDEX companion_timers_due ON companion_timers (ends_at) WHERE ends_at IS NOT NULL",
            "CREATE UNIQUE INDEX companion_timers_label ON companion_timers (user_id, label)",
            f"""
            CREATE TABLE companion_reminders (
                reminder_id INTEGER PRIMARY KEY AUTOINCREMENT,
                user_id TEXT NOT NULL,
                {_OPTIONAL_GUILD},
                channel_id TEXT,
                body TEXT NOT NULL CHECK (length(body) BETWEEN 1 AND 500),
                due_at INTEGER NOT NULL,
                created_at INTEGER NOT NULL,
                CHECK (channel_id IS NULL OR guild_id IS NOT NULL)
            )
            """,
            "CREATE INDEX companion_reminders_due ON companion_reminders (due_at)",
            """
            CREATE TABLE echo_imports (
                source TEXT NOT NULL,
                item TEXT NOT NULL,
                imported_at INTEGER NOT NULL,
                PRIMARY KEY (source, item)
            ) WITHOUT ROWID
            """,
        ),
    ),
    Migration(
        10,
        "web music, volume where 100 is the original level",
        (
            """
            CREATE TABLE music_settings_v10 (
                guild_id TEXT PRIMARY KEY REFERENCES guild_settings (guild_id) ON DELETE CASCADE,
                volume INTEGER NOT NULL DEFAULT 100 CHECK (volume BETWEEN 0 AND 200),
                dj_role_id TEXT,
                idle_secs INTEGER NOT NULL DEFAULT 180 CHECK (idle_secs BETWEEN 30 AND 3600),
                updated_at INTEGER NOT NULL
            )
            """,
            "INSERT INTO music_settings_v10 (guild_id, volume, dj_role_id, idle_secs, updated_at) SELECT guild_id, MIN(200, volume * 2), dj_role_id, idle_secs, updated_at FROM music_settings",
            "DROP TABLE music_settings",
            "ALTER TABLE music_settings_v10 RENAME TO music_settings",
            f"""
            CREATE TABLE music_tracks_v10 (
                guild_id TEXT NOT NULL REFERENCES guild_settings (guild_id) ON DELETE CASCADE,
                playlist_id INTEGER NOT NULL REFERENCES music_playlists (playlist_id) ON DELETE CASCADE,
                position INTEGER NOT NULL CHECK (position BETWEEN 0 AND 99),
                kind TEXT NOT NULL CHECK (kind IN ({_TRACKS_V10})),
                ref TEXT NOT NULL CHECK (length(ref) BETWEEN 1 AND 512),
                title TEXT NOT NULL CHECK (length(title) BETWEEN 1 AND 100),
                added_at INTEGER NOT NULL,
                PRIMARY KEY (playlist_id, position)
            )
            """,
            "INSERT INTO music_tracks_v10 (guild_id, playlist_id, position, kind, ref, title, added_at) SELECT guild_id, playlist_id, position, kind, ref, title, added_at FROM music_tracks",
            "DROP TABLE music_tracks",
            "ALTER TABLE music_tracks_v10 RENAME TO music_tracks",
            f"""
            CREATE TABLE music_likes_v10 (
                guild_id TEXT NOT NULL REFERENCES guild_settings (guild_id) ON DELETE CASCADE,
                user_id TEXT NOT NULL,
                kind TEXT NOT NULL CHECK (kind IN ({_TRACKS_V10})),
                ref TEXT NOT NULL CHECK (length(ref) BETWEEN 1 AND 512),
                title TEXT NOT NULL CHECK (length(title) BETWEEN 1 AND 100),
                liked_at INTEGER NOT NULL,
                PRIMARY KEY (guild_id, user_id, kind, ref)
            )
            """,
            "INSERT INTO music_likes_v10 (guild_id, user_id, kind, ref, title, liked_at) SELECT guild_id, user_id, kind, ref, title, liked_at FROM music_likes",
            "DROP TABLE music_likes",
            "ALTER TABLE music_likes_v10 RENAME TO music_likes",
            "ALTER TABLE fun_polls ADD COLUMN multiple INTEGER NOT NULL DEFAULT 0 CHECK (multiple IN (0, 1))",
            f"""
            CREATE TABLE fun_poll_votes_v10 (
                {_GUILD},
                poll_id INTEGER NOT NULL REFERENCES fun_polls (poll_id) ON DELETE CASCADE,
                user_id TEXT NOT NULL,
                choice INTEGER NOT NULL CHECK (choice BETWEEN 0 AND 9),
                voted_at INTEGER NOT NULL,
                PRIMARY KEY (poll_id, user_id, choice)
            )
            """,
            "INSERT INTO fun_poll_votes_v10 (guild_id, poll_id, user_id, choice, voted_at) SELECT guild_id, poll_id, user_id, choice, voted_at FROM fun_poll_votes",
            "DROP TABLE fun_poll_votes",
            "ALTER TABLE fun_poll_votes_v10 RENAME TO fun_poll_votes",
            "ALTER TABLE birthday_settings ADD COLUMN message TEXT CHECK (message IS NULL OR length(message) BETWEEN 1 AND 500)",
            f"""
            CREATE TABLE stats_channels_v10 (
                channel_id TEXT PRIMARY KEY,
                {_GUILD},
                kind TEXT NOT NULL CHECK (kind IN ({_STATS_V10})),
                goal INTEGER CHECK (goal IS NULL OR goal BETWEEN 1 AND 10000000),
                last_value INTEGER,
                last_name TEXT,
                renamed_at INTEGER,
                created_at INTEGER NOT NULL,
                CHECK (kind = 'goal' OR goal IS NULL),
                CHECK (kind <> 'goal' OR goal IS NOT NULL)
            )
            """,
            "INSERT INTO stats_channels_v10 (channel_id, guild_id, kind, goal, last_value, last_name, renamed_at, created_at) SELECT channel_id, guild_id, kind, goal, last_value, last_name, renamed_at, created_at FROM stats_channels",
            "DROP TABLE stats_channels",
            "ALTER TABLE stats_channels_v10 RENAME TO stats_channels",
            "CREATE UNIQUE INDEX stats_one_per_kind ON stats_channels (guild_id, kind)",
        ),
    ),
)

LATEST_VERSION = MIGRATIONS[-1].version
