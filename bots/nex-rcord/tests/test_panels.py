from __future__ import annotations

import re
import unittest

from nex_rcord.cogs.help import ALIASES, CATEGORY_ORDER, category_of
from nex_rcord.core.parsers import fold_words
from nex_rcord.ui import LOCKED, PANEL_TTL, panel_id

from .slash import Panels, Reply
from .support import GUILD, HELPER_ROLE, LOGS, MEMBER, MOD_ROLE, MODERATOR, OTHER, OWNER

LABEL = re.compile(r"`(/[^`]+)`")


class HelpCenter(unittest.IsolatedAsyncioTestCase):
    def setUp(self) -> None:
        self.panels = Panels()

    def tearDown(self) -> None:
        self.panels.close()

    async def test_home_counts_every_category_from_the_registry(self) -> None:
        reply = await self.panels.slash(MODERATOR, "help")
        self.assertTrue(reply.ephemeral)
        self.assertEqual(reply.embeds[0]["title"], "Centre d’aide de Nex")
        counts = {field["name"].split(" ", 1)[1]: field["value"].split("\n")[0] for field in reply.embeds[0]["fields"]}
        commands = self.panels.registry.commands
        self.assertEqual(counts["Modération"], f"{sum(1 for command in commands if command.path[0] == 'mod')} commande(s)")
        self.assertEqual(counts["Configuration"], f"{sum(1 for command in commands if category_of(command) == 'config')} commande(s)")
        self.assertEqual(counts["Sécurité"], f"{sum(1 for command in commands if category_of(command) == 'security')} commande(s)")
        self.assertEqual(counts["Accueil et rôles"], f"{sum(1 for command in commands if category_of(command) == 'welcome')} commande(s)")
        self.assertEqual(counts["Niveaux"], f"{sum(1 for command in commands if category_of(command) == 'levels')} commande(s)")
        self.assertEqual(counts["Menus contextuels"], f"{len(self.panels.registry.menus)} commande(s)")
        self.assertEqual(reply.option_values("help:cat"), ["general", "fun", "moderation", "security", "welcome", "levels", "economy", "casino", "music", "tickets", "community", "config", "menus", "owner"])
        self.assertEqual(reply.labels, ["Rechercher"])

    async def test_every_registered_command_is_listed_once(self) -> None:
        home = await self.panels.slash(OWNER, "help")
        listed: list[str] = []
        for category in home.option_values("help:cat"):
            page = await self.panels.click(OWNER, home.control("help:cat")["custom_id"], [category])
            self.assertEqual(page.kind, "update_message")
            listed += LABEL.findall(page.embeds[0]["description"])
            while "Suivant" in page.labels and not page.button("Suivant").get("disabled"):
                page = await self.panels.click(OWNER, page.button("Suivant")["custom_id"])
                listed += LABEL.findall(page.embeds[0]["description"])
        expected = sorted("/" + " ".join(command.path) for command in self.panels.registry.commands)
        self.assertEqual(sorted(listed), expected)

    async def test_categories_are_paginated_with_a_way_back(self) -> None:
        home = await self.panels.slash(OWNER, "help")
        page = await self.panels.click(OWNER, home.control("help:cat")["custom_id"], ["moderation"])
        self.assertEqual(page.labels, ["Précédent", "Page 1 sur 2", "Suivant", "Retour"])
        second = await self.panels.click(OWNER, page.button("Suivant")["custom_id"])
        self.assertIn("Page 2 sur 2", second.labels)
        back = await self.panels.click(OWNER, second.button("Retour")["custom_id"])
        self.assertEqual(back.embeds[0]["title"], "Centre d’aide de Nex")

    async def test_a_command_card_gives_syntax_example_options_permission_and_cooldown(self) -> None:
        home = await self.panels.slash(MODERATOR, "help")
        page = await self.panels.click(MODERATOR, home.control("help:cat")["custom_id"], ["moderation"])
        card = await self.panels.click(MODERATOR, page.control("help:cmd")["custom_id"], ["slash:mod.warn"])
        fields = {field["name"]: field["value"] for field in card.embeds[0]["fields"]}
        self.assertEqual(card.embeds[0]["title"], "/mod warn")
        self.assertEqual(fields["Syntaxe"], "`/mod warn membre1:@membre [raison:texte]`")
        self.assertEqual(fields["Exemple"], "`/mod warn membre1:@Camille raison:Spam répété`")
        self.assertIn("`membre1` à `membre5`", fields["Options"])
        self.assertEqual(fields["Permission requise"], "Exclure temporairement, ou un rôle modérateur de Nex")
        self.assertEqual(fields["Délai entre deux utilisations"], "3 s")
        self.assertEqual(fields["Votre accès"], "Vous pouvez utiliser cette commande.")
        self.assertEqual(card.labels, ["Retour : Modération", "Accueil"])

    async def test_commands_out_of_reach_are_flagged(self) -> None:
        home = await self.panels.slash(MEMBER, "help")
        moderation = next(field for field in home.embeds[0]["fields"] if "Modération" in field["name"])
        self.assertIn(LOCKED, moderation["value"])
        self.assertIn(LOCKED, home.embeds[0]["footer"]["text"])
        page = await self.panels.click(MEMBER, home.control("help:cat")["custom_id"], ["moderation"])
        self.assertIn(f"{LOCKED} `/mod ban`", page.embeds[0]["description"])
        self.assertIn("`/mod history`", page.embeds[0]["description"])
        self.assertNotIn(f"{LOCKED} `/mod history`", page.embeds[0]["description"])
        card = await self.panels.click(MEMBER, page.control("help:cmd")["custom_id"], ["slash:mod.ban"])
        access = next(field["value"] for field in card.embeds[0]["fields"] if field["name"] == "Votre accès")
        self.assertTrue(access.startswith(LOCKED))
        self.assertIn("Bannir des membres", access)

    async def test_search_is_accent_insensitive_through_a_modal(self) -> None:
        home = await self.panels.slash(MEMBER, "help")
        opened = await self.panels.click(MEMBER, home.button("Rechercher")["custom_id"])
        self.assertEqual(opened.kind, "modal")
        field = opened.body["components"][0]
        self.assertEqual((field["custom_id"], field["min_length"], field["max_length"]), ("requete", 1, 50))
        self.assertTrue(field["placeholder"].startswith("Ex. "))
        single = await self.panels.submit(MEMBER, opened.body["custom_id"], {"requete": "DEVERROUILLER"})
        self.assertEqual(single.kind, "update_message")
        self.assertEqual(single.embeds[0]["title"], "/mod unlock")
        several = await self.panels.submit(MEMBER, opened.body["custom_id"], {"requete": "verrouiller"})
        self.assertEqual(several.embeds[0]["title"], "Résultats pour « verrouiller »")
        self.assertEqual(set(LABEL.findall(several.embeds[0]["description"])), {"/mod lock", "/mod unlock"})
        menus = await self.panels.submit(MEMBER, opened.body["custom_id"], {"requete": "casier"})
        self.assertIn("**Casier**", menus.embeds[0]["description"])
        self.assertIn("menu:2:Casier", menus.option_values("help:cmd"))
        nothing = await self.panels.submit(MEMBER, opened.body["custom_id"], {"requete": "zzz"})
        self.assertIn("Aucune commande ne correspond", nothing.text)
        self.assertEqual(nothing.labels, ["Nouvelle recherche", "Accueil"])

    async def test_context_menus_explain_where_to_find_them(self) -> None:
        home = await self.panels.slash(MODERATOR, "help")
        page = await self.panels.click(MODERATOR, home.control("help:cat")["custom_id"], ["menus"])
        card = await self.panels.click(MODERATOR, page.control("help:cmd")["custom_id"], ["menu:2:Warn rapide"])
        fields = {field["name"]: field["value"] for field in card.embeds[0]["fields"]}
        self.assertEqual(fields["Où la trouver"], "Clic droit sur un membre › Applications › Warn rapide")
        self.assertEqual(fields["Permission requise"], "Exclure temporairement, ou un rôle modérateur de Nex")

    async def ask(self, author: str, query: str) -> Reply:
        self.panels.world.clock.advance(3.5)
        return await self.panels.slash(author, "help", recherche=query)

    async def test_search_takes_aliases_slash_paths_and_accents(self) -> None:
        alias = await self.ask(MEMBER, "BJ")
        self.assertEqual(alias.embeds[0]["title"], "/casino blackjack")
        aliases = next(field["value"] for field in alias.embeds[0]["fields"] if field["name"] == "Alias de recherche")
        self.assertIn("`bj`", aliases)
        path = await self.ask(MEMBER, "/mod history")
        self.assertEqual(path.embeds[0]["title"], "/mod history")
        accented = await self.ask(MEMBER, "/CONFIG DÉMARRAGE")
        self.assertEqual(accented.embeds[0]["title"], "/config demarrage")
        casier = await self.ask(MEMBER, "casier")
        self.assertEqual(set(LABEL.findall(casier.embeds[0]["description"])), {"/mod history"})
        self.assertIn("menu:2:Casier", casier.option_values("help:cmd"))
        for short, title in (("np", "/music nowplaying"), ("rank", "/xp rang"), ("q", "/music queue")):
            found = await self.ask(MEMBER, short)
            self.assertEqual(found.embeds[0]["title"], title, short)

    async def test_autocomplete_suggests_commands_and_opens_the_picked_card(self) -> None:
        choices = await self.panels.autocomplete(MEMBER, "help", "recherche", "rank")
        self.assertEqual(choices[0]["value"], "slash:xp.rang")
        self.assertTrue(all(len(choice["name"]) <= 100 for choice in choices))
        empty = await self.panels.autocomplete(MEMBER, "help", "recherche", "")
        self.assertEqual(len(empty), 25)
        card = await self.ask(MEMBER, choices[0]["value"])
        self.assertEqual(card.embeds[0]["title"], "/xp rang")

    async def test_owner_commands_stay_listed_but_locked(self) -> None:
        card = await self.ask(OWNER, "/owner botstats")
        fields = {field["name"]: field["value"] for field in card.embeds[0]["fields"]}
        self.assertTrue(fields["Votre accès"].startswith(LOCKED))
        self.assertIn("NEX_OWNER_IDS", fields["Permission requise"])
        self.panels.registry.owner_ids = frozenset({OWNER})
        opened = await self.ask(OWNER, "/owner botstats")
        fields = {field["name"]: field["value"] for field in opened.embeds[0]["fields"]}
        self.assertEqual(fields["Votre accès"], "Vous pouvez utiliser cette commande.")

    def test_every_command_and_alias_lands_in_a_known_category(self) -> None:
        paths = {command.path for command in self.panels.registry.commands}
        for alias, path in ALIASES.items():
            self.assertIn(path, paths, alias)
            self.assertEqual(alias, fold_words(alias))
        used = {category_of(command) for command in self.panels.registry.commands} | {"menus"}
        self.assertEqual(used, set(CATEGORY_ORDER))

    def test_folding_ignores_case_accents_and_spaces(self) -> None:
        self.assertEqual(fold_words("  Déverrouiller   UN  Salon "), "deverrouiller un salon")
        self.assertEqual(fold_words("Modération"), fold_words("MODERATION"))


class ConfigPanel(unittest.IsolatedAsyncioTestCase):
    def setUp(self) -> None:
        self.panels = Panels()
        self.world = self.panels.world

    def tearDown(self) -> None:
        self.panels.close()

    async def section(self, name: str) -> Reply:
        home = await self.panels.slash(OWNER, "config voir")
        return await self.panels.click(OWNER, home.control("cfg:open")["custom_id"], [name])

    async def test_the_home_shows_the_current_state_and_every_section(self) -> None:
        self.world.store.update_settings(GUILD, log_channel_id=LOGS)
        home = await self.panels.slash(OWNER, "config voir")
        self.assertTrue(home.ephemeral)
        fields = {field["name"].split(" ", 1)[1]: field["value"] for field in home.embeds[0]["fields"]}
        self.assertEqual(fields["Journaux"], f"<#{LOGS}>")
        self.assertEqual(fields["Langue"], "français")
        self.assertEqual(
            home.option_values("cfg:open"),
            ["logs", "langue", "sanctions", "roles", "traduction", "diagnostic", "donnees", "automod", "antiraid", "antinuke", "captcha", "arrivee", "depart", "autoroles", "reglement", "panneaux", "niveaux", "multiplicateurs", "recompenses", "annonces", "economie", "musique", "tickets"],
        )
        self.assertIn("Niveaux : désactivé", fields["Niveaux"])
        self.assertIn("AutoMod : 0 règles actives sur 9", fields["Sécurité"])
        self.assertIn("Captcha : aucun salon de vérification", fields["Sécurité"])
        self.assertIn("Arrivées : désactivé", fields["Accueil et rôles"])
        self.assertIn("Économie : désactivé", fields["Économie"])
        self.assertLessEqual(len(home.option_values("cfg:open")), 25)

    async def test_the_logs_section_offers_a_text_channel_picker_with_the_current_one(self) -> None:
        self.world.store.update_settings(GUILD, log_channel_id=LOGS)
        logs = await self.section("logs")
        picker = logs.control("cfg:logs")
        self.assertEqual((picker["type"], picker["channel_types"], picker["default_values"]), ("channel_select", ["text"], [LOGS]))
        off = await self.panels.click(OWNER, logs.button("Désactiver les journaux")["custom_id"])
        self.assertIsNone(self.world.store.settings(GUILD).log_channel_id)
        self.assertIn("Le salon des journaux est désactivé.", off.text)
        self.assertNotIn("Désactiver les journaux", off.labels)

    async def test_language_is_changed_in_place(self) -> None:
        langue = await self.section("langue")
        changed = await self.panels.click(OWNER, langue.control("cfg:lang")["custom_id"], ["en"])
        self.assertEqual(changed.kind, "update_message")
        self.assertEqual(self.world.store.settings(GUILD).locale, "en")
        self.assertEqual(changed.embeds[0]["title"], "Setting saved")

    async def test_thresholds_and_expiry_are_edited_through_modals(self) -> None:
        sanctions = await self.section("sanctions")
        form = await self.panels.click(OWNER, sanctions.button("Modifier les paliers")["custom_id"])
        self.assertEqual(form.kind, "modal")
        self.assertTrue(form.body["components"][0]["placeholder"].startswith("Ex. 3:timeout:1h"))
        saved = await self.panels.submit(OWNER, form.body["custom_id"], {"valeur": "5:kick, 3:timeout:1h"})
        self.assertEqual([entry.count for entry in self.world.store.settings(GUILD).thresholds], [3, 5])
        self.assertIn("3:timeout:1h, 5:kick", saved.text)
        expiry = await self.panels.click(OWNER, saved.button("Modifier l’expiration")["custom_id"])
        refused = await self.panels.submit(OWNER, expiry.body["custom_id"], {"jours": "dix"})
        self.assertIn("comprise entre 0 et 3650", refused.text)
        kept = await self.panels.submit(OWNER, expiry.body["custom_id"], {"jours": "30"})
        self.assertEqual(self.world.store.settings(GUILD).warn_expiry_days, 30)
        self.assertIn("30 jour(s)", kept.text)

    async def test_the_direct_message_toggle_and_template(self) -> None:
        sanctions = await self.section("sanctions")
        before = self.world.store.settings(GUILD).sanction_dm
        toggled = await self.panels.click(OWNER, sanctions.button("Couper le message privé" if before else "Activer le message privé")["custom_id"])
        self.assertEqual(self.world.store.settings(GUILD).sanction_dm, not before)
        form = await self.panels.click(OWNER, toggled.button("Modifier le modèle")["custom_id"])
        self.assertEqual(form.body["components"][0]["style"], "paragraph")
        saved = await self.panels.submit(OWNER, form.body["custom_id"], {"texte": "Sanction {action} sur {serveur}"})
        self.assertEqual(self.world.store.settings(GUILD).sanction_dm_template, "Sanction {action} sur {serveur}")
        reset = await self.panels.click(OWNER, saved.button("Revenir au modèle par défaut")["custom_id"])
        self.assertIsNone(self.world.store.settings(GUILD).sanction_dm_template)
        self.assertNotIn("Revenir au modèle par défaut", reset.labels)

    async def test_moderator_roles_are_picked_with_a_role_menu(self) -> None:
        roles = await self.section("roles")
        picker = roles.control("cfg:roles")
        self.assertEqual((picker["type"], picker["min_values"], picker["max_values"]), ("role_select", 0, 10))
        await self.panels.click(OWNER, picker["custom_id"], [HELPER_ROLE, MOD_ROLE])
        self.assertEqual(sorted(self.world.store.settings(GUILD).moderator_roles), sorted([HELPER_ROLE, MOD_ROLE]))
        again = await self.section("roles")
        self.assertEqual(sorted(again.control("cfg:roles")["default_values"]), sorted([HELPER_ROLE, MOD_ROLE]))
        await self.panels.click(OWNER, again.control("cfg:roles")["custom_id"], [MOD_ROLE])
        self.assertEqual(self.world.store.settings(GUILD).moderator_roles, (MOD_ROLE,))
        refused = await self.panels.click(OWNER, again.control("cfg:roles")["custom_id"], [GUILD])
        self.assertIn("autre que @everyone", refused.text)

    async def test_the_diagnostic_is_a_card(self) -> None:
        diagnostic = await self.section("diagnostic")
        names = [field["name"] for field in diagnostic.embeds[0]["fields"]]
        self.assertEqual(names, ["Permissions de Nex", "Permissions de Nex (suite)", "Réglages", "Chaîne média et outils"])
        self.assertIn("point(s) à corriger", diagnostic.embeds[0]["description"])

    async def test_erasing_takes_two_steps_and_can_be_cancelled(self) -> None:
        self.world.store.update_settings(GUILD, warn_expiry_days=12)
        first = await self.panels.slash(OWNER, "config effacer-donnees")
        self.assertEqual(first.labels, ["Continuer", "Annuler"])
        second = await self.panels.click(OWNER, first.button("Continuer")["custom_id"])
        self.assertEqual(second.labels, ["Effacer définitivement", "Annuler"])
        cancelled = await self.panels.click(OWNER, second.button("Annuler")["custom_id"])
        self.assertIn("Effacement annulé", cancelled.text)
        self.assertEqual(self.world.store.settings(GUILD).warn_expiry_days, 12)
        erased = await self.panels.click(OWNER, second.button("Effacer définitivement")["custom_id"])
        self.assertEqual(erased.embeds[0]["title"], "Données effacées")
        self.assertNotEqual(self.world.store.settings(GUILD).warn_expiry_days, 12)

    async def test_a_member_without_manage_guild_cannot_use_a_forged_panel(self) -> None:
        forged = panel_id("cfg", "dm", owner=OTHER, now=self.world.clock())
        refused = await self.panels.click(OTHER, forged)
        self.assertEqual(refused.embeds[0]["title"], "Action refusée")
        self.assertIn("Gérer le serveur", refused.text)


class ModerationPanels(unittest.IsolatedAsyncioTestCase):
    def setUp(self) -> None:
        self.panels = Panels()
        self.world = self.panels.world

    def tearDown(self) -> None:
        self.panels.close()

    async def test_a_sanction_answers_with_its_case_card_and_logs_it(self) -> None:
        self.world.store.update_settings(GUILD, log_channel_id=LOGS)
        reply = await self.panels.slash(MODERATOR, "mod warn", membre1=MEMBER, raison="spam")
        embed = reply.embeds[0]
        self.assertEqual(embed["title"], "Cas n° 1 · Avertissement")
        self.assertIn(f"<@{MEMBER}>", embed["description"])
        self.assertEqual(embed["fields"][0], {"name": "Raison", "value": "spam", "inline": False})
        self.assertEqual(reply.labels, ["Voir le cas"])
        self.assertIn((LOGS, "", 1), self.world.sender.sent)

    async def test_a_case_card_edits_its_reason_in_place(self) -> None:
        await self.panels.slash(MODERATOR, "mod warn", membre1=MEMBER, raison="spam")
        card = await self.panels.slash(MODERATOR, "mod case", numero=1)
        self.assertEqual(card.labels, ["Modifier la raison", "Voir le casier", "Supprimer"])
        form = await self.panels.click(MODERATOR, card.button("Modifier la raison")["custom_id"])
        self.assertEqual(form.body["components"][0]["value"], "spam")
        updated = await self.panels.submit(MODERATOR, form.body["custom_id"], {"raison": "spam répété"})
        self.assertEqual(updated.kind, "update_message")
        stored = self.world.store.case(GUILD, 1)
        assert stored is not None
        self.assertEqual(stored.reason, "spam répété")

    async def test_deleting_a_case_asks_for_confirmation_in_place(self) -> None:
        await self.panels.slash(MODERATOR, "mod warn", membre1=MEMBER, raison="spam")
        card = await self.panels.slash(MODERATOR, "mod case", numero=1)
        asking = await self.panels.click(MODERATOR, card.button("Supprimer")["custom_id"])
        self.assertEqual(asking.kind, "update_message")
        self.assertEqual(asking.embeds[0]["title"], "Supprimer le cas n° 1 ?")
        self.assertEqual(asking.labels, ["Confirmer la suppression", "Annuler"])
        back = await self.panels.click(MODERATOR, asking.button("Annuler")["custom_id"])
        self.assertEqual(back.embeds[0]["title"], "Cas n° 1 · Avertissement")
        self.assertIsNotNone(self.world.store.case(GUILD, 1))
        done = await self.panels.click(MODERATOR, asking.button("Confirmer la suppression")["custom_id"])
        self.assertEqual(done.embeds[0]["title"], "Cas n° 1 supprimé")
        self.assertIsNone(self.world.store.case(GUILD, 1))

    async def test_the_record_is_paginated_and_opens_a_case(self) -> None:
        for index in range(7):
            await self.world.sanctions.warn(GUILD, MODERATOR, MEMBER, f"raison {index}")
        record = await self.panels.slash(MODERATOR, "mod history", membre=MEMBER)
        self.assertEqual(record.labels, ["Précédent", "Page 1 sur 2", "Suivant"])
        self.assertEqual(len(record.embeds[0]["fields"]), 5)
        second = await self.panels.click(MODERATOR, record.button("Suivant")["custom_id"])
        self.assertEqual(len(second.embeds[0]["fields"]), 2)
        opened = await self.panels.click(MODERATOR, second.control("case:pick")["custom_id"], [second.option_values("case:pick")[0]])
        self.assertIn("Retour", opened.labels)
        back = await self.panels.click(MODERATOR, opened.button("Retour")["custom_id"])
        self.assertIn("Page 2 sur 2", back.labels)

    async def test_an_expired_panel_says_so(self) -> None:
        await self.panels.slash(MODERATOR, "mod warn", membre1=MEMBER)
        card = await self.panels.slash(MODERATOR, "mod case", numero=1)
        self.world.clock.advance(PANEL_TTL + 1)
        expired = await self.panels.click(MODERATOR, card.button("Supprimer")["custom_id"])
        self.assertTrue(expired.ephemeral)
        self.assertIn("Ce panneau a expiré.", expired.text)
        self.assertIn("15 minutes", expired.text)
        self.assertIsNotNone(self.world.store.case(GUILD, 1))

    async def test_someone_else_cannot_use_a_panel(self) -> None:
        await self.panels.slash(MODERATOR, "mod warn", membre1=MEMBER)
        card = await self.panels.slash(MODERATOR, "mod case", numero=1)
        refused = await self.panels.click(OWNER, card.button("Supprimer")["custom_id"])
        self.assertTrue(refused.ephemeral)
        self.assertIn(f"ouvert par <@{MODERATOR}>", refused.text)
        self.assertIsNotNone(self.world.store.case(GUILD, 1))

    async def test_old_unsealed_buttons_are_reported_as_stale(self) -> None:
        stale = await self.panels.click(MODERATOR, "nex:case:delete:1")
        self.assertIn("Ce bouton n’est plus valable", stale.text)

    async def test_a_close_button_deletes_the_panel(self) -> None:
        closed = await self.panels.click(MODERATOR, panel_id("panel", "close", owner=MODERATOR, now=self.world.clock()))
        self.assertTrue(closed.deleted)


if __name__ == "__main__":
    unittest.main()
