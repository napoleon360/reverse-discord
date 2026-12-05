# Jalon J51c-3 — Nex : jeux, thèmes, commandes personnalisées, statistiques, propriétaire et démarrage rapide

5 décembre 2026. Ce fichier donne le détail du jalon ; le résumé est dans `ETAT_PROJET.md` (sections 1, 2, 8, 9, 11 et 13). J51c-3 est la dernière passe de J51c et termine Nex (`bots/nex-rcord/`). Elle repose sur le socle de J51a-1, le kit d’interface de J51a-ui, la règle des rôles de J51a-2 et les modules de J51b, J51c-1 et J51c-2. La fiche de parité marquée ligne par ligne est `docs/parite/nex-rcord-fun-config-exploitation.md`.

## Ce qui a été livré

| Partie | Fichiers | Contenu |
| --- | --- | --- |
| Base | `core/migrations.py`, `core/store.py` | Migration v8, précédée d’une copie de la base (`pre-migration-v7-to-v8`), avec sept tables : `fun_polls`, `fun_poll_votes`, `custom_commands`, `theme_deployments`, `guild_themes`, `stats_settings`, `stats_channels`. Toutes rattachées à `guild_settings` (`ON DELETE CASCADE`) : `/config effacer-donnees` et la purge à 30 jours les vident (`tests/test_storage.py`, classe `FunToolsErasure`). |
| Jeux | `cogs/fun.py`, `core/fun_store.py` | `/fun 8ball`, `choix`, `piece`, `de`, `nombre`, `calin`, `sondage`, `pfc`. Sondage : vrai message du salon, boutons `nexp:` persistants, un vote par membre modifiable et retirable, compteurs édités au plus toutes les 3 s par sondage, clôture par l’auteur ou « Gérer les messages », clôture à l’échéance après un redémarrage. Pierre-feuille-ciseaux : solo, ou duel avec Accepter et Refuser, coups secrets en éphémère, expiration propre à 2 min. Textes des membres filtrés par l’AutoMod. |
| Configuration | `cogs/config.py`, `cogs/config_utils.py`, `core/sections.py` | `/config voir` : un menu par groupe (Communauté, Configuration) et quatre rubriques nouvelles (Fuseau horaire, Commandes perso, Salons stats, Thèmes). `/config demarrage` : assistant en cinq étapes (langue, fuseau, journal, modules, récapitulatif) avec retour arrière. `/config diagnostic` : permissions des nouveaux modules, salons réglés puis supprimés, réglages incomplets par rubrique (`ConfigSection.problems`), champs découpés sous 1 024 caractères. |
| Commandes personnalisées | `core/custom.py`, `cogs/config_utils.py` | 50 par serveur ; texte ou embed coloré ; variables `{args}`, `{random:a-b}`, `{choose:a|b|c}` lues une seule fois ; mentions neutralisées ; rôle facultatif validé par la règle de délégation ; `/perso nom [arguments]` avec autocomplétion ; déclencheur en début de message (sans `%`) par la chaîne `on_message`, après l’AutoMod, ignoré pour les robots et les webhooks, 3 s par salon et 5 s par membre. |
| Salons de statistiques | `core/stats.py`, `cogs/config_utils.py` | Membres, Humains, Robots, En vocal, Objectif (🎉 une fois atteint), salons vocaux sans connexion dans « 📊 Statistiques » ; `RenameLimiter` (2 renommages par 600 s et par salon, relu de la base au démarrage) ; arrivées, départs et vocaux marquent le serveur, une passe complète toutes les 10 min ; salon supprimé à la main oublié sans erreur. |
| Thèmes | `core/themes.py`, `cogs/config_utils.py` | Communauté, Gaming, Études et dev : aperçu, confirmation, déploiement additif (noms comparés sans accents, casse ni émojis), rôles sans permission, verrou par serveur en base et en mémoire, attente de `retry_after` sur un 429 (trois essais), arrêt sur un 403, rapport final, historique et thème actif. |
| Aide | `cogs/help.py` | Quatorze catégories (Jeux et Hébergement en plus), alias (`bj`, `casier`, `rank`, `np`, `setup`…), recherche par nom, chemin slash ou alias, insensible à la casse et aux accents, autocomplétion de `/help recherche:`, 🔒 aussi pour `/owner`. |
| Utilitaires | `cogs/utility.py` | `/ping`, `/profil [membre]` (niveau et économie seulement si actifs, anniversaire, rien pour un robot), `/info bot`, `serveur`, `membre`, `avatar`, `banniere` (absence signalée clairement, aucun fichier). |
| Propriétaire | `cogs/owner.py`, `cogs/__init__.py`, `core/ownership.py`, `core/host.py` | `/owner sync`, `reload module`, `backup`, `botstats`, réservés à `NEX_OWNER_IDS` (vide : refus pour tous), éphémères, masqués aux non-administrateurs. Rechargement à chaud par propriétaire d’enregistrement : commandes, routes, menus, chaîne de messages, tâches, rubriques et fermetures du module retirées puis réinscrites dans l’ordre, état précédent restauré en cas d’échec. |
| Sonde | `core/health.py`, `core/config.py`, `app.py` | `GET /health` sur `HEALTHCHECK_HOST` (`127.0.0.1` par défaut) et `HEALTHCHECK_PORT` (vide : désactivée) : `200` `{status, latency_ms, guilds, version}` ou `503` ; arrêt avec Nex. |
| Démarrage | `run-nex.ps1`, `.env.example`, `README.md` | Lanceur Windows PowerShell 5.1 et PowerShell 7 (UTF-8 avec BOM) : Python 3.11+ vérifié, `.venv` créé, SDK installé, jeton lu dans `RCORD_BOT_TOKEN`, `NEX_TOKEN` ou `.env`, adresse `http://127.0.0.1:8080` par défaut, `-Url`, `-Check` (tout préparer et vérifier sans lancer Nex), `-Reinstall`, `-Help`. README complet en français : modules, permissions, toutes les variables, ffmpeg, Pillow, tzdata, limites systemd avec ffmpeg, sonde. |
| SDK | `sdk/python/examples/community_bot.py`, `sdk/python/README.md` | L’exemple annonce au démarrage qu’il reste léger et renvoie vers `bots/nex-rcord/` ; le README du SDK aussi. |

Commandes : six racines nouvelles (`fun`, `perso`, `ping`, `profil`, `info`, `owner`) ; Nex synchronise 21 commandes slash racines et 6 menus contextuels (plafond de 50), `/config` a 17 options de premier niveau (plafond de 25). 420 clés FR et EN ajoutées, une modifiée.

## Audit de J51c-2

| Point | Résultat |
| --- | --- |
| Verrouiller et Masquer d’un vocal temporaire, propriétaire non administrateur | Aucun défaut : la surcharge du propriétaire garde `VIEW_CHANNEL` et `CONNECT`. Tests renforcés : masquer, réafficher, remasquer en unitaire (`test_tempvoice.py`) et en conditions réelles (`test_live_community.py`). |
| Rafales de clics RSVP et suggestions | Aucun défaut : le panneau d’un événement passe par le `Refresher` (5 s, 5 par passage), un vote de suggestion répond par `update_message` sans requête de plus. |
| Rappels groupés | Défaut : un événement très suivi envoyait tous ses rappels en un passage. Corrigé : 8 MP de rappel au plus par passage de 15 s (`REMINDERS_PER_SWEEP`), test `test_a_crowded_event_spreads_its_reminders_over_several_sweeps`. |

## Défauts trouvés et corrigés pendant le jalon

| Défaut | Correction |
| --- | --- |
| Le diagnostic tronquait son champ « Permissions » à 1 024 caractères et cachait les nouveaux modules. | `line_fields` répartit les lignes sur plusieurs champs « (suite) ». |
| La recherche `bj` de `/help` renvoyait plusieurs résultats au lieu de la fiche du blackjack. | Un alias ou un nom exact ne garde que les résultats exacts. |
| Sans base IANA (Python Windows sans `tzdata`), l’assistant proposait `Europe/Paris`, aussitôt refusé. Trouvé par la passe Python 3.11. | Le menu ne propose alors que des décalages fixes et le dit (`setup.zone_fixed_only`) ; test `test_without_the_iana_database_the_wizard_offers_fixed_offsets`. |
| Sous Windows PowerShell 5.1, la vérification du SDK de `run-nex.ps1` (`import rcord_bot` avec erreur redirigée, sous `$ErrorActionPreference = "Stop"`) arrêtait le premier lancement d’un clone neuf. Trouvé par la relecture. | Préférence `Continue`, `-ErrorAction Stop` sur les seules commandes PowerShell, vérification par `importlib.util.find_spec` qui n’écrit rien sur la sortie d’erreur ; option `-Check` pour essayer tout le chemin sans lancer Nex. |
| Deux littéraux de `core/health.py` et `core/fun_store.py` contenaient de vrais retours chariot après une écriture. | Constante `CRLF` et remplacement explicite ; Pyright et `ast` relancés. |

## Choix à valider

1. Jeux sous une seule racine `/fun` ; utilitaires sous `/info`, avec `/ping` et `/profil` directs.
2. Sondage : réponses séparées par `|` (ou `;`), de 1 h à 7 jours, 24 h par défaut, 25 ouverts par serveur, compteurs édités au plus toutes les 3 s ; pas de choix multiple.
3. Duel de pierre-feuille-ciseaux gardé en mémoire : il expire à 2 min ou au redémarrage de Nex.
4. Commandes personnalisées : 50 par serveur, gérées dans `/config voir`, lancées par `/perso` ou par un mot déclencheur en début de message ; trois variables seulement.
5. Salons de statistiques : salons vocaux sans connexion, « En ligne » non proposé (aucune donnée pour un robot).
6. Thèmes : trois thèmes, ajout seul, rôles sans permission, aucune surcharge de salon.
7. `/owner` masqué aux non-administrateurs et refusé hors de `NEX_OWNER_IDS`.
8. Sonde `GET /health` désactivée par défaut, sur `127.0.0.1`.
9. Mute All des vocaux temporaires retire `SPEAK` au salon (imposé aux présents par le SFU) plutôt que de rendre muets les membres (`server_mute`, enregistré sur le membre à l’échelle du serveur).
10. Rappels d’événement : 8 MP au plus par passage de 15 s.

## Limites connues

- `tests/test_live_tools.py` ne tourne pas en CI, comme les autres tests réels de Nex (le job `sdk` ne compile pas `rcord-server`). Le lancer à la main avant de pousser une modification de ces modules.
- Le test du lanceur dans `tests/test_runtime.py` appelle PowerShell s’il est installé (`pwsh` sur les machines Linux de GitHub, `powershell` sous Windows) ; ailleurs, il se saute après les contrôles du fichier.
- Le compteur « En ligne » n’existe pas : rcord ne transmet pas les présences aux robots.
- Les limites systemd avec ffmpeg sont documentées mais **jamais mesurées sur un Pi**.
- Non fait (repris en section 11) : choix multiple des sondages, surcharges de salon copiées par les thèmes, contrôle de `MUTE_MEMBERS` dans `/config diagnostic` (demandé par la consigne ; aucun module de Nex ne s’en sert, une ligne afficherait une fausse alerte).

## Tests

- Nex : 580 tests (523 avant), dont `tests/test_fun.py` 12, `tests/test_custom.py` 9, `tests/test_server_tools.py` 13, `tests/test_owner.py` 8, `tests/test_utility.py` 4, `tests/test_live_tools.py` 1, `tests/test_storage.py` 20, `tests/test_panels.py` 29, `tests/test_events.py` 13, `tests/test_runtime.py` 16.
- Test réel `tests/test_live_tools.py` : sonde `200` puis fermée à l’arrêt, sondage publié et voté avec compteur relu, commande personnalisée créée dans `/config voir` puis lancée par déclencheur et par `/perso`, recherche `bj` de `/help`, `/ping`, `/profil`, `/owner botstats` (schéma v8), salon de statistiques créé, thème Études et dev déployé, assistant de démarrage.
- Python 3.13 avec les tests réels : 580 sur 580, 1 sauté (le vrai signal). Python 3.11 sans `tzdata`, tests réels sautés comme en CI : 580, 12 sautés. Pyright strict : 0 erreur dans `bots/nex-rcord` et `sdk/python`, sous Windows et en `--pythonplatform Linux`.
- `run-nex.ps1` : `-Help` et le refus d’une adresse `ftp://` sous Windows PowerShell 5.1 et PowerShell 7 (aussi dans `tests/test_runtime.py`, sur chaque PowerShell installé) ; `-Check` depuis un `.venv` supprimé sous 5.1 (création, installation du SDK), puis relancé sous 5.1 et 7, et `-Reinstall -Check` sous 5.1 ; un lancement réel sous PowerShell 7 a démarré Nex contre `http://127.0.0.1:8080` (aucune instance ne tournait : Nex réessayait la connexion, comme prévu).
- SDK : `python -B -m unittest discover -s tests` 41 sur 41 ; parcours réel « Python community bot » de `sdk/ts/tests/live.test.ts` (`RCORD_LIVE_ONLY`) passé avec la nouvelle ligne de `community_bot.py`.
- Rust, interface, protocole : non touchés, aucun contrôle lancé localement.
- CI run `47477315563` **verte** sur `6901546` : `rust` 1 166 tests passés, 1 ignoré, 36G libres en fin de job ; `sdk` : SDK Python 41 (7 sautés), Nex 580 tests sous Linux (12 sautés, dont les tests réels, sans binaire en CI ; le test du lanceur passé sous `pwsh`), `test_png` 14 avec Pillow, Pyright 0 erreur ; `deny` ×2.

## Non essayé en conditions réelles

Rien n’a été essayé à la main dans le client. À faire sur un serveur avec plusieurs personnes : un sondage voté par plusieurs membres jusqu’à sa clôture ; un duel de pierre-feuille-ciseaux ; l’assistant `/config demarrage` puis `/config voir` en entier ; une commande personnalisée avec rôle et déclencheur ; les salons de statistiques sur une heure d’arrivées et de départs ; un thème sur un serveur existant ; `/owner reload` et `/owner backup` ; `run-nex.ps1` contre une instance locale lancée par `tools/scripts/run-local.ps1` ; Nex sous systemd sur le Pi avec ffmpeg et la sonde.
