from __future__ import annotations

import ast
import json
import re
import tempfile
import unittest
from pathlib import Path

import nex_rcord
from nex_rcord.core.i18n import DEFAULT_LOCALE, LOCALE_DIR, LOCALES, Catalog, fill, format_date, normalize_locale, placeholders, resolve_locale
from nex_rcord.core.permissions import PERMISSION_NAMES

PACKAGE = Path(nex_rcord.__file__).resolve().parent
KEY = re.compile(r"^(?:actions|ban|cases|clearwarns|commands|config|diagnostic|dm|errors|hierarchy|language|lock|menus|moderation|note|options|permissions|slowmode|tempban|thresholds|timeout|translation|unban|unlock|untimeout|unwarn)\.[a-z_.\-]+$")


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
            "help.categories.": ("general", "moderation", "config", "menus"),
            "help.blurb.": ("general", "moderation", "config", "menus"),
            "help.menu.": ("infos-membre", "casier", "warn-rapide", "signaler-au-staff", "infos-traduire-message"),
            "config.sections.": ("logs", "langue", "sanctions", "roles", "traduction", "diagnostic", "donnees"),
            "config.blurb.": ("logs", "langue", "sanctions", "roles", "traduction", "diagnostic", "donnees"),
            "moderation.log_titles.": ("clear", "lock", "unlock", "slowmode"),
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
