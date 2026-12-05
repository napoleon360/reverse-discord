# Echo vers Nex : audit, répartition et fiche de parité (J51d-1)

Fiche du jalon J51d-1 (5 décembre 2026), écrite et vérifiée par exécution **avant tout code**, puis marquée à la fin du jalon. Nex (`bots/nex-rcord/`) devient le robot officiel de l’instance, provisionné et lancé avec `rcord-server`. Echo reste en place jusqu’à J51d-2 : cette passe ne retire aucun code d’Echo, elle prouve que Nex fait mieux et prépare `migrate-echo`. Echo est retiré en J51d-2 : voir la section 8.

Chaque élément d’Echo est rangé dans une catégorie :

- **S — reste dans le serveur** : fonction propre à l’instance, qu’un robot ne voit pas et ne doit pas voir ;
- **N — déjà couvert par Nex** : la commande Nex existante est gardée, l’écart éventuel comblé, l’ancien nom d’Echo ajouté aux alias de `/help` ;
- **A — absent de Nex, ajouté dans Nex** : fonction compagnon ajoutée en plus des commandes de J51a à J51c ;
- **C — reste dans le client** : fonction de l’interface qu’un robot ne peut pas rendre (texte tapé par la personne, présence, Messages enregistrés, état de l’appareil). Elle n’est pas portée ; son sort (garder dans l’interface comme commande intégrée façon Discord, ou retirer) se décide en J51d-2 et figure en section 11 d’`ETAT_PROJET.md`.

La quatrième catégorie a été ajoutée par l’audit : sans elle, `/shrug`, `/status` ou la visite guidée auraient été rangés de force dans une catégorie fausse.

## Sources consultées (5 décembre 2026)

- Discord, développeurs, « Application Commands » : contextes d’interaction `GUILD` (0), `BOT_DM` (1, MP avec le robot de l’application) et `PRIVATE_CHANNEL` (2, groupes et MP entre personnes, réservé aux commandes installées par l’utilisateur) ; `contexts` remplace `dm_permission`, déprécié ; une commande de serveur ne peut pas porter `BOT_DM` ; par défaut, toutes les commandes globales acceptent tous les contextes. https://docs.discord.com/developers/interactions/application-commands
- Discord, développeurs, « Receiving and Responding to Interactions » : mêmes réponses dans un MP que dans un salon (message, report, message éphémère, mise à jour du message cliqué, fenêtre) ; `guild_id` absent dans un MP. https://docs.discord.com/developers/interactions/receiving-and-responding
- Discord, développeurs, « Developing a User-Installable App » et « Application Resource » : `integration_types` et `contexts` par commande. https://docs.discord.com/developers/tutorials/developing-a-user-installable-app · https://docs.discord.com/developers/resources/application
- Discord, support, « Using Apps on Discord » : une application s’utilise dans un serveur, dans son MP et, si installée par l’utilisateur, partout. https://support.discord.com/hc/en-us/articles/21334461140375-Using-Apps-on-Discord
- Discord, support des applications, « Slash Commands FAQ » : la permission « Utiliser les commandes de l’application » ne touche pas les commandes intégrées (`/giphy`, `/nick`, `/me`). https://support-apps.discord.com/hc/en-us/articles/26501837786775-Slash-Commands-FAQ
- Discord, support, « Server Nicknames » (`/nick` intégré) et « Markdown Text 101 » (`||spoiler||`). https://support.discord.com/hc/en-us/articles/219070107-Server-Nicknames · https://support.discord.com/hc/en-us/articles/210298617-Markdown-Text-101-Chat-Formatting-Bold-Italic-Underline
- Discord n’a ni absence, ni minuteur, ni rappel, ni récapitulatif, ni statistiques intégrés : la référence de ces fonctions est Echo lui-même (J33, J34 Echo v2, J44) et les robots courants qui les proposent, comme pour les fiches de J51a à J51c.
- Code rcord lu : `crates/rcord-server/src/echo.rs`, `api/echo.rs`, `api/companion.rs`, `system.rs`, `api/dms.rs`, `api/friends.rs`, `api/guilds.rs`, `api/interactions.rs`, `app.rs` ; `crates/rcord-proto/src/echo.rs`, `companion.rs`, `system.rs`, `social.rs`, `interaction.rs` ; `crates/rcord-db/src/repos/echo.rs`, `repos/instance.rs`, migrations `0034` et `0042` ; `apps/desktop/ui/src/lib/companion.ts`, `echoRun.ts`, `echoMath.ts`, `echoFeed.ts`, `components/DmConversation.svelte` ; `tools/scripts/run-local.ps1` ; `deploy/systemd/rcord-server.service` ; `bots/nex-rcord/` ; `sdk/python/rcord_bot/`.

## Vérification par exécution

Avant toute modification, sur `3803b3e` :

| Exécution | Résultat |
| --- | --- |
| `cargo test -p rcord-server --test e2e_j44_echo_v3 --test e2e_j34_echo_and_system_v2 --test e2e_system_account_and_companion` | 8, 6 et 5 tests, tous verts (absence, statistiques, `/recap`, alertes, rapport de santé, notes de version, compte officiel, annonces, `/ask`). |
| `node --test tests/j33.test.ts tests/j34_echo.test.ts tests/j44_echo.test.ts` (interface) | 44 tests, tous verts. |
| Sonde de 230 appels sur les analyseurs d’Echo (`companion.ts`, `echoMath.ts`) : calculatrice, conversions, fuseaux, minuteurs, absence, rappels, dés, tirages, sondages, équipes, Pomodoro, statut, taux | Défauts listés ci-dessous (colonne « Défauts »), chacun relu dans `echoRun.ts` pour écarter ce que le gestionnaire de la commande rattrape (bornes de `/coin`, `/pick`, `/team`). |

Les défauts de la sonde sont reproduits par des tests de caractérisation qui affirment le comportement actuel d’Echo (`apps/desktop/ui/tests/j51d_echo_defects.test.ts` et un test unitaire de `crates/rcord-server/src/echo.rs`) : ils passent tant qu’Echo existe et seront retirés avec lui en J51d-2. Le test Nex correspondant affirme le comportement corrigé (`bots/nex-rcord/tests/test_companion_parity.py`).

## 1. Données d’Echo

| Donnée | Lieu | Après J51d-2 | `migrate-echo` |
| --- | --- | --- | --- |
| Absence en cours : raison, début, retour estimé, numéro d’absence, compteur de mentions manquées, présence d’avant | `rcord.db`, table `user_afk` (et le registre `AfkBook` en mémoire, rechargé au démarrage) | supprimée | copiée : raison, début, retour estimé |
| Mentions reçues pendant une absence (identifiants seulement, jamais le texte) | `rcord.db`, table `user_afk_mentions` | supprimée | copiées pour les mentions de salon de l’absence en cours ; les mentions de MP ne le sont pas (Nex ne voit pas les MP entre personnes) |
| Temps vocal par jour UTC | `rcord.db`, table `user_voice_stats` | supprimée | copié en total par jour et par personne, sans serveur (Echo ne le rangeait pas par serveur) |
| Nombre de messages par personne, salon et jour | aucun : Echo les comptait à la demande dans `messages` et `dm_messages` | — | non copié : Nex compte à partir de son arrivée ; les messages anciens restent dans `rcord.db` |
| Réglages de l’IA locale (activée, adresse, modèle) | `rcord.db`, table `instance_settings` (clés renommées `instance_ai_*` par la migration `0050`, valeurs gardées) | **restent** (réglage de l’instance, catégorie S) | non copiés : Nex les lit par `GET /official-bot/ai` |
| Visite guidée terminée, dernière version vue | `rcord.db`, `user_ui_preferences` | restent (interface et notes de version) | — |
| Minuteurs et Pomodoro en cours | navigateur, `localStorage` `rcord.echo.timers:<compte>` | — | **invisibles** pour l’outil (sur l’appareil) ; signalé dans le guide de mise à jour |
| Taux de change saisis par `/rate` | navigateur, `localStorage` `rcord.echo.rates` | — | **invisibles** (sur l’appareil) ; à ressaisir par `/rate definir` |
| Rappels créés par `/remind` | `rcord.db`, `message_reminders` (fonction de J23, « Me le rappeler ») | restent : ce sont les rappels de la plateforme | non copiés : ils continuent d’arriver par la boîte de réception |
| Messages d’Echo | mémoire de l’onglet (20 par conversation) | — | rien à copier |
| Cartes du fil officiel (alertes, santé, notes de version) | `rcord.db`, `system_notice_cards` | restent (catégorie S) | — |

`migrate-echo` ouvre `rcord.db` en lecture seule (`mode=ro`), accepte aussi une sauvegarde d’avant J51d-2, et note chaque ligne importée dans un registre (`echo_imports`) : une seconde exécution n’importe rien, même si Nex a écrit entre-temps.

## 2. Inventaire et répartition

### Commandes d’Echo

| Echo | Ce qu’il fait | Cat. | Dans Nex | Défauts constatés (vérifiés) | Test |
| --- | --- | --- | --- | --- | --- |
| `/help`, `/aide` | aide par catégorie, détail d’une commande | N | `/help` ; les 31 noms d’Echo deviennent des alias de recherche | aucun | `test_help_finds_every_echo_name` |
| `/echo <commande>` | force Echo devant un robot homonyme | C | — (chaque commande de Nex a son nom propre) | aucun | — |
| `/ping` | latence de l’API, du gateway et de la voix (RTT WebRTC) | N et C | `/ping` (latence du robot) ; la latence de l’onglet et de la voix reste au client | aucun | — |
| `/serverinfo` | fiche du serveur, « niveau de sécurité » heuristique | N | `/info serveur` | E-01 : niveau de sécurité tiré des seuls droits de `@everyone` (section 9) ; Nex ne l’affiche pas | — |
| `/userinfo` | fiche d’un membre et date d’arrivée | N | `/info membre` | aucun | — |
| `/diagnostics` | fiche technique de l’onglet, rapport anonymisé | C | — | aucun | — |
| `/clear` | efface les messages d’Echo du salon | C | — (les réponses de Nex sont de vrais messages ou des éphémères) | aucun | — |
| `/shrug`, `/tableflip`, `/unflip`, `/me`, `/spoiler` | transforment le message de la personne | C | — (commandes intégrées de Discord, qu’un robot ne peut pas imiter : il n’écrit pas au nom de la personne) | aucun | — |
| `/roll`, `/dice`, `/des` | dés `NdM±K`, `kh`/`kl`, avantage, `d%`, 8 termes | N | `/fun de` ; écart comblé : option `formule` (même grammaire) | aucun dans l’analyseur ; Nex n’avait que faces et nombre | `test_dice_formula_matches_echo_grammar` |
| `/coinflip`, `/coin`, `/pile` | jusqu’à 100 lancers | N | `/fun piece` ; écart comblé : option `nombre` (1 à 100) | aucun | `test_coin_counts_up_to_a_hundred` |
| `/pick`, `/choose`, `/choix` | tirage parmi 2 à 25 choix | N | `/fun choix` | aucun | — |
| `/team`, `/teams`, `/equipes` | équipes au hasard (salon vocal ou liste) | A | `/fun equipes` | aucun dans l’analyseur ; limité au vocal de l’appelant | `test_teams_from_the_voice_channel_of_the_caller` |
| `/oracle`, `/boule` | boule magique | N | `/fun 8ball` | aucun | — |
| `/poll`, `/sondage` | sondage en une ligne | N | `/fun sondage` (boutons persistants, échéance) | aucun | — |
| `/remind`, `/rappel` | rappel accroché au dernier message (J23) | A | `/remind creer`, `liste`, `supprimer` : rappels propres à Nex, persistants, en MP riche ou dans le salon | E-02 : `/remind 1h30 x` sonne à 01:30 la nuit alors que `/timer 1h30` dure 90 min ; E-03 : `/remind 23h x` vaut « dans 23 heures », `18h30` vaut 18 h 30 ; E-04 : `25h` accepté comme durée sans borne lisible ; E-05 : formes anglaises refusées (`in 2h`, `tomorrow 9am`) alors que l’interface parle aussi anglais ; E-06 : fuseau du système de l’appareil, aucun fuseau propre au compte (section 9) ; E-07 : sans message à quoi l’accrocher, le rappel part dans Messages enregistrés | `test_e02_remind_clock_and_duration_tokens`, `test_e03_bare_hour_is_a_clock_time`, `test_e04_out_of_range_hour_is_refused`, `test_e05_english_moments`, `test_e06_reminders_follow_the_personal_zone`, `test_e07_reminder_needs_no_anchor` |
| `/recap`, `/resume` | résumé local (participants, liens, questions, épinglés, réactions) ; `ia` | A | `/recap [nombre] [ia]` | E-08 : salon principal seulement, aucune pièce jointe ni intégration (section 9) ; E-09 : le résumé IA est borné à 50 messages et refuse `ia 100` alors que `/recap 100` passe | `test_e08_recap_counts_attachments_and_embeds`, `test_e09_ai_recap_accepts_every_local_count` |
| `/status`, `/statut` | statut personnalisé ou présence | C | — (un robot ne change pas la présence d’une personne) | aucun | — |
| `/afk`, `/absent` | absence jusqu’au prochain message, avis aux mentionneurs, récapitulatif au retour | A | `/afk activer`, `fin`, `mentions` | E-10 : `/afk 0m` enregistre « 0m » comme raison au lieu de refuser ; E-11 : seule une mention directe ou une réponse prévient, jamais une mention de rôle (section 9) ; E-12 : l’absence passe la présence en Absent (un robot ne peut pas : adapté) | `test_e10_zero_duration_is_refused`, `test_e11_role_mentions_reach_absent_members`, `test_afk_notice_and_return_in_a_channel` |
| `/stats` | semaine personnelle ; salon et serveur sur 30 jours | A | `/stats moi`, `salon`, `serveur` | E-13 : le temps vocal est échantillonné à la minute, jusqu’à 59 s perdues à chaque départ (section 9) ; E-14 : un jour statistique est le jour UTC ; E-15 : l’heure la plus active d’un fuseau à demi-heure est arrondie à l’heure inférieure | `test_e13_voice_time_is_counted_to_the_second`, `test_e14_days_follow_the_server_zone`, `test_e15_half_hour_zones_keep_their_minutes` ; caractérisation Rust `a_stay_under_a_minute_is_not_sampled` |
| `/note`, `/memo` | range une note dans Messages enregistrés | C | — (écrire dans les notes d’une personne demande son jeton) | aucun | — |
| `/timer`, `/minuteur` | minuteurs nommés, pause, reprise, +5 min | A | `/timer lancer`, `liste`, `pause`, `reprendre`, `prolonger`, `arreter` | E-16 : un minuteur ne sonne que si un onglet est ouvert, perdu à la fermeture, propre à chaque appareil (section 9) ; E-17 : `0:61`, `1:61:00` et `99:00` acceptés (secondes ou minutes à 60 et plus) ; E-18 : `1h90` accepté (90 minutes après une heure) | `test_e16_timers_survive_a_restart_and_ring_by_message`, `test_e17_clock_fields_are_bounded`, `test_e18_minutes_after_hours_are_bounded` |
| `/pomodoro`, `/pomo` | cycles 25/5 avec statut « Concentration » | A | `/timer pomodoro`, `/timer arreter` | E-12 bis : le statut personnalisé n’est pas à la portée d’un robot (adapté : chaque phase est annoncée par message) | `test_pomodoro_phases_are_announced` |
| `/time`, `/heure` | horloge mondiale et horodatages | A | `/time horloge`, `/time fuseau` | E-19 : `Kolkata` inconnu alors qu’`Asia/Kolkata` passe ; E-20 : décalages `UTC+2` refusés | `test_e19_city_names_resolve_from_the_zone_database`, `test_e20_fixed_offsets_are_accepted` |
| `/calc`, `/math` | calculatrice sans `eval` | A | `/calc` | E-21 : `sin(pi)` affiche `1.224647e-16` ; E-22 : `tan(pi/2)` affiche `1.633124e+16` ; E-23 : `max(3,7)` vaut 3,7 sans avertissement ; E-24 : une erreur sur `×2` cite « * » au lieu de « × » ; E-25 : `1 000 + 1` (séparateur de milliers français) refusé | `test_e21_float_noise_is_rounded_away`, `test_e22_undefined_tangent_is_refused`, `test_e23_function_arguments_split_on_commas`, `test_e24_errors_quote_what_was_typed`, `test_e25_thousands_separators` |
| `/convert`, `/conv` | unités, devises, fuseaux | A | `/convert valeur de vers` | E-19 et E-20 (fuseaux) | mêmes tests |
| `/rate`, `/taux` | taux de change saisi, par appareil | A | `/rate definir`, `liste`, `effacer` | E-26 : taux propres à l’appareil, jamais synchronisés (section 9) | `test_e26_rates_follow_the_account` |
| `/password`, `/mdp` | mot de passe généré dans l’onglet | C | — : un mot de passe ne doit transiter ni par le serveur ni par un robot | aucun | — |
| `/ask` | question à l’IA locale de l’instance | A | `/ask` (salon et MP) | E-27 : jamais essayé avec un vrai moteur, réponse sans flux (section 9) ; repli propre si aucune IA | `test_ask_without_engine_explains`, `test_ask_pins_the_configured_host` |

### Fonctions sans commande

| Echo | Ce qu’il fait | Cat. | Dans Nex | Défauts | Test |
| --- | --- | --- | --- | --- | --- |
| Avis d’absence (`AFK_NOTICE`) | carte privée à l’auteur d’une mention, une fois par minute et par paire | A | réponse dans le salon, sans mention, supprimée après 30 s (réglable), une fois par 5 min et par paire | E-28 : l’avis n’existe que dans l’interface rcord (un client SDK ne le voit pas) | `test_afk_notice_and_return_in_a_channel` |
| Retour d’absence (`AFK_RETURN`, `GET /users/@me/afk/mentions`) | carte de retour et liste des mentions | A | message de retour avec bouton « Voir mes mentions » (liste éphémère, liens vers les messages) ; liste aussi par `/afk mentions`, en salon et en MP | aucun | même test |
| Échantillonnage vocal (boucle de maintenance) | temps vocal par jour | A | arrivées et départs suivis par `VOICE_STATE_UPDATE`, à la seconde ; chaque minute, les sessions sont réconciliées avec les états vocaux connus (membres déjà en vocal au démarrage de Nex, départ manqué pendant une coupure) | E-13 | `test_e13_voice_time_is_counted_to_the_second`, `test_voice_time_of_members_already_in_voice_at_startup_is_counted` |
| Pastilles des minuteurs, son, notification | dans l’onglet | A | MP riche (ou salon) avec boutons Pause, +5 min, Arrêter | E-16 | `test_e16_timers_survive_a_restart_and_ring_by_message` |
| Bouton « Envoyer dans la conversation » | rend public un tirage privé | N | les commandes amusantes de Nex répondent déjà en public | aucun | — |
| Fil d’Echo (20 messages, vidé au rechargement) | messages locaux | C | — | aucun | — |
| Visite guidée d’un compte neuf | trois cartes au-dessus du compositeur | C | — | E-29 : couvre le bas de l’écran sur téléphone (section 9, J51a-ui) | — |
| Explications d’erreurs (envoi refusé, fichier trop lourd, refus de MP, mode lent) | cartes d’Echo à la place de la bannière | C | — | aucun | — |
| Priorité dans le menu `/` (robot homonyme d’abord, refus sans liste) | interface | C | — | aucun | — |
| Refus dans une conversation secrète | interface | C | — (Nex n’entre jamais dans une conversation chiffrée) | aucun | — |
| Badge COMPAGNON et avatar d’Echo | interface | C | Nex porte le badge **OFFICIEL** (nouveau) | aucun | e2e `the_official_bot_is_badged_in_users_and_members` |
| Horodatages `<t:…>` | Markdown de la plateforme | C | — (Nex les emploie dans ses réponses) | aucun | — |
| Réglages de l’IA (`/admin/instance-ai`, `rcord-cli admin instance-ai` depuis J51d-2) | réglage de l’instance | S | lus par Nex (`GET /official-bot/ai`) | aucun | e2e `only_the_official_bot_reads_the_instance_ai` |
| `GET /instance/status` (ancien chemin d’Echo renommé en J51d-2) | version, IA disponible | S | — | aucun | — |
| `GET /guilds/{id}/members/{id}/joined` | date d’arrivée | S | — | aucun | — |

### Fonctions système (restent dans le serveur)

| Fonction | Cat. | Défauts constatés | Correction dans J51d-1 |
| --- | --- | --- | --- |
| Compte officiel `rcord`, fil officiel en lecture seule | S | aucun (e2e verts) | — |
| Alertes de connexion et de sécurité, cartes « C’était moi » et « Révoquer » | S | E-30 : un client sans jeton d’appareil (CLI) déclenche une alerte à chaque connexion, plafonnée à 20 par heure (limite connue) | non corrigé : limite gardée, notée en section 9 |
| Annonces de l’administrateur (REST et CLI) | S | E-31 : une annonce du CLI n’arrive qu’au prochain chargement (aucun gateway dans le CLI) | non corrigé : limite gardée |
| Notes de version | S | E-32 : la carte n’arrive qu’à une connexion au gateway | non corrigé : limite gardée |
| Rapport de santé (disque, base, médias, erreurs 500) | S | E-33 : le compteur d’erreurs 500 est perdu si le serveur s’arrête avant le passage de la boucle de maintenance (30 min) | **corrigé** : `rcord-server` gagne un arrêt propre sur `SIGINT`/`SIGTERM` (et Ctrl+C sous Windows), qui verse le compteur en base avant de rendre la main ; test `the_error_counter_is_flushed_on_shutdown` |

## 3. Bot officiel : restrictions `40048` site par site

| Site | Refus d’aujourd’hui | Bot officiel | Bot tiers |
| --- | --- | --- | --- |
| `dms.rs`, `admit_bot_direct` | un robot n’ouvre pas de MP avec un robot | gardé | gardé |
| `dms.rs`, `admit_direct` | une personne n’ouvre pas de MP avec un robot (`40048`) | **levé** : c’est le chemin pour parler à Nex en MP ; le blocage reste respecté | gardé |
| `dms.rs`, `send` (robot) | un robot n’écrit ni dans un groupe, ni dans une conversation chiffrée, ni dans des notes | gardé | gardé |
| `dms.rs`, `send` (robot), contenu | un robot n’envoie que du texte en MP (ni autocollant, ni sondage, ni transfert ; aucun embed, composant ni fichier n’existe dans un MP) | **levé** pour les embeds, composants et pièces jointes ; autocollants, sondages et transferts restent refusés | gardé |
| `dms.rs`, `send` (personne) | une personne ne répond pas dans le MP d’un robot (`40048`) | **levé** : texte libre permis (Nex s’en sert pour terminer une absence) ; le compositeur propose les commandes de Nex | gardé |
| `dms.rs`, refus du serveur commun (`40106`) | un robot n’écrit qu’à une personne avec qui il partage un serveur | **levé** dans un MP qui existe déjà (ouvert par la personne ou par Nex) ; ouvrir un nouveau MP demande toujours un serveur commun | gardé |
| `friends.rs` | pas d’ami robot | gardé | gardé |
| `guilds.rs`, transfert de propriété | pas de robot propriétaire | gardé | gardé |
| `POST /interactions` dans un MP (nouveau) | — | permis pour les commandes globales du bot officiel qui déclarent le contexte `bot_dm`, et pour les composants et fenêtres de ses messages de MP | refusé `40048` |

Le blocage (`40107`) et la fermeture des MP aux robots (`40108`) s’appliquent au bot officiel comme à tout robot ; un compte suspendu ou supprimé ne reçoit rien.

## 4. Fiche Discord : interactions dans le MP d’un robot

| Ligne | Référence Discord | rcord (J51d-1) |
| --- | --- | --- |
| Contexte d’une commande | `contexts` : `GUILD`, `BOT_DM`, `PRIVATE_CHANNEL` ; défaut : tous | `contexts` : `guild`, `bot_dm` ; défaut : `guild` seul |
| `BOT_DM` refusé pour une commande de serveur | oui | oui (`400`) |
| Commandes proposées dans le MP du robot | les commandes globales qui portent `BOT_DM` | idem, pour le seul bot officiel |
| `PRIVATE_CHANNEL` (groupes, MP entre personnes) | applications installées par l’utilisateur | non |
| Réponse publique, report, éphémère, mise à jour, suivi, fenêtre, fichiers | tous dans un MP | tous dans le MP du bot officiel |
| Composants sur un message de MP du robot | oui | oui |
| `guild_id` d’une interaction de MP | absent | absent ; `context: "bot_dm"` et `dm_id` |
| Permissions par défaut (`default_member_permissions`) | sans objet dans un MP | ignorées dans un MP |
| Une personne bloque le robot | plus aucun MP | plus aucun MP ni aucune interaction de MP (`40107`) |
| Badge des applications vérifiées | « Vérifiée » | badge **OFFICIEL** sur le compte et dans les membres, réservé au bot désigné de l’instance |

## 5. Bot officiel : provisionnement et cycle de vie

- Désignation : clé `official_bot_application_id` de `instance_settings` ; `rcord-cli admin official-bot set | show | clear | rotate-token`, utilisable serveur arrêté. Quand un Nex fait main existe déjà, `RCORD_OFFICIAL_BOT_PROVISION=0` est posé avant la mise à jour pour ne pas en créer un second, puis `set` et `rotate-token` sont lancés avec le nouveau CLI (l’ancien n’a pas `official-bot`, et `install-pi.sh` redémarre aussitôt `rcord-server`) ; guide d’administration, section 19.
- Provisionnement au démarrage, sauf `RCORD_OFFICIAL_BOT_PROVISION=0` : si aucun bot n’est désigné, `rcord-server` crée l’application « Nex » (propriétaire : le compte système), son compte robot, ses intents, et la désigne. Le jeton n’est jamais stocké en clair en base (haché) ; il est écrit dans `<RCORD_DATA_DIR>/official-bot/token` (droits `0600` sous Unix, dossier `0750`) et n’apparaît dans aucun argument ni aucun journal. Sous systemd, `nex-rcord.service` le reçoit par `LoadCredential=` : systemd le lit et l’expose au seul service, l’utilisateur `nex` n’a aucun droit sur `/var/lib/rcord`.
- Arrivée dans les serveurs : chaque serveur existant et chaque nouveau serveur reçoit Nex, avec le rôle dédié de l’application aux permissions minimales (`VIEW_CHANNEL`, `SEND_MESSAGES`, `ATTACH_FILES`, `ADD_REACTIONS` : voir les salons et leur historique, écrire avec embeds, joindre des fichiers, réagir ; jamais `ADMINISTRATOR`). Un propriétaire peut relever ce rôle ; un redémarrage ne le rabaisse pas. Un échec n’empêche jamais la création du serveur ; le robot ne compte pas dans le plafond de serveurs d’un compte humain.
- Retrait : un propriétaire (ou un administrateur du serveur) qui expulse, bannit ou désinstalle Nex enregistre un refus (`official_bot_optouts`) ; Nex n’est plus jamais réajouté à ce serveur, au démarrage comme ailleurs, jusqu’à ce qu’un administrateur du serveur le réinstalle lui-même (ce qui efface le refus).
- Lancement : `RCORD_OFFICIAL_BOT_AUTOSTART` (actif par défaut ; `0` dans les serveurs de test et dans l’unité systemd) ; Python 3.11+ cherché dans `NEX_PYTHON`, puis `bots/nex-rcord/.venv`, puis `python3`, puis `python` (une valeur explicite l’emporte sur la découverte) ; `RCORD_URL` et `RCORD_BOT_TOKEN` passés par l’environnement ; relance à temporisation exponentielle (1 s à 5 min, remise à zéro après 10 min de bon fonctionnement) ; arrêt propre sur `SIGINT`/`SIGTERM` ; le processus fils meurt avec `rcord-server`, même tué d’office : Nex surveille son entrée standard, que la mort de `rcord-server` ferme sous tous les systèmes (aucun objet de travail Windows n’est nécessaire). Sous systemd, `rcord-server.service` garde `RCORD_OFFICIAL_BOT_AUTOSTART=0` et tire `nex-rcord.service` (`Wants=`), qui le suit (`After=`, `PartOf=`) avec ses propres limites cgroup. Introuvable : avertissement et démarrage normal.

## 6. Écarts adaptés à rcord (décidés, non des oublis)

1. Avis d’absence public (sans mention, supprimé après 30 s) au lieu d’une carte privée : un robot n’a pas de message privé dans un salon hors interaction ; réglable par serveur (`/config voir` › Absences et activité, rubrique renommée en J51d-2).
2. L’absence ne change pas la présence : un robot ne touche pas à la présence d’une personne.
3. Un MP entre personnes ne compte plus comme mention pendant une absence : Nex ne voit pas ces MP.
4. `/stats moi` couvre les serveurs où Nex est présent, depuis son arrivée ; les MP ne sont pas comptés.
5. Pomodoro sans statut personnalisé : chaque phase est annoncée par message.
6. Minuteurs et rappels livrés par MP (ou dans le salon si demandé et permis) : ils sonnent même sans onglet ouvert.
7. `/password` reste dans le client (sécurité) ; `/shrug`, `/me`, `/status`, `/note`, `/clear`, `/diagnostics`, la visite et les explications d’erreurs restent dans le client (J51d-2 décide).
8. Un fil n’accepte pas les commandes de robot (règle de la plateforme) : `/recap` lit un salon, pas un fil.

## 7. Marques de fin de jalon

Remplies ligne par ligne dans le compte rendu `docs/etat/j51d-1-nex-officiel.md` (section « Fiche de parité marquée »).

## 8. Retrait d’Echo (J51d-2)

Jalon J51d-2 (5 décembre 2026). Echo disparaît du serveur, du protocole, de la base, du client, des tests actifs et de la documentation active ; il ne reste que comme trace datée : historique git, `docs/archive/`, comptes rendus et audits des jalons passés (`docs/etat/j*.md`, `docs/audit/`), lignes datées de `docs/etat/03` à `06` et du journal d’`ETAT_PROJET.md`, sections de migration (guide d’administration, API, README de Nex) et cette fiche, qui documente la migration. Les commandes de catégorie C sont tranchées dans `docs/parite/commandes-natives.md`.

| Élément | Sort | Marque |
| --- | --- | --- |
| `/shrug`, `/tableflip`, `/unflip`, `/me`, `/spoiler` | commandes intégrées de rcord, sans nom ni icône d’Echo | identique |
| `/status`, `/note`, `/password` | commandes intégrées de rcord ; `/password` dans une fenêtre locale, `/note` refusé dans une conversation secrète | adapté à rcord (un robot ne touche ni à la présence, ni aux notes, ni à un secret) |
| `/diagnostics` et la partie client de `/ping` (latences de l’API, du gateway et de la voix) | commande intégrée `/diagnostics` ; `/ping` reste à Nex | adapté à rcord |
| `/echo`, `/clear`, fil local d’Echo | retirés, sans objet | adapté à rcord |
| Visite guidée | refaite : rcord, Nex (ou les commandes intégrées sans bot désigné), réglages ; tient dans l’écran d’un téléphone (E-29 corrigé) | adapté à rcord |
| Explications d’erreurs | bulles d’information du client, en français, avec « Ouvrir Confidentialité » ou « Voir les personnes bloquées » | adapté à rcord |
| Priorité du menu `/` | une commande intégrée tapée en entier l’emporte ; un choix dans le menu fait foi | adapté à rcord |
| Badge COMPAGNON, avatar d’Echo | retirés ; **OFFICIEL** pour le compte système et le bot désigné | adapté à rcord |
| Minuteurs et taux restés dans le navigateur (`rcord.echo.*`) | effacés au premier lancement ; à recréer par `/timer` et `/rate definir` | adapté à rcord |
| `/recap non-lus`, résumé local dans un MP ou un groupe entre personnes | — | non fait (Nex ne lit pas ces conversations) ; section 11, J51e |
| Commandes du compagnon dans un MP ou un groupe entre personnes, ou une conversation secrète | — | non fait (Nex n’y est pas) ; section 11, J51e |
| Routes `GET`/`PUT`/`DELETE /users/@me/afk`, `GET`/`DELETE /users/@me/afk/mentions`, `GET /users/@me/stats`, `GET /channels/{id}/echo-stats`, `GET /guilds/{id}/echo-stats`, `POST /companion/ask`, `POST /companion/recap` | retirées : 404 | identique à la cible (fonctions servies par Nex) |
| `GET /companion/status`, `GET`/`PATCH /admin/companion-ai`, `rcord-cli admin companion-ai` | renommés `GET /instance/status`, `GET`/`PATCH /admin/instance-ai`, `rcord-cli admin instance-ai` ; anciens chemins : 404 | adapté à rcord (le réglage appartient à l’instance) |
| Événements `AFK_NOTICE`, `AFK_RETURN`, code `40069` | retirés | identique à la cible |
| Section `echo` de l’export de données | retirée ; l’export garde compte, messages, MP, réglages et fil officiel | identique à la cible |
| Nom réservé `echo` | libéré ; les autres noms réservés restent | adapté à rcord |
| Tables `user_afk`, `user_afk_mentions`, `user_voice_stats` | supprimées par la migration `0050`, après la sauvegarde automatique d’avant migration (`backups/pre-migration-0049-to-0050-….db` à côté de `rcord.db`) ; un compte encore en absence retrouve sa présence d’avant | identique à la cible |
| Fonctions système : compte `rcord`, alertes de connexion et de sécurité, annonces, notes de version, rapport de santé | gardées ; code déplacé dans `repos/notices.rs` et `api/notices.rs` ; tests `e2e_j34_system_v2`, `e2e_system_account`, `j34_system_tests` | identique |
| `python -m nex_rcord migrate-echo` | lit toujours une sauvegarde d’avant J51d-2 (`rcord-cli admin backup` ou sauvegarde automatique d’avant migration) ; sur une base déjà migrée, il signale l’absence des tables sans rien écrire | identique |
