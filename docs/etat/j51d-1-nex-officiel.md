# Jalon J51d-1 — Nex, bot officiel co-lancé, MP riches, compagnon et migration d’Echo

5 décembre 2026. Ce fichier donne le détail du jalon ; le résumé est dans `ETAT_PROJET.md` (sections 1, 2, 8, 9, 11 et 13). Nex (`bots/nex-rcord/`) devient le robot officiel de chaque instance : `rcord-server` le crée, l’ajoute aux serveurs, le lance et l’arrête. Les fonctions d’Echo qu’un robot peut rendre passent dans Nex, corrigées. Echo n’est pas supprimé : J51d-2 décide de son retrait. Fiche d’audit et de parité : `docs/parite/echo-vers-nex.md`.

## Ce qui a été livré

| Partie | Fichiers | Contenu |
| --- | --- | --- |
| Base de rcord | `crates/rcord-db/migrations/0049_j51d_official_bot.sql`, `repos/official_bot.rs`, `repos/dm_apps.rs` | `users.is_official`, `official_bot_optouts` (refus par serveur), `dm_message_app_data` (fiches, composants et interaction d’un message de robot en MP), `application_commands.contexts` (`guild` pour toutes les commandes existantes). Copie d’avant migration comme d’habitude. |
| Désignation et provisionnement | `crates/rcord-server/src/official_bot.rs`, `app.rs` | Clé `official_bot_application_id` ; au démarrage (sauf `RCORD_OFFICIAL_BOT_PROVISION=0`), application « Nex » créée une fois, propriété du compte système, avec son robot et ses intents. Jeton haché en base, en clair seulement dans `<RCORD_DATA_DIR>/official-bot/token` (`0600`, dossier `0750`, remplacé d’un bloc), refait de lui-même s’il manque ou ne correspond plus. Ajout à chaque serveur existant et nouveau avec un rôle `VIEW_CHANNEL`, `SEND_MESSAGES`, `ATTACH_FILES`, `ADD_REACTIONS`, jamais rabaissé après un relèvement par le propriétaire. Refus enregistré après expulsion, bannissement ou désinstallation, levé par une réinstallation. |
| Badge | `rcord-proto` (`User.official`), `MemberList.svelte`, `UserPopover.svelte`, `GuildMessage.svelte`, `OfficialBadge.svelte` | Badge **OFFICIEL** du seul robot désigné, dans les messages, la liste des membres, le profil et les MP. |
| CLI | `crates/rcord-cli/src/lib.rs` | `rcord-cli admin official-bot show | set <application_id> | clear | rotate-token`, serveur arrêté possible ; `show` rend du JSON, jamais le jeton. |
| Lancement par `rcord-server` | `crates/rcord-server/src/supervisor.rs`, `app.rs` | `RCORD_OFFICIAL_BOT_AUTOSTART` (actif par défaut) ; dossier `RCORD_NEX_DIR` ou `bots/nex-rcord` ; Python 3.11 de `NEX_PYTHON`, puis `.venv`, puis `python3`, puis `python` ; `RCORD_URL` et `RCORD_BOT_TOKEN` par l’environnement seulement, liste blanche de variables, `NEX_*` sauf `NEX_TOKEN` ; relances à 1 s puis doublées jusqu’à 5 min ; arrêt par fermeture de l’entrée standard, aussi quand `rcord-server` est tué d’office. Arrêt propre de `rcord-server` sur `SIGINT`, `SIGTERM` et Ctrl+C, qui verse aussi le compteur d’erreurs 500 (E-33). Sans Python ni dossier, avertissement et démarrage normal. |
| MP du bot officiel | `api/dms.rs`, `api/interactions.rs`, `api/applications.rs`, `rcord-proto` (`interaction.rs`, `social.rs`, `gateway.rs`) | Une personne ouvre un MP avec Nex et y écrit ; Nex y envoie fiches, composants et fichiers ; commandes globales `bot_dm`, composants et fenêtres dans le MP ; réponses publique, éphémère, différée, mise à jour sur place, suivi, fenêtre. `GET /dms/{id}/commands`. Blocage `40107`, MP fermés `40108` (sauf réponse à une interaction), serveur commun exigé seulement pour ouvrir un nouveau MP. Tout autre robot garde les règles de J50a et J50b (`40048`). `GET /official-bot/ai`. |
| Interface | `DmConversation.svelte`, `RichMessage.svelte`, `AppMessageParts.svelte`, `slashCommands.ts`, `store.ts`, `botsApi.ts`, `api.ts`, `interactionTrace.ts` | Commandes de Nex proposées dans le compositeur de son MP (cache vidé à chaque `APPLICATION_COMMANDS_UPDATE`) ; fiches et boutons de Nex en MP ; mise à jour sur place (`DM_MESSAGE_UPDATE` à plat, `app` gardé) ; éphémères marqués ; fenêtres ouvertes depuis un MP. |
| SDK Python | `sdk/python/rcord_bot/` | `InteractionContext`, `SlashCommandBuilder(contexts=)`, `set_contexts`, contrôle local des contextes ; `Interaction.context`, `in_dm`, `dm_id` ; `send_dm` avec embeds, composants et fichiers ; `User.official`, `DmMessage.app`, `OfficialAi`, `api.official_ai()`. CHANGELOG « Non publié ». |
| Nex : compagnon | `cogs/companion.py`, `core/companion.py`, `core/companion_store.py`, `core/ai.py` | `/afk activer`, `fin`, `mentions` (mentions de rôle comprises, avis sans notification supprimé après 30 s réglables, une fois par 5 min et par paire, bouton « Voir mes mentions ») ; `/stats moi`, `salon`, `serveur`, `effacer` (temps vocal à la seconde, jours et heures dans le fuseau du serveur, salons visibles seulement, 35 jours) ; `/recap [nombre] [ia]` (20, 50 ou 100, pièces jointes et intégrations comptées) ; `/ask` (IA de l’instance, bibliothèque standard, adresse locale ou privée seulement, épinglée, 15 s, 64 Kio). Rubrique **Compagnon** de `/config voir`, quatre contrôles dans `/config diagnostic`. |
| Nex : outils | `cogs/tools.py`, `core/calc.py`, `core/convert.py` | `/timer lancer`, `liste`, `pause`, `reprendre`, `prolonger`, `arreter`, `pomodoro` (5 minuteurs persistants, sonnerie en MP ou dans le salon avec `ici`, boutons réservés au propriétaire) ; `/remind creer`, `liste`, `supprimer` (français et anglais, fuseau personnel) ; `/time horloge`, `horodatage`, `fuseau` ; `/calc` sans `eval` ; `/convert` (unités, devises, fuseaux) ; `/rate definir`, `liste`, `effacer`. |
| Nex : MP et `/help` | `core/commands.py`, `cogs/help.py` | `Command(..., dm=True)` déclare `guild` et `bot_dm` ; `/help`, `/ping`, `/info bot`, `/fun` (8ball, choix, piece, de, equipes, nombre), `/langue` et le compagnon en MP. `/fun de formule:` (grammaire d’Echo), `/fun piece nombre:` (1 à 100). Les 31 noms d’Echo sont des alias de recherche de `/help`. 37 commandes racines synchronisées. |
| Nex : base v9 | `core/migrations.py` | `activity_counts`, `afk_mentions`, `afk_status`, `companion_prefs`, `companion_reminders`, `companion_settings`, `companion_timers`, `echo_imports`, `echo_voice_days`, `exchange_rates`, `voice_seconds`, effacées avec les données d’un serveur. |
| Nex : mode supervisé | `__main__.py`, `core/config.py` | `NEX_SUPERVISED=1` : jeton lu seulement dans `RCORD_BOT_TOKEN` ou `RCORD_BOT_TOKEN_FILE`, arrêt à la fermeture de l’entrée standard ; refus de démarrer avec un SDK plus ancien que Nex (code 2). |
| `migrate-echo` | `nex_rcord/migrate_echo.py` | `python -m nex_rcord migrate-echo --source <rcord.db> [--data-dir]` : lecture seule, sauvegarde de `nex.db`, absences en cours, mentions de salon et temps vocal des 35 derniers jours ; registre `echo_imports` (une seconde exécution ne copie rien) ; rapport en français de ce qui n’est pas copié. |
| Lancement local | `tools/scripts/run-local.ps1`, `bots/nex-rcord/run-nex.ps1` | Une commande : `run-local.ps1` prépare Nex (`run-nex.ps1 -Prepare`), puis lance `rcord-server`, qui lance Nex ; données dans `data/nex`, journal dans `data/nex-logs` ; `-Check` attend la synchronisation des commandes ; `-NoNex`. |
| systemd | `deploy/systemd/rcord-server.service`, `bots/nex-rcord/deploy/nex-rcord.service` | Serveur : `Wants=nex-rcord.service`, `RCORD_OFFICIAL_BOT_AUTOSTART=0` avant `EnvironmentFile`. Nex : `After=` et `PartOf=rcord-server.service`, `LoadCredential=rcord-bot-token:/var/lib/rcord/official-bot/token`, `RCORD_BOT_TOKEN_FILE=%d/rcord-bot-token`, `WantedBy=rcord-server.service`. |
| Documentation | `docs/parite/echo-vers-nex.md`, `docs/protocol/rest-api.md`, `docs/protocol/gateway.md`, `docs/guide-admin.md` (section 19), `docs/etat/07-recettes.md`, `bots/nex-rcord/README.md`, `sdk/python/CHANGELOG.md` | Fiche d’audit et de parité, protocole, guide d’administration et de mise à jour, garde-fous, README de Nex. |

Locales : 328 clés ajoutées, 3 449 en français comme en anglais (`test_i18n`).

## Défauts trouvés et corrigés pendant le jalon

| Défaut | Correction |
| --- | --- |
| Le superviseur laissait tomber l’entrée standard de Nex pendant l’attente du processus : Nex s’arrêtait aussitôt et était relancé en boucle. | `supervise` prend le tuyau avant `child.wait()` et le garde tant que Nex doit vivre ; sa fermeture est le signal d’arrêt. |
| Le test réel ne lisait pas le `pid=` du journal de `rcord-server`, coloré. | `supervised_pids` retire les codes ANSI avant la lecture. |
| Un clic sur un bouton de minuteur en MP publiait une nouvelle fiche au lieu de mettre la première à jour. | Mise à jour sur place (`update_message`) dans un MP comme dans un salon. |
| `applyDmUpdate` perdait `app` : après un clic, la fiche de Nex perdait ses boutons. | `app` gardé ; `DM_MESSAGE_UPDATE` est un message à plat, documenté dans `gateway.md`. |
| Une interaction dans le MP d’une personne qui bloque Nex répondait `40003`. | `refuse_blocked_official` de `api/interactions.rs` répond `40107` ; `interactive_channel`, partagé avec la modification, les réactions et l’épinglage entre personnes, garde son code. |
| Les membres déjà en vocal au démarrage de Nex n’étaient pas comptés. | `reconcile_voice` rattrape ces membres et oublie un départ manqué, chaque minute. |
| `migrate_echo.py` utilisait `print`, interdit dans `nex_rcord/` (`test_invariants`). | Sortie par `sys.stdout.write`. |
| Doublons : cinq copies du repliement de texte, deux de la recherche du fuseau personnel. | `fold` et `fold_words` dans `core/parsers.py`, `preferred_zone` dans `core/companion.py`. `convert.py`, `captcha.py` et `automod.py` gardent leurs variantes, qui ne font pas la même chose. |
| Le test de `DmMessageUpdateEvent` dans `rcord-proto` ne compilait plus (champ `app`), vu seulement par `clippy --all-targets`. | Champ ajouté, absence de `app` vérifiée dans le JSON. |
| 23 tests de migration de `rcord-db` attendaient une copie `…-to-0048-`. | Noms passés à `to-0049-` ; recette ajoutée à `07-recettes.md`. |
| `migrate-echo` sous systemd était documenté avec `--source /var/lib/rcord/rcord.db` lancé par `nex`, qui ne peut pas lire `/var/lib/rcord` (`0700`) (trouvé par la relecture). | Import depuis une sauvegarde de `rcord-cli admin backup`, confiée à `nex` en `0600` puis supprimée (README de Nex). |
| La procédure de mise à jour d’un Nex lancé à la main demandait `official-bot set` avant la mise à jour : l’ancien `rcord-cli` n’a pas cette commande, et `install-pi.sh` redémarre `rcord-server` aussitôt (trouvé par la relecture). | `RCORD_OFFICIAL_BOT_PROVISION=0` avant la mise à jour, puis `set` et `rotate-token` avec le nouveau CLI (guide, section 19 ; README de Nex). |

## Choix à valider

1. `rcord-server.service` tire `nex-rcord.service` par `Wants=` (sans effet si l’unité n’est pas installée) ; pour ne pas lancer Nex : `systemctl mask nex-rcord`.
2. Sous systemd, le jeton passe par `LoadCredential=` plutôt que par un groupe partagé : l’utilisateur `nex` n’a aucun droit sur `/var/lib/rcord`. Au premier démarrage, l’unité de Nex échoue une fois puis réessaie 30 s plus tard.
3. `NEX_PYTHON` l’emporte sur le `.venv` de Nex.
4. `run-local.ps1` range les données de Nex dans `data/nex` et son journal dans `data/nex-logs`, à côté de l’instance ; `-NoNex` lance l’instance sans Nex.
5. Une interaction dans le MP d’une personne qui bloque Nex (dans un sens ou l’autre) répond `40107`, comme l’envoi.
6. Contexte des commandes : `guild` par défaut ; `bot_dm` réservé au bot officiel ; pas de `PRIVATE_CHANNEL`.
7. Avis d’absence public dans le salon, sans mention, supprimé après 30 s (réglable), une fois par 5 min et par paire ; l’absence ne change pas la présence.
8. Temps vocal réconcilié chaque minute : un départ manqué pendant une coupure du gateway n’est pas compté (moins de 60 s perdues).
9. Minuteurs (5 par personne) et rappels sonnent en MP ; dans le salon seulement avec `ici`, si Nex peut y écrire.
10. Le test d’arrêt par `SIGTERM` et `SIGINT` ne tourne que sous Unix, donc seulement en CI.
11. `/ask` et `/recap ia` n’appellent qu’une adresse locale ou privée (nom résolu puis épinglé, aucune redirection), la même règle que `POST /companion/ask` de l’instance : la garde contre la falsification de requêtes refuse donc les adresses publiques, à l’inverse d’une récupération de fichier, pour qu’aucune question ne sorte du réseau local.

## Fiche de parité marquée

Marques des lignes de `docs/parite/echo-vers-nex.md`. « Identique » compare à Discord quand Discord a la fonction, sinon à Echo, la référence des fonctions compagnon (section « Sources » de la fiche). Règle des lignes de catégorie C : une fonction de l’interface qu’un robot ne peut pas rendre reste dans le client, où elle marche toujours ; ce choix est délibéré et écrit, donc « adapté à rcord ». Seule une ligne que rien ne couvre est « non faite » : `PRIVATE_CHANNEL`.

### 1. Données d’Echo (`migrate-echo`)

| Donnée | Marque |
| --- | --- |
| Absence en cours | identique : copiée (raison, début, retour estimé) ; une absence déjà ouverte dans Nex est gardée |
| Mentions reçues pendant une absence | adapté à rcord : mentions de salon copiées ; celles des MP entre personnes ne le sont pas, Nex ne voit pas ces MP |
| Temps vocal par jour | adapté à rcord : copié par jour et par personne, sans serveur (Echo ne le rangeait pas par serveur) ; un jour déjà compté par Nex est gardé |
| Nombre de messages | adapté à rcord : non copié, Nex compte depuis son arrivée (Echo le recalculait à la demande dans `rcord.db`) |
| Réglages de l’IA | identique : restent dans l’instance, lus par Nex (`GET /official-bot/ai`) |
| Visite guidée, dernière version vue | identique : restent (interface) |
| Minuteurs et Pomodoro en cours | adapté à rcord : invisibles pour l’outil (navigateur de chaque appareil), signalés dans le rapport et le guide |
| Taux de change saisis | adapté à rcord : même raison, à ressaisir par `/rate definir` |
| Rappels de la plateforme (`message_reminders`) | identique : restent, continuent d’arriver par la boîte de réception |
| Messages d’Echo | identique : rien à copier (mémoire de l’onglet) |
| Cartes du fil officiel | identique : restent (catégorie S) |

### 2. Commandes d’Echo

| Echo | Marque |
| --- | --- |
| `/help`, `/aide` | identique : `/help`, les 31 noms d’Echo en alias |
| `/echo <commande>` | adapté à rcord : reste dans le client, qu’un robot ne peut pas remplacer (chaque commande de Nex a son nom propre, aucun homonyme à départager) ; Echo le garde, J51d-2 décide de son sort |
| `/ping` | adapté à rcord : latence du robot ; celle de l’onglet et de la voix reste au client, qu’un robot ne mesure pas |
| `/serverinfo` | adapté à rcord : `/info serveur` sans le « niveau de sécurité » heuristique (E-01) |
| `/userinfo` | identique : `/info membre` |
| `/diagnostics` | adapté à rcord : reste dans le client, qu’un robot ne peut pas remplacer (fiche technique de l’onglet) ; Echo le garde, J51d-2 décide de son sort |
| `/clear` | adapté à rcord : reste dans le client, qu’un robot ne peut pas remplacer (les messages d’Echo vivent dans l’onglet ; ceux de Nex sont de vrais messages ou des éphémères) ; Echo le garde, J51d-2 décide de son sort |
| `/shrug`, `/tableflip`, `/unflip`, `/me`, `/spoiler` | identique : commandes intégrées du client, comme sur Discord ; un robot n’écrit pas au nom de la personne |
| `/roll`, `/dice`, `/des` | identique : `/fun de formule:`, même grammaire |
| `/coinflip`, `/coin`, `/pile` | identique : `/fun piece nombre:` (1 à 100) |
| `/pick`, `/choose`, `/choix` | identique : `/fun choix` |
| `/team`, `/teams`, `/equipes` | identique : `/fun equipes` (liste ou vocal de l’appelant) |
| `/oracle`, `/boule` | identique : `/fun 8ball` |
| `/poll`, `/sondage` | identique : `/fun sondage` (boutons persistants, échéance) |
| `/remind`, `/rappel` | adapté à rcord : rappels de Nex, persistants, en MP ou dans le salon (`ici`), au lieu d’un rappel accroché au dernier message ; E-02 à E-07 corrigés |
| `/recap`, `/resume` | identique : `/recap [nombre] [ia]`, E-08 (pièces jointes et intégrations) et E-09 (`ia` jusqu’à 100) corrigés ; un fil n’est pas lu (écart 8) |
| `/status`, `/statut` | adapté à rcord : reste dans le client, qu’un robot ne peut pas remplacer (un robot ne change pas la présence d’une personne) ; Echo le garde, J51d-2 décide de son sort |
| `/afk`, `/absent` | adapté à rcord : `/afk activer`, `fin`, `mentions` ; E-10 et E-11 corrigés ; la présence ne change pas (E-12, écart 2) |
| `/stats` | identique : `/stats moi`, `salon`, `serveur`, plus `effacer` ; E-13, E-14, E-15 corrigés ; MP non comptés (écart 4) |
| `/note`, `/memo` | adapté à rcord : reste dans le client, qu’un robot ne peut pas remplacer (écrire dans les notes d’une personne demanderait son jeton) ; Echo le garde, J51d-2 décide de son sort |
| `/timer`, `/minuteur` | adapté à rcord : minuteurs persistants qui sonnent par message (écart 6) ; E-16, E-17, E-18 corrigés |
| `/pomodoro`, `/pomo` | adapté à rcord : chaque phase annoncée par message, sans statut personnalisé (écart 5) |
| `/time`, `/heure` | identique : `/time horloge`, `horodatage`, `fuseau` ; E-19 et E-20 corrigés |
| `/calc`, `/math` | identique : `/calc` ; E-21 à E-25 corrigés |
| `/convert`, `/conv` | identique : `/convert` ; E-19 et E-20 corrigés |
| `/rate`, `/taux` | identique : `/rate definir`, `liste`, `effacer` ; E-26 corrigé (taux liés au compte) |
| `/password`, `/mdp` | adapté à rcord : reste dans le client, qu’un robot ne peut pas remplacer (un mot de passe ne transite ni par le serveur ni par un robot) ; Echo le garde, J51d-2 décide de son sort |
| `/ask` | identique : `/ask` en salon et en MP, repli clair sans IA ; E-27 (vrai moteur, réponse sans flux) reste une limite (section 9) |

### 2 bis. Fonctions sans commande

| Echo | Marque |
| --- | --- |
| Avis d’absence | adapté à rcord : réponse publique sans mention, supprimée après 30 s (écart 1) ; vue par tous les clients, SDK compris (E-28 corrigé) |
| Retour d’absence et liste des mentions | adapté à rcord : message de retour avec bouton « Voir mes mentions » (liste éphémère avec liens) au lieu d’une carte de l’interface |
| Échantillonnage vocal | identique, à la seconde, réconcilié chaque minute (E-13 corrigé) |
| Pastilles, son et notification des minuteurs | adapté à rcord : fiche en MP avec Pause, +5 min, Arrêter (écart 6) |
| Bouton « Envoyer dans la conversation » | adapté à rcord : les commandes amusantes de Nex répondent déjà en public |
| Fil d’Echo | adapté à rcord : reste dans le client, qu’un robot ne peut pas remplacer (messages locaux de l’onglet) ; Echo le garde, J51d-2 décide de son sort |
| Visite guidée d’un compte neuf | adapté à rcord : reste dans le client, qu’un robot ne peut pas remplacer (cartes au-dessus du compositeur) ; Echo le garde, J51d-2 décide de son sort |
| Explications d’erreurs | adapté à rcord : reste dans le client, qu’un robot ne peut pas remplacer (cartes à la place de la bannière d’erreur) ; Echo le garde, J51d-2 décide de son sort |
| Priorité dans le menu `/` | adapté à rcord : reste dans le client, qu’un robot ne peut pas remplacer (ordre du menu de l’interface) ; Echo le garde, J51d-2 décide de son sort |
| Refus dans une conversation secrète | identique : Nex n’entre jamais dans une conversation chiffrée |
| Badge COMPAGNON | adapté à rcord : badge **OFFICIEL** de Nex |
| Horodatages `<t:…>` | identique : Markdown de la plateforme, employé par Nex |
| Réglages de l’IA | identique : restent dans l’instance, lus par Nex |
| `GET /companion/status`, `GET …/joined` | identique : restent dans le serveur |

### 2 ter. Fonctions système

| Fonction | Marque |
| --- | --- |
| Compte officiel `rcord` et fil officiel | identique : restent dans le serveur |
| Alertes de connexion et de sécurité | identique ; E-30 gardé comme limite (section 9) |
| Annonces de l’administrateur | identique ; E-31 gardé comme limite |
| Notes de version | identique ; E-32 gardé comme limite |
| Rapport de santé | identique ; E-33 corrigé par l’arrêt propre de `rcord-server` |

### 3. Restrictions `40048` site par site

| Site | Marque |
| --- | --- |
| `admit_bot_direct` (un robot n’ouvre pas de MP avec un robot) | identique pour tous |
| `admit_direct` (une personne ouvre un MP avec un robot) | identique pour Nex (blocage respecté) ; adapté à rcord pour les autres robots (refus de J50a, consigne) |
| `send` (robot) : groupes, conversations chiffrées, notes | adapté à rcord pour tous (règle de J50a) |
| `send` (robot) : contenu | identique pour Nex (embeds, composants, fichiers ; autocollants, sondages et transferts refusés) ; adapté à rcord pour les autres (texte seul) |
| `send` (personne) dans le MP d’un robot | identique pour Nex ; adapté à rcord pour les autres (`40048`) |
| Serveur commun (`40106`) | adapté à rcord : exigé pour ouvrir un nouveau MP, plus dans un MP qui existe déjà avec Nex |
| Pas d’ami robot | identique |
| Pas de robot propriétaire d’un serveur | identique |
| `POST /interactions` dans un MP | identique pour Nex ; adapté à rcord pour les autres (`40048`) |

### 4. Fiche Discord : interactions dans le MP d’un robot

| Ligne | Marque |
| --- | --- |
| Contexte d’une commande | adapté à rcord : `guild` et `bot_dm`, `guild` par défaut pour ne rien changer aux commandes existantes |
| `BOT_DM` refusé pour une commande de serveur | identique (400) |
| Commandes proposées dans le MP du robot | adapté à rcord : réservé au bot officiel (consigne) |
| `PRIVATE_CHANNEL` | non fait : rcord n’a pas d’applications installées par l’utilisateur, hors du jalon (section 11) |
| Réponses (publique, report, éphémère, mise à jour, suivi, fenêtre, fichiers) | identique |
| Composants sur un message de MP du robot | identique |
| `guild_id` d’une interaction de MP | identique (absent) ; `context` et `dm_id` en plus |
| `default_member_permissions` dans un MP | identique (ignorées) |
| Une personne bloque le robot | identique (`40107`) |
| Badge des applications vérifiées | adapté à rcord : **OFFICIEL**, réservé au bot de l’instance ; aucune vérification centrale sur une instance auto-hébergée |

### 5. Provisionnement et cycle de vie

Discord n’a pas de robot d’instance : chaque ligne est **adaptée à rcord** (auto-hébergement), faite comme la fiche la décrit : désignation et CLI, provisionnement et jeton, arrivée dans les serveurs, retrait et refus, lancement et arrêt, couplage systemd.

### 6. Écarts adaptés

Les huit écarts de la section 6 de la fiche sont **adaptés à rcord**, chacun avec sa raison dans la fiche.

## Limites connues

- Echo reste en place jusqu’à J51d-2 : pendant ce temps, ses commandes du client et celles de Nex coexistent (`/afk`, `/timer`…), avec des données séparées ; `migrate-echo` ne copie qu’une fois.
- Un départ du vocal manqué pendant une coupure du gateway de Nex n’est pas compté (moins de 60 s perdues).
- `/ask` n’a jamais été essayé avec un vrai moteur d’IA ; la réponse arrive d’un bloc, sans flux (E-27).
- Nex ne voit pas les MP entre personnes : ils ne comptent ni comme mention pendant une absence ni dans `/stats`.
- Après `rotate-token`, Nex garde l’ancien jeton jusqu’à sa relance.
- E-30, E-31 et E-32 (système) restent des limites, inchangées.
- Les tests réels de Nex et le test d’arrêt par signal ne tournent pas sous Windows en CI : le premier jamais en CI, le second seulement sous Linux.

## Tests

- e2e `e2e_j51d_official_bot` : 10 sur 10 sous Windows (provisionnement unique et CLI, badge, IA réservée au bot officiel, arrivée avec droits minimaux et refus, MP riches et commandes, robots tiers limités, compteur d’erreurs versé à l’arrêt, relance et arrêt par le superviseur, blocage et MP fermés, rôle relevé gardé) ; le onzième (`SIGTERM` et `SIGINT`) ne tourne que sous Unix.
- `rcord-db --lib` 218 sur 218 (dont `j51d_tests`, migration 0049 sur une base 0048 remplie) ; `rcord-proto --lib` 210 ; `rcord-cli --lib` 6 ; `rcord-server --lib` 341 sur 342, l’échec étant `a_real_socket_exchange_falls_back_to_tcp_when_truncated` (DNS, non touché), passé seul aussitôt après ; e2e `e2e_j50_bot_api_v3` 10, `e2e_j34_echo_and_system_v2` 8, `e2e_j45_bots_modals_voice` 4.
- `cargo fmt --all -- --check` et `cargo clippy --workspace --all-targets -j 4 -- -D warnings` propres ; `Cargo.toml`, `Cargo.lock` et `apps/desktop/src-tauri` inchangés.
- Nex : 647 tests (580 avant). Python 3.13 avec les tests réels : 647, 2 sautés. Python 3.11 sans `tzdata`, tests réels sautés comme en CI : 647, 14 sautés. Pyright strict 0 erreur, sous Windows et en `--pythonplatform Linux`. Test réel `tests/test_live_official.py` : MP et serveur (`/calc`, minuteur mis à jour sur place puis sonnerie, `/ask` sans IA, absence et mentions, `migrate-echo` contre la base en service), puis `rcord-server` qui lance et arrête Nex.
- SDK Python : 45 sur 45 (`tests/test_j51d.py` nouveau), Pyright 0 erreur ; SDK TypeScript : 31 sur 31, `tsc` propre (harnais : bot officiel coupé).
- Interface : `tsc` 0 erreur, `svelte-check --fail-on-warnings` 0 sur 492 fichiers, `npm test` 378 sur 378 (dont `j51d_official.test.ts` et `j51d_echo_defects.test.ts`, caractérisation des défauts d’Echo), `vite build` : paquet de démarrage 482,56 kB.
- Scénario Chrome sans tête (hors dépôt) : 24 sur 24 contrôles : `rcord-server` lance Nex sans que le jeton paraisse dans les journaux ; Nex rejoint un serveur créé après lui ; compositeur et menu « / » du MP (commandes MP seulement) ; `/calc` avec badge **OFFICIEL** ; fiche éphémère du minuteur mise à jour sur place par Pause, sans faux « n’a pas répondu » ; sonnerie en MP ; tout est là après F5 ; axe sans violation grave ; liste des membres ; téléphone 390×844 sans défilement horizontal ; console propre ; Nex arrêté quand `rcord-server` est tué d’office.
- `run-local.ps1 -Check -NoBuild` sur un dossier de données jetable : Nex préparé, lancé par `rcord-server`, commandes synchronisées, aucun processus restant.
- CI run `47540190915` **verte** sur `9dd7c07` : `rust` 1 193 tests passés, 1 ignoré, dont l’arrêt de Nex par `SIGTERM` et `SIGINT` sous Linux, 36G libres en fin de job ; `sdk` : SDK Python 45 (7 sautés), SDK TypeScript 31, Nex 647 tests sous Linux (14 sautés, dont les tests réels, sans binaire en CI), `test_png` 14 avec Pillow, Pyright 0 erreur ; `deny` ×2.

## Non essayé en conditions réelles

- Le couplage systemd (`Wants=`, `PartOf=`, `LoadCredential=`) sur Linux ou sur le Pi, y compris le premier démarrage où l’unité de Nex réessaie.
- `/ask` et `/recap ia` avec un vrai moteur d’IA.
- `migrate-echo` sur une vraie base de production.
- L’arrêt par `SIGTERM` hors CI.
- Le compagnon et les MP de Nex par plusieurs personnes depuis le client de bureau et un téléphone : absences et mentions de rôle, statistiques sur plusieurs jours, minuteurs et rappels après un redémarrage, mise à jour d’un Nex lancé à la main (section 19 du guide).

## Initiative

- `run-local.ps1 -NoNex` : lancer l’instance locale sans Nex, par exemple pour un essai de robot tiers. Option du script, sans interface ; ne pas la passer pour garder Nex.
