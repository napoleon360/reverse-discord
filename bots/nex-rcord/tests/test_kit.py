from __future__ import annotations

import re
import unittest
from pathlib import Path
from typing import Any, cast

from nex_rcord.core.i18n import Catalog
from nex_rcord.ui import (
    CATEGORIES,
    KIND_TONES,
    PANEL_TTL,
    TONES,
    Choice,
    Field,
    card,
    category_color,
    confirm,
    contrast,
    every_color,
    failure,
    is_nex_id,
    kind_color,
    menu,
    modal,
    pager,
    paginate,
    panel_id,
    read_panel_id,
    refusal,
    success,
    text_field,
    tone_color,
)

THEME = Path(__file__).resolve().parents[3] / "apps" / "desktop" / "ui" / "src" / "theme.css"
THEMES = ("dark", "light", "midnight_obsidian", "abyssal_cyan", "crimson_eclipse", "emerald_forest")
SURFACE = re.compile(r':where\(([^)]*)\)\s*\{[^}]*?--rcord-surface-raised:\s*#([0-9a-fA-F]{6})', re.S)
PREFIX_SYNTAX = re.compile(r"(?<![\w{%])%[a-z]|pr[ée]fix", re.I)


def surfaces() -> dict[str, int]:
    found: dict[str, int] = {}
    for selector, color in SURFACE.findall(THEME.read_text(encoding="utf-8")):
        for theme in THEMES:
            if f'data-theme="{theme}"' in selector:
                found[theme] = int(color, 16)
    return found


def plain(value: object) -> dict[str, Any]:
    return cast("dict[str, Any]", value)


def translate(catalog: Catalog) -> Any:
    def t(key: str, /, **values: object) -> str:
        return catalog.text("fr", key, **values)

    return t


class Palette(unittest.TestCase):
    def test_every_theme_surface_is_read_from_the_stylesheet(self) -> None:
        self.assertEqual(set(surfaces()), set(THEMES))

    def test_every_color_stays_readable_on_the_six_themes(self) -> None:
        for name, color in every_color().items():
            for theme, surface in surfaces().items():
                self.assertGreaterEqual(contrast(color, surface), 3.0, f"{name} on {theme}")

    def test_one_color_per_category_and_status(self) -> None:
        self.assertEqual(len(set(CATEGORIES.values())), len(CATEGORIES))
        self.assertEqual(len(set(TONES.values())), len(TONES))
        self.assertTrue(set(CATEGORIES.values()).isdisjoint(TONES.values()))
        self.assertEqual(category_color("moderation"), CATEGORIES["moderation"])
        for kind, tone in KIND_TONES.items():
            self.assertEqual(kind_color(kind), tone_color(tone))
        self.assertEqual(kind_color("inconnu"), tone_color("info"))


class Templates(unittest.TestCase):
    def setUp(self) -> None:
        self.t = translate(Catalog.load())

    def test_success_is_one_green_card(self) -> None:
        panel = success("Réglage enregistré", "Les journaux iront dans <#1>.")
        embed = plain(panel.embeds[0].to_dict())
        self.assertEqual((embed["title"], embed["color"], panel.rows), ("Réglage enregistré", tone_color("success"), []))

    def test_failure_gives_the_cause_then_what_to_do(self) -> None:
        embed = plain(failure(self.t, "Action impossible", "Durée invalide.", "Écrivez 10m, 2h ou 7d.").embeds[0].to_dict())
        self.assertEqual(embed["description"], "Durée invalide.")
        self.assertEqual(embed["color"], tone_color("error"))
        self.assertEqual([field["name"] for field in embed["fields"]], ["Que faire"])
        bare = plain(failure(self.t, "Action impossible", "Durée invalide.").embeds[0].to_dict())
        self.assertNotIn("fields", bare)

    def test_refusal_names_the_missing_permission(self) -> None:
        embed = plain(refusal(self.t, "Vous n’avez pas la permission de faire cela.", permissions="Bannir des membres", remedy="Demandez-la.").embeds[0].to_dict())
        self.assertEqual(embed["title"], "Action refusée")
        self.assertEqual([(field["name"], field["value"]) for field in embed["fields"]], [("Permission requise", "Bannir des membres"), ("Que faire", "Demandez-la.")])

    def test_confirmation_offers_a_danger_button_and_a_cancel(self) -> None:
        panel = confirm(self.t, "Supprimer le cas n° 3 ?", "La suppression est définitive.", confirm_id="nex:case:confirm:1.a:3", cancel_id="nex:case:show:1.a:3", confirm_label="Confirmer", fields=[Field("Membre", "<@1>", True)])
        row = plain(panel.rows[0].to_dict())
        styles = [(button["style"], button["label"]) for button in row["components"]]
        self.assertEqual(styles, [("danger", "Confirmer"), ("secondary", "Annuler")])
        gentle = confirm(self.t, "Effacer ?", "Première étape.", confirm_id="nex:a:b:1.a", cancel_id="nex:a:c:1.a", confirm_label="Continuer", tone="warning")
        self.assertEqual(plain(gentle.rows[0].to_dict())["components"][0]["style"], "primary")
        self.assertEqual(plain(gentle.embeds[0].to_dict())["color"], tone_color("warning"))

    def test_cards_drop_empty_fields_and_clip_long_text(self) -> None:
        embed = plain(card("t" * 300, color=1, description="d", fields=[Field("vide", "  "), Field("n", "v" * 2000)]).to_dict())
        self.assertEqual(len(embed["title"]), 256)
        self.assertEqual([len(field["value"]) for field in embed["fields"]], [1024])

    def test_menus_keep_emojis_descriptions_and_one_default(self) -> None:
        row = plain(menu("nex:a:b:1.a", "Choisir", [Choice("Un", "1", "premier", "🧭", True), Choice("Deux", "2", default=True)]).to_dict())
        select = row["components"][0]
        self.assertEqual(select["options"][0]["emoji"], "🧭")
        self.assertEqual(select["options"][0]["description"], "premier")
        self.assertEqual([option.get("default", False) for option in select["options"]], [True, False])
        with self.assertRaises(ValueError):
            menu("nex:a:b:1.a", "Choisir", [])

    def test_modals_show_an_example_and_clear_limits(self) -> None:
        field = text_field("jours", "Jours avant expiration (0 = jamais) et plus encore", placeholder="Ex. 30 (de 0 à 3650)", max_length=4, value="123456")
        built = plain(modal("nex:cfg:expsave:1.a", "Un titre de modale bien trop long pour tenir dans la limite", field).to_dict())
        self.assertLessEqual(len(built["title"]), 45)
        entry = built["components"][0]
        self.assertLessEqual(len(entry["label"]), 45)
        self.assertEqual((entry["placeholder"], entry["max_length"], entry["value"]), ("Ex. 30 (de 0 à 3650)", 4, "1234"))


class Pagination(unittest.TestCase):
    def setUp(self) -> None:
        self.t = translate(Catalog.load())

    def test_pages_are_clamped(self) -> None:
        self.assertEqual(paginate(0, 3, 5).number, 1)
        self.assertEqual(paginate(0, 3, 5).count, 1)
        page = paginate(12, 9, 5)
        self.assertEqual((page.number, page.count, page.offset, page.first, page.last), (3, 3, 10, False, True))
        self.assertEqual(paginate(12, -4, 5).offset, 0)
        with self.assertRaises(ValueError):
            paginate(3, 1, 0)

    def test_pager_shows_previous_page_number_next_and_back(self) -> None:
        row = pager(self.t, paginate(12, 1, 5), target=lambda number: f"nex:hist:page:1.a:7:{number}", indicator="nex:hist:pages:1.a:7", back="nex:help:home:1.a")
        assert row is not None
        buttons = plain(row.to_dict())["components"]
        self.assertEqual([button["label"] for button in buttons], ["Précédent", "Page 1 sur 3", "Suivant", "Retour"])
        self.assertEqual([button.get("disabled", False) for button in buttons], [True, True, False, False])
        self.assertEqual(buttons[2]["custom_id"], "nex:hist:page:1.a:7:2")

    def test_a_single_page_needs_no_pager(self) -> None:
        self.assertIsNone(pager(self.t, paginate(3, 1, 5), target=str, indicator="x"))
        alone = pager(self.t, paginate(3, 1, 5), target=str, indicator="x", back="nex:a:b:1.a")
        assert alone is not None
        self.assertEqual([button["label"] for button in plain(alone.to_dict())["components"]], ["Retour"])


class PanelIds(unittest.TestCase):
    def test_ids_carry_owner_time_and_arguments(self) -> None:
        custom = panel_id("case", "show", 12, owner="1003", now=1_800_000_000)
        self.assertTrue(is_nex_id(custom))
        self.assertLessEqual(len(custom), 100)
        read = read_panel_id(custom)
        assert read is not None
        self.assertEqual((read.key, read.owner, read.args), ("case:show", "1003", ("12",)))
        self.assertTrue(read.owned_by("1003"))
        self.assertFalse(read.owned_by("1004"))

    def test_ids_expire_after_the_panel_lifetime(self) -> None:
        read = read_panel_id(panel_id("help", "home", owner="1", now=1_000))
        assert read is not None
        self.assertFalse(read.expired(1_000 + PANEL_TTL))
        self.assertTrue(read.expired(1_000 + PANEL_TTL + 1))
        self.assertTrue(read.expired(1_000 - PANEL_TTL - 1))

    def test_old_and_malformed_ids_are_not_panels(self) -> None:
        for raw in ("nex:case:edit:3", "nex:hist:page:1004:2", "nex::x:1.a", "nex:a:b:x.1", "nex:a:b:1", "autre:a:b:1.a"):
            self.assertIsNone(read_panel_id(raw), raw)
        with self.assertRaises(ValueError):
            panel_id("help", "cmd", "slash:mod.warn", owner="1", now=1)
        with self.assertRaises(ValueError):
            panel_id("help", "cmd", "x" * 100, owner="1", now=1)


class NoPrefixSyntax(unittest.TestCase):
    def test_no_text_shows_a_prefix_command(self) -> None:
        catalog = Catalog.load()
        for locale in catalog.locales:
            for key in sorted(catalog.keys(locale)):
                text = catalog.raw(locale, key) or ""
                self.assertIsNone(PREFIX_SYNTAX.search(text), f"{locale} {key}: {text}")


if __name__ == "__main__":
    unittest.main()
