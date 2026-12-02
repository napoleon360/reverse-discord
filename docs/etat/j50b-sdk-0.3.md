# Jalon J50b — SDK 0.3, correctifs de `/mod` et `/radio`, documentation développeur

2 décembre 2026. Détail du jalon ; le résumé est dans `ETAT_PROJET.md` (sections 1, 2, 8, 9, 11 et 13).

## Bugs reproduits avant correction

Les scénarios de `sdk/ts/tests/j50b.live.test.ts` pilotent les deux robots communautaires (TypeScript et Python) contre un vrai `rcord-server`. Premier passage sur l’arbre intact (options de commande de la 0.2) : **31 sur 31 en échec**, chacun pour la raison attendue.

| Scénario | Échec sur l’arbre intact | Cause | Correction |
| --- | --- | --- | --- |
| M1 refus éphémère | refus publié publiquement | `defer()` public avant le contrôle de permission | contrôles avant toute réponse, `replyEphemeral`, `autoDefer: { ephemeral: true }` sur `/mod` |
| M2 hiérarchie du modérateur | un modérateur de rang 3 exclut un vétéran de rang 6 | seul le robot était comparé à la cible | `targetProblem` : soi-même, robot, propriétaire, administrateur, rang du modérateur, rang du robot |
| M3 durées libres | « 1440 min » pour un jour ; durées figées à 4 choix | entier à choix, division par 60 | option texte `duree`, `timeoutSeconds`, `formatDuration` (« 1 j », « 1 h 30 min ») |
| M4 raison au journal | « Exclusion par … », purge sans raison | raison inventée, pas d’en-tête | `reason` sur chaque action, « raison (par modérateur) » |
| M5 surcharge de salon | purge acceptée malgré un refus de « Gérer les messages » dans le salon | permissions de serveur seulement | `memberChannelPermissions` (catégorie, @everyone, rôles, membre) |
| M6 robot dépassé | message public « hors de portée » | défaut de M1 | refus éphémère explicite |
| R1 pas de salon vocal | « Lecture de… » public puis erreur générique | aucun contrôle | salon par défaut = salon de l’auteur (états vocaux du cache), refus clairs |
| R2 station inconnue | la mélodie jouait quand même | repli silencieux | « Station introuvable » avec la liste |
| R3 flux coupé | stations HTTP ignorées | aucune station de flux | `RCORD_RADIO_STATIONS`, reprise après coupure (rattrapage des paquets d’un flux à la demande) |
| R4 déjà en lecture | le second salon prenait la place du premier | aucune réservation | une lecture par serveur, refus éphémère |
| R5 deux serveurs | la lecture du premier serveur s’arrêtait | `joinVoice` fermait les autres connexions (SDK) | une `VoiceConnection` par serveur (SDK) |
| R6 arrêt | « Lecture arrêtée. » sans lecture en cours ; flux bloqué impossible à arrêter | réponse fixe, source attendue sans l’arrêt | « Aucune lecture en cours », `play` attend source et arrêt ensemble |
| R7 flux mort | aucun message | aucun suivi des échecs | trois nouvelles tentatives, « Flux coupé » |

Bug serveur trouvé pendant le jalon (exemple documenté des permissions) : un robot qui refusait `SEND_MESSAGES` à @everyone ne pouvait plus accorder ce droit à un rôle ni lever le refus (`40112`), car J50a comparait les bits aux droits du salon lui-même. Discord compare aux droits du serveur ou de la catégorie parente. Test e2e `a_bot_lifts_the_lock_it_put_on_everyone_like_discord` rouge (403 `40112`), puis vert après `parent_authority` dans `api/roles.rs` (aussi pour `sync-permissions`), en **union** avec les droits du salon pour ne rien retirer de J50a (relecture de l’advisor : un délégué qui tient `MANAGE_ROLES` et un bit par une surcharge du salon le délègue toujours ; le test vérifie ce cas et un salon rangé dans une catégorie). Aucune route nouvelle.

Défauts trouvés en route et corrigés : deux robots Python bloquaient leur boucle asyncio en fermant une réponse `urllib` lue dans un fil (battements manqués, gateway fermé) : lecture HTTP réécrite en `asyncio.open_connection` ; quatre codes d’erreur de `rcord-proto` manquaient à la table des SDK (`E2EE_PLAINTEXT_REFUSED`, `E2EE_KEY`, `ADMIN_2FA_REQUIRED`, `HASHING_BUSY`), trouvés par le test de cohérence.

## Contrôles

- `cargo fmt --all -- --check` sortie 0 ; `cargo clippy --workspace --all-targets -j 4 -- -D warnings` sans avertissement.
- `rcord-proto --lib` 209 sur 209, `rcord-server --lib` 330 sur 330 ; `e2e_j50_bot_api_v3` 8 sur 8 (dont la régression) ; anciennes suites liées aux surcharges : `e2e_j47d_security` 5 sur 5, `e2e_j45_bots_modals_voice` 4 sur 4, `e2e_channels_advanced` 23 sur 23.
- SDK TypeScript : `tsc --strict` 0 erreur (sources, exemples, tests), `tsc -p tsconfig.build.json` 0 erreur ; tests unitaires 31 sur 31 sous Node 22.23 ; en direct : `j50b.live.test.ts` 43 tests (robots d’exemple M1 à M6 et R1 à R7 dans les deux langages, 10 vérifications du SDK) ; `live.test.ts` vert en deux appels (démarrages, balayage des 68 routes, cog, SFU ; quickstarts, robots communautaires, extraits documentés).
- SDK Python : Pyright strict 0 erreur ; `unittest` 41 sur 41 (dont `test_j50b` 13 et `test_j50b_live`) ; suites unitaires vertes sous Python 3.11.
- Interface : `tsc --noEmit` 0 erreur, `svelte-check --fail-on-warnings` 0 erreur et 0 avertissement (490 fichiers), `npm test` 363 sur 363, `vite build` : paquet de démarrage 481,05 kB (inchangé ; `DeveloperDocs` 54,96 kB chargé à la demande) ; scénario Chrome headless 27 sur 27 (1440×900, 1280×720, 390×844 : 14 exemples et guide de migration dans les deux langages, sans défilement horizontal, sans erreur ni réponse 4xx/5xx, axe-core sans violation critique ou sérieuse).
- `R6` Python a échoué une fois sur un passage complet (message final au-delà de 15 s), avant la réécriture de la lecture HTTP ; trois passages ensuite sans échec.
- Relecture de l’advisor après le premier commit, suivie : règle `40112` en union (salon, catégorie, serveur) au lieu de la seule règle de Discord, avec deux cas e2e de plus ; fichiers sur un `followUp` public et un `editReply` réussis, et `autoDefer` éphémère suivi d’une réponse publique (message « réfléchit… » supprimé, `MESSAGE_DELETE` reçu), dans les deux SDK ; option d’horloge d’`Interaction` nommée `clock` dans les deux langages ; `npm install --package-lock-only` sans différence sur le verrou. Passage complet ensuite sur le serveur recompilé : `j50b.live.test.ts` 43 sur 43, Python 41 sur 41, unitaires TypeScript 31 sur 31 sous Node 22.

## À essayer à la main

- Un vrai robot communautaire sur le Pi : `/mod` (refus, hiérarchie, `2h30m`, journal), menus contextuels depuis l’interface, fichiers, MP de bienvenue.
- Une vraie radio Internet en Ogg Opus (Icecast) dans `RCORD_RADIO_STATIONS`, sur deux serveurs à la fois, avec coupure du réseau.
- Les SDK sous Node 22.0 à 22.17 (le `.ts` ne s’y exécute pas tel quel) et sous Python 3.12.
