# Fiche d’audit et de parité : mise à niveau de Nex (J51e)

Fiche du jalon J51e (6 décembre 2026). Elle recense tout ce qui était bridé, tronqué ou absent dans Nex (modules de J51a à J51d), dans son rendu côté client et dans les reliquats de J51d-2, puis donne la décision prise pour chaque point. Rien n’a été essayé par un humain : chaque ligne « fait » est couverte par un test nommé, et les parcours principaux par les tests en direct contre le vrai serveur.

Chaque ligne est marquée :

- **fait** : livré dans ce jalon, au niveau de la définition de fini ; quand la fonction existe sur Discord, la marque précise **identique** ou **adapté à rcord** avec la raison ;
- **adapté à rcord** : écart voulu et motivé ;
- **reportée** : non livré, avec la raison ; la ligne est reprise en section 11 d’`ETAT_PROJET.md`.

Chemins relatifs à `bots/nex-rcord/` sauf mention contraire.

## Sources consultées (6 décembre 2026)

- Discord, « Polls FAQ » : 10 réponses au plus, choix unique ou multiple décidé par l’auteur, durées de 1 h à 1 semaine, résultats visibles avec la liste des votants. https://support.discord.com/hc/en-us/articles/22163184112407-Polls-FAQ
- Discord, « Poll Resource » : champ `allow_multiselect` (faux par défaut), 10 réponses, durée en heures. https://docs.discord.com/developers/resources/poll
- Discord, « Component Reference » : menus de type chaîne (25 options, libellés de 100 caractères), utilisateur, rôle, mentionnable (utilisateurs et rôles) et salon ; `min_values` de 0 à 25, `max_values` jusqu’à 25 ; un menu par rangée. https://docs.discord.com/developers/components/reference
- Discord, « Message Resource », limites des embeds : 25 champs, nom de 256 caractères, valeur de 1 024, description de 4 096, 6 000 caractères au total ; `inline` aligne les champs côte à côte (trois par ligne sur ordinateur). https://docs.discord.com/developers/resources/message
- Discord, « Guild Resource » : `with_counts` renvoie `approximate_member_count` et `approximate_presence_count`. https://docs.discord.com/developers/resources/guild
- yt-dlp, options de ligne de commande (extracteurs, `--no-config`, `--ignore-config`, `--`), lue dans l’aide de la version installée (`python -m yt_dlp --help`).
- Les robots musicaux de Discord (Jockie Music, FredBoat, Hydra) servent de référence d’usage pour `/music` : recherche par nom, lecteur avec pochette et barre de progression, file, boucle, mélange, filtres.

## 1. Musique

| # | Constat de l’audit | Décision | Preuve |
|---|---|---|---|
| M1 | `/music play` n’acceptait que stations, fichiers locaux et flux HTTPS directs ; aucune recherche par nom ni lien YouTube | **fait**, adapté à rcord : `yt-dlp` lancé en liste d’arguments avec `--` devant l’entrée, extracteurs restreints (YouTube, SoundCloud, Bandcamp), flux tiré par Nex lui-même sur une IP publique validée puis passé à `ffmpeg` par tube | `tests/test_web_music.py` (`Arguments`, `WebRuns`, `Fetching`, `WebCommands`) |
| M2 | Pas de `/music search` | **fait** : 5 résultats, menu de choix, source YouTube ou SoundCloud | `WebCommands` |
| M3 | Lecteur sans pochette, sans auteur, sans durée réelle | **fait** : pochette (retirée si le relais d’images la refuse), auteur, durée, barre de progression, « Demandé par », champs en ligne volume, filtre, file, salon | `tests/test_music_cog.py`, `WebCommands` |
| M4 | Contrôles limités ; boucle et mélange absents | **fait** : boutons pause, passer, arrêter, boucle, mélanger, ±10 s, volume, j’aime, « Ajouter un titre », file, quitter ; `/music loop`, `/music shuffle` | `tests/test_music_cog.py` |
| M5 | Liens de flux périmés dans une file longue | **fait** : résolution juste avant la lecture, à chaque lancement | `JustInTime` |
| M6 | `/music radio` masquait `/music play` dans l’aide et le lecteur | **fait** : `/music play` est l’entrée principale, la radio reste un bonus ; sans station, `/music radio` ouvre un menu | `tests/test_music_cog.py` |
| M7 | Volume 100 % = moitié du niveau d’origine, réencodage systématique | **fait** : 100 % = niveau d’origine (migration v10), copie Opus sans réencodage à 100 % sans filtre | `MigrationTen`, `tests/test_music.py` |
| M8 | Playlists | **fait**, plafonnées à 50 titres, durée d’une piste plafonnée (`NEX_MUSIC_MAX_MINUTES`) | `Parsing`, `WebCommands` |
| M9 | Spotify, Deezer, Apple Music | **adapté à rcord** : non pris en charge, ces services n’exposent pas de flux audio lisible sans compte ni DRM ; le message d’erreur le dit | `Arguments` |
| M10 | Unité systemd sans moteur JavaScript | **adapté à rcord** : `NEX_YTDLP_JS=aucun` par défaut sur Raspberry Pi (`MemoryDenyWriteExecute` conservé) ; voir la section « Essais » pour ce que cela change | section 9 |

## 2. Fun, compagnon et aide

| # | Constat de l’audit | Décision | Preuve |
|---|---|---|---|
| F1 | Sondage à choix unique seulement | **fait**, identique à Discord (choix multiple décidé par l’auteur) ; migration v10 | `tests/test_fun.py::test_a_multiple_choice_poll_keeps_every_answer_of_a_member`, `MigrationTen` |
| F2 | Question coupée à 240 caractères, pas de liste des votants | **fait** : question longue dans la description, bouton « Votants » (même après clôture) | `tests/test_fun.py` |
| F3 | Dés : `2d20 kh1` refusé pour une espace | **fait** : espaces tolérées autour de `d`, `k`, `kh`, `kl` ; `NdM+K`, `4d6kh3`, avantage, désavantage et `d%` existaient déjà | `tests/test_companion_parity.py::Dice` |
| F4 | `/fun piece` multi-lancers | déjà livré en J51d-1 (1 à 100 lancers) ; vérifié | `test_coin_counts_up_to_a_hundred` |
| F5 | `/team` n’existait que comme alias de recherche | **fait** : racine `/team` (même commande que `/fun equipes`), option `taille` | `test_teams_from_the_voice_channel_of_the_caller` |
| F6 | `/help` : onze racines rangées dans « Général » faute de catégorie | **fait** pour la racine neuve `/team`, rangée dans « Fun » ; constat en partie périmé : `/perso`, `/afk`, `/stats` et `/recap` avaient déjà leur catégorie ; les outils (`/calc`, `/convert`, `/time`, `/timer`, `/remind`, `/ask`) restent dans « Général », qui est leur place | scénario Chrome (`/help`) |
| F7 | `/afk` : une raison posée en message privé n’était jamais filtrée par AutoMod | **fait** : la raison est repassée au filtre du serveur à l’endroit où elle s’affiche, et remplacée par « raison masquée » si le filtre la refuse | `tests/test_companion_parity.py::test_j51e_a_reason_written_in_dm_is_screened_again_where_it_is_shown` |
| F8 | Commandes personnalisées 26 à 50 ingérables (liste de 25) | **fait** : panneau paginé, les 50 commandes sont atteignables | `test_every_command_up_to_the_limit_is_reachable_from_the_panel` |
| F10 | `/team` : `taille` et `nombre` donnés ensemble, ou une taille qui dépasse le nombre d’équipes permis | **fait** : refus expliqué dans les deux cas | `tests/test_companion_parity.py` |
| F9 | `/remind` sans récurrence, `/recap` en compteurs seuls, `/ask` en un tour, `/convert` sans taux réel | **reportée** : fonctions nouvelles hors du périmètre de ce jalon | |

## 3. Économie et casino

| # | Constat de l’audit | Décision | Preuve |
|---|---|---|---|
| E1 | Blackjack sans « Séparer » | **fait** : une séparation par partie sur deux cartes de même valeur, mise doublée dans la même transaction que le changement d’état, as séparés servis d’une carte, 21 après séparation payé 1 pour 1, double permis après séparation | `tests/test_casino.py` (4 tests de règles, 3 de parcours) |
| E2 | Partie abandonnée | **fait** : les deux mains sont réglées par le balayage | `test_an_abandoned_split_is_settled_on_both_hands` |
| E3 | Mise entière seulement depuis le menu du casino | **fait** : `tout`, `moitié`, `2k`, `1,5k` acceptés comme dans les commandes, bornés par le portefeuille et la mise maximale du serveur | `tests/test_casino.py` (`parse_stake`) |
| E5 | Graphique de la bourse sans axe du temps | **fait** : quatre repères (« il y a 12 h », « maintenant ») | `tests/test_png.py::ChartsAndCaptchas` |
| E6 | Pas de « Rejouer », roulette à un pari, course à parieur unique, partie ouverte sans abandon | **reportée** : confort de jeu hors de la liste du jalon | |
| E4 | `/eco admin` sans ajout ni retrait d’argent | **reportée** : fonction d’administration nouvelle | |

## 4. Communauté

| # | Constat de l’audit | Décision | Preuve |
|---|---|---|---|
| C1 | Message d’anniversaire figé | **fait** : message personnalisable dans `/config voir` > Anniversaires, variables `{user}` et `{age}`, variables inconnues refusées, mentions `@everyone`, `@here`, rôles et autres membres neutralisées, texte passé au filtre AutoMod ; un membre sans année reçoit le message par défaut si le modèle contient `{age}` | `tests/test_birthdays.py::test_a_custom_wish_fills_user_and_age_and_cannot_ping_anyone_else` |

| C2 | Fuseaux : saisie libre sensible à la casse, douze fuseaux figés, repli muet sur UTC sans base | **fait** : `tzdata` est une dépendance, tout nom IANA est accepté quelle que soit sa casse, ses espaces ou ses tirets (`new york`, `america/new_york`, `Tokyo`), `UTC±HH:MM` reste admis ; `/time fuseau` propose les fuseaux au fil de la frappe avec l’heure locale (« Asia/Tokyo · 11:29 ») ; la fenêtre des événements lit la même saisie | `tests/test_companion_parity.py` (`test_j51e_zone_*`), scénario Chrome |
| C3 | Dates en texte fixe (`JJ/MM/AAAA HH:MM (Zone)`) dans les panneaux d’événements et de giveaways | **fait**, identique à Discord : horodatages `<t:…:F>` et `<t:…:R>`, rendus par le client dans le fuseau de chaque lecteur | `tests/test_events.py`, `tests/test_giveaways.py` |
| C4 | Thèmes de serveur : salons d’accueil ouverts à l’écriture | **fait** : `bienvenue`, `règlement` et `annonces` sont créés en lecture seule par des surcharges de salon (écriture refusée à `@everyone`, accordée au rôle d’équipe du thème et à Nex) ; l’aperçu les marque d’un cadenas ; si une surcharge échoue, le rapport le dit salon par salon ; le rôle créé ne reçoit aucune permission de serveur | `tests/test_server_tools.py` |
| C5 | Salons de statistiques sans « En ligne » | **fait**, adapté à rcord : agrégat `GET /guilds/{id}/counts` (`member_count`, `online_count`) ouvert à tout membre, robot compris ; les personnes invisibles n’y figurent pas et aucune identité n’est donnée | `e2e_j51e::guild_counts_give_members_and_visible_presences_to_members_only`, `tests/test_server_tools.py` |
| C6 | `/info serveur` et `/info membre` sans bannière | **fait** : la bannière est l’image de l’embed, `/info serveur` affiche « En ligne » | scénario Chrome (`/info serveur`) |
| C7 | `{game}` des vocaux temporaires vaut toujours « Discussion » | **fait**, adapté à rcord : nouvelle route `GET /guilds/{id}/members/{user_id}/activities`, qui rend l’activité d’un membre telle que la voit un autre membre du serveur (seulement s’il la partage sur les serveurs, jamais s’il est invisible). Parmi les robots, seul le bot officiel la lit (403 pour un robot tiers) ; `PRESENCE_UPDATE` reste refusé à tous les robots. Nex ne la lit qu’à la création ou au renommage d’un salon dont le modèle contient `{game}`, et seulement s’il est le bot officiel ; le formulaire du modèle dit ce que `{game}` devient, ou qu’il reste « Discussion » pour un Nex non officiel. Le réglage « Partager l’activité sur les serveurs » du client le dit aussi | `e2e_j51e::the_official_bot_reads_only_the_activity_a_member_shares_with_servers`, `tests/test_tempvoice.py`, `tests/test_live_official.py` (en direct) |
| C8 | Giveaways (menu « Reroll », liste des participants, MP aux gagnants), événements (modification), suggestions (fenêtre de saisie, retrait par l’auteur), vocaux temporaires (réclamer, expulser), tickets (`add`, `remove`, `close`, pièces jointes dans le transcript) | **reportée** : fonctions nouvelles, hors de la liste du jalon ; seules les dates (C3) ont été reprises | |

## 4 bis. Modération, AutoMod et accueil

| # | Constat de l’audit | Décision | Preuve |
|---|---|---|---|
| S1 | `/mod warn` ne prévenait pas le membre ; le MP d’un `timeout` partait avant l’appel et mentait en cas de refus | **fait**, identique aux robots de modération de Discord : MP à l’avertissement, MP du `timeout` seulement après la sanction | `tests/test_moderation.py` |
| S2 | `softban` : un débannissement raté laissait le membre banni sans cas | **fait** : un cas « ban » est enregistré et l’erreur dit que le membre reste banni | `test_a_softban_whose_unban_fails_is_recorded_as_the_ban_it_left` |
| S3 | `/mod clear` : une seule page de 100, aucun filtre, épinglés supprimés | **fait** : jusqu’à 500 messages sur 2 000 lus, filtres `type` (robots, humains, liens, fichiers) et `contient`, messages épinglés toujours gardés, rapport qui dit ce qui a été gardé ou ce qui manque | `tests/test_moderation.py::ClearSweeps` |
| S4 | AutoMod : la fenêtre d’une liste coupait à 4 000 caractères puis remplaçait la liste, d’où une perte de données | **fait** : au-delà de 4 000 caractères la fenêtre passe en « ajouter » et « retirer », la liste en place n’est jamais tronquée | `tests/test_automod.py::Preview` |
| S5 | Cartes d’accueil : une ligne coupée à 120 caractères | **fait** : 240 caractères sur plusieurs lignes, voir section 5 | `tests/test_png.py::Cards` |
| S6 | Journaux étendus (messages supprimés ou modifiés, arrivées, départs, rôles, vocal), anti-raid avec boutons, panneaux de rôles avec emoji et description, captcha « nouvelle image », `lock` et `slowmode` avec durée | **reportée** : fonctions nouvelles de taille L, hors de la liste du jalon | |

## 5. Visuels (cartes et graphiques)

| # | Constat de l’audit | Décision | Preuve |
|---|---|---|---|
| V1 | Moteur d’images maison : police bitmap 5×7, tout caractère non latin rendu par un carré, titre coupé vers 21 caractères, deux lignes au plus | **fait** : Pillow est une dépendance obligatoire ; dessin suréchantillonné deux fois puis réduit, vraie police (DejaVu Sans, embarquée avec sa licence dans `nex_rcord/assets/fonts/`), chaîne de repli vers les polices du système pour le CJK, l’arabe, l’hébreu et les emojis, texte ajusté à la largeur puis coupé par une ellipse, retour à la ligne | `tests/test_png.py` (17 tests, joués en CI avec Pillow) |
| V2 | Sans police de repli, un caractère inconnu | **adapté à rcord** : il devient un cadre, la ligne n’est jamais cassée ; sur un Pi, `fonts-noto-cjk` et `fonts-noto-color-emoji` complètent la couverture (README) | `test_without_system_fonts_an_unknown_glyph_becomes_a_box_instead_of_breaking_the_line` |
| V3 | Second moteur « pur Python » et variable `NEX_PNG_BACKEND` | **fait** : retirés, il n’y a plus qu’un moteur | `tests/test_png.py::Encoding` |
| V4 | Carte de rang envoyée par Nex mais invisible dans le client tant que le salon n’était pas rechargé | **fait**, défaut trouvé par le scénario Chrome : `MESSAGE_UPDATE` porte maintenant `attachments` quand l’édition change les fichiers du message ; le client, `rcord-client-core` et la documentation du protocole suivent | `e2e_j50_bot_api_v3::bots_send_files_with_alt_text_and_embeds_under_the_upload_rules`, scénario Chrome (« la carte PNG de Nex s’affiche en direct ») |
| V5 | Classements en embeds de texte, fond de carte stocké en 450×140 | **reportée** : hors de la liste du jalon | |

Mesure sur le poste de développement : carte de rang, carte d’accueil, graphique et captcha rendus en 56 à 76 ms chacun.

## 6. Rendu dans le client rcord

| # | Constat | Décision | Preuve |
|---|---|---|---|
| U1 | Listes des `Select` décalées de leur déclencheur (écarts de 39 et 131 px en ouverture vers le haut, largeur 350 à 378 px pour un déclencheur de 220 px) | **fait**, identique à Discord : liste portée sur `document.body`, placée par `getBoundingClientRect()`, même largeur que le déclencheur bornée à la fenêtre, ouverture vers le bas ou le haut ancrée par le bord réel, suivie au défilement et au redimensionnement, fermée si le déclencheur sort de son cadre | `apps/desktop/ui/tests/j51e.test.ts`, scénario Chrome |
| U2 | Clic extérieur, Échap et piège de focus ignoraient les listes portées hors de leur conteneur | **fait** : `holds()` remonte du portail vers son propriétaire | scénario Chrome (modale) |
| U3 | Trois champs `inline` tronqués | **fait**, identique à Discord : grille de trois colonnes qui se replie selon la largeur, texte jamais coupé | scénario Chrome (1440 px et 390 px) |
| U4 | Sur un téléphone, l’invite du champ de saisie passait sur deux lignes et sortait de son cadre | **fait** : une seule ligne, coupée au bord du cadre, sans points de suspension visibles | scénario Chrome (390 px) |
| U5 | Fichiers ajoutés par l’édition d’un message invisibles sans rechargement | **fait**, voir V4 | scénario Chrome |

## 7. SDK et voix

| # | Constat | Décision | Preuve |
|---|---|---|---|
| K1 | R5 de `j50b.live.test.ts` (radio sur deux serveurs à la fois) échouait une fois sur deux sous Windows | **fait** : cinq passages verts de suite | essais en direct du SDK TypeScript |
| K2 | Parité des codes d’erreur vérifiée dans un seul sens | **fait** : les deux SDK portent exactement les codes du serveur, et le test échoue dans les deux sens | `sdk/python/tests/test_j50b.py`, `sdk/ts/tests/j50b.test.ts` |
| K3 | Pas d’accès aux compteurs d’un serveur | **fait** : `guild_counts` (Python) et `guildCounts` (TypeScript) | essais en direct des deux SDK (`sdk/python/tests/test_live.py`, `sdk/ts/tests/live.test.ts`), `e2e_j51e::guild_counts_give_members_and_visible_presences_to_members_only` |
| K4 | Menu « mentionnable » limité aux membres | **fait**, identique à Discord : membres et rôles du serveur | `e2e_j51e::a_mentionable_menu_takes_members_and_roles_of_the_server_only` |
| K5 | Sous Python 3.11 (celui du Raspberry Pi), `asyncio.wait_for` avale une annulation qui arrive en même temps que le résultat : un `/music stop` tombant à la fin d’une extraction laissait le lecteur bloqué pour toujours | **fait**, défaut trouvé par la passe 3.11 : attentes du chemin audio passées à `asyncio.timeout` (`core/waiting.py::within`), fermeture du flux et du lecteur par `settle`, qui annule la tâche, lui laisse 8 s pour finir son nettoyage, et ne l’annule à nouveau qu’en dernier recours | `tests/test_waiting.py` (5 tests), passe 3.11 de toute la suite |
| K6 | Trois `reportDeprecated` de Pyright 1.1.414 (`core/bank.py`, `core/db.py`, `core/host.py`) | **fait** en J51e-2 : `Generator` à la place d’`Iterator`, 0 erreur sous 1.1.408 et 1.1.414, tous deux dans la CI | |
| K7 | Aucun moyen, pour le bot officiel, de lire le jeu qu’un membre partage | **fait** : `member_activities` dans le SDK Python ; le SDK TypeScript ne l’expose pas, comme `official_ai`, la route étant réservée au bot officiel | essai en direct du SDK Python (403 pour un robot tiers), `e2e_j51e` |

## 8. Sécurité (contrôles conservés ou ajoutés)

- Processus externes : aucun `shell=True`, arguments en liste, `--` devant toute entrée, entrée commençant par `-` refusée, `--ignore-config`, environnement filtré, délais sur l’extraction et la lecture, sémaphore de deux extractions, plafonds de durée et de taille de playlist.
- Réseau : seules les URL `https` sont admises ; IP privées, de bouclage, lien-local et de métadonnées refusées avant connexion et après chaque redirection ; `ffmpeg` ne reçoit qu’un tube (`-protocol_whitelist pipe`) ; `file://` et tout chemin disque refusés.
- Mentions : tout texte personnalisé passe par `Outbox.clean` ; le message d’anniversaire est rempli par expression régulière et jamais par `str.format` (`{user.__class__}`, `{0}` et `{age:>9}` restent du texte).
- SQL paramétré ; migration v10 précédée de la sauvegarde habituelle.
- Délégation de rôles : le rôle créé par un thème n’a aucune permission de serveur ; la lecture seule passe par des surcharges de salon, posées après vérification de « Gérer les rôles ».
- Vie privée : `GET /guilds/{id}/counts` ne donne que deux nombres, refuse les non-membres par un 404 et ne compte pas les personnes invisibles ; l’activité d’un membre n’est lue, parmi les robots, que par le bot officiel (`GET /guilds/{id}/members/{user_id}/activities`), dans la limite de ce que ce membre partage sur les serveurs ; aucun robot ne reçoit `PRESENCE_UPDATE` (C7).
- Raison d’absence filtrée à l’affichage ; liste AutoMod jamais tronquée.

## 9. Essais

Rien n’a été essayé par un humain. Ce qui a tourné pour de vrai, sur le poste de développement (Windows) :

- Musique sans moteur JavaScript (`NEX_YTDLP_JS=aucun`, le réglage du Raspberry Pi) contre le vrai YouTube : recherche en 1,2 s, premier paquet Opus en 1,5 à 1,8 s, 500 paquets valides sur 500 depuis le début, 250 sur 250 depuis 1 min, 250 sur 250 depuis 30 s à 150 % avec le filtre « bassboost ». Non mesuré sur un Pi.
- Suite de Nex, tests en direct compris (vrai `rcord-server`, vrai `rcord-voice`, `ffmpeg`) : 725 tests, 1 sauté (signal sous Windows) ; passe Python 3.11 de tous les tests hors direct : 714, 1 sauté. Les onze essais en direct couvrent, entre autres, la radio avec et sans `ffmpeg`, les cartes PNG, « Séparer » (sabot imposé : une paire de 8, deux mains gagnantes, gain vérifié), le sondage à choix multiple (deux réponses d’un même votant, compteurs mis à jour), les surcharges d’un thème (refus à `@everyone`, accord au rôle d’équipe et à Nex, rôle créé sans permission) et `{game}` (bot officiel, activité partagée sur les serveurs, salon nommé « Hades · … »).
- SDK : Python 45 tests, essai en direct compris ; TypeScript 31 tests et 11 essais en direct (`tests/live.test.ts`), balayage des routes compris.
- Scénario Chrome sans tête, vraie pile (serveur, Nex officiel, robot « Panneaux ») : 308 contrôles, 0 échec. Écart liste-déclencheur de 4 px pour les cinq types de `Select`, en bas et au milieu du salon, vers le haut et vers le bas, après défilement et redimensionnement ; trois `Select` empilés dans une réponse éphémère ; `Select` dans une fenêtre modale ; trois champs en ligne sans troncature en 1440×900 et 390×844 ; six thèmes ; carte de rang affichée en direct ; zéro erreur dans la console, au bureau et au téléphone.

## 10. Bilan des marques

- **Identique à Discord** : sondage à choix multiple (F1), horodatages (C3), `Select` (U1), champs en ligne (U3), menu mentionnable (K4).
- **Adapté à rcord** : musique par `yt-dlp` restreint (M1), services à DRM refusés (M9), moteur JavaScript coupé sur le Pi (M10), agrégat « en ligne » sans identité (C5), activité d’un membre lue par le seul bot officiel (C7), cadre à la place d’un caractère sans police (V2).
- **Reportée**, reprise en section 11 d’`ETAT_PROJET.md` : F9, E4, E6, C8, S6, V5, et les lignes laissées par J51d-2 (`/recap non-lus` et les commandes de Nex dans un MP ou un groupe entre personnes). J51e-2 a fait depuis K6 et la réponse éphémère gardée après un changement de salon (`docs/parite/j51e-2-ephemeres-diagnostics-ia.md`).
