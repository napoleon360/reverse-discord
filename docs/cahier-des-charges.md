# Cahier des charges — rcord

Plateforme de discussion auto-hébergée en Rust (texte, voix, partage d’écran) pour Raspberry Pi 4.

| | |
| --- | --- |
| Version | 2.0 — 11 novembre 2026 |
| Remplace | Version 1.0 du 10 novembre 2026 (PDF à la racine du dépôt, résumé jusqu’ici dans ce fichier) |
| Auteur | Lucas |
| Statut | Référence du projet, validée intégralement par l’auteur le 11 novembre 2026 avec les décisions D1 à D7 (section 8). L’avancement réel se lit dans `ETAT_PROJET.md`. |

La version 1.0 décrivait une application de démonstration : comptes, texte, voix, puis partage d’écran. Une bonne partie est faite, et plusieurs fonctions prévues en V2 ou V3 existent déjà (rôles, permissions par salon, pièces jointes, recherche, réactions, amis, messages privés). La version 2.0 vise une application **complète et exploitable** par un vrai groupe : modération, administration, notifications, sécurité de production, voix et stream par un relais média, déploiement documenté. Elle garde les cibles mesurables, les contraintes du Pi et le cadre légal de la 1.0, et reprend le planning à partir de l’existant.

## Sommaire

1. Contexte et objectifs
2. Périmètre, hypothèses et cadre légal
3. Utilisateurs et rôles
4. Exigences fonctionnelles
5. Exigences non fonctionnelles
6. Architecture et choix techniques
7. Contraintes du Raspberry Pi 4
8. Décisions structurantes
9. Risques
10. Tests et critères d’acceptation
11. Planning par jalons
12. Livrables
13. Hors périmètre
14. Glossaire

## 1. Contexte et objectifs

**Contexte.** Projet d’école. Discord sert de référence fonctionnelle : on comprend et on recrée ses mécanismes (API REST, gateway temps réel, voix et vidéo) avec un serveur léger, sans infrastructure cloud. Discord n’est jamais un serveur cible.

**Objectif général.** Livrer une plateforme qu’un groupe de quelques dizaines de personnes (classe, association, groupe d’amis) peut utiliser au quotidien à la place d’un service hébergé : fiable, sécurisée, administrable, avec une voix et un stream au moins aussi réactifs que Discord dans ce cadre restreint.

Objectifs détaillés :

1. Un serveur Rust qui tient sur un Raspberry Pi 4 de 4 Go et se déploie en moins d’une heure en suivant la documentation.
2. Une messagerie complète : serveurs, salons, rôles, messages riches, fichiers, réactions, recherche, messages privés, notifications.
3. Une voix et un partage d’écran passant par un relais média (SFU) sur le Pi, chiffrés de bout en bout du transport (DTLS-SRTP).
4. Des outils de modération et d’administration suffisants pour ouvrir l’instance à des personnes extérieures au projet.
5. Des mesures publiées : latence vocale, qualité du stream, tenue en charge, comparées à Discord selon un protocole identique.

**Cibles mesurables.** Ce sont des objectifs à valider par mesure, pas des promesses ; le rapport final donne la valeur obtenue pour chacun.

| Indicateur | Cible | Conditions |
| --- | --- | --- |
| Latence vocale bouche-à-oreille, réseau local | ≤ 80 ms | Ethernet, 2 clients, Opus 20 ms |
| Latence vocale via Internet | ≤ 120 ms | RTT client–serveur ≤ 40 ms |
| Livraison d’un message | ≤ 50 ms au 95e centile | Réseau local, 100 clients connectés |
| Connexions gateway simultanées | 200 | CPU du Pi < 50 % |
| Salon vocal | 10 participants par le SFU | CPU du Pi < 40 % |
| Salons vocaux simultanés | 3 salons de 5 participants | CPU du Pi < 50 % |
| Partage d’écran | 720p30 puis 1080p30 à 6 Mbit/s, 5 spectateurs | CPU du Pi < 60 %, aucune perte visible |
| Mémoire du serveur | < 300 Mo pour l’ensemble des deux binaires | Charge des lignes ci-dessus |
| Redémarrage | Service rétabli en < 30 s après une coupure de courant | systemd, SSD USB |
| Reprise après coupure réseau | Aucun message perdu ni dupliqué si la coupure dure < 2 min | Reprise de session du gateway |

## 2. Périmètre, hypothèses et cadre légal

**Périmètre.** Le Raspberry Pi 4 héberge tout : API, gateway, relais média, base de données, fichiers. Les utilisateurs se connectent depuis un navigateur ou depuis l’application de bureau, sous Windows, Linux ou macOS. La plateforme a son propre protocole et n’est pas compatible avec Discord.

**Hypothèses.**

- Une instance correspond à un Pi ; pas de répartition sur plusieurs machines.
- Quelques dizaines d’utilisateurs actifs, 200 connexions au plus.
- Pi relié en Ethernet, exposé par une redirection de port TCP 443 et d’un port UDP pour le média, ou par un tunnel.
- Pas de serveur de courrier : aucune fonction indispensable ne dépend d’un envoi d’e-mail.
- Le client web est le client de référence ; l’application de bureau l’embarque.

**Cadre légal.**

1. Les conditions d’utilisation de Discord interdisent en principe l’ingénierie inverse de ses services et l’usage de clients non officiels. Le projet s’appuie uniquement sur la documentation publique pour développeurs et sur l’observation du produit comme référence fonctionnelle.
2. Le protocole est propre au projet et documenté dans `docs/protocol/`.
3. Aucun client ni serveur du dépôt ne se connecte aux services de Discord.
4. Aucune marque, aucun logo, aucune ressource graphique ni aucun son de Discord n’est repris : l’interface a sa propre identité visuelle.
5. Dès que des personnes extérieures au projet s’inscrivent, le RGPD s’applique et l’administrateur de l’instance est responsable du traitement. La plateforme lui fournit l’export et la suppression des données d’un compte, et des durées de conservation réglables (exigences F-SEC et N-CONF).

## 3. Utilisateurs et rôles

| Rôle | Qui | Ce qu’il fait |
| --- | --- | --- |
| Administrateur d’instance | La personne qui installe le Pi | Installe, met à jour, sauvegarde ; choisit le mode d’inscription ; suspend un compte ; consulte les signalements et les métriques. |
| Propriétaire de serveur | Le créateur d’un serveur | Tous les droits sur son serveur, y compris le supprimer ou le transmettre. |
| Modérateur | Membre doté de rôles de modération | Supprime des messages, expulse, bannit, rend muet, consulte le journal d’audit, dans la limite de sa position dans la hiérarchie des rôles. |
| Membre | Utilisateur inscrit sur un serveur | Lit, écrit, parle, partage son écran selon ses permissions. |
| Utilisateur | Compte de l’instance | Gère son profil, ses amis, ses messages privés, ses sessions et ses notifications. |

Dans l’interface, un « serveur » est un espace communautaire ; dans le code et le protocole, il s’appelle `guild`.

## 4. Exigences fonctionnelles

Chaque exigence a un identifiant stable, une priorité et un état de départ.

- **Priorité.** P1 : indispensable à la version 1.0. P2 : attendue en 1.0, peut glisser en 1.1 si le temps manque. P3 : souhaitable, réalisée seulement si les P1 et P2 sont terminées.
- **État au 11 novembre 2026.** Fait : code présent et exécuté. Écrit : code présent, tests écrits mais pas encore exécutés. Partiel : une partie seulement existe. À faire : rien n’existe. Le détail vit dans `ETAT_PROJET.md` ; cette colonne n’est pas tenue à jour au fil de l’eau.
- **Relevé du 11 novembre 2026.** `cargo test --workspace` a été exécuté par l’auteur sur le commit `d943ef6`, sous Windows : 174 tests passés, 0 échec. Les exigences de la passe « fonctionnalités sociales », notées « Écrit » jusque-là, passent donc à « Fait » ; une parenthèse garde ce qui reste à couvrir.
- **Relevé de fin de jalon J25, 23 novembre 2026.** Hors numérotation : design system propre à rcord (jetons `--rcord-*`, composants `RcordSelect`, `RcordSwitch`, `RcordSlider`, `RcordTooltip`, plus aucune liste déroulante native, sons et icônes harmonisés), paramètres complets façon Discord (quatre groupes, 23 sections, recherche, accessibilité, chat, éditeur de raccourcis locaux et globaux, langue anglaise préparée, mode streamer, mode développeur, réglages d’activité prêts pour la suite ; paramètres du serveur regroupés avec membres et export d’archives) et studio CSS et thèmes 100 % côté client (personnalisation guidée, image de fond locale, thèmes importés, édités et exportés, assainissement strict, plafond de 256 Ko, mode sans échec). Aucune migration ; N-UX-04 (choix de la langue) préparé. Vérifié par 650 tests Rust, 31 tests de bureau, 128 tests de l’interface et 57 contrôles dans Chrome. Détail dans `ETAT_PROJET.md`.
- **Relevé de fin de jalon J26, 24 novembre 2026.** Hors numérotation : statuts personnalisés persistants (emoji, texte, échéance, effacement par le serveur) et activités en direct dans la présence (deux par session, amis seulement sauf partage sur les serveurs, jamais en Invisible), détection locale et facultative dans l’application de bureau Windows (jeux enregistrés par l’instantané des processus, sans injection ; musique et vidéo par les contrôles multimédias de Windows, sans OAuth ni clé tierce), cartes d’activité avec progression en direct, et Session de jeu automatique (« Ne pas déranger » avec amis proches, mini-overlay, effets baissés, appuyer-pour-parler au choix, restauration exacte à la fermeture du jeu). Migration `0025`. Vérifié par 665 tests Rust, 44 tests de bureau, 136 tests de l’interface et 35 contrôles dans Chrome (bureau simulé). Détail dans `ETAT_PROJET.md`.
- **Relevé de fin de jalon J24, 22 novembre 2026.** Hors numérotation : chuchotement vocal ciblé à la manière de TeamSpeak (`whisper_targets` par `PATCH /voice/state` ou l’opcode 4, dix cibles présentes dans le salon au plus ; seules les cibles reçoivent la voix, par le SFU, par le relais WebSocket et en pair-à-pair ; `VOICE_WHISPER_UPDATE` et l’anneau de parole réservés à l’émetteur et aux cibles ; « Chuchoter à <Nom> » au clic droit et sous le participant, en bascule ou en maintien, bandeau « Chuchotement vers … — Cliquer pour revenir à tous », badge « Chuchote » et son discret chez la cible) et mini-overlay vocal de l’application de bureau Windows (fenêtre Tauri `voice-overlay` séparée, toujours au premier plan, sans injection dans le jeu, traversée par les clics et jamais activée une fois verrouillée, affichée seulement pendant un appel si l’option « Paramètres → Bureau Windows → Mini-overlay vocal » est cochée). Aucune migration. Détail dans `ETAT_PROJET.md`.
- **Relevé de fin de jalon J23, 22 novembre 2026.** Hors numérotation, fonctions propres à rcord : messages silencieux (`silent` ou préfixe `@silent`, aucun son ni notification chez le destinataire, même d’un ami proche en « Ne pas déranger », non-lus et mentions inchangés), messages éphémères (5 min, 1 h ou 24 h, supprimés par une boucle de 15 s et annoncés par `MESSAGE_DELETE_BULK`), rappels personnels sur un message (`GET`, `POST`, `DELETE /users/@me/reminders`, 100 en attente, `REMINDER_TRIGGERED`, son doux et notification qui ouvre le message, `READY`, export) et boîte de réception unifiée (« Non-lus », « Mentions » par `GET /users/@me/mentions`, « Rappels », Ctrl + I), migration `0024`. Vérifié par 644 tests Rust, 104 tests de l’interface et 47 contrôles dans Chrome.
- **Relevé de fin de jalon J22, 22 novembre 2026.** Hors numérotation : suite d’effets sonores synthétisés par Web Audio (seize événements, dont l’arrivée et le départ des participants, l’appuyer-pour-parler, le partage d’écran, la tonalité d’appel sortant et l’alerte d’un ami proche), trois profils (« Cristal », « Doux », « Minimal »), volume global et interrupteur par son ; liste d’amis proches (50 au plus, migration `0023`, `GET`, `PUT` et `DELETE /users/@me/close-friends`, `CLOSE_FRIENDS_UPDATE`, `READY.close_friends`, export) qui contourne « Ne pas déranger » pour les messages privés, mentions directes et appels (F-NOTIF-04). Vérifié par 628 tests Rust, `npm test` et un scénario Chrome sans interface de 59 contrôles ; rien entendu par une personne, application de bureau non reconstruite.
- **Relevé de fin de jalon J21, 22 novembre 2026.** Hors numérotation : sélecteur de partage maison dans l’application de bureau Windows (onglets « Applications » et « Écrans », aperçus, 720p, 1080p ou 1440p à 30 ou 60 i/s, son de l’application ou du système sans celui de rcord), capture native par GDI et WASAPI dans `rcord.exe`, transmise à la page par un WebSocket local à jeton unique ; même fenêtre de réglages avant `getDisplayMedia` dans un navigateur. Correctifs : couleur des rôles enregistrée telle que choisie (F-ROLE-01) et colonne des membres repliable. Vérifié par les tests de `rcord-desktop`, `npm test`, un scénario Chrome sans interface et le vrai `rcord.exe` piloté par CDP ; 60 i/s non atteint pour un écran 1080p (39 à 42 i/s mesurées, cause non mesurée), réception par un second poste jamais vérifiée, jamais essayé par une personne ni dans un jeu avec anticheat.
- **Relevé de fin de jalon J19, 22 novembre 2026.** F-CHAN-03 et F-CHAN-06 passent à « Fait », et F-CHAN-04 perd sa réserve : sujet de salon, mode lent tenu par le serveur, limite de participants des salons vocaux, héritage des permissions de catégorie avec synchronisation. S’y ajoutent, hors numérotation, les menus contextuels du clic droit (membre, salon, catégorie, message, serveur), le serveur marqué lu en une requête et les liens directs de messages. 590 tests passés, 68 tests de l’interface, 112 contrôles dans Chrome. Restent : l’effet de l’héritage sur les serveurs dont une catégorie était déjà réglée, à confirmer ; essais par une personne (souris, doigt, lecteur d’écran) ; application de bureau non reconstruite ; tout sur le Pi.
- **Relevé de fin de jalon J18, 21 novembre 2026.** F-MSG-10 passe à « Fait » : aperçus de liens générés par le serveur (OpenGraph, oEmbed de YouTube), miniatures téléchargées, ré-encodées et servies par lui, garde contre les requêtes vers le réseau interne, cache de 24 heures, purge à 7 jours, masquage par l’auteur ou un modérateur, réglage d’instance, lecteur `youtube-nocookie.com` au clic et visionneuse d’images. N-CONF-04 est complétée d’une réserve : les lecteurs ne contactent toujours aucun tiers, mais le serveur contacte par défaut les sites dont un lien est publié. 576 tests passés, 59 tests de l’interface, 50 contrôles sur 50 dans Chrome ; rien exécuté sur le Pi.
- **Relevé de fin de jalon J15, 18 novembre 2026.** HTTPS partout et durcissement avant déploiement : plus aucun HTTP ni WebSocket en clair hors `localhost` et `127.0.0.1` (clients qui refusent une autre adresse `http://`, serveur qui refuse les requêtes en clair d’une autre machine et écoute par défaut sur `127.0.0.1`, origines `https://` seulement, CSP resserrées, Caddyfile à redirection et TLS 1.3, certificat Tailscale et son minuteur). F-AUTH-03 corrigée par un jeton d’appareil ; N-SEC-01, N-SEC-07, N-SEC-08 et N-CONF-04 précisées ci-dessous ; codes de secours salés, liens signés liés à l’accès, `/metrics` toujours sous jeton, secrets TOTP jamais en clair, compteurs d’authentification en base, quota global de stockage, origine vérifiée à l’ouverture des WebSocket. 530 tests passés, dont `e2e_j15_hardening` (8 tests), un scénario Chrome de 39 contrôles (annoncé alors 41, deux lignes d’information comptées) et 5 contrôles sur le vrai `rcord.exe` reconstruit. Caddy, systemd, Tailscale et le Pi : écrits, jamais exécutés. **Finalisation, le même jour** : choix validés ; F-AUTH-03 révisée (le bon mot de passe n’est jamais refusé par les compteurs) ; secret partagé entre le proxy et le serveur (`RCORD_PROXY_SECRET`) pour `X-Forwarded-*` ; clé de débit IPv6 par /64 ; `GET /users/{id}` réservé à soi, aux amis et aux membres d’un serveur commun ; export écrit en flux ; `[::1]` traité par le serveur comme par les clients. 536 tests passés (dont `e2e_j15_hardening`, 11 tests), 39 contrôles dans Chrome. `cargo deny check` lancé pour la première fois : `bans`, `licenses` et `sources` passent, `advisories` échouait sur quatre avis « non maintenu » tirés par Tauri pour Linux. **Correctif de J15** (`fix(j15): scope dependency audit to shipped targets and restore departed member profiles`) : quatre exceptions nommées dans `deny.toml` (RUSTSEC-2024-0370, RUSTSEC-2026-0370, 0371, 0372), chacune avec sa raison (avis « non maintenu », aucune dans le serveur, pile Linux de Tauri jamais compilée) et une revue le 18 février 2027 ; `cargo deny check` passe. `GET /users/{id}` renvoie un profil réduit (nom et avatar) pour l’auteur d’un message d’un salon que l’appelant voit, 404 sinon ; vérifié par `e2e_j15_hardening` (12 tests).
- **Relevé de fin de jalon J13, 17 novembre 2026.** F-SRCH-03 passe à « Fait » : recherche plein texte dans les messages privés de l’appelant, par conversation ou sur toutes, avec saut au message dans son contexte. F-CHAN-02 gagne le glisser-déposer des salons et des catégories, à la souris et au clavier. S’y ajoutent, hors numérotation, les sondages des salons et des messages privés et les messages enregistrés (signets personnels gardés par le serveur). 501 tests passés, 49 contrôles dans Chrome. Restent : fils et messages transférés, nommés sans consigne ; échéance des sondages ; essai au doigt ; tri par pertinence à 33,0 ms au p95 pour un appelant de 400 conversations ; tout sur le Pi.
- **Relevé de fin de jalon J12, 17 novembre 2026.** F-PROF-02 passe à « Fait » : avatar, bannière, icône et bannière de serveur et avatar par serveur envoyés comme fichiers, redimensionnés par le serveur, GIF animés conservés. F-CLI-05 gagne quatre thèmes travaillés et une couleur d’accentuation (la langue manque toujours, la ligne reste « Partiel »). S’y ajoutent, hors numérotation : emojis personnalisés utilisables dans tous les serveurs, les messages privés et les réactions, profils par serveur (surnom, avatar, biographie, couleur), messages vocaux avec courbe d’onde, brouillons par conversation, compteur des 4 000 caractères, plafond de fichier porté à 500 Mio et 200 serveurs par défaut. Les stickers, cités dans le titre de la demande, ne sont pas faits. 486 tests passés à la passe complète, 487 avec le test ajouté ensuite, dont `e2e_cosmetics` (3 tests) ; interface essayée dans Chrome sans interface contre le vrai serveur (47 contrôles). Rien d’essayé sur le Pi ni entre deux machines.
- **Relevé de fin de jalon J11, 17 novembre 2026.** F-STREAM-05 et F-STREAM-06 passent à « Fait » (portée et limites dans leur ligne). S’y ajoutent, hors numérotation : coupure réelle de l’émission en mode détection de la voix (porte de 180 ms, DTX d’Opus par le SFU), sonde UDP toutes les 45 s qui ramène un client relayé vers le SFU, maintien de 10 s du visionnage pendant une micro-coupure de l’émetteur, soundboard (sons de serveur et six sons intégrés). 463 tests passés, dont `e2e_soundboard` (3 tests) ; interface essayée dans Chrome sans interface contre les vrais exécutables release (59 contrôles). Rien d’essayé sur le Pi ni entre deux machines.
- **Relevé de fin de jalon J10, 16 novembre 2026.** F-SOC-06 passe à « Fait » : appels vocaux et vidéo dans les messages privés 1 à 1 et de groupe, par le SFU, le pair-à-pair et le relais WebSocket. 443 tests passés, dont `e2e_dm_calls` (3 tests) ; interface essayée dans Chrome sans interface contre le vrai serveur (59 contrôles), en pair-à-pair seulement. Rien d’essayé sur le Pi ni entre deux machines.
- **Relevé de la passe de finition, 12 novembre 2026.** Après J8 : recherche corrigée (N-PERF-03 atteint sur le poste Windows, voir `docs/benchmarks.md`, section 12), sélection multiple de messages dans l’interface (F-MOD-05), durées de conservation (N-CONF-02), page de confidentialité (N-CONF-03), statut de présence enregistré en base (F-PROF-03). 406 tests passés, dont `e2e_release` (3 tests), `search_tests` (2) et `release_tests` (6) ; interface essayée dans Chrome contre le vrai serveur (42 contrôles), et les scénarios de J4 à J8 rejoués sans régression. Rien n’a été essayé sur le Pi.
- **Relevé de fin de jalon J8, 12 novembre 2026.** Mesures faites sur le poste de développement Windows seulement, en boucle locale ; matériel, commandes et chiffres dans `docs/benchmarks.md`, bilan dans `docs/rapport-final.md`. Aucune ne vaut pour le Raspberry Pi 4, où toutes restent à refaire.
  - **États relevés, avec une preuve exécutée pendant J8 :** F-PROF-02 passe à « Partiel » (avatar envoyé comme fichier, vérifié dans le test de fumée Chrome de J8 ; la bannière reste une adresse saisie) ; N-PERF-01, 02 et 03 deviennent « Partiel » (mesurés sur Windows, à mesurer sur le Pi ; N-PERF-03 n’est pas atteint pour un terme présent dans la moitié des messages) ; N-PERF-04 devient « Fait » dans la portée qu’il définit (tests d’allocations nulles passés dans la suite finale).
  - **Numérotation :** `.queue/J8.md` cite N-PERF-05 à 08, qui n’existent pas ici, et donne à N-PERF-01 à 03 et à F-SRCH-03 un autre sens (latences REST et gateway, mémoire, latence de la recherche plein texte) ; les états suivent le texte de ce cahier, et F-SRCH-03 (recherche dans les messages privés) restait « À faire » jusqu’à J13, qui l’a faite.
  - **Décompte :** ce cahier identifie 136 exigences (99 fonctionnelles, 37 non fonctionnelles), et non 110 comme l’écrit `.queue/J8.md`.
  - **Non faits :** comparaison avec Discord (protocole décrit dans `docs/benchmarks.md`, non exécuté, faute de compte et de second PC), essai d’une semaine, démonstration, toute mesure sur le Pi.
- **Relevé de fin de jalon J6, 12 novembre 2026.**
  - **Faites :** F-AUTH-03, 06, 07, 08 et 10, N-SEC-02, 07, 08 et 09, N-CONF-01, avec 374 tests passés, dont `e2e_security` (5 tests) et `security_tests` (4 tests). L’interface a été essayée dans Chrome contre le vrai serveur, sous la CSP de production élargie à l’origine de l’API (39 contrôles).
  - **Écrits, jamais exécutés :** le déploiement sur le Pi (systemd, Caddy, pare-feu, minuteur de sauvegarde), l’image Docker et la compilation croisée. N-SEC-01, 10, 11 et 12 restent donc partielles, et le test de charge n’a pas été fait.
  - **Numérotation :** les identifiants de `.queue/J6.md` ne sont pas ceux de ce cahier (par exemple, ses N-SEC-09, N-CONF-02, N-CONF-03 et F-AUTH-08 correspondent ici à N-SEC-02, F-AUTH-10, N-SEC-09 et F-AUTH-07 ; ses N-DEPL-01 à 05 n’existent pas ici). Les états ci-dessous suivent le texte de ce cahier.
  - **Non traitées :** N-CONF-02 (durées de conservation) et N-CONF-03 (page de confidentialité).
- **Relevé de fin de jalon J5, 12 novembre 2026.** Les exigences de J5 (F-MOD-01 à 06, F-ADM-01 à 06, F-AUTH-04, 05 et 09) sont faites, sauf F-MOD-05, partielle (pas de sélection multiple dans l’interface) : 346 tests passés, dont `e2e_moderation_admin` (8 tests) ; interface essayée dans Chrome contre le vrai serveur et le vrai CLI (66 contrôles). Les numéros de `.queue/J5.md` diffèrent de ceux de ce cahier pour F-MOD-04 et F-MOD-05 : les états ci-dessous suivent le texte du cahier. Rien n’a été essayé sur le Pi ni entre deux machines.
- **Relevé de fin de jalon J1, 11 novembre 2026.** Les exigences de J1 (F-SRV-02 à 04, F-CHAN-02, F-ROLE-02, N-FIAB-01 à 03) et les décisions D4 et D5 sont réalisées : 228 tests passés, interface essayée dans Chrome contre le vrai serveur (51 contrôles). Le défaut de permission relevé pendant le jalon sur le gateway (événements de salon non filtrés par `VIEW_CHANNEL`) a été corrigé et testé avant le commit de J1.

### 4.1 Comptes, sessions, sécurité du compte (F-AUTH)

| Id | Exigence | Prio | État |
| --- | --- | --- | --- |
| F-AUTH-01 | Inscription par nom d’utilisateur unique (2 à 32 caractères) et mot de passe (8 à 128), haché en Argon2id. | P1 | Fait |
| F-AUTH-02 | Connexion, déconnexion, sessions opaques révocables, durée configurable. | P1 | Fait |
| F-AUTH-03 | Limitation des tentatives de connexion par compte et par adresse, sans permettre de bloquer durablement le titulaire légitime. | P1 | Fait (J15 : le compteur de J6, 10 essais par 5 minutes par nom d’utilisateur réussites comprises, laissait une seule adresse bloquer le titulaire indéfiniment. Désormais, jeton d’appareil (« device cookie » de l’OWASP) remis à chaque connexion réussie et à l’inscription, mémorisé par le client et renvoyé à la connexion : seuls les échecs comptent, 10 par 5 minutes et par compte pour les appareils inconnus, 10 par 5 minutes pour chaque appareil connu, si bien qu’un tiers ne bloque jamais le titulaire sur ses appareils connus ; échecs du second facteur limités à 10 par 15 minutes et par compte ; compteurs en base, qui survivent au redémarrage ; seau par adresse inchangé. Finalisation de J15 : le mot de passe est toujours vérifié et ces compteurs ne refusent plus que les mots de passe faux (429 au lieu de 401 au-delà du seuil) ; un bon mot de passe passe toujours, même d’un appareil nouveau, si bien que personne ne peut bloquer le titulaire. Le compteur du second facteur garde son plafond (choix validé : seul qui connaît le mot de passe peut le remplir). Contrepartie : le nombre d’essais n’est plus borné que par le seau de connexion par adresse (30, puis 1 toutes les 10 secondes ; une adresse IPv6 publique compte pour son /64) et par les deux places de hachage d’Argon2 ; aucune saturation nouvelle. Vérifié par `e2e_j15_hardening` (titulaire sous attaque qui se connecte d’un appareil nouveau) et dans Chrome, derrière la boucle locale seulement) |
| F-AUTH-04 | Mode d’inscription choisi par l’administrateur : ouverte, sur invitation, fermée. | P1 | Fait (J5 : `open`, `invite_only` avec codes d’instance consommés dans la transaction d’inscription, `closed` ; écran d’inscription selon `GET /instance` ; vérifié par `e2e_moderation_admin` et dans Chrome) |
| F-AUTH-05 | Changement de mot de passe, qui révoque les autres sessions. | P1 | Fait (J5 : ancien mot de passe vérifié, toutes les autres sessions révoquées et leurs connexions gateway fermées aussitôt ; vérifié par `e2e_moderation_admin` et dans Chrome) |
| F-AUTH-06 | Liste des sessions actives (appareil, date, adresse approximative) et révocation individuelle. | P2 | Fait (J6 : `GET /auth/sessions` avec user-agent, réseau `/24` ou `/48`, création, dernière activité et session courante ; `DELETE /auth/sessions/{id}` et `DELETE /auth/sessions` (toutes les autres), connexions gateway fermées aussitôt ; vérifié par `e2e_security` et dans Chrome contre le vrai serveur) |
| F-AUTH-07 | Double authentification TOTP, avec codes de secours. | P2 | Fait (J6 : RFC 6238 en Rust pur (HMAC-SHA1, 6 chiffres, 30 s, une période de tolérance, rejeu refusé), QR code SVG généré dans l’interface, 8 codes de secours à usage unique hachés, connexion en deux temps (`mfa_required`), désactivation par mot de passe et code ; vérifié par les vecteurs des RFC 4226 et 6238, `e2e_security` et dans Chrome, QR code décodé par `jsqr` ; J9 : secret chiffré au repos en AES-256-GCM (clé HKDF-SHA256), codes acceptés avec espaces et tirets, régénération des codes de secours par `POST /auth/totp/backup-codes`, vérifiés par `e2e_hardening` et dans Chrome) |
| F-AUTH-08 | Récupération de compte sans e-mail : codes de secours, ou réinitialisation par l’administrateur. | P2 | Fait (J6 : codes de secours ; la réinitialisation du mot de passe par l’administrateur désactive aussi la double authentification ; vérifié par `e2e_security`, codes de secours aussi dans Chrome) |
| F-AUTH-09 | Suppression de son compte : messages anonymisés, données personnelles effacées. | P1 | Fait (J5 : messages conservés sous « Utilisateur supprimé », profil, sessions, relations, appartenances, groupes privés, envois en attente et avatar effacés, nom libéré ; refusée tant que l’utilisateur possède un serveur ; vérifié par `e2e_moderation_admin` et dans Chrome) |
| F-AUTH-10 | Export de ses données (profil, messages, fichiers envoyés) en archive JSON. | P2 | Fait (J6 : `GET /users/@me/export`, profil, compte, serveurs, relations, messages de salon et privés écrits, métadonnées des fichiers envoyés, sessions ; jamais d’empreinte ni de secret ; les fichiers eux-mêmes ne sont pas dans l’archive ; vérifié par `e2e_security`, `security_tests` et dans Chrome. Finalisation de J15 : archive écrite en flux, par pages de 500 lignes et morceaux de 64 Kio, sans être construite en mémoire ; vérifié par `e2e_j15_hardening` sur trois pages) |

### 4.2 Profils et présence (F-PROF)

| Id | Exigence | Prio | État |
| --- | --- | --- | --- |
| F-PROF-01 | Nom affiché, avatar, bannière, biographie, statut personnalisé. | P1 | Fait |
| F-PROF-02 | Envoi d’un avatar et d’une bannière comme fichiers, redimensionnés côté serveur. Aujourd’hui ce sont des URL saisies. | P2 | Fait en J12 (avatar depuis J5, 8 Mio, carré de 256 px ; depuis J12 : GIF animé conservé et animé au survol ou quand l’utilisateur parle, bannière de 10 Mio ramenée dans 960 × 540, icône et bannière de serveur, avatar par serveur ; type déduit des octets, image ré-encodée ; vérifié par `e2e_cosmetics` et dans Chrome (47 contrôles) ; les URL saisies restent acceptées par l’API) |
| F-PROF-03 | Présence : en ligne, absent, ne pas déranger, invisible, hors ligne ; visible des membres des serveurs communs et des amis. | P1 | Fait (les quatre statuts au choix, dont « Invisible » ; depuis la passe de finition, le statut choisi est enregistré en base par la migration `0014` et survit au redémarrage du serveur, vérifié par `e2e_release` et dans Chrome avec un vrai arrêt du serveur) |
| F-PROF-04 | Carte de profil : rôles sur le serveur courant, serveurs et amis en commun. | P2 | Fait (J20 : `GET /users/{id}/mutuals`, onglets de la carte) |
| F-PROF-05 | Note privée sur un autre utilisateur. | P3 | Fait (J20 : `PUT /users/{id}/note`, 256 caractères, dans l’export) |

### 4.3 Serveurs et invitations (F-SRV)

| Id | Exigence | Prio | État |
| --- | --- | --- | --- |
| F-SRV-01 | Créer un serveur, qui reçoit un salon texte et un salon vocal par défaut. | P1 | Fait |
| F-SRV-02 | Modifier le nom et l’icône ; supprimer le serveur ; transférer la propriété. | P1 | Fait (l’icône est une URL saisie) |
| F-SRV-03 | Invitations à durée et nombre d’usages limités ; liste et révocation des invitations. | P1 | Fait (J17 : vrais liens `<origine>/invite/<code>`, aperçu public `GET /api/v1/invites/{code}` limité par adresse, acceptation idempotente qui renvoie la guilde, page d’invitation avec carte, fenêtre « Inviter des amis », cartes dans les messages, liens `rcord://` de l’application de bureau ; vérifié par `e2e_invites` et dans Chrome, l’association `rcord://` seulement compilée) |
| F-SRV-04 | Quitter un serveur. | P1 | Fait |
| F-SRV-05 | Liste des membres avec rôles et présence, regroupés par rôle affiché séparément. | P1 | Fait |
| F-SRV-06 | Surnom propre au serveur. | P2 | À faire |
| F-SRV-07 | Écran d’accueil d’un nouveau membre : règles à accepter, salon d’arrivée. | P3 | À faire |

### 4.4 Salons (F-CHAN)

| Id | Exigence | Prio | État |
| --- | --- | --- | --- |
| F-CHAN-01 | Salons texte, vocaux et catégories. | P1 | Fait |
| F-CHAN-02 | Modifier, supprimer, réordonner un salon ; le déplacer dans une catégorie. | P1 | Fait (boutons depuis J1 ; depuis J13, glisser-déposer des salons et des catégories à la souris et au clavier, en un seul `PATCH` groupé, vérifié dans Chrome ; jamais essayé au doigt) |
| F-CHAN-03 | Sujet du salon et mode lent (délai minimal entre deux messages d’un membre). | P2 | Fait (J19 : sujet de 1 024 caractères affiché dans l’en-tête, envoyé aux seuls membres qui voient le salon ; mode lent de 0 à 6 heures tenu par le serveur, 429 avec `retry_after`, compte à rebours sous le composeur ; `MANAGE_CHANNELS` et `MANAGE_MESSAGES` en sont dispensés) |
| F-CHAN-04 | Permissions propres au salon ou à la catégorie, par rôle ou par membre, héritées par les salons d’une catégorie. | P1 | Fait (J19 : les réglages de la catégorie s’appliquent à ses salons, affinés par ceux du salon cible par cible ; `POST /channels/{id}/sync-permissions` et état « Synchronisé avec la catégorie » dans l’éditeur) |
| F-CHAN-05 | Écran de réglage des permissions d’un salon. | P1 | Fait (par rôle et par membre : hériter, autoriser ou refuser chaque permission de salon) |
| F-CHAN-06 | Limite de participants d’un salon vocal. | P2 | Fait (J19 : 0 à 99, 403 quand le salon est plein sauf `MOVE_MEMBERS` et administrateurs, compteur `2/5` dans la liste des salons) |
| F-CHAN-07 | Fils de discussion rattachés à un message. | P3 | Fait dans les salons (J20 : table `threads`, `messages.thread_id`, panneau latéral) ; pas dans les messages privés |

### 4.5 Rôles et permissions (F-ROLE)

| Id | Exigence | Prio | État |
| --- | --- | --- | --- |
| F-ROLE-01 | Rôles avec nom, couleur, position, affichage séparé et champ de bits de permissions. | P1 | Fait (J21 : couleur de l’éditeur corrigée, qui revenait au gris ou s’enregistrait en gris) |
| F-ROLE-02 | Rôle « tout le monde » réel en base, modifiable, au lieu de la convention actuelle (identifiant de la guilde). | P1 | Fait (le rôle porte l’identifiant de sa guilde ; seules ses permissions se modifient) |
| F-ROLE-03 | Hiérarchie stricte : on ne gère que les rôles et les membres placés sous son rôle le plus haut ; le propriétaire y échappe. | P1 | Fait |
| F-ROLE-04 | Permissions vérifiées côté serveur pour chaque action et chaque salon ; l’interface n’affiche que ce qui est permis. | P1 | Fait |
| F-ROLE-05 | Permissions couvertes : voir, écrire, gérer les messages, joindre des fichiers, réagir, mentionner tout le monde, se connecter, parler, partager son écran, rendre muet, déplacer, expulser, bannir, gérer les salons, les rôles, le serveur, les invitations, voir le journal d’audit, administrateur. | P1 | Partiel (« mentionner tout le monde » ajoutée en J2, « mettre en sourdine » en J3, « partager son écran » (`STREAM`) appliquée en J4 à l’écran et à la caméra ; restent les invitations et le journal d’audit) |
| F-ROLE-06 | Rôles mentionnables. | P2 | Fait (J20 : `mentionable`, vrai par défaut) |

### 4.6 Messages (F-MSG)

| Id | Exigence | Prio | État |
| --- | --- | --- | --- |
| F-MSG-01 | Envoi et réception en temps réel, historique paginé, édition par l’auteur, suppression par l’auteur ou un modérateur. | P1 | Fait |
| F-MSG-02 | Réponse à un message, avec aperçu du message cité. | P1 | Fait |
| F-MSG-03 | Mise en forme Markdown (gras, italique, code, blocs de code, citations, spoilers), sans HTML injecté. | P1 | Fait (interface vérifiée sous Node et dans Chrome contre un faux serveur) |
| F-MSG-04 | Mentions d’utilisateur, de rôle, de tout le monde et de salon, résolues côté serveur. | P1 | Fait (contenu enregistré sous forme canonique `<@id>` et `<@&id>` ; `@everyone` et `@here` soumis à une permission ; la mention de salon `<#id>` est rendue par le client) |
| F-MSG-05 | Indicateur « en train d’écrire ». | P1 | Fait (salons et messages privés) |
| F-MSG-06 | Pièces jointes dans l’interface : envoi par glisser-déposer ou collage, barre de progression, aperçu d’image avec miniature générée par le serveur, lecture audio et vidéo. | P1 | Fait |
| F-MSG-07 | Réactions emoji, avec liste des personnes ayant réagi. | P1 | Fait |
| F-MSG-08 | Messages épinglés. | P1 | Fait |
| F-MSG-09 | État de lecture par salon : non lus, compteur de mentions, séparateur « nouveaux messages », marquer comme lu. | P1 | Fait |
| F-MSG-10 | Aperçus de liens générés par le serveur (titre, description, image) avec protections contre les requêtes vers le réseau interne. | P2 | Fait (J18 : métadonnées OpenGraph et oEmbed de YouTube lues par le serveur, miniature ré-encodée et servie par lui, cache de 24 heures, purge à 7 jours, masquage par l’auteur ou un modérateur, réglage d’instance ; `https://` et port 443 seulement, résolution DNS par le serveur, adresses de bouclage, privées, de lien local, partagées, multicast et IPv6 non globales refusées, trois redirections revérifiées, 4 secondes, 512 Kio ; lecteur `youtube-nocookie.com` au clic ; `e2e_embeds`, tests unitaires de la garde, Chrome 50 sur 50. Jamais exécuté sur le Pi) |
| F-MSG-11 | Emojis personnalisés par serveur. | P3 | À faire |
| F-MSG-12 | Webhooks entrants : publier dans un salon depuis un script par une URL secrète. | P3 | À faire |

### 4.7 Recherche (F-SRCH)

| Id | Exigence | Prio | État |
| --- | --- | --- | --- |
| F-SRCH-01 | Recherche plein texte (FTS5) limitée aux salons visibles, triée par pertinence ou par date, paginée. | P1 | Fait |
| F-SRCH-02 | Filtres : auteur, salon, avant ou après une date, contient un fichier, un lien, une mention. | P2 | Fait sauf « contient une mention » (J20 : `author_id`, `before`, `after`, `has`, jetons `de:`, `dans:`, `contient:`, `avant:`, `après:`) |
| F-SRCH-03 | Recherche dans les messages privés. | P2 | Fait (J13 : index FTS5 `dm_messages_fts` (migration `0017`), `GET /dms/search` limité par la requête SQL aux conversations dont l’appelant est destinataire, tri par pertinence ou par date, une conversation ou toutes ; Ctrl+F dans une conversation et sur l’accueil, saut au message par `around` ; banc sur 100 000 messages privés : p95 de 5,5 à 13,8 ms sauf la pertinence pour un appelant de 400 conversations, 33,0 ms ; vérifié par `j13_tests`, `e2e_collections` et dans Chrome) |
| F-SRCH-04 | Saut au message trouvé dans son contexte. | P1 | Fait (fenêtre `around`, chargement vers le haut et vers le bas, surbrillance) |

### 4.8 Amis et messages privés (F-SOC)

| Id | Exigence | Prio | État |
| --- | --- | --- | --- |
| F-SOC-01 | Demandes d’ami, acceptation, refus, retrait, blocage. Un blocage masque les messages et empêche tout contact. | P1 | Fait |
| F-SOC-02 | Messages privés à deux et en groupe (10 personnes au plus). | P1 | Fait |
| F-SOC-03 | Mêmes fonctions qu’un salon dans les messages privés : édition, suppression, réponses, réactions, pièces jointes, état de lecture. | P1 | Fait (avec les épingles et l’indicateur d’écriture) |
| F-SOC-04 | Gestion d’un groupe : nom, ajout et retrait de membres, départ. | P2 | Fait (J20 : nom, icône, ajout, retrait par le créateur, départ, appels tenus à jour) |
| F-SOC-05 | Réglage de confidentialité : qui peut m’envoyer une demande d’ami ou un message privé. | P2 | Fait (J20 : `dm_privacy`, `friend_request_privacy`) |
| F-SOC-06 | Appel vocal en message privé. | P3 | Fait en J10 (appels vocaux et vidéo 1 à 1 et de groupe : `POST /voice/join` avec `dm_id`, sonnerie `CALL_RINGING`, `CALL_UPDATE`, `CALL_ENDED` après le dernier départ ou 45 s sans réponse, `POST /dms/{id}/call/ring` et `/call/decline`, droit `STREAM` d’office, blocage refusé ; SFU et relais WebSocket vérifiés par `e2e_dm_calls`, pair-à-pair et interface essayés dans Chrome seulement, sans SFU, sonnerie jamais entendue) |

### 4.9 Notifications (F-NOTIF)

| Id | Exigence | Prio | État |
| --- | --- | --- | --- |
| F-NOTIF-01 | Badges de non-lus et de mentions sur les salons, les serveurs et les messages privés. | P1 | Fait |
| F-NOTIF-02 | Notifications du système (navigateur ou bureau) pour les mentions et les messages privés, avec son. | P1 | Fait (navigateur : API `Notification` et son synthétisé. Bureau, J14 : `tauri-plugin-notification` 2.8.1, décision toujours prise par `announce()` du store, seul le canal d’envoi change ; un clic sur la notification tant qu’elle est affichée ramène la fenêtre et ouvre le salon ou la conversation, pas depuis le Centre de notifications. Vérifié sur le vrai `rcord.exe` : notification envoyée fenêtre cachée, ouverture du salon par l’événement du clic ; toast jamais vu à l’œil ni cliqué à la main) |
| F-NOTIF-03 | Réglage par serveur et par salon : tout, mentions seulement, rien ; mise en sourdine temporaire. | P2 | Fait (J7 : niveaux `all`, `mentions`, `nothing` en global, par serveur et par salon texte, sourdine de 15 min à « jusqu’à réactivation », `@everyone`/`@here` ignorables, enregistrés par compte (migration `0013`, `GET`/`PATCH /users/@me/settings`, `READY`, `USER_SETTINGS_UPDATE`), appliqués au son et à la notification système, badges conservés ; vérifié par `e2e_ux_preferences` et dans Chrome sans interface en comptant les `new Notification` et les oscillateurs démarrés (pas de vraie notification du système ni de son entendu) ; pas de réglage pour un salon vocal ni pour un message privé particulier) |
| F-NOTIF-04 | Mode « ne pas déranger » qui coupe les notifications. | P2 | Fait (J7 : statut « Ne pas déranger » choisi dans l’interface, envoyé par l’opcode 3, rendu par `READY.user.status`, coupe son et notification système en gardant les badges ; vérifié dans Chrome sans interface ; le statut vit en mémoire du serveur et revient à « En ligne » après son redémarrage. J22 : exception des amis proches, réglable, pour leurs messages privés, mentions directes et appels, avec une alerte sonore distincte) |

### 4.10 Voix (F-VOICE)

| Id | Exigence | Prio | État |
| --- | --- | --- | --- |
| F-VOICE-01 | Rejoindre et quitter un salon vocal ; liste des participants visible de tout le serveur. | P1 | Fait |
| F-VOICE-02 | Audio Opus par le relais média (SFU) du Pi, avec ICE-lite et DTLS-SRTP sur un port UDP unique. Le pair-à-pair actuel reste une solution de repli pour deux ou trois personnes. | P1 | Fait en J3 (str0m 0.25, ICE-lite et DTLS-SRTP sur un port UDP ; repli pair-à-pair automatique quand le SFU manque ; essayé dans Chrome contre les vrais exécutables) |
| F-VOICE-03 | Micro coupé, sourdine, indicateur de parole. | P1 | Fait |
| F-VOICE-04 | Suppression de bruit, annulation d’écho, gain automatique (fournis par la pile WebRTC du client). | P1 | Fait (réglages du navigateur) |
| F-VOICE-05 | Volume par participant de 0 à 200 %. | P1 | Fait (au-delà de 100 %, jamais essayé à l’oreille) |
| F-VOICE-06 | Appuyer pour parler dans l’application ; raccourci global dans l’application de bureau. | P2 | Fait sur Windows (J7 : appuyer pour parler dans l’application, touche configurable, délai de 0 à 500 ms. J14 : raccourci global par `RegisterHotKey` (`tauri-plugin-global-shortcut` 2.4.1, `global-hotkey` 0.8.0, sans crochet clavier ni injection), branché sur la même machine d’appui (`pushToTalk.ts`), enregistré seulement en appel et fenêtre hors du premier plan, touche physique traduite selon la disposition du clavier ; plus Ctrl+Maj+M pour couper le micro. Relâchement vérifié par de vraies frappes `SendInput` : 2 à 21 ms après la levée ; dans le vrai `rcord.exe`, fenêtre cachée : micro ouvert 1 à 2 ms après l’appui, refermé 240 à 249 ms après la levée pour un délai de 200 ms. Jamais essayé dans un jeu ni avec un anticheat) |
| F-VOICE-07 | Choix des périphériques d’entrée et de sortie, test du micro. | P1 | Fait en J3 (changement à chaud, choix gardé dans le navigateur, jauge de niveau et retour local) |
| F-VOICE-08 | Indicateur de qualité réseau : ping, perte, gigue. | P2 | Fait en J3 (lu par `getStats()` toutes les 2 secondes) |
| F-VOICE-09 | Modération vocale : rendre muet, mettre en sourdine, déplacer, déconnecter un participant. | P2 | Fait en J3 (imposée par le SFU ; en pair-à-pair, par les clients seulement) |
| F-VOICE-10 | Relais TURN optionnel pour les réseaux qui bloquent l’UDP. | P2 | À faire |
| F-VOICE-11 | Reconnexion automatique après une coupure réseau, sans action de l’utilisateur. | P1 | Fait |

### 4.11 Partage d’écran et vidéo (F-STREAM)

| Id | Exigence | Prio | État |
| --- | --- | --- | --- |
| F-STREAM-01 | Partage d’un écran ou d’une fenêtre en 720p30 vers un salon vocal, par le SFU. | P1 | Fait (J4 : publication simulcast vers `rcord-voice`, permission `STREAM` vérifiée, trames 720p décodées dans Chrome contre les vrais exécutables, à 19 ou 20 i/s avec la source factice de Chrome sans interface : 30 i/s jamais mesuré ; jamais essayé sur le Pi, entre deux machines ni sur un vrai réseau ; en repli pair-à-pair, la vidéo passe depuis la refonte par le relais WebSocket du serveur, en une seule qualité) |
| F-STREAM-02 | Spectateurs : choisir quel partage regarder, plein écran, plusieurs partages simultanés dans un salon. | P1 | Fait (J4 : abonnement sélectif par le SFU, vue principale et vignettes, plein écran, arrêt immédiat de la réception, deux partages simultanés vérifiés dans Chrome et par `e2e_stream_sfu`) |
| F-STREAM-03 | 1080p30 à 6 Mbit/s avec simulcast (2 ou 3 couches) et contrôle de congestion (TWCC, NACK, PLI). | P2 | Partiel (J4 : trois couches simulcast, choix 720p, 1080p ou auto, PLI et retransmission NACK vérifiés par les tests, 1920×1080 décodé dans Chrome, estimation TWCC de str0m utilisée pour le choix automatique ; 6 Mbit/s n’est qu’un plafond configuré, jamais atteint avec les sources factices (moins de 1 Mbit/s mesuré), et 30 i/s jamais mesuré ; l’analyseur TWCC brut de `twcc.rs` reste sans appelant en production) |
| F-STREAM-04 | Caméra. | P2 | Fait (J4 : caméra 720p en simulcast par le SFU, permission `STREAM`, badge `CAM`, vérifiée dans Chrome avec la caméra factice) |
| F-STREAM-05 | Partage de l’audio du système. | P3 | Fait en J11 (son de l’onglet, de la fenêtre ou de l’écran demandé à `getDisplayMedia` sans traitement, Opus stéréo à 96 kbit/s par le SFU et par le relais WebSocket, relayé aux seuls spectateurs de l’écran, volume propre sur la tuile ; vérifié dans Chrome sans interface avec une source de son simulée dans la page, jamais avec le son d’un vrai onglet ni à l’oreille) |
| F-STREAM-06 | 1080p60. | P3 | Fait en J11 (profils 720p60, 1080p60 à 8 Mbit/s et 1440p60 à 12 Mbit/s, ouverts à tout détenteur de `STREAM` ; profil annoncé au SFU, qui en tire les débits et les seuils de la qualité automatique, avec une hystérésis de 15 % et 3 s de stabilisation ; couches à 30, 60 et 60 i/s relevées dans Chrome ; 60 i/s et 8 Mbit/s jamais mesurés en réception avec une vraie source) |

### 4.12 Modération (F-MOD)

| Id | Exigence | Prio | État |
| --- | --- | --- | --- |
| F-MOD-01 | Expulser un membre. | P1 | Fait (J5 : `KICK_MEMBERS` et hiérarchie, retrait de la voix, motif au journal ; vérifié par `e2e_moderation_admin` et dans Chrome) |
| F-MOD-02 | Bannir un membre, avec motif et suppression optionnelle de ses messages récents ; liste et levée des bannissements. | P1 | Fait (J5 : `BAN_MEMBERS` et hiérarchie, purge de 0 à 7 jours de messages, invitations refusées au banni (403), liste et levée, onglet « Bannissements » ; vérifié par `e2e_moderation_admin` et dans Chrome) |
| F-MOD-03 | Exclusion temporaire : le membre ne peut plus écrire ni parler pendant une durée choisie. | P2 | Fait (J5 : 28 jours au plus, `MODERATE_MEMBERS` ; envoi et modification de messages, indicateur d’écriture, réactions, fichiers et voix refusés, retrait du salon vocal ; durées de 60 s à 1 semaine dans l’interface ; vérifié par `e2e_moderation_admin` (voix comprise) et dans Chrome (sans la voix)) |
| F-MOD-04 | Journal d’audit par serveur : qui a fait quoi, quand, sur qui, avec quel motif. | P1 | Fait (J5 : 17 types d’action, filtres par action et par auteur, pagination, entrées en direct pour les détenteurs de `VIEW_AUDIT_LOG` ; vérifié par `e2e_moderation_admin` et dans Chrome) |
| F-MOD-05 | Suppression en masse de messages. | P2 | Fait (J5 : `POST /channels/{id}/messages/bulk-delete` (2 à 100 messages) et purge au bannissement, événement `MESSAGE_DELETE_BULK` appliqué par l’interface, vérifiés par `e2e_moderation_admin` et dans Chrome ; passe de finition : sélection multiple dans l’interface pour les détenteurs de `MANAGE_MESSAGES`, de 2 à 100 messages avec confirmation, vérifiée dans Chrome par deux navigateurs) |
| F-MOD-06 | Signalement d’un message ou d’un utilisateur aux modérateurs du serveur ou à l’administrateur. | P2 | Fait (J5 : bouton « Signaler » sur les messages et les membres, onglet « Signalements » des modérateurs, signalements de toutes les guildes pour l’administrateur ; vérifié par `e2e_moderation_admin` et dans Chrome ; aucun avertissement en direct) |
| F-MOD-07 | Filtre automatique : mots interdits, limite de mentions par message. | P3 | À faire |

### 4.13 Administration de l’instance (F-ADM)

| Id | Exigence | Prio | État |
| --- | --- | --- | --- |
| F-ADM-01 | Compte administrateur créé à l’installation par une commande du serveur. | P1 | Fait (J5 : `rcord-cli admin promote <nom>` sur la base du serveur ; J34 : seule voie restante, avec `--yes` et trace au journal de sécurité, `RCORD_INITIAL_ADMIN` retirée, double authentification obligatoire et liste blanche `RCORD_ADMIN_ALLOWLIST` ; vérifié par `e2e_moderation_admin`, `e2e_security_hardening` et le scénario Chrome) |
| F-ADM-02 | Page d’administration : réglages de l’instance, liste des comptes, suspension, réinitialisation d’un mot de passe. | P1 | Fait (J5 : vue d’ensemble, réglages, codes d’inscription, comptes (recherche, désactivation et réactivation, quota, révocation des sessions, réinitialisation du mot de passe), serveurs, signalements, purge et sauvegarde ; vérifié par `e2e_moderation_admin` et dans Chrome) |
| F-ADM-03 | Quotas : taille maximale d’un fichier, espace total par utilisateur, nombre de serveurs créés par utilisateur. | P2 | Fait (J5 : taille par fichier réglable de 1 Kio à 100 Mio, quota par utilisateur et quota par défaut, nombre de serveurs possédés par utilisateur ; vérifié par `e2e_moderation_admin`, quota personnel aussi dans Chrome) |
| F-ADM-04 | Sauvegarde et restauration de la base et des fichiers par une commande, planifiable. | P1 | Fait (J5 : `rcord-cli admin backup` et `POST /admin/backup` (`VACUUM INTO` et archive des fichiers), `rcord-cli admin restore <dossier> --yes`, serveur arrêté ; commandes non interactives ; J6 : minuteur systemd quotidien `rcord-backup.timer` avec rotation (`tools/scripts/backup.sh`) et `restore.sh`, écrits, jamais exécutés ; vérifié par `e2e_moderation_admin` et dans le scénario Chrome, instance restaurée redémarrée ; jamais exécuté sur le Pi) |
| F-ADM-05 | Mise à jour sans perte : migrations appliquées au démarrage, sauvegarde automatique juste avant. | P1 | Fait (J5 : copie `VACUUM INTO` avant toute migration en attente sur une base sur fichier ; vérifié en rejouant `0011` sur une base `0010` peuplée) |
| F-ADM-06 | Purge des sessions expirées et des fichiers orphelins ; durées de conservation réglables. | P1 | Fait (J5 : tâche toutes les 30 minutes, route et commande ; sessions expirées ou révoquées, envois jamais rattachés après une durée réglable (24 h par défaut, effet du réglage vérifié par le test), fichiers non référencés de plus d’une heure ; la durée de conservation des sessions n’est pas réglable : elles sont purgées dès leur expiration ; vérifié par `e2e_moderation_admin` et dans Chrome) |
| F-ADM-07 | Santé et métriques : `/health`, `/metrics` Prometheus réservé à l’administrateur ou au réseau local, tableau de bord Grafana fourni en exemple. | P2 | Partiel (J6 : le Caddyfile répond 404 à `/metrics` et l’environnement de production n’écoute que sur `127.0.0.1`, jamais déployé ; J9 : `/metrics` ouvert sans jeton à la seule boucle locale, sinon `RCORD_METRICS_TOKEN` ou session d’un administrateur de l’instance, vérifié par `e2e_hardening` et dans Chrome ; un redirecteur local sans `X-Forwarded-For` le rend lisible à travers un tunnel ; pas de tableau de bord) |

### 4.14 Clients (F-CLI)

| Id | Exigence | Prio | État |
| --- | --- | --- | --- |
| F-CLI-01 | Client web servi par le Pi, utilisable dans Chrome, Edge et Firefox récents. | P1 | Fait |
| F-CLI-02 | Application de bureau Windows : le client web dans Tauri 2, avec notifications natives, démarrage avec le système et raccourci global d’appui pour parler. | P2 | Fait sur Windows (J14 : Tauri 2.12 et ses plugins derrière la feature `desktop-gui`, cible Windows seulement, rien n’est compilé sous Linux ; `rcord.exe` et installateur NSIS `rcord_1.0.0_x64-setup.exe` pour l’utilisateur courant avec `uninstall.exe`, amorceur WebView2 embarqué ; zone de notification, réduction à la fermeture, instance unique ; notifications natives (F-NOTIF-02) ; raccourcis globaux (F-VOICE-06) ; démarrage avec Windows par `tauri-plugin-autostart` dans `HKCU\…\Run`, désactivé par défaut, lancement réduit ; adresse du serveur saisie et mémorisée. 33 contrôles sur 33 sur le livrable `rcord.exe` et 3 sur 3 sur la zone de notification (6,7 min cachée, démarrage automatique) ; liens vers le navigateur par défaut, retour au premier plan sans frappe simulée ; installation, désinstallation et SmartScreen jamais essayés à la main ; installateur non signé) |
| F-CLI-03 | Application de bureau Linux et macOS. | P3 | À faire |
| F-CLI-04 | Interface adaptée aux petits écrans (navigateur mobile), sans application mobile. | P2 | Fait (J7 : sous 768 px, tiroirs pour les serveurs et salons et pour les membres, voile et `Échap`, toutes les cibles d’au moins 44 × 44 px et aucun débordement horizontal, mesurés dans dix-sept états à 375 × 812 dans Chrome sans interface avec émulation tactile ; jamais essayé sur un vrai téléphone) |
| F-CLI-05 | Paramètres utilisateur : thème clair ou sombre, taille du texte, langue, raccourcis clavier. | P2 | Partiel (J12 : quatre thèmes de plus, Midnight Obsidian, Abyssal Cyan, Crimson Eclipse et Emerald Forest, et une couleur d’accentuation personnalisée qui garde 4,5:1, enregistrés par compte ; J7 : thèmes sombre et clair complets, taille du texte 90, 100, 110 et 125 %, enregistrés par compte et relus après rechargement ; raccourcis clavier `Ctrl+K`, `Échap`, `Flèche haut`, `?` et `Ctrl+/` avec leur aide, touche d’appuyer-pour-parler configurable, les autres raccourcis ne sont pas réglables ; pas de choix de langue, l’interface n’existe qu’en français) |
| F-CLI-06 | Client en ligne de commande pour les tests, couvrant toutes les routes. | P2 | Partiel (routes du MVP ; J5 : `admin promote`, `demote`, `backup`, `restore`, `purge` ; J7 : modération par l’API (`mod kick`, `ban`, `unban`, `bans`, `timeout`, `audit-log`), compte (`account show`, `password`, `delete`, `sessions`, `revoke`, `export`, `settings`) et `admin settings`, tous exécutés contre un vrai serveur sur une base jetable par `e2e_ux_preferences` ; restent sans commande les amis, messages privés, rôles, réglages de salon, fichiers, réactions, épingles, recherche, signalements, double authentification, vidéo et la plupart des routes `/admin/…`) |
| F-CLI-07 | Mode hors ligne dégradé : bannière de reconnexion, messages en attente renvoyés à la reconnexion. | P2 | Fait (J7 : bannière de reconnexion, file locale visible « En attente de réseau… » avec « Réessayer » et « Annuler », gardée dans le navigateur, envoyée dans l’ordre au retour de la connexion ; envoi sans réponse vérifié dans l’historique avant d’être renvoyé ; vérifié dans Chrome sans interface par un vrai arrêt du serveur puis sa relance sur la même base et le même port, message reçu une seule fois par l’autre client, message annulé reçu par personne ; l’envoi de la file après une reprise `RESUMED` et la file d’un message privé ne sont pas mesurés) |

## 5. Exigences non fonctionnelles

### 5.1 Performance et capacité (N-PERF)

Les cibles de la section 1 s’appliquent. S’y ajoutent :

- N-PERF-01 : première page du client web affichée en moins de 2 s sur le réseau local ; paquet JavaScript compressé de moins de 500 Kio. Partiel en J8 : paquet JavaScript de 141,15 Kio en gzip (444 Kio brut), sous le seuil ; première page connectée affichée en 228 ms (médiane de cinq démarrages à froid, cache vide) dans Chrome sans interface, l’interface étant servie par `vite preview` sur la même machine ; jamais mesurée sur un vrai réseau local ni servie par le Pi.
- N-PERF-02 : ouverture d’un salon de 10 000 messages en moins de 300 ms (pagination de 50 messages). Partiel en J8 : sur le poste Windows, page la plus récente d’un salon de 10 000 messages servie par l’API en 5,9 ms au 95e centile (7,2 ms à la seconde campagne), salon affiché par l’interface en 34 ms ; à mesurer sur le Pi.
- N-PERF-03 : recherche sur 100 000 messages en moins de 200 ms au 95e centile. Partiel : atteint sur le poste Windows après la passe de finition (campagne `m3` : 95e centile de 6 à 19 ms pour des termes présents dans 0,1 à 10 % des messages, 8 ms pour une requête à deux termes, 48 ms par pertinence et 20 ms par date pour un terme présent dans la moitié des messages, contre 450 et 462 ms en J8 avant correction) ; à mesurer sur le Pi.
- N-PERF-04 : le chemin média n’alloue pas de mémoire à chaque paquet. Depuis J3, tenu par la table de routage du SFU seule : str0m alloue pour déchiffrer et rechiffrer chaque paquet. Depuis J4, la décision de couche vidéo (routes par source, choix de couche) est couverte par le même test d’allocations à zéro ; la charge utile vidéo est partagée entre spectateurs (`Arc`), sans copie. Fait en J8 dans cette portée : tests d’allocations nulles de la table de routage et de la décision de couche passés dans la suite finale ; recherche d’une route vers neuf destinataires en 8,5 ns (Criterion, poste Windows).

### 5.2 Fiabilité (N-FIAB)

- N-FIAB-01 : reprise de session du gateway avec rejeu des événements manqués ; repli sur un rechargement complet de l’état si la reprise est refusée. Fait en J1.
- N-FIAB-02 : une connexion gateway sans battement de cœur est fermée après deux intervalles. Fait en J1 (code de fermeture 4009).
- N-FIAB-03 : un client trop lent pour le flux d’événements est déconnecté proprement et invité à reprendre, sans perte silencieuse. Fait en J1 (`Reconnect` puis code de fermeture 4010).
- N-FIAB-04 : chaque écriture sur plusieurs tables se fait dans une seule transaction.
- N-FIAB-05 : redémarrage automatique par systemd ; le relais média redémarre seul sans couper le texte. (J6 : unités `Restart=always` séparées pour le serveur et le SFU, écrites, jamais exécutées.)
- N-FIAB-06 : aucune perte de données après une coupure de courant (SQLite en mode WAL, synchronisation `NORMAL` au minimum).

### 5.3 Sécurité (N-SEC)

Un serveur exposé sur Internet depuis un réseau domestique est durci dès la version 1.0.

| Id | Exigence | État |
| --- | --- | --- |
| N-SEC-01 | TLS 1.3 sur l’API et le gateway (Caddy et Let’s Encrypt) ; DTLS-SRTP sur tout le média, y compris par le SFU. | Partiel (DTLS-SRTP sur tout le média WebRTC depuis J3 ; le média passé par le relais WebSocket de la refonte n’est protégé que par TLS, sauf dans un appel réglé sur « Chiffré (expérimental) », où il est aussi chiffré de bout en bout depuis J62c. J15 : HTTPS obligatoire de bout en bout hors `localhost` et `127.0.0.1` — l’interface, l’application de bureau, `rcord-cli`, `rcord-client-core` et `rcord-loadtest` refusent toute autre adresse `http://` ou `ws://`, le WebSocket se déduit en `wss://` de l’adresse HTTPS, le serveur écoute par défaut sur `127.0.0.1:8080` et répond 403 à une requête en clair d’une autre machine qui ne passe pas par un proxy de confiance en HTTPS ; Caddyfile en TLS 1.3 avec redirection de `http://` (308) et HSTS, au choix certificat Let’s Encrypt ou certificat Tailscale renouvelé par un minuteur systemd. Restent hors TLS par conception : l’UDP du SFU (DTLS-SRTP), le canal de contrôle serveur ↔ SFU (signé, non chiffré, sur la boucle locale), le tronçon Caddy → serveur sur la boucle locale. Finalisation : `[::1]` refusé en `http://` par le serveur comme par les clients ; en variante Docker, un client en clair de l’hôte reste refusé (documenté, pas assoupli). Caddy, Tailscale et le minuteur sont écrits, jamais exécutés) |
| N-SEC-02 | Jetons de session stockés hachés en base ; sessions expirées purgées. | Fait (J6 : migration `0012`, seule l’empreinte SHA-256 du jeton est écrite (`token_hash`), les sessions en clair antérieures sont supprimées ; purge depuis J5 ; vérifié par `security_tests` et `e2e_security`) |
| N-SEC-03 | Permissions vérifiées côté serveur pour chaque action ; une ressource inaccessible répond 404, une action interdite 403. | Fait |
| N-SEC-04 | Validation de chaque champ ; taille maximale des messages et des trames ; noms de fichiers générés par le serveur. | Fait |
| N-SEC-05 | Fichiers : type vérifié sur le contenu, images ré-encodées sans métadonnées, envoi en flux sans tout charger en mémoire, servis avec `Content-Disposition` et `X-Content-Type-Options: nosniff`. | Fait (PNG, JPEG, WebP et GIF ré-encodés ; tout autre fichier servi en téléchargement) |
| N-SEC-06 | Accès aux fichiers par URL signée à durée limitée, pour que les balises `<img>` fonctionnent sans exposer le jeton de session. | Fait (HMAC-SHA256, valable une à deux heures par défaut) |
| N-SEC-07 | Politique CORS limitée à l’origine de l’instance ; en-têtes de sécurité (CSP stricte, HSTS, `frame-ancestors`). | Fait pour le serveur (J6 : liste blanche `RCORD_ALLOWED_ORIGINS`, boucle locale et Tauri par défaut ; CSP `default-src 'self'`, `script-src 'self'`, `object-src 'none'`, `frame-ancestors 'none'`, `nosniff`, `no-referrer`, `X-Frame-Options`, HSTS derrière un proxy de confiance en HTTPS ; vérifié par `e2e_security` et contre le vrai serveur. J15 : `RCORD_ALLOWED_ORIGINS` n’accepte plus d’origine `http://` hors `localhost` et `127.0.0.1` (refus de démarrer) ; l’ouverture du gateway et du relais vérifie l’en-tête `Origin` (origine admise ou même hôte que `Host`, 403 sinon) ; CSP de l’interface servie et du Caddyfile identiques, sans `https:` dans `img-src` ; CSP de la fenêtre de bureau limitée à `https:`, `wss:` et la boucle locale (`connect-src`, `img-src`, `media-src`), vérifiée par un test et sur le vrai `rcord.exe` ; aucune violation dans Chrome ; Caddy jamais déployé. Finalisation : HSTS seulement avec le secret du proxy ; `http://[::1]` retiré des origines de développement par défaut et refusé dans `RCORD_ALLOWED_ORIGINS`) |
| N-SEC-08 | Limitation de débit par compte et par adresse réelle du client derrière le proxy ; plafond de connexions gateway. | Fait (J6 : `X-Forwarded-For` lu de droite à gauche seulement depuis la boucle locale ou `RCORD_TRUSTED_PROXIES`, seaux par adresse pour la connexion, l’inscription (20 d’un coup puis 20 par heure), l’envoi de messages et les fichiers. J15 : plafond propre aux inscriptions ouvertes, indépendant de l’adresse, 30 comptes par heure pour toute l’instance (les inscriptions sur invitation y échappent) ; compteurs d’authentification par compte et par appareil (F-AUTH-03) en base, qui survivent au redémarrage ; les autres seaux restent en mémoire (une écriture SQLite par requête coûterait trop sur la carte SD). Finalisation : « adresse réelle derrière le proxy » durcie, `X-Forwarded-For` n’étant lu que si le proxy de confiance présente `RCORD_PROXY_SECRET` (posé par `header_up` dans le `Caddyfile`), pour qu’un redirecteur TCP local ne laisse plus le client choisir sa clé de débit ; une adresse IPv6 publique compte pour tout son /64, une adresse privée (Tailscale) pour elle seule. Vérifié par tests unitaires, `e2e_security` et `e2e_j15_hardening` derrière la boucle locale, jamais derrière un vrai Caddy) |
| N-SEC-09 | Journaux sans données personnelles ni secrets : codes d’invitation, termes de recherche et jetons masqués. | Fait (J6 : chemin masqué dans `request_log` et le span HTTP, chaîne de requête remplacée par `[REDACTED]`, aucun corps journalisé ; vérifié par `e2e_security` sur la sortie réelle des journaux et dans le journal du vrai serveur pendant le scénario Chrome) |
| N-SEC-10 | `cargo audit` et `cargo deny` bloquants en CI ; mises à jour de dépendances au moins mensuelles. | Partiel (J6 : `deny.toml` au format 2, `cargo deny check` passe sur le poste, les deux étapes ne sont plus `continue-on-error`, Dependabot mensuel ; un avis ignoré par décision écrite (RUSTSEC-2026-0459, SQLite de `libsqlite3-sys` 0.30) ; GitHub Actions jamais relevé) |
| N-SEC-11 | Pi : pare-feu limité aux ports 443 et au port UDP média, SSH par clé uniquement, fail2ban. | Partiel (J6 : `deploy/ufw-rules.sh` écrit, syntaxe vérifiée, jamais appliqué ; SSH par clé et fail2ban documentés, non automatisés) |
| N-SEC-12 | Secrets par variables d’environnement ou fichier hors dépôt, droits de fichier restreints. | Partiel (J6 : `/etc/rcord/rcord.env` en `0600 root`, secrets tirés à l’installation, données en `0700` et `UMask=0077` dans les unités ; écrit, jamais exécuté sur le Pi) |

### 5.4 Confidentialité (N-CONF)

- N-CONF-01 : export et suppression des données d’un compte (F-AUTH-09, F-AUTH-10). Fait (suppression en J5, export en J6).
- N-CONF-02 : durées de conservation réglables pour les messages, les fichiers et les journaux. Fait (passe de finition : trois réglages d’instance en jours, illimités par défaut, pour les messages, les fichiers rattachés et le journal d’audit, appliqués par la purge périodique ; réglables par l’interface d’administration, `PATCH /admin/settings` et `rcord-cli admin settings` ; vérifié par `e2e_release` et `release_tests`. Les journaux du processus relèvent de journald et ne sont pas couverts).
- N-CONF-03 : page « confidentialité » de l’instance, modifiable par l’administrateur. Fait (passe de finition : fenêtre « Confidentialité & Données » ouverte depuis l’écran de connexion et depuis « Mon compte », texte écrit par l’administrateur et durées de conservation lus sans authentification par `GET /instance/privacy` ; vérifié par `e2e_release` et dans Chrome).
- N-CONF-04 : aucune donnée envoyée à un service tiers par défaut ; un serveur STUN ou TURN externe n’est utilisé que s’il est configuré. Fait (J6 : le QR code de la double authentification est dessiné dans l’interface, sans service tiers. J15 : plus aucune image tierce chargée, qui révélerait l’adresse IP des lecteurs : les aperçus de liens sont des cartes sans image, l’interface n’affiche que des images de son propre serveur, le serveur refuse les avatars, bannières et icônes par URL externe (400) et la migration `0018` efface ceux qui existaient, la CSP de l’interface servie n’admet plus `https:` dans `img-src`. Vérifié par `e2e_social`, `e2e_consolidation`, la migration rejouée et dans Chrome, aucune requête vers un autre site. J18 : les aperçus de liens retrouvent une image sans que les lecteurs contactent un tiers, le serveur la téléchargeant, la ré-encodant et la servant lui-même ; `img-src` reste `'self' data: blob:` et seul `frame-src https://www.youtube-nocookie.com` s’ajoute, pour le lecteur qu’un membre lance d’un clic. Réserve : c’est désormais le serveur qui contacte par défaut les sites dont un membre publie le lien (et `www.youtube.com`, `i.ytimg.com` pour une vidéo), ce qui leur montre son adresse IP publique ; le réglage `link_previews_enabled` le coupe. Vérifié dans Chrome : une seule requête tierce de tout l’essai, celle du lecteur après le clic.)

### 5.5 Ergonomie et accessibilité (N-UX)

- N-UX-01 : tout se fait au clavier ; ordre de tabulation logique ; raccourcis documentés. Partiel en J7 : raccourcis documentés dans l’aide (`?`, `Ctrl+/`), palette `Ctrl+K`, `Échap`, `Flèche haut`, fenêtres à focus piégé et rendu, anneau de focus visible ; vérifié dans Chrome pour la palette, l’aide, « Mon compte », les fenêtres de notifications et les tiroirs ; la tabulation complète de « Permissions du salon », du signalement et du panneau d’administration n’a pas été parcourue.
- N-UX-02 : contrastes conformes à WCAG 2.1 niveau AA, dans les deux thèmes. Fait en J7 : jetons de couleur des deux thèmes, contraste calculé par `getComputedStyle` sur 973 paires texte et fond en sombre et 972 en clair dans quinze vues (minimum 4,57:1 et 4,61:1), plus 316 paires sur les fenêtres nouvelles de J7 (minimum 4,57:1), axe-core (WCAG 2.1 A et AA) sans violation sur les vues mesurées.
- N-UX-03 : éléments interactifs étiquetés pour les lecteurs d’écran ; annonces des nouveaux messages dans une région `aria-live`. Fait en J7 : `aria-label` sur les boutons d’icône, `role="log"` et `aria-live="polite"` sur les flux de messages, `aria-live` sur l’indicateur d’écriture, fenêtres `role="dialog"` ; vérifié par axe-core et par le scénario Chrome (nouveau message reçu dans la région, aucun bouton sans nom) ; jamais essayé avec un vrai lecteur d’écran.
- N-UX-04 : interface en français, textes regroupés pour permettre l’anglais en P2. Partiel en J7 : phrases revues et traduites (dont « Couper le micro », « EN DIRECT », erreurs du serveur traduites selon le code HTTP) ; les textes restent écrits dans les composants, pas regroupés dans un catalogue.
- N-UX-05 : chaque erreur du serveur est montrée en clair, sans perte de la saisie en cours. Partiel en J7 : mesuré seulement pour l’envoi d’un message (429 du serveur affiché dans une alerte, texte gardé dans le composeur, rien mis en file, dans Chrome) ; un refus du serveur sur les réglages (message en français et retour à l’état du serveur) est écrit mais n’a pas été provoqué par le scénario ; les erreurs sont traduites par un message français générique selon le code HTTP, qui ne reprend pas le détail du serveur.

### 5.6 Compatibilité (N-COMP)

- Serveur : Raspberry Pi OS Lite 64 bits (Debian 12 ou plus), `aarch64-unknown-linux-gnu` ; aussi Linux x86_64 pour le développement.
- Client web : deux dernières versions de Chrome, Edge et Firefox ; Safari en P3.
- Bureau : Windows 10 et 11 ; Linux et macOS en P3.

### 5.7 Maintenabilité et qualité (N-QUAL)

- N-QUAL-01 : workspace Cargo organisé selon les règles de `docs/architecture.md` ; `rcord-proto` ne dépend d’aucune autre crate du workspace.
- N-QUAL-02 : `cargo fmt`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `tsc --noEmit` et `vite build` passent en CI à chaque commit sur `main`.
- N-QUAL-03 : conventions de code du projet : aucun commentaire dans le code, aucun stub (`todo!`, `unimplemented!`, fonction factice), code complet.
- N-QUAL-04 : protocole versionné (`/api/v1`, version du gateway) et documenté dans `docs/protocol/` ; une rupture de compatibilité change de version.
- N-QUAL-05 : migrations SQL numérotées, jamais modifiées après publication.
- N-QUAL-06 : chaque route a au moins un test d’intégration, chaque règle de permission un test unitaire.

## 6. Architecture et choix techniques

**Vue d’ensemble.** Monolithe modulaire sans service externe, deux binaires Rust sur le Pi :

| Composant | Rôle | Protocole | Technologie |
| --- | --- | --- | --- |
| `rcord-server` | API REST, gateway temps réel, fichiers, client web | HTTPS + JSON, WebSocket sur TLS | axum, tokio, tower |
| `rcord-voice` | Relais média (SFU) : transmet les paquets RTP sans les décoder | UDP, ICE-lite, DTLS-SRTP | str0m, routage RTP maison |
| Base de données | Comptes, serveurs, messages, index de recherche | Fichier local | SQLite en mode WAL, sqlx, FTS5 |
| Stockage | Pièces jointes, avatars, miniatures | Système de fichiers | tokio::fs, SSD USB |
| Proxy | TLS, certificats, compression | HTTPS | Caddy |
| Client | Interface, capture audio et écran | HTTPS, WSS, WebRTC | Svelte 5, TypeScript, Vite ; Tauri 2 pour le bureau |

Séparer la voix permet de lui donner une priorité temps réel et de la redémarrer seule. `rcord-server` et `rcord-voice` ne partagent que `rcord-proto` et `rcord-common` ; ils communiquent par un jeton vocal signé (HMAC-SHA256).

**Parcours d’un appel vocal.**

1. Le client demande à rejoindre le salon (`POST /api/v1/voice/join` ou gateway).
2. Le serveur vérifie les permissions et répond avec l’adresse du SFU et un jeton à usage unique.
3. Le client négocie WebRTC (SDP, ICE, DTLS) avec le SFU par le gateway.
4. L’audio Opus part en trames de 10 à 20 ms ; le SFU le redistribue aux autres participants par SSRC.

**Choix techniques.**

| Besoin | Choix | Raison |
| --- | --- | --- |
| Exécution et HTTP | tokio, axum, tower | Écosystème tower pour les limites de débit et les journaux |
| Base de données | SQLite (WAL, FTS5) par sqlx | Aucun service lourd sur le Pi ; migration vers PostgreSQL possible |
| Sérialisation | JSON | Lisible pour le débogage ; un format binaire n’est étudié que si une mesure le justifie |
| Authentification | Argon2id, sessions opaques en base | Révocation immédiate, contrairement aux JWT |
| TLS | Caddy en proxy, rustls côté Rust | Certificats Let’s Encrypt automatiques |
| Relais média | str0m (Rust pur), avec un backend cryptographique Rust pur ou compatible MSVC | ICE, DTLS, SRTP, RTCP sans dépendance native ni installation système (ni OpenSSL, ni NASM, ni CMake), pour que la compilation locale sous Windows ne casse jamais ; routage RTP gardé maison |
| Audio et vidéo côté client | Pile WebRTC du navigateur ou de la webview | Opus, annulation d’écho, suppression de bruit, encodeurs matériels H.264 ou VP8 fournis sans code natif |
| Client | Svelte 5, TypeScript ; Tauri 2 pour le bureau | Interface rapide à produire, même code pour le web et le bureau |
| Observabilité | tracing, métriques Prometheus | Mesurer latence et CPU sur le Pi |
| Compilation | cross ou cargo-zigbuild vers `aarch64-unknown-linux-gnu` | Compiler sur le Pi prend plusieurs fois plus de temps |
| Tests | cargo test, criterion, Playwright ou Puppeteer, tc netem | Unitaires, intégration, bout en bout, réseau dégradé |

L’arborescence réelle du dépôt est décrite dans `ETAT_PROJET.md` (section 4) et `docs/architecture.md`.

**Conception de la voix pour la faible latence.** Le SFU ne décode ni ne transcode jamais.

| Étape | Ordre de grandeur | Levier |
| --- | --- | --- |
| Capture audio | 5 à 20 ms | Tampons courts de la pile WebRTC |
| Encodage Opus | 10 à 20 ms | Trames de 10 à 20 ms, FEC et DTX |
| Réseau | RTT du trajet | Serveur proche, UDP, marquage DSCP EF |
| Relais | < 1 ms | Transmission par SSRC, tampons préalloués, `recvmmsg` et `sendmmsg` |
| Tampon de gigue | 20 à 60 ms | Taille adaptative |
| Décodage et lecture | 10 à 20 ms | Correction de perte (PLC) |

Vidéo : encodage matériel chez l’émetteur, simulcast en 2 ou 3 couches, choix de la couche par spectateur selon l’estimation TWCC, retransmission NACK et demande d’image clé PLI.

## 7. Contraintes du Raspberry Pi 4

| Contrainte | Impact | Parade |
| --- | --- | --- |
| Cortex-A72, 4 cœurs à 1,5 GHz, sans extensions cryptographiques ARMv8 | SRTP et TLS en logiciel, plus coûteux que sur un PC | Mesurer le débit de chiffrement dès le jalon voix |
| 2, 4 ou 8 Go de mémoire | Pas de place pour des services lourds | Empreinte < 300 Mo ; ni Redis, ni JVM, ni Node côté serveur |
| microSD lente et sujette à l’usure | Écritures lentes, risque de panne | SSD USB 3 obligatoire ; écritures groupées |
| Wi-Fi | Gigue | Ethernet Gigabit obligatoire |
| Température | Bridage vers 80 °C, latence irrégulière | Dissipateur et ventilateur ; surveiller `vcgencmd get_throttled` |
| Alimentation | Coupures en cas de sous-tension | Alimentation officielle 5 V 3 A |
| Tampons réseau du noyau | Pertes UDP sous charge | Augmenter `net.core.rmem_max` et `wmem_max` ; gouverneur `performance` |
| Bande montante de la box | 5 spectateurs à 6 Mbit/s demandent 30 Mbit/s montants | Simulcast ; limiter le nombre de spectateurs selon la bande mesurée |

Système conseillé : Raspberry Pi OS Lite 64 bits, services lancés par systemd, sans interface graphique.

## 8. Décisions structurantes

Ces décisions découlent de ce que l’existant a appris. L’auteur les a toutes validées le 11 novembre 2026 ; elles font foi. Celles qui demandent du code (D1, D4, D5) s’appliquent au jalon indiqué ; d’ici là le code existant décrit le comportement réel.

| N° | Décision | Statut | Conséquence |
| --- | --- | --- | --- |
| D1 | La voix des clients web passe par le SFU ; le pair-à-pair n’est gardé qu’en repli pour deux ou trois personnes. | Validée, appliquée en J3 (str0m 0.25, fonction `rust-crypto` : DTLS et SRTP en Rust pur, `aws-lc-sys` compilé par MSVC seul pour générer le certificat ; `cargo check` passé du premier coup) | `rcord-voice` adopte str0m (ICE-lite, DTLS-SRTP). Remplace la décision du 11 novembre qui réservait le SFU aux clients natifs. Contrainte posée à la validation : str0m s’utilise avec un backend cryptographique Rust pur ou compatible MSVC, sans aucune installation système externe (ni OpenSSL, ni NASM, ni CMake), pour ne jamais casser la compilation locale sous Windows. Le backend est choisi au début de J3 et retenu seulement si `cargo check --workspace` passe du premier coup sur le poste Windows. |
| D2 | Abandon du pipeline audio natif (`cpal`, Opus en Rust) au profit de la pile WebRTC du client. | Validée | Les briques audio de `rcord-client-core` (gigue, VAD, AGC) restent dans le dépôt sans être branchées. Le risque « latence audio côté client » baisse. |
| D3 | L’application de bureau est le client web dans Tauri 2, activée seulement quand sa compilation est fiable sur la machine de développement. | Validée (jalon J7) | Le client web est livré en premier ; le bureau passe en P2. |
| D4 | Les identifiants passent en chaînes JSON dans la version 1.0 du protocole. | Validée, appliquée en J1 | La conversion a disparu de `api.ts`. Le serveur émet des chaînes et accepte en entrée une chaîne ou un entier. |
| D5 | Un rôle « tout le monde » réel en base remplace la convention « identifiant de la guilde ». | Validée, appliquée en J1 | Migration `0008` : une ligne `roles` par guilde, dont l’identifiant est celui de la guilde ; les permissions de départ d’un membre se lisent dans ce rôle et se modifient. |
| D6 | JSON seul ; MessagePack abandonné sauf mesure contraire. | Validée | Simplifie le protocole et le débogage. |
| D7 | Les huit choix pris pendant la passe « fonctionnalités sociales » (section 8 de `ETAT_PROJET.md`). | Validée | Ce sont des règles du protocole. Le troisième choix (réglage de salon visant l’identifiant de la guilde, sans rôle « tout le monde » en base) est remplacé par D5 dès J1. |

## 9. Risques

| Risque | Pourquoi | Parade | Niveau |
| --- | --- | --- | --- |
| Périmètre trop large | Discord représente des années de travail d’équipes entières | Priorités P1, P2, P3 et ligne de coupe du planning (section 11) | Élevé |
| SFU WebRTC | ICE, DTLS, SRTP, RTCP et TWCC sont complexes | str0m au lieu de tout réécrire ; essai d’abord avec un seul salon et l’audio | Élevé |
| Backend cryptographique de str0m | Un backend qui exige OpenSSL, NASM ou CMake casserait la compilation sous Windows | Backend Rust pur ou compatible MSVC uniquement (D1) ; `cargo check` sur le poste Windows avant d’adopter la dépendance | Moyen |
| Congestion et simulcast | Adapter le débit sans coupure ni image figée | TWCC et simulcast ; tests avec tc netem | Élevé |
| Binaires bloqués par intermittence sur le poste Windows | La stratégie de contrôle d’application bloque au hasard des binaires fraîchement liés (erreur 4551) : binaires de test, `rcord-server.exe`, script de compilation | `cargo test --workspace` se lance à la fin de chaque passe (228 tests passés le 11 novembre) ; un binaire bloqué est relié puis relancé, sans toucher aux réglages de sécurité (procédure dans `ETAT_PROJET.md`, section 10) ; la CI Linux reste le recours ; aucune fonction marquée finie sans test exécuté | Moyen |
| Travail non vérifié qui s’accumule | Une partie de l’interface n’a été essayée que contre un faux serveur | Premier jalon consacré à la consolidation ; essai de l’interface contre le vrai serveur | Moyen |
| WebRTC dans la webview Linux | Prise en charge partielle par WebKitGTK | Bureau Windows d’abord ; navigateur sous Linux | Moyen |
| NAT et UDP bloqué | Beaucoup de box bloquent l’UDP entrant | Port UDP unique, ICE-lite, TURN optionnel, IPv6 | Moyen |
| Performances du Pi | Chiffrement logiciel, limites thermiques | Mesures dès le jalon voix ; refroidissement actif | Moyen |
| Ordre et reprise des événements | Les reconnexions peuvent perdre ou dupliquer | Numéro de séquence, tampon de rejeu, identifiants snowflake | Moyen |
| Comparaison honnête avec Discord | Réseau, matériel et réglages faussent la mesure | Protocole de `docs/benchmarks.md` | Moyen |
| Sécurité d’une instance ouverte | Comptes et fichiers d’inconnus | Jalon sécurité avant toute ouverture ; inscription sur invitation par défaut | Moyen |
| Cadre légal | Les conditions de Discord limitent l’ingénierie inverse | Protocole propre, aucune connexion à Discord, aucune ressource reprise | Faible |

## 10. Tests et critères d’acceptation

**Stratégie de test.**

| Type | Outil | Ce qu’on vérifie |
| --- | --- | --- |
| Unitaires | cargo test | Permissions, identifiants, Markdown, routage RTP, règles de validation |
| Intégration | `crates/rcord-server/tests/`, SQLite en mémoire | Chaque route, chaque événement gateway, chaque refus de permission |
| Bout en bout | Navigateur sans interface contre le vrai serveur | Parcours complets : inscription, serveur, messages, voix, partage d’écran |
| Charge | `tools/loadtest` | Connexions et messages par seconde sur le Pi |
| Performance | criterion | Coût par paquet du relais, chiffrement SRTP |
| Réseau dégradé | tc netem | 30 ms de délai, 1 à 5 % de perte, gigue |
| Latence vocale | Enregistrement simultané du micro et de la sortie | Latence bouche-à-oreille réelle |
| Stream | `getStats` WebRTC | Débit, images par seconde, pertes, résolution |
| Sécurité | cargo audit, cargo deny, revue des points N-SEC | Vulnérabilités connues, licences, durcissement |

Protocole de comparaison avec Discord : mêmes deux PC, même réseau, même casque, même micro, 20 mesures par configuration, médiane et écart publiés.

**Définition de « terminé » pour une exigence.** Le code est sur `main` ; les tests correspondants ont été **exécutés** et passent en CI ; la documentation du protocole est à jour ; l’interface expose la fonction si elle concerne l’utilisateur ; `ETAT_PROJET.md` est mis à jour.

**Critères d’acceptation de la version 1.0.**

1. Toutes les exigences P1 sont terminées au sens ci-dessus.
2. Trois personnes utilisent l’instance pendant une semaine sans perte de données ni intervention sur le Pi.
3. Deux utilisateurs échangent des messages en temps réel, avec reprise après coupure réseau et sans perte ni doublon.
4. Un salon vocal de 6 personnes passant par le SFU tient 30 minutes sans coupure ; la latence en réseau local est mesurée et publiée.
5. Un partage d’écran 720p30 est regardé par 3 spectateurs pendant 15 minutes.
6. Le serveur tient 200 connexions gateway avec un CPU du Pi sous 50 %.
7. Le serveur redémarre seul après une coupure de courant ; une restauration depuis une sauvegarde est réussie.
8. La revue de sécurité ne laisse aucun point N-SEC P1 ouvert.
9. Une personne extérieure au projet déploie l’instance sur un Pi en suivant la documentation.

## 11. Planning par jalons

Les phases 0 à 2 de la version 1.0 sont faites ; les phases 3 (voix) et 5 (durcissement) sont partielles. Le planning reprend à partir de là. Les durées sont des estimations pour une personne, à ajuster à la date de rendu.

| Jalon | Contenu | Livrable | Durée |
| --- | --- | --- | --- |
| J1 Consolidation (réalisé le 11 novembre, 228 tests passés ; reste à relever la CI) | Exécuter tous les tests et corriger ; trancher D1 à D7 ; appliquer D4 et D5 ; F-SRV-02 à 04, F-CHAN-02, F-ROLE-02 ; événements gateway manquants (arrivée d’un membre, rôles, profils, réglages de salon) ; N-FIAB-01 à 03. | CI verte avec tests exécutés ; API serveurs et salons complète | 1,5 semaine |
| J2 Messagerie complète (réalisé le 11 novembre, 284 tests passés, 65 contrôles de l’interface contre le vrai serveur ; F-MSG-07 complétée au passage) | F-MSG-04 à 06 et 09, F-SOC-03, F-NOTIF-01 et 02, F-CHAN-05, F-SRCH-04, N-SEC-05 et 06. | Messagerie utilisable au quotidien | 2,5 semaines |
| J3 Voix par le SFU (réalisé les 11 et 12 novembre, 291 tests passés, 46 contrôles dans Chrome contre les vrais `rcord-server` et `rcord-voice` ; restent les mesures sur le Pi et le relevé de latence) | str0m dans `rcord-voice` avec un backend cryptographique Rust pur ou compatible MSVC (ni OpenSSL, ni NASM, ni CMake), ICE-lite et DTLS-SRTP sur un port UDP, bascule du client web, F-VOICE-07 à 09, mesures de chiffrement sur le Pi, premier relevé de latence. | Salon vocal de 6 personnes par le SFU | 4 semaines |
| J4 Partage d’écran | F-STREAM-01 et 02 en 720p30, puis F-STREAM-03 si le temps le permet. | Stream 720p30, puis 1080p30 | 2,5 semaines |
| J5 Modération et administration | F-MOD-01 à 04, F-ADM-01 à 06, F-AUTH-04, 05 et 09. | Instance qu’on peut ouvrir à des inconnus | 2 semaines |
| J6 Sécurité et déploiement (code réalisé le 12 novembre, 374 tests passés, 39 contrôles de l’interface contre le vrai serveur ; déploiement écrit, jamais exécuté) | Points N-SEC restants, F-AUTH-06 à 08, déploiement réel sur le Pi (systemd, Caddy, pare-feu), test de charge, sauvegarde et restauration. | Serveur stable, déployé et documenté | 2 semaines |
| J7 Bureau et finition (finition réalisée le 12 novembre, 384 tests passés, 91 contrôles de l’interface contre le vrai serveur ; application de bureau non faite, Tauri désactivé) | F-CLI-02, F-VOICE-06, F-NOTIF-03 et 04, N-UX-01 à 03, F-CLI-04. | Application de bureau Windows | 1,5 semaine |
| J8 Mesures et rapport | Benchmarks de `docs/benchmarks.md` sur le Pi, comparaison avec Discord, essai d’une semaine, démonstration. | Rapport final et démonstration | 1 semaine |

Total estimé : environ 17 semaines.

**Ligne de coupe.** Si le temps manque, l’ordre de renoncement est : P3, puis J7, puis F-STREAM-03 et suivants, puis les P2 de J5 et J6. J1, J3, la partie P1 de J5, J6 et J8 ne sont jamais coupés : sans eux, l’application n’est ni utilisable par un groupe réel ni évaluable.

## 12. Livrables

1. Dépôt Git avec le code, la CI verte et l’historique des jalons.
2. Binaires `aarch64` de `rcord-server` et `rcord-voice`, et le client web compilé.
3. Installateur Windows de l’application de bureau (si J7 est réalisé).
4. Documentation : ce cahier des charges, `docs/architecture.md`, `docs/protocol/`, guide de déploiement sur le Pi, guide d’administration, guide de l’utilisateur.
5. Rapport de mesures avec la comparaison à Discord.
6. Démonstration sur un Raspberry Pi 4.

## 13. Hors périmètre

- Application mobile native ; seul le navigateur mobile est visé (F-CLI-04).
- Fédération entre instances, découverte de serveurs publics.
- Plateforme de bots et boutique d’extensions ; seuls les webhooks entrants sont envisagés (F-MSG-12).
- Monétisation, abonnements, comptes payants.
- Répartition sur plusieurs machines, haute disponibilité.
- Chiffrement de bout en bout des messages ; celui de la voix (insertable streams) peut être étudié après la version 1.0.
- Envoi d’e-mails ; une passerelle SMTP optionnelle pourra être ajoutée plus tard.

## 14. Glossaire

| Terme | Sens |
| --- | --- |
| Serveur, guilde | Espace communautaire regroupant des salons et des membres ; `guild` dans le code |
| Salon | Canal texte, vocal, ou catégorie qui en regroupe d’autres |
| Gateway | Connexion WebSocket qui pousse les événements temps réel au client |
| Opcode | Type d’une trame du gateway |
| Snowflake | Identifiant de 64 bits qui encode la date de création |
| Rôle | Ensemble de permissions attribué à des membres, ordonné par position |
| Réglage de salon | Permissions ajoutées ou retirées à un rôle ou un membre dans un salon (`overwrite`) |
| SFU | Relais média qui reçoit les flux de chaque participant et les redistribue sans les décoder |
| ICE-lite, DTLS-SRTP | Établissement de la connexion WebRTC et chiffrement du média |
| TWCC, NACK, PLI | Retours RTCP pour estimer la bande, demander une retransmission, demander une image clé |
| Simulcast | Envoi d’une même vidéo en plusieurs qualités pour que le relais choisisse par spectateur |
| FTS5 | Moteur de recherche plein texte de SQLite |
