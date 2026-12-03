# Jalon J51a-ui — présentation de Nex : kit, centre d’aide et panneau de configuration

3 décembre 2026. Détail du jalon ; le résumé est dans `ETAT_PROJET.md` (sections 1, 2, 8, 11 et 13). Le jalon ne touche qu’à la présentation : aucune commande ne change de comportement. Seule exception, demandée par la consigne : la suppression complète des commandes à préfixe.

Fiches de parité : `docs/parite/affichage-embeds-composants.md` (rendu dans rcord) et `docs/parite/nex-rcord-presentation.md` (présentation de Nex). La section 2 de `docs/parite/nex-rcord-socle-moderation.md` est réécrite pour le retrait du préfixe.

## Ce qui a été livré

| Partie | Fichiers | Contenu |
| --- | --- | --- |
| Protocole et serveur | `crates/rcord-proto/src/interaction.rs`, `crates/rcord-server/src/api/interactions.rs`, `docs/protocol/rest-api.md` | Emoji d’une option de menu (`SelectOption.emoji`) ; menus de salons filtrés (`channel_types`) ; valeurs présélectionnées des menus de membres, de rôles et de salons (`default_values`, bornées par `max_values`, contrôlées à l’envoi et au clic). E2E `e2e_j51a_ui_components.rs`. |
| SDK | `sdk/python` et `sdk/ts` (`builders`, `models`/`types`, `CHANGELOG.md`) | Les trois ajouts dans les constructeurs des deux SDK, avec leurs tests. |
| Interface | `AppMessageParts.svelte`, `EmbedMarkdown.svelte` (nouveau), `RcordSelect.svelte`, `selectModel.ts`, `botKit.ts`, `appTypes.ts`, `slashCommands.ts`, `OnboardingTour.svelte` ; test `tests/j51a_ui.test.ts` | Markdown et mentions nommées dans le titre, la description et les champs d’un embed ; grille des champs en ligne (3 colonnes, 2 à côté d’une vignette ou sous 340 px) ; vignette à côté des champs ; emoji et description des options, y compris en choix multiple ; valeurs par défaut affichées ; menus de salons filtrés ; bouton lien avec icône externe ; message clair sur un clic expiré (404) ; attente levée même quand la mise à jour précède la réponse HTTP ; contraste du bouton « Suivant » de la visite d’Echo. |
| Kit de Nex | `bots/nex-rcord/nex_rcord/ui/` (`palette.py`, `ids.py`, `kit.py`) | Palette (catégories et tons, contraste testé), gabarits (`card`, `success`, `failure`, `refusal`, `notice`, `confirm`, `paginate`/`pager`, `menu`, `channel_menu`, `role_menu`, `text_field`, `modal`, `close_button`), identifiants scellés (auteur, heure, 15 min). |
| Routage | `core/commands.py` | `ctx.pid`, `ctx.show`, `ctx.replace` ; refus clairs d’un panneau expiré, d’un autre membre ou d’un ancien bouton ; route `panel:close` ; `syntax()` slash seulement ; `/mod warn` à cinq membres. |
| Centre d’aide | `cogs/help.py` (nouveau) | `/help` : accueil par catégorie, listes paginées, fiches, recherche sans accents par fenêtre, commandes interdites marquées 🔒. Liste tirée du registre. |
| Configuration | `cogs/config.py` | `/config voir` : panneau à rubriques modifiables sur place (menus de salons et de rôles, menus, fenêtres préremplies, boutons) ; les sous-commandes `/config …` partagent les mêmes fonctions de réglage. |
| Modération | `cogs/moderation.py`, `cogs/menus.py`, `core/sanctions.py` | Fiche du cas et ses boutons, casier paginé avec menu des cas, suppression confirmée en place, carte de synthèse d’un avertissement multiple, cartes de journal, MP de sanction sans formule de contact. |
| Retrait du préfixe | `core/pipeline.py`, `core/parsers.py`, `core/migrations.py`, `core/store.py`, catalogues, `README.md`, tests | Routeur à préfixe et étape `on_message` supprimés (AutoMod, observateurs, commandes personnalisées et XP gardent leur ordre) ; `/config prefixe` retiré ; colonne supprimée par la migration v2, après copie de la base ; `split_leading_members` et `split_duration` supprimés, `parse_dur` et `fmt_dur` gardés. |

## Intents

`MESSAGE_CONTENT` reste demandé, décision écrite dans le README de Nex : sans lui, rcord masque le contenu des messages lus par `GET`, et l’extrait joint à « Signaler au staff » serait vide. La chaîne `on_message` reste en place pour les étapes à venir (AutoMod, observateurs, commandes personnalisées, XP).

## Défauts trouvés et corrigés

| Défaut | Comment il est apparu | Correction |
| --- | --- | --- |
| Après un clic ou une fenêtre sur un panneau, « Nex réfléchit… » restait affiché, puis un faux « Nex n’a pas répondu » s’affichait 5,5 s plus tard. | Captures du scénario Chrome ; le contrôle ajouté échoue sur l’ancien code (2 sur 2) et passe après correction. | Le serveur garde dans `MESSAGE_UPDATE` l’interaction d’origine (la commande slash), et une mise à jour locale arrive souvent avant la réponse HTTP du clic. `slashCommands.ts` retient les mises à jour par message (`earlyUpdates`) et rattache une fenêtre au message dont elle vient. |
| Bouton « Suivant » de la visite d’Echo illisible dans le thème Clair (texte `#04121c` sur `#4338ca`). | axe-core dans le scénario Chrome. | Jetons des boutons principaux (`--rcord-accent`, `--text-on-accent`). |
| `hist:page` ne trouvait pas le membre. | Test des panneaux. | `member_id` attend 17 à 20 chiffres : un identifiant tiré d’un `custom_id` se teste par `isdigit()`. |
| Bandeau d’enregistrement titré par la note elle-même. | Relecture des captures. | Titre « Réglage enregistré », la note en dessous. |
| Saut de ligne réel dans une f-string de `sanctions.py`. | Pyright. | Corrigé ; les scripts d’édition passent par l’outil Write. |

## Initiatives (section 4 de la consigne)

| Initiative | Ce qu’elle améliore | Où la voir | Comment la retirer |
| --- | --- | --- | --- |
| Grille des champs par requête de conteneur | Champs en ligne lisibles sur téléphone (2 colonnes sous 340 px) | Tout embed à champs en ligne, en 390×844 | Règle `@container` de `AppMessageParts.svelte` |
| Markdown et mentions nommées dans les embeds | Gras, code, listes, liens masqués et mentions lisibles, sans notification | Tous les panneaux de Nex | `EmbedMarkdown` remplacé par du texte brut dans `AppMessageParts.svelte` |
| Identifiants scellés (auteur, heure) | Un panneau expiré ou d’un autre membre est refusé avec la cause et le remède, sans table en mémoire | Cliquer un panneau de plus de 15 min, ou celui d’un autre | `PANEL_TTL` dans `ui/ids.py` |
| Bandeau « Réglage enregistré » au-dessus de la rubrique | Confirme le changement sans quitter la rubrique | `/config voir`, toute modification | `_with_note` dans `cogs/config.py` |
| Recherche classée, sans accents, ouverture directe d’un résultat unique | Trouver une commande par un mot de sa description, en français ou en anglais | `/help` › Rechercher | `search` dans `cogs/help.py` |
| Champ « Votre accès » et compte des commandes interdites | Le membre sait tout de suite s’il peut utiliser la commande | `/help`, accueil et fiches | `card_for` et `home` dans `cogs/help.py` |
| Test de contraste de la palette contre `theme.css` | Une couleur illisible dans un thème casse la CI | `tests/test_kit.py`, `Palette` | Retirer la classe de test |
| Carte de synthèse d’un avertissement multiple | Une seule réponse pour cinq membres, avec la raison de chaque échec | `/mod warn membre1:… membre2:…` | `warn` dans `cogs/moderation.py` |
| Confirmation de suppression dans le même panneau | Pas de second message, retour à la fiche par « Annuler » | Fiche d’un cas › Supprimer | Route `case:delete` |
| Message clair sur un clic expiré | « Ce message n’est plus disponible, relancez la commande. » au lieu du texte du serveur | Cliquer un message éphémère de plus de 15 min | `press` dans `slashCommands.ts` |

## Choix pris sans question, à valider

1. `/config` s’ouvre par `/config voir` : `/config` a des sous-commandes, et Discord comme rcord interdisent de lancer seule une commande qui en a.
2. Le centre d’aide montre les commandes interdites, marquées 🔒, au lieu de les cacher comme le sélecteur `/`.
3. Un panneau vit 15 min et n’obéit qu’à celui qui l’a ouvert, éphémère ou public.
4. Le MP de sanction reste en texte (le serveur n’accepte qu’un MP de robot en texte seul) et ne nomme pas le modérateur, sauf modèle avec `{moderateur}`.
5. `MESSAGE_CONTENT` reste demandé (extrait du signalement).
6. Pages : 10 commandes par page dans l’aide, 5 cas par page dans le casier, 25 résultats de recherche au plus.
7. Menu de mentionnables, composants « V2 » et nouveaux composants des fenêtres de Discord non ajoutés : Nex n’en a pas besoin (section 11).

## Contrôles

- Rust : `cargo fmt --all -- --check` sortie 0 ; `cargo clippy --workspace --all-targets -j 4 -- -D warnings` sans avertissement ; `rcord-proto --lib` 210 sur 210 ; `rcord-server --lib` 330 sur 330 ; `e2e_j51a_ui_components` 1 sur 1 ; `e2e_bots_webhooks_interactions` 4 sur 4 ; `e2e_j45_bots_modals_voice` 4 sur 4 ; `e2e_j50_bot_api_v3` 8 sur 8. `Cargo.toml` et `Cargo.lock` inchangés.
- SDK : Python 41 sur 41, TypeScript 31 sur 31.
- Nex : 200 tests (`python -B -m unittest discover -s tests -t .`), dont le test réel contre `rcord-server` ; 1 sauté (vrai signal, CI Linux). Nouveaux : `test_kit.py` (17), `test_panels.py` (25), `test_commands.py` réécrit (24). Pyright strict 0 erreur.
- Interface : `tsc --noEmit` 0 erreur ; `svelte-check --fail-on-warnings` 0 erreur, 0 avertissement (491 fichiers) ; `npm test` 367 sur 367 ; `vite build` : paquet de démarrage 481,09 kB (+0,04 kB), `AppMessageParts` 19,66 kB chargé à la demande.
- Scénario Chrome headless, hors du dépôt : vrai `rcord-server` qui sert `dist`, vrai Nex, deux comptes (propriétaire et modérateur), 1440×900 et 390×844, six thèmes : **56 contrôles sur 56**. Il couvre l’accueil de `/help`, la catégorie Modération avec verrou et pages, la fiche `/mod ban`, la fenêtre de recherche et le résultat sans accents, puis `/config voir`, la rubrique Sanctions et l’expiration changée par fenêtre, le salon des journaux choisi par le menu de salons, l’absence de défilement horizontal, d’attente restée affichée et de faux « n’a pas répondu », axe-core sans violation grave dans chaque thème, et ni erreur de console, ni violation de CSP, ni réponse 4xx ou 5xx. 36 captures relues.

## Reste à essayer à la main

- Nex sur un vrai serveur avec plusieurs personnes : `/help` et sa recherche, `/config voir` (chaque rubrique), un casier de plusieurs pages, la suppression d’un cas, `/mod warn` à plusieurs membres, un panneau cliqué par un autre membre puis après 15 min.
- Les panneaux sur un vrai téléphone et dans le vrai `rcord.exe`, avec un lecteur d’écran.
- La migration v2 sur une vraie base de J51a-1 (copie `pre-migration` puis colonne supprimée).
