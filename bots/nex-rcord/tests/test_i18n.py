from __future__ import annotations

import ast
import json
import re
import tempfile
import unittest
from pathlib import Path

import nex_rcord
from nex_rcord.core.i18n import DEFAULT_LOCALE, LOCALE_DIR, LOCALES, Catalog, fill, format_date, normalize_locale, placeholders, resolve_locale
from nex_rcord.core.levels import ANNOUNCE_MODES, ANNOUNCE_STYLES, BOARD_KINDS, BOARD_PERIODS, REWARD_MODES
from nex_rcord.cogs.welcome_roles import MASS_TARGETS
from nex_rcord.core.automod import ACTIONS, LISTED_RULES
from nex_rcord.core.captcha import SENTENCES
from nex_rcord.cogs.casino import GAMES
from nex_rcord.cogs.tickets import PERIODS
from nex_rcord.core.audio_sources import STATION_KEYS
from nex_rcord.core.music import FILTERS
from nex_rcord.core.player import VOICE_REFUSALS
from nex_rcord.cogs.economy import ADMIN_PAGES, FORMS, TOGGLES
from nex_rcord.core.casino import COIN_SIDES, ROULETTE_BETS
from nex_rcord.core.economy import WORK_EVENTS
from nex_rcord.core.market import EVENTS
from nex_rcord.cogs.config_utils import SETUP_MODULES
from nex_rcord.cogs.fun import BALL_ANSWERS, MOVES
from nex_rcord.cogs.help import CATEGORY_ORDER
from nex_rcord.core.ai import AI_REASONS
from nex_rcord.core.convert import FAMILIES
from nex_rcord.core.migrations import AUTOMOD_RULES, CUSTOM_KINDS, ECONOMY_JOBS, POMODORO_PHASES, RSVP_STATUSES, SHOP_KINDS, STAT_KINDS, SUGGESTION_STATUSES, THEME_KEYS, TRANSACTION_KINDS
from nex_rcord.core.sections import MENU_GROUPS, SECTION_GROUPS
from nex_rcord.core.themes import THEMES
from nex_rcord.core.permissions import PERMISSION_NAMES
from nex_rcord.core.sanctions import PURGE_CHOICES
from nex_rcord.core.welcome_store import AUTOROLE_MODES

PACKAGE = Path(nex_rcord.__file__).resolve().parent
SECTIONS = ("logs", "langue", "sanctions", "roles", "traduction", "diagnostic", "donnees", "fuseau", "perso", "stats", "themes", "automod", "antiraid", "antinuke", "captcha", "arrivee", "depart", "autoroles", "reglement", "panneaux", "niveaux", "multiplicateurs", "recompenses", "annonces", "economie", "musique", "tickets", "giveaways", "evenements", "suggestions", "anniversaires", "vocaux", "compagnon")
KEY = re.compile(r"^(?:actions|automod|autoroles|ban|birthdays|captcha|cases|casino|clearwarns|commands|community|companion|config|custom|diagnostic|dm|economy|errors|events|fun|giveaways|help|hierarchy|info|language|levels|lock|market|massrole|menus|moderation|music|note|nuke|options|owner|permissions|profile|raid|rolepanels|rules|security|setup|shop|slowmode|stats|suggestions|tempban|tempvoice|themes|thresholds|tickets|timeout|tools|translation|unban|unlock|untimeout|unwarn|welcome)\.[a-z_.\-]+$")


def literal_keys() -> set[str]:
    found: set[str] = set()
    for path in PACKAGE.rglob("*.py"):
        for node in ast.walk(ast.parse(path.read_text(encoding="utf-8"))):
            if isinstance(node, ast.Constant) and isinstance(node.value, str) and KEY.match(node.value) and not node.value.endswith((".", "_")):
                found.add(node.value)
    return found


class CatalogParity(unittest.TestCase):
    def setUp(self) -> None:
        self.catalog = Catalog.load()

    def test_every_locale_has_a_file(self) -> None:
        self.assertEqual(sorted(self.catalog.locales), sorted(LOCALES))
        for locale in LOCALES:
            self.assertTrue((LOCALE_DIR / f"{locale}.json").is_file())

    def test_french_and_english_have_the_same_keys(self) -> None:
        self.assertEqual(self.catalog.keys("fr") - self.catalog.keys("en"), set())
        self.assertEqual(self.catalog.keys("en") - self.catalog.keys("fr"), set())

    def test_variables_match_between_languages(self) -> None:
        mismatched = [key for key in sorted(self.catalog.keys("fr")) if placeholders(self.catalog.raw("fr", key) or "") != placeholders(self.catalog.raw("en", key) or "")]
        self.assertEqual(mismatched, [])

    def test_no_empty_message(self) -> None:
        for locale in LOCALES:
            empty = [key for key in self.catalog.keys(locale) if not (self.catalog.raw(locale, key) or "").strip()]
            self.assertEqual(empty, [], locale)

    def test_every_key_written_in_the_code_exists(self) -> None:
        missing = sorted(key for key in literal_keys() if not self.catalog.has(key))
        self.assertEqual(missing, [])

    def test_dynamic_key_families_are_complete(self) -> None:
        families = {
            "cases.dm_": ("sent", "failed", "disabled"),
            "language.names.": LOCALES,
            "translation.names.": ("deepl", "libretranslate"),
            "actions.": ("warn", "unwarn", "clearwarns", "timeout", "untimeout", "kick", "ban", "unban", "softban", "note"),
            "syntax.": ("boolean", "channel", "duration", "integer", "member", "members", "role", "text", "word"),
            "help.examples.": ("boolean", "channel", "duration", "member", "members", "role", "text", "word"),
            "help.categories.": CATEGORY_ORDER,
            "help.blurb.": CATEGORY_ORDER,
            "help.menu.": ("infos-membre", "casier", "warn-rapide", "signaler-au-staff", "infos-traduire-message", "fond-de-carte-xp"),
            "config.sections.": SECTIONS,
            "config.blurb.": SECTIONS,
            "config.groups.": SECTION_GROUPS,
            "config.pick_": MENU_GROUPS,
            "custom.kinds.": CUSTOM_KINDS,
            "stats.kinds.": STAT_KINDS,
            "stats.blurb.": STAT_KINDS,
            "themes.names.": THEME_KEYS,
            "themes.blurb.": THEME_KEYS,
            "themes.roles.": tuple(role.key for theme in THEMES.values() for role in theme.roles),
            "themes.categories.": tuple(category.key for theme in THEMES.values() for category in theme.categories),
            "themes.channels.": tuple(channel.key for theme in THEMES.values() for category in theme.categories for channel in category.channels),
            "setup.modules.": SETUP_MODULES,
            "setup.modules_blurb.": SETUP_MODULES,
            "fun.ball.": tuple(str(index) for index in range(BALL_ANSWERS)),
            "fun.moves.": MOVES,
            "fun.coin.": ("heads", "tails"),
            "fun.vote_": ("added", "changed", "removed"),
            "fun.duel_": ("refused", "cancelled", "expired"),
            "profile.months.": tuple(str(month) for month in range(1, 13)),
            "events.rsvp.": RSVP_STATUSES,
            "suggestions.statuses.": SUGGESTION_STATUSES,
            "tempvoice.audit_": ("create", "delete", "sync", "limit", "rename", "transfer", "locked", "hidden", "muted"),
            "music.stations.": STATION_KEYS,
            "music.station_blurb.": STATION_KEYS,
            "music.filters.": FILTERS,
            "music.filter_blurb.": FILTERS,
            "music.actions.": ("skip", "stop", "clearqueue"),
            "music.voice_refused_": tuple(str(code) for code in VOICE_REFUSALS),
            "tickets.periods.": tuple(PERIODS),
            "economy.jobs.": ECONOMY_JOBS,
            "economy.job_blurb.": ECONOMY_JOBS,
            "economy.events.": tuple(event for event, _ in WORK_EVENTS if event != "normal"),
            "economy.kinds.": TRANSACTION_KINDS,
            "economy.fields.": tuple({column for columns in FORMS.values() for column in columns} | set(TOGGLES)),
            "economy.forms.": tuple(FORMS),
            "economy.pages.": ADMIN_PAGES,
            "economy.toggled.": tuple(f"{column}_{state}" for column in TOGGLES for state in ("on", "off")),
            "shop.kinds.": SHOP_KINDS,
            "market.events.": EVENTS,
            "market.event_lines.": EVENTS,
            "casino.games.": GAMES,
            "casino.rules.": GAMES,
            "casino.bets.": tuple(ROULETTE_BETS),
            "casino.colors.": ("rouge", "noir", "vert"),
            "casino.sides.": COIN_SIDES,
            "casino.bj_outcomes.": ("blackjack", "win", "push", "lose", "bust"),
            "casino.duel_": ("refused", "cancelled", "expired"),
            "levels.kinds.": BOARD_KINDS,
            "levels.periods.": BOARD_PERIODS,
            "levels.reward_modes.": REWARD_MODES,
            "levels.announce_modes.": ANNOUNCE_MODES,
            "levels.announce_styles.": ANNOUNCE_STYLES,
            "levels.confirm_": ("add", "set", "reset", "wipe", "move"),
            "levels.toggled_": ("enabled_on", "enabled_off", "voice_enabled_on", "voice_enabled_off", "antifarm_on", "antifarm_off"),
            "moderation.log_titles.": ("clear", "lock", "unlock", "slowmode"),
            "moderation.purge.": PURGE_CHOICES,
            "automod.rules.": AUTOMOD_RULES,
            "automod.blurb.": AUTOMOD_RULES,
            "automod.help.": AUTOMOD_RULES,
            "automod.actions.": ACTIONS,
            "automod.limits.": tuple(rule for rule in AUTOMOD_RULES if rule not in LISTED_RULES),
            "automod.limit_labels.": tuple(rule for rule in AUTOMOD_RULES if rule not in LISTED_RULES),
            "automod.list_titles.": LISTED_RULES,
            "automod.list_empty.": LISTED_RULES,
            "automod.list_labels.": LISTED_RULES,
            "automod.list_placeholders.": LISTED_RULES,
            "raid.young.": ("kick", "quarantine"),
            "nuke.families.": ("channels", "roles", "webhooks"),
            "captcha.sentence_": tuple(str(index) for index in range(1, SENTENCES + 1)),
            "welcome.modes.": ("text", "embed", "card"),
            "welcome.default_": ("join", "leave", "dm"),
            "welcome.card_join_": ("title", "count", "alt"),
            "welcome.card_leave_": ("title", "count", "alt"),
            "welcome.embed_": ("join_title", "leave_title"),
            "autoroles.modes.": AUTOROLE_MODES,
            "rolepanels.styles.": ("buttons", "menu"),
            "massrole.stopped.": ("forbidden", "error", "cancelled"),
            "massrole.targets.": MASS_TARGETS,
            "massrole.title_": ("add", "remove"),
            "companion.weekdays.": tuple(str(day) for day in range(7)),
            "companion.phases.": POMODORO_PHASES,
            "companion.families.": FAMILIES,
            "companion.ai_reasons.": AI_REASONS,
            "companion.pomodoro_": ("rest_title", "work_title"),
            "fun.dice_modes.": ("advantage", "disadvantage"),
        }
        for family, suffixes in families.items():
            for suffix in suffixes:
                self.assertTrue(self.catalog.has(family + suffix), family + suffix)

    def test_every_permission_has_a_label(self) -> None:
        for name, _bit in PERMISSION_NAMES:
            self.assertTrue(self.catalog.has(f"permissions.{name}"), name)

    def test_slash_descriptions_fit_the_limit(self) -> None:
        for locale in LOCALES:
            for key in self.catalog.keys(locale):
                if key.startswith(("commands.", "options.")):
                    self.assertLessEqual(len(self.catalog.raw(locale, key) or ""), 100, key)

    def test_french_uses_the_formal_vous(self) -> None:
        informal = re.compile(r"\b(tu|ton|ta|tes|toi)\b", re.IGNORECASE)
        offenders = [key for key in self.catalog.keys("fr") if informal.search(self.catalog.raw("fr", key) or "")]
        self.assertEqual(offenders, [])


class Lookup(unittest.TestCase):
    def test_fallback_goes_to_french_then_to_the_key(self) -> None:
        catalog = Catalog({"fr": {"a.b": "Bonjour {name}", "a.c": "Seulement en français"}, "en": {"a.b": "Hello {name}"}})
        self.assertEqual(catalog.text("en", "a.b", name="Camille"), "Hello Camille")
        self.assertEqual(catalog.text("en", "a.c"), "Seulement en français")
        self.assertEqual(catalog.text("de", "a.b", name="Camille"), "Bonjour Camille")
        self.assertEqual(catalog.text("fr", "a.inconnu"), "a.inconnu")

    def test_fill_leaves_unknown_and_braces_alone(self) -> None:
        self.assertEqual(fill("{a} {b} {{c}} {Z}", {"a": 1}), "1 {b} {{c}} {Z}")
        self.assertEqual(fill("{a}", {"a": "{b}"}), "{b}")

    def test_locale_resolution(self) -> None:
        self.assertEqual(resolve_locale("en", "fr"), "en")
        self.assertEqual(resolve_locale(None, "en"), "en")
        self.assertEqual(resolve_locale(None, None), DEFAULT_LOCALE)
        self.assertEqual(resolve_locale("xx", None), DEFAULT_LOCALE)
        self.assertEqual(normalize_locale(" EN-gb "), "en")
        self.assertIsNone(normalize_locale("de"))

    def test_dates_follow_the_locale(self) -> None:
        self.assertEqual(format_date(0, "fr"), "01/01/1970 00:00 UTC")
        self.assertEqual(format_date(0, "en"), "1970-01-01 00:00 UTC")

    def test_loading_refuses_a_broken_catalog(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            Path(folder, "fr.json").write_text(json.dumps({"a.b": 3}), encoding="utf-8")
            with self.assertRaises(ValueError):
                Catalog.load(Path(folder))


if __name__ == "__main__":
    unittest.main()
