# État du projet — point de sauvegarde

Dernière mise à jour : 17 novembre 2026, avec la passe « chrono » (dépendance `chrono` retirée pour l’avis RUSTSEC-2026-0543, non committée), posée sur `cce07c4` (fiche allégée, committée et poussée sur `origin/main`), elle-même posée sur le jalon J11.

Cette fiche remplace une relecture du dépôt. Pour reprendre : lire les sections 1 et 2, lancer `git status`, puis n’ouvrir que les fichiers que la section 4 désigne pour la tâche. Elle décrit le code réellement présent et les contrôles réellement exécutés ; un module qui compile n’est pas une fonctionnalité terminée. La section 14 dit quoi mettre à jour après chaque passe.

Ordre de lecture au démarrage : `ETAT_PROJET.md`, puis `CODE_GRAPH.md`. N’ouvrir un fichier de `docs/etat/` (texte complet des sections 3 à 7) ou de `docs/archive/` (historique de J1 à J9, de la passe de finition et du relais média, repris mot pour mot) que si la tâche le demande.

## 1. Point de sauvegarde

| | |
| --- | --- |
| Projet | `rcord`, plateforme de discussion auto-hébergée en Rust pour Raspberry Pi 4. Discord n’est qu’une référence fonctionnelle : le protocole est propre au projet. |
| Branche | `main`, poussée sur `origin/main` jusqu’à `cce07c4` (fiche allégée), posé sur `92bf6fd` (jalon J11). |
| Dernier commit | `cce07c4` `docs: archive J1-J9 and split state sheet to cut agent startup reading to ~110 KB` (historique de J1 à J9 dans `docs/archive/`, sections 3 à 7 dans `docs/etat/`), posé sur `92bf6fd` `feat(j11): 60fps screen share with audio, voice activity gate, UDP relay-to-SFU probe and soundboard`. |
| Travail non committé | Passe chrono : `chrono` retiré du workspace (`Cargo.toml` racine, `rcord-db`, `rcord-server`, fonctionnalité `chrono` de sqlx), nom des dossiers de sauvegarde construit par `time` dans `crates/rcord-server/src/maintenance.rs` (fonction `backup_stamp`, test `backup_stamps_are_utc_with_truncated_milliseconds`), `Cargo.lock` élagué (retraits seulement), cette fiche. `CODE_GRAPH.md` et `graphify-out/` sont exclus par `.git/info/exclude` et restent sur le poste. Les scripts jetables de la passe (`relink-tests.ps1`, `advisories.py`, journaux de tests) sont dans le scratchpad, hors dépôt. |
| Compilation | Sur l’arbre de la passe chrono : `cargo check --workspace --all-targets` passe ; `cargo clippy --workspace --all-targets -- -D warnings` sans avertissement (lancé avant que rustfmt ne replie une instruction du test, sans autre changement) ; `cargo fmt --all` puis `cargo fmt --all -- --check` : sortie 0 ; `cargo tree -i chrono --workspace --all-features --target all -e all` ne trouve plus aucun paquet. `cargo deny` toujours absent du poste, non lancé (substitut en section 10). Interface non touchée : `tsc`, `svelte-check`, `vite build` et `npm test` non relancés. Aucun commentaire ni stub dans les fichiers touchés. Sur l’arbre final de J11 : `cargo fmt --all` puis `cargo fmt --all -- --check` : sortie 0 ; `cargo clippy --workspace --all-targets -- -D warnings` sans avertissement (la première passe a relevé `question_mark` dans `storage/media.rs`, corrigé en `rate?` ; dernière passe sur l’arbre final, après la validation des choix) ; interface vérifiée dans `apps/desktop/ui` même : `tsc --noEmit` 0 erreur, `svelte-check --fail-on-warnings` 0 erreur et 0 avertissement sur 156 fichiers, `vite build` sans avertissement (JavaScript de démarrage 475,03 kB, 151,17 kB en gzip ; CSS 128,85 kB ; worklet `voice-gate-worklet` 1,14 kB), `npm test` (nouveau, `node --test`, Node 24) 10 sur 10. Aucune dépendance nouvelle (`Cargo.lock` et `package-lock.json` inchangés) ; `cargo deny check` non relancé. Aucun commentaire ni stub dans les fichiers touchés. |
| Tests Rust | Passe chrono : **465 passés, 0 échec**, en deux temps à cause des blocages 4551 : 453 à la troisième passe de `cargo test --workspace --no-fail-fast -- --test-threads=4` (toutes les suites sauf l’exécutable de test de `rcord-loadtest`, refusé), puis les 12 de `rcord-loadtest` par `cargo test --workspace --bin rcord-loadtest -- --test-threads=4` une fois l’exécutable accepté ; un de plus qu’en J11 (`backup_stamps_are_utc_with_truncated_milliseconds`). J11 : **464 passés, 0 échec** sur l’arbre final (`cargo test --workspace --no-fail-fast -- --test-threads=4`, passe complète relancée après la validation des choix, 33 suites, aucun blocage 4551). 21 de plus qu’en J10 : `rcord-proto` 3, `rcord-db` 2, `rcord-server` (unitaires) 5, `e2e_soundboard` 3 (nouveau), `e2e_stream_sfu` 1, `e2e_voice_relay` 1, `rcord-voice` 6. |
| Interface | Scénario de J11 : **59 contrôles sur 59** trois fois de suite après le correctif du relais vidéo, la dernière sur l’arbre final (binaires release et `dist` reconstruits), alors qu’avant ce correctif il donnait 58 sur 59 trois fois et 59 sur 59 deux fois sur cinq passages ; une seule instance de Chrome sans interface, trois contextes isolés, contre les vrais `rcord-server.exe` et `rcord-voice.exe` release, interface servie par `RCORD_UI_DIR` : phase relais (SFU annoncé sur `127.0.0.1`, injoignable par Chrome), puis SFU relancé sur l’IP du réseau local et bascule de chacun par la sonde ; détail en section 10. Défaut trouvé et corrigé en route : blocage de la capture d’écran après un passage relais → SFU (images du `MediaStreamTrackProcessor` jamais fermées, section 13). Scénarios J4 à J10 et du relais **non rejoués**, sur consigne. |
| Mesures | Campagne `m3` sur le poste Windows, exécutables finaux, machine au repos (`docs/benchmarks.md`, section 12) : recherche d’un terme présent dans la moitié des 100 000 messages à 48,1 ms au p95 par pertinence et 19,8 ms par date (449,6 et 462,5 ms en J8) ; banc `history_search` à 56,6 et 13,5 ms (213,9 et 213,7 ms). **Rien de mesuré sur le Pi** ; J11 n’a rien remesuré. |
| En attente de l’utilisateur | Passe chrono : valider ses trois choix (section 8), la committer et la pousser, puis relever le job `audit` de GitHub Actions (`cargo deny check advisories`), seule preuve que l’avis est levé. Essayer le son d’un vrai onglet ou d’un jeu, le 1080p60 et le 1440p60 réels, le soundboard entre deux postes, la sonde à travers un vrai tunnel (les douze choix de J11 sont validés). Restent de J10 : essayer un appel privé entre deux postes, par le SFU et à travers le tunnel (les dix choix de J10 sont validés). Restent de J9 : points 3, 4, 7 et 9 à 12 de son bloc de la section 8, essai dans un vrai Microsoft Edge (jamais lancé). Restent d’avant : essai de `main` à travers le tunnel avec un second poste, validation de la refonte et des arbitrages de la passe de finition (section 8), déploiement et mesures sur le Pi, comparaison avec Discord, relevé de GitHub Actions, `docker compose config` (Docker absent du poste). |

Prochaine action utile : la première ligne de la section 11.

## 2. Avancement global

Le cahier des charges version 2.0 (`docs/cahier-des-charges.md`) découpe le travail en huit jalons J1 à J8 et donne à chaque exigence un identifiant (`F-AUTH-01`, `N-SEC-02`…), une priorité P1 à P3 et un état. Il est validé intégralement, avec ses décisions D1 à D7.

| Jalon | État | Ce qui est acquis | Ce qui manque |
| --- | --- | --- | --- |
| J11 Multimédia « Nitro gratuit » | Fait sur Windows, committé et poussé | F-STREAM-05 et 06 : profils 720p60, 1080p60 (8 Mbit/s) et 1440p60 (12 Mbit/s) annoncés au SFU, hystérésis de 15 % et 3 s de stabilisation, son de l’écran en Opus stéréo à 96 kbit/s par le SFU et le relais, vers les seuls spectateurs, volume sur la tuile ; abonnement gardé 10 s pendant une micro-coupure de l’émetteur ; coupure réelle de l’émission en détection de la voix (porte à 180 ms, DTX d’Opus par le SFU) ; sonde UDP toutes les 45 s et bascule relais → SFU sans coupure ; soundboard (migration `0015`, sons de serveur vérifiés par `media.rs`, six sons intégrés, mélange dans le flux sortant, badge animé) ; correctif du blocage de capture du relais vidéo. 464 tests, 59 contrôles dans Chrome | Vraies sources (onglet, jeu, écran) et réception à 60 i/s jamais mesurées ; Pi, deux machines, tunnel réel ; choix validés |
| J10 Appels privés | Fait sur Windows, committé et poussé | F-SOC-06 : appels vocaux et vidéo dans les messages privés 1 à 1 et de groupe ; le `dm_id` sert de salle vocale (SFU, pair-à-pair et relais WebSocket inchangés, jeton à `guild_id = 0`) ; destinataire et blocage contrôlés par `/voice/join`, `/voice/state`, `/voice/sfu`, l’opcode 4 et le relais ; `STREAM` d’office ; `CALL_RINGING`, `CALL_UPDATE`, `CALL_ENDED` (dernier départ, 45 s sans réponse, refus de tous, blocage) ; `POST /dms/{id}/call/ring` et `/call/decline` ; `READY.calls` ; interface : boutons d’appel, modale et bannière d’appel entrant, sonnerie Web Audio soumise à « Ne pas déranger », scène d’appel (participants, anneau de parole, caméra, écran, contrôles du dock). 443 tests, 59 contrôles dans Chrome | Appel privé par le SFU dans Chrome, entre deux machines, à travers un tunnel ; sonnerie jamais entendue ; gestion des membres d’un groupe (F-SOC-04) |

Fonctions du MVP de la version 1.0 du cahier des charges, toutes faites : comptes et sessions, serveurs et invitations, salons texte et voix, messages temps réel, vocal Opus entre navigateurs. Restent partiels : le client de bureau (l’interface web fonctionne dans un navigateur, Tauri est désactivé, essai de J7 en section 8) et le chiffrement du transport (DTLS-SRTP sur tout le média WebRTC depuis J3, par le SFU comme en pair-à-pair ; le média du relais WebSocket de la refonte n’est protégé que par TLS ; TLS prévu par Caddy, jamais déployé).

Jalons archivés, trois lignes chacun (acquis, manques, contrôles) ; détail dans `docs/archive/ETAT_PROJET_J1-J9.md` :

- **J1 Consolidation** (11 novembre 2026, `fcffbb0`, fait) : identifiants en chaînes (D4), rôle « tout le monde » réel (D5), serveurs, invitations et salons gérables, événements gateway de membres, serveurs, salons, rôles et profils, événements de salon filtrés par `VIEW_CHANNEL`, fermetures 4009 et 4010.
  Manque : relevé de GitHub Actions ; essai réel de la voix entre deux pairs et du volume au-delà de 100 %.
  Contrôles : 228 tests, 51 contrôles de l’interface contre le vrai serveur.
- **J2 Messagerie complète** (11 novembre 2026, `2d0dbdf`, fait) : mentions résolues par le serveur, indicateur d’écriture, pièces jointes de bout en bout (images ré-encodées, miniatures, URL signées), états de lecture et badges, notifications du navigateur, messages privés au niveau des salons, écran de permissions de salon, saut au message trouvé.
  Manque : relevé de GitHub Actions ; limites de la section 9 (« API et persistance »).
  Contrôles : 284 tests, 65 contrôles de l’interface contre le vrai serveur ; treize choix validés.
- **J3 Voix par le SFU** (11 et 12 novembre 2026, `d4effbd`, fait) : `str0m` 0.25 (`rust-crypto`) en ICE-lite et DTLS-SRTP sur un port UDP, routage par `RtpRouter`, signalisation par `POST /voice/sfu` et canal de contrôle TCP signé, repli pair-à-pair décidé par salon, modération vocale et éviction, choix des périphériques et qualité réseau.
  Manque : mesures du chiffrement et de la latence sur le Pi ; salon de 6 personnes réelles ; TURN (F-VOICE-10) ; scénario audio de J3 jamais rejoué.
  Contrôles : 291 tests, 46 contrôles dans Chrome contre les deux vrais exécutables, banc Criterion ; seize choix validés.
- **J4 Partage d’écran** (nuit du 12 novembre 2026, `306da66`, fait sauf F-STREAM-03 partiel) : écran (720p30, 1080p30) et caméra en simulcast vers le SFU, abonnement sélectif, vue spectateur, permission `STREAM`, choix de couche par spectateur, PLI et NACK.
  Manque : 6 Mbit/s et 30 i/s jamais mesurés (sources factices), H.264 jamais exercé ; Pi, deux machines, vrai réseau.
  Contrôles : 307 tests, 44 contrôles dans Chrome contre les deux vrais exécutables.
- **J5 Modération et administration** (nuit du 12 novembre 2026, `167a5ce`, fait) : expulsion, bannissement, exclusion temporaire, journal d’audit, signalements ; modes d’inscription, changement de mot de passe, suppression de compte ; administrateur de l’instance, quotas, sauvegarde et restauration, purge périodique (migration `0011`).
  Manque : minuteur de sauvegarde jamais exécuté ; rien d’essayé sur le Pi.
  Contrôles : 346 tests dont `e2e_moderation_admin`, 66 contrôles dans Chrome.
- **J6 Sécurité et déploiement** (nuit du 12 novembre 2026, `02d45a0`, fait pour le code) : sessions hachées (migration `0012`) et révocables, double authentification TOTP avec codes de secours, export RGPD, CSP, CORS par liste blanche, proxys de confiance, journaux masqués ; Docker en deux conteneurs, systemd, Caddy, ufw, `deny.toml` et CI bloquante.
  Manque : déploiement réel sur le Pi (systemd, Caddy, TLS, pare-feu), test de charge, sauvegarde et restauration sur le Pi ; N-SEC-10 à 12 seulement écrits ; GitHub Actions jamais relevé.
  Contrôles : 374 tests, 39 contrôles dans Chrome.
- **J7 Bureau et finition** (nuit du 12 novembre 2026, `31ed182`, fait sauf le bureau) : réglages de notifications par serveur et par salon, « Ne pas déranger » (migration `0013`), thèmes et taille du texte, tiroirs mobiles et accessibilité, appuyer-pour-parler dans l’application, palette et raccourcis, file hors ligne, commandes `mod`, `account` et `admin settings` du CLI.
  Manque : Tauri désactivé (ni raccourci global, ni notifications natives) ; vrai lecteur d’écran, vrai téléphone, Firefox et Safari ; choix de langue.
  Contrôles : 384 tests, 91 contrôles dans Chrome.
- **J8 Mesures et rapport** (12 novembre 2026, `206a5ad`, fait sur Windows) : `rcord-loadtest` réécrit (`setup`, `seed`, `rest`, diffusion gateway, `voice`), banc `history_search`, campagnes de mesure sur Windows, `docs/benchmarks.md`, rapport final, guides de l’utilisateur et de l’administrateur.
  Manque : toutes les mesures sur le Pi, latence bouche-à-oreille entre deux PC, comparaison avec Discord, essai d’une semaine, démonstration.
  Contrôles : 392 tests, test de fumée Chrome 18 sur 18, scénarios de J4 à J7 rejoués sans échec.
- **Passe de finition** (12 novembre 2026, `3c50a90`, fait sur Windows) : recherche à 48 ms au p95 pour 50 000 correspondances (N-PERF-03), sélection multiple et suppression groupée (F-MOD-05), durées de conservation (N-CONF-02), page de confidentialité (N-CONF-03), statut persisté (migration `0014`), CI, Dependabot et fichiers de déploiement corrigés.
  Manque : Pi, Docker et CI GitHub jamais exécutés ni relevés ; arbitrages d’exécution à valider (section 8).
  Contrôles : 406 tests, six scénarios Chrome verts (42, 91, 39, 66, 44, 18).
- **Relais média et refonte** (13 novembre 2026, `e357dfc`, fusionné sur `main`) : relais média par WebSocket sur le port de l’API (`/api/v1/voice/relay`, Opus et VP8 par WebCodecs) quand WebRTC ne passe pas, interface servie par `RCORD_UI_DIR`, refonte « Midnight Glass & Precision » (jetons, icônes, dock vocal, jonction d’un clic, scène 16:9, écrans chargés à la demande).
  Manque : essai à travers un vrai tunnel avec un second poste (cause déduite, jamais reproduite) ; Firefox et Safari ; annulation d’écho sur le son relayé ; choix à valider (section 8).
  Contrôles : 421 tests ; six scénarios Chrome existants verts sans modification ; scénario du relais 89 sur 89 deux fois.
- **J9 Correctifs, Edge, PWA et durcissement** (16 novembre 2026, `c1fb74c`) : formulaires aux attributs `autocomplete` standard, codes TOTP et de secours normalisés, régénération des codes de secours, secret TOTP chiffré en AES-256-GCM, PWA installable, purge annoncée par `MESSAGE_DELETE_BULK`, `/metrics` protégé, `RCORD_DB_MMAP_MB`.
  Manque : vrai Microsoft Edge, Caddyfile jamais exécuté, branche « message privé » de la suppression groupée jamais exercée dans Chrome ; points 3, 4, 7 et 9 à 12 à valider (section 8).
  Contrôles : 434 tests, 29 contrôles dans Chrome.

## 3. Ce qui existe, par domaine

- Tableau de chaque domaine (identifiants, comptes, modération, messages, pièces jointes, gateway, voix et SFU, vidéo, relais, sécurité, préférences, interface, CLI, mesures, appels privés, multimédia de J11, soundboard) avec son niveau de vérification : A exécuté, B vérifié indirectement, C compilé ou relu.
- Presque tout est en A sur Windows (tests Rust, scénarios Chrome contre les vrais exécutables) ; rien n’a tourné sur le Pi, entre deux machines, ni dans Firefox, Safari ou un vrai Edge.
- En B ou C seulement : H.264, sonnerie et notification système, appel privé par le SFU dans Chrome, son d’un vrai onglet, MP3 et OGG réels envoyés par l’interface ; fichiers de déploiement jamais exécutés ; audio natif testé mais branché nulle part (D2).

Texte complet, à tenir à jour selon la section 14 : `docs/etat/03-ce-qui-existe.md`.

## 4. Carte du code

- Carte du code : `CODE_GRAPH.md` à la racine (carte du workspace, routes, flux, requêtes utiles), puis `graphify query`, `graphify path` et `graphify explain` (lancement sur ce poste : section 12, point 12).
- Sans `CODE_GRAPH.md` ni graphify (non versionnés), ou pour les modules des dernières passes (relais, J9 à J11) que la carte du workspace ne détaille pas : `docs/etat/04-carte-du-code.md`, texte de cette section, tenu à jour selon la section 14.

Texte complet, à tenir à jour selon la section 14 : `docs/etat/04-carte-du-code.md`.

## 5. Protocole en bref

- Routes REST sous `/api/v1` par domaine, règle des codes d’erreur (404, 403, 400, 422, 413, 429, 401 avec 40011 ou 40012), en-têtes de sécurité, identifiants en chaînes, formes des messages, pièces jointes et états de lecture.
- Opcodes et codes de fermeture du gateway (4009, 4010), liste des événements, métriques, signal interne `SESSIONS_REVOKED`, variables d’environnement.
- Voix en bref (`sfu` ou `p2p`, offre SDP, vidéo, 503), puis les ajouts de la passe de finition, de J9, J10, J11 et du relais ; la référence reste `docs/protocol/`.

Texte complet, à tenir à jour selon la section 14 : `docs/etat/05-protocole.md`.

## 6. Base de données

- SQLite en WAL, clés étrangères actives, migrations appliquées par `Db::connect` avec copie `VACUUM INTO` avant migration, réglages posés sur les huit connexions (`mmap_size` réglable par `RCORD_DB_MMAP_MB`) ; une migration publiée ne se modifie pas, on en ajoute une.
- Tableau des migrations `0001_users` à `0015_j11_soundboard` et de leur contenu ; J4 et J10 sans migration (états vidéo et appels en mémoire).
- Conventions : compte supprimé en ligne tombeau, rôle « tout le monde » à l’identifiant de sa guilde, colonnes d’URL, envois en attente, `stored_name` et miniatures, état de lecture à 0.

Texte complet, à tenir à jour selon la section 14 : `docs/etat/06-base-de-donnees.md`.

## 7. Recettes pour modifier le code

- Ajouter une route (types dans `rcord-proto`, SQL dans `repos/`, handler, contrôle d’accès, limite de débit, test d’intégration, `rest-api.md`), renvoyer des messages, ajouter un événement gateway (`GatewayEvent::guild`, `channel`, `user`…), modifier l’interface (store `app`, identifiants en chaînes, applications sans effet la seconde fois).
- Vérifier l’interface dans `apps/desktop/ui` même (`tsc --noEmit`, `svelte-check --fail-on-warnings`, `vite build`, scénario Chrome à une seule instance fermée dans un `finally`) ; règles de la modération et de l’administration, de la sécurité, des préférences, du micro et du soundboard.
- Règles de la voix (sortie d’un salon, `sync_sfu`, `reconcile`, moteur du SFU, vidéo, candidat joignable par Chrome, exécutables `release`, appels privés) et des mesures (dossier jetable, ordre d’une campagne, limites du serveur respectées).

Texte complet, à tenir à jour selon la section 14 : `docs/etat/07-recettes.md`.

## 8. Décisions

Validées par l’utilisateur :

1. `POST /voice/join` répond 200 sans secret vocal, avec `endpoint` et `token` nuls.
2. Le protocole UDP du SFU exige la clé `session` reçue dans `JOINED` pour `LEAVE`, `MUTE` et `PING`.
3. Tauri reste désactivé ; ne pas activer de dépendance native lourde si la compilation locale risque de casser.
4. D1 — la voix des clients web passe par le SFU avec str0m depuis J3 ; le pair-à-pair reste en repli pour deux ou trois personnes. Contrainte posée à la validation : backend cryptographique Rust pur ou compatible MSVC, sans aucune installation système externe (ni OpenSSL, ni NASM, ni CMake), retenu seulement si `cargo check --workspace` passe du premier coup sur le poste Windows. **Appliquée en J3** avec `rust-crypto` (voir le premier choix de J3 ci-dessous).
5. D2 — abandon du pipeline audio natif ; les briques audio de `rcord-client-core` restent dans le dépôt sans être branchées.
6. D3 — le bureau est le client web dans Tauri 2, activé seulement quand sa compilation est fiable (jalon J7).
7. D4 — identifiants en chaînes JSON. **Appliquée en J1.**
8. D5 — rôle « tout le monde » réel en base. **Appliquée en J1.**
9. D6 — JSON seul, MessagePack abandonné sauf mesure contraire.
10. D7 — les choix de la passe sociale : `ADD_REACTIONS` dans les permissions de départ ; permissions de salon appliquées aux routes existantes (un membre privé de `VIEW_CHANNEL` reçoit 403) ; rôles gérés avec `MANAGE_GUILD` et une hiérarchie stricte par `position`, le propriétaire y échappant ; message privé 1 à 1 entre amis ou membres d’une même guilde, groupe réservé aux amis du créateur, dix personnes au plus ; recherche par préfixes, tous les mots exigés ; `self_stream` et badge `LIVE` sans transport du flux ; ajouts au-delà de la demande (`CHANNEL_PINS_UPDATE`, `banner_url`, routes de réglages de salon, `GET /channels/{id}/permissions`, saisie multiligne, édition du profil dans la carte). Le choix « réglage de salon visant l’identifiant de la guilde, sans rôle en base » est remplacé par D5.

Choix des jalons archivés, résumés ; ils restent en vigueur sauf mention ou remplacement par un jalon postérieur (ainsi J9 ajoute la régénération des codes de secours que le choix 6 de J6 excluait, et J11 coupe l’émission en détection de la voix, que le choix 10 de J7 laissait continue). Leur texte complet, numéroté comme à l’origine, est dans la section 8 de `docs/archive/ETAT_PROJET_J1-J9.md` :

- **J1** (12 choix, validés) : le rôle « tout le monde » a l’identifiant de sa guilde ; identifiants émis en chaînes, acceptés en chaînes ou en entiers (422 sinon) ; réordonnancement groupé des salons ; supprimer un salon ou une guilde supprime ses messages et ses fichiers ; le propriétaire transmet la propriété ou supprime la guilde ; fermetures 4009 et 4010 ; événements de salon filtrés par `VIEW_CHANNEL` ; `rcord-client-core` ignore membres, rôles et réglages de salon (le client web fait référence).
- **J2** (13 choix, validés) : contenu des messages enregistré sous forme canonique (`<@id>`, `<@&id>`) ; `MENTION_EVERYONE` (bit 15) absente des permissions de départ ; fichiers envoyés en deux temps (`POST /uploads`, puis `attachment_ids`) ; toute image reconnue est ré-encodée ou refusée ; une URL signée n’est liée à aucun utilisateur ; `PATCH` d’un message renvoie le message complet ; supprimer un message supprime ses fichiers ; dans un message privé, tout destinataire peut épingler.
- **J3** (16 choix, validés) : `str0m` 0.25 avec `rust-crypto` (seul `rcgen` tire `aws-lc-sys`, compilé par MSVC) et MSRV 1.89 ; protocole UDP en clair supprimé ; signalisation par `POST /voice/sfu` et canal TCP signé HMAC ; le client émet toujours l’offre et réaffecte ses transceivers `recvonly` ; mode `sfu` ou `p2p` fixé par salon tant qu’il est occupé ; `server_mute` et `server_deaf` enregistrés sur le membre (migration `0010`) ; hiérarchie stricte de la modération vocale ; éviction par `reconcile` ; en pair-à-pair, seul le plus petit identifiant appelle.
- **J4** (12 choix, validés) : `STREAM` absente des permissions de départ et vérifiée par `PATCH /voice/state` (403), l’opcode 4 et le SFU ; drapeaux vidéo remis à `false` à chaque arrivée et à la perte de `STREAM` ; estimation de débit de `str0m` sur toutes les sessions ; profils à 30 i/s (couches de 300 kbit/s, 2,5 et 6 Mbit/s, VP8 préféré à H.264) ; changement de couche sur image clé, PLI répété toutes les 500 ms tant qu’elle manque ; vidéo en pair-à-pair remplacée par le relais de la refonte ; analyseur TWCC brut limité aux tests (passe de finition).
- **J5** (17 choix, validés) : `POST /channels/{id}/messages/bulk-delete` et `MESSAGE_DELETE_BULK` ; hiérarchie de la modération vocale pour l’expulsion, le bannissement et l’exclusion ; exclusion par contrôles explicites, sans événement à l’échéance ; suppression de compte par ligne tombeau ; changement de mot de passe qui révoque les autres sessions (403 si l’actuel est faux) ; avatar en PNG de 256 px au plus ; premier administrateur par `rcord-cli admin promote` ou `RCORD_INITIAL_ADMIN` (compte déjà existant) ; sauvegarde par `VACUUM INTO` et archive ustar, restauration par le CLI seul ; purge toutes les 30 minutes.
- **J6** (21 choix, validés) : la migration `0012` supprime toutes les sessions existantes ; adresse de session approximative (`/24`, `/48`) ; TOTP configuré avec le mot de passe, rejeu refusé, 8 codes de secours ; la réinitialisation par l’administrateur désactive la double authentification ; CORS sans `Allow-Credentials` ; CSP de l’interface sans `unsafe-inline` pour les styles, images `https:` admises ; paliers par adresse ; RUSTSEC-2026-0459 ignoré par décision écrite (choix 18 : sqlx 0.9 exige Rust 1.94) ; `.gitattributes` en LF pour `*.sh` et `deploy/**` ; déploiement dans `/opt/rcord`, `/var/lib/rcord` et `/etc/rcord/rcord.env`.
- **J7** (11 choix, validés) : Tauri reste désactivé (choix 2 : bibliothèques GTK absentes de la CI Linux, licences MPL-2.0 refusées par `cargo deny`) ; migration `0013` sans ligne pour les comptes existants, valeurs par défaut données par le serveur ; réglages d’un serveur quitté ou d’un salon supprimé masqués ; règle de notification appliquée par le client ; `rcord-cli` devenu bibliothèque, `RestClient` avec `ApiError` ; écarts de couleur du thème sombre pour tenir 4,5:1 ; la file hors ligne relit l’historique avant tout renvoi.
- **J8** (14 choix, validés) : la numérotation du cahier fait foi ; corpus de 100 000 messages inséré directement par `rcord-loadtest seed`, serveur arrêté ; le générateur respecte les limites du serveur ; latences en microsecondes par une horloge monotone ; voix mesurée par de vrais clients `str0m` ; banc `history_search` réduit à 2 000 messages en mode test ; comparaison avec Discord décrite, non exécutée.
- **Passe de finition** (12 arbitrages d’exécution, **à valider**) : 1 recherche (`temp_store` par défaut, `mmap_size` de 128 Mio sur les huit connexions, tri par date sur `messages_fts.rowid`, comptage en parallèle) ; 2 `mmap_size` et écritures plus lentes d’environ 20 % ; 3 analyseur TWCC brut sous `#[cfg(test)]` ; 4 conservation qui supprime réellement, épinglés compris ; 5 page de confidentialité en texte brut ; 6 statut de présence persisté (migration `0014`) ; 7 port de `ufw-rules.sh` et `env_file` facultatif de Docker ; 8 CI par `cargo-deny-action` et Dependabot à 0 ; 9 motif de RUSTSEC-2026-0459 ; 10 `.queue/` supprimé ; 11 entrée du mode sélection et fenêtre de confidentialité ; 12 options de conservation de `rcord-cli admin settings`.
- **Relais et refonte** (10 choix, **à valider**) : 1 cause déduite, jamais reproduite sur un vrai tunnel ; 2 relais WebSocket plutôt que TURN ; 3 média encodé par WebCodecs, en clair sur le serveur (TLS seul) ; 4 bascule automatique après 4 s sans WebRTC ; 5 audio relayé seulement sans chemin WebRTC, file vidéo de 48 Kio ; 6 interface servie par le port de l’API ; 7 palette de la demande et tons dérivés pour 4,5:1 ; 8 écarts imposés par les scénarios existants ; 9 aucun scénario existant modifié ; 10 cinq écrans chargés à la demande.
- **J9** (12 choix ; 1, 2, 5, 6 et 8 validés, **3, 4, 7 et 9 à 12 à valider**) : 1 régénération des codes de secours par un code TOTP seulement ; 2 clé HKDF de `RCORD_TOTP_SECRET`, sinon du secret vocal ; 3 secrets en clair lus puis rechiffrés au démarrage ; 4 normalisation des codes (blancs et tirets) ; 5 sortie `nom=valeur` de `rcord-cli admin purge` ; 6 `MESSAGE_DELETE_BULK` `{ ids, dm_id }` pour les messages privés ; 7 accès à `/metrics` ; 8 service worker minimal ; 9 formulaire unique de connexion et d’inscription ; 10 bandeau « nouveaux messages » ; 11 pastilles de mention, titre de l’administration et barre de la scène sur téléphone ; 12 `strip = "symbols"`.

Prises pendant le jalon J10 (16 novembre 2026), validées intégralement par l’utilisateur le 16 novembre :

1. Un message privé est une salle vocale comme une autre : son `dm_id` tient lieu de `channel_id` au registre, au SFU et au relais (même générateur de snowflakes que les salons, donc sans collision) ; `guild_id` devient facultatif dans l’état vocal, les événements vocaux et le jeton (codé 0). `rcord-voice` n’a changé que pour ce type de jeton.
2. Les changements d’un appel émettent à la fois `VOICE_STATE_UPDATE` (pour que le client réutilise sa voix de salon telle quelle) et `CALL_UPDATE` (état complet de l’appel) : deux événements par changement, vers dix destinataires au plus.
3. Le premier participant qui rejoint ouvre l’appel et fait sonner les autres : « Appeler » est une jonction. `POST /dms/{id}/call/ring` sert à refaire sonner et exige d’être dans l’appel (400 sinon) ; il relance le délai de 45 s et remet l’appel « sans réponse ».
4. Fin sans réponse : au bout de 45 s, si personne n’a répondu et que l’appelant est seul, il est retiré de l’appel (`CALL_ENDED` `unanswered`) ; de même quand tous les sonnés ont refusé (`declined`). Un appel qui a eu une réponse ne fait qu’arrêter la sonnerie des silencieux, et dure jusqu’au dernier départ.
5. Blocage : refusé en 1 à 1 (403) à la jonction, à la sonnerie, à `/voice/state`, `/voice/sfu`, à l’opcode 4 et au relais, comme l’envoi d’un message ; un blocage en cours d’appel coupe l’appel 1 à 1 (`CALL_ENDED` `blocked`, au-delà de la consigne) ; dans un groupe, l’appel reste permis mais les membres qui ont un blocage avec l’appelant ne sonnent pas.
6. Dans un message privé, tout destinataire a d’office le droit `STREAM`.
7. Le délai de 45 s est une constante du protocole (`CALL_RING_TIMEOUT_SECS`) portée par `AppState.call_ring_timeout`, que seuls les tests raccourcissent ; aucune variable d’environnement.
8. Un corps de `/voice/join` incomplet répond désormais 400 (cible absente ou double) au lieu de 422, les trois champs étant facultatifs à la désérialisation ; aucun test existant n’attendait 422.
9. Interface : la modale d’appel entrant est une fenêtre (`role="dialog"`, focus piégé sur la fenêtre elle-même pour qu’un Entrée tapé ailleurs ne décroche pas, `Échap` = Ignorer), affichée hors de la conversation concernée, même en « Ne pas déranger » (sans son ni notification système) ; « Rejoindre » depuis la modale ouvre la conversation. La sonnerie suit la règle des notifications de messages privés (`shouldNotify`), le réglage du son et la connexion au gateway.
10. Interface : la scène d’appel s’affiche en haut de la conversation dès qu’on est dans l’appel, même sans vidéo, avec les contrôles du dock vocal (variante `compact` de `VoiceDock`) ; la scène de guilde ne montre rien pendant un appel privé ; le dock indique « Appel privé ».

Prises pendant le jalon J11 (17 novembre 2026), validées intégralement par l’utilisateur le 17 novembre :

1. Le son de l’écran n’est pas une nouvelle `VideoSource` mais une piste audio de la source `screen` (`track: "audio"` dans `publications` et `subscriptions`, `RelayKind::ScreenAudio` code 4) : `SFU_PUBLICATIONS_MAX` passe de 2 à 3. Le SFU ne le relaie qu’aux spectateurs qui ont à la fois l’abonnement audio et l’abonnement vidéo à cet écran, jamais à un spectateur en sourdine ; le micro coupé (même par un modérateur) de l’émetteur ne coupe pas ce son, qui suit `self_stream`. L’interface s’abonne au son dès qu’elle regarde un écran, et le curseur de volume (0 à 100 %) est toujours présent sur une tuile d’écran, même sans son.
2. Le profil d’émission est annoncé au SFU (`publications.profile`), qui en déduit débits et seuils de la qualité automatique ; côté spectateur, `quality` plafonne une classe de couche (`720p*` → `mid`, `1080p*` et `1440p60` → `high`) et l’interface ne propose plus que « Auto », « 720p » et « Pleine qualité ». Les débits choisis : 500 kbit/s pour la couche basse des profils 60 i/s (à 30 i/s), 3 Mbit/s pour la couche intermédiaire de 1080p60 et 1440p60, 4 Mbit/s pour 720p60.
3. Hystérésis de 15 % et stabilisation de 3 s dans les deux sens (une baisse de débit attend aussi 3 s) ; choix immédiat à la première sélection, à un changement de qualité ou de flux, et quand la couche courante n’est plus reçue.
4. Le maintien de 10 s est porté par le client du spectateur (et par le relais, qui garde les `watch`) ; le serveur retire toujours l’émetteur du salon dès que son gateway tombe, si bien que la liste des participants montre son départ et son retour.
5. Détection de la voix : porte appliquée à une copie de la piste du micro (la piste d’origine sert à l’indicateur de parole), par un worklet (fenêtres de 20 ms) ; porte ouverte faute de mesure récente ; **DTX d’Opus (`usedtx=1`) ajoutée** à la réponse du SFU pour la piste micro, au-delà de la consigne, parce qu’une piste désactivée envoyait encore 3 500 octets en 2 s (contre 145 à 180 avec la DTX).
6. Sonde : route nouvelle `POST /voice/token` (mêmes contrôles que `/voice/sfu`, 6 par minute, 503 sans secret vocal) ; lien d’essai muet, 8 s pour atteindre `connected` ; la sonde ne tourne qu’en mode `sfu` (en pair-à-pair, il n’y a pas de SFU à sonder).
7. Soundboard : ajout réservé à `MANAGE_GUILD` (pas de permission nouvelle) et refusé pendant une exclusion temporaire, suppression par l’auteur ou `MANAGE_GUILD`, compteur commun de 10 envois et suppressions par 10 minutes ; 48 sons par serveur ; durée stricte de 5 000 ms ; formats WAV (PCM ou flottant), MP3 et OGG (Opus, Vorbis) seulement, type déduit des octets et pas de colonne `content_type` (l’extension du nom stocké suffit) ; journal d’audit `sound_create` et `sound_delete`.
8. Routes en plus de la consigne : `GET /guilds/{id}/sounds/{sound_id}/audio` (fichier servi avec en-tête d’autorisation) et `POST /voice/soundboard` (contrôle de l’appel, 403 si muet ou en sourdine, 8 par 20 s), qui diffuse `VOICE_SOUNDBOARD` pour le badge.
9. Dans un appel privé, seuls les six sons intégrés sont jouables (400 pour un `sound_id`) ; ces sons sont synthétisés par le client, sans fichier ; le mélangeur Web Audio n’est créé qu’au premier son joué (la piste émise reste sinon une simple copie de celle du micro).
10. Stéréo : retouche du SDP par le client (`stereo=1;sprop-stereo=1;maxaveragebitrate=96000` dans la réponse pour la seule piste du son de l’écran, `stereo=1` dans l’offre locale pour toutes les sections audio, avec retour à l’offre d’origine si Chrome refuse la retouche).
11. Émetteur vidéo du relais : un seul lecteur `MediaStreamTrackProcessor` par piste, mis en pause plutôt qu’annulé quand la demande s’arrête (correctif d’un blocage de la capture, hors consigne).
12. Tests de l’interface : `npm test` lance `node --test tests/*.test.ts` (Node 24 lit le TypeScript sans outil), sans dépendance nouvelle ; les sons des serveurs ne sont pas ajoutés à l’export RGPD (contenu du serveur, pas donnée du compte).

Prises pendant la passe chrono (17 novembre 2026), **à valider** :

1. L’avis RUSTSEC-2026-0543 (`chrono` non maintenu, aucune version corrigée) est levé en retirant `chrono`, pas en l’ignorant dans `deny.toml` : il ne servait qu’à nommer les dossiers de sauvegarde (`rcord-AAAAMMJJ-HHMMSSmmm`, en UTC, millisecondes tronquées, format inchangé).
2. Remplaçant : `time` 0.3 (déjà dans le graphe par `str0m`, `dimpl` et `rcgen`, version minimale de Rust 1.88, sous le `rust-version` 1.89 du workspace), avec ses seules fonctionnalités par défaut, sans `macros` (une DLL de macro de plus, exposée au blocage 4551) ; `jiff`, l’autre remplaçant proposé par l’avis, aurait ajouté une dépendance.
3. La fonctionnalité `chrono` de sqlx est retirée : aucune requête ne décode de date (colonnes `TEXT`, aucune macro `query!`).

## 9. Défauts et limites connus

Multimédia (J11) :

- Le 1080p60, le 1440p60 et 8 ou 12 Mbit/s n’ont jamais été mesurés en réception avec une vraie source : le scénario partage un `<canvas>` à 60 i/s, dont la couche haute part rarement faute d’estimation de débit suffisante.
- Le son de l’écran n’a été essayé qu’avec un oscillateur injecté dans la page à la place de `getDisplayMedia` ; jamais avec le son d’un onglet, d’une fenêtre ou d’un jeu, jamais à l’oreille ; la stéréo est vérifiée dans le SDP, pas dans le signal décodé.
- La porte de la détection de la voix réagit après une fenêtre de 20 ms : le tout début d’un mot peut être rogné. Par WebRTC, la DTX laisse passer quelques paquets de bruit de confort (145 à 180 octets en 2 s).
- La sonde suppose le SFU joignable au moment où elle appelle `/voice/sfu` : s’il ne l’est pas, le serveur bascule le salon en pair-à-pair, comme avant J11 (le scénario relance le SFU entre deux sondes).
- Pendant le maintien de 10 s, les autres participants voient l’émetteur quitter puis rejoindre le salon. Le client ne distingue pas une micro-coupure d’un départ volontaire ou d’un changement de salon de l’émetteur : dans ces deux cas aussi, la tuile affiche « le flux reprend » pendant 10 s avant de se fermer.
- Soundboard : la liste des sons n’est relue qu’à l’ouverture du panneau (pas d’événement gateway) ; le formulaire d’ajout n’apparaît que si le serveur du salon vocal est le serveur affiché ; dans un appel privé, seuls les sons intégrés.
- Par le relais WebSocket, l’écran reste envoyé à 15 i/s et en 1280 × 720 au plus (1,5 Mbit/s) : les profils à 60 i/s et le choix de qualité ne valent que par le SFU ; seul le son de l’écran passe à l’identique par les deux chemins.
- JavaScript de démarrage : +32,2 kB (475,03 kB, 151,17 kB en gzip, contre 442,83 kB en J10) ; le soundboard n’est pas chargé à la demande.

Gateway :

- Une requête qui envoie un événement de salon entre l’écriture d’un changement de permission et la diffusion de l’événement de ce changement est jugée avec l’ancienne permission ; l’écart dure le temps d’une requête.
- `VOICE_STATE_UPDATE`, `VOICE_MODE_UPDATE` et `VOICE_SPEAKING` restent diffusés à toute la guilde, salon vocal visible ou non.
- Un événement rejoué par `Resume` peut porter une URL signée périmée ; l’interface la renouvelle.

API et persistance :

- Les permissions d’une catégorie ne sont pas héritées par ses salons.
- Compteur de mentions : un acquittement partiel compte un `@here` comme un `@everyone` ; supprimer un message qui mentionnait un rôle ou tout le monde ne retire rien aux compteurs ; un membre qui perd puis retrouve l’accès à un salon garde l’ancien compteur.
- Une URL signée reste utilisable jusqu’à son expiration par qui la détient, même s’il a perdu l’accès au salon entre-temps (deux heures au plus par défaut).
- Les fichiers audio, vidéo et tous les fichiers non reconnus comme image sont stockés tels quels, métadonnées comprises. Les images HEIC et AVIF ne sont pas ré-encodées : elles ne se téléchargent que comme fichiers.
- Une image de plus de 40 millions de pixels est refusée. Un WebP ré-encodé sans perte peut dépasser la taille du fichier envoyé.
- Quotas de stockage (J5) : par utilisateur seulement, pas de quota global de l’instance ; contrôle sur la taille reçue, avant ré-encodage ; avatars et miniatures non comptés.
- Les miniatures passent par la limite de débit par adresse IP (120 requêtes en rafale) : un salon très chargé en images se charge par vagues.
- Les mentions de salon `<#id>` ne sont pas vérifiées par le serveur.
- Dix tentatives de connexion en cinq minutes bloquent ce nom d’utilisateur, titulaire compris. L’inscription n’a pas de limite propre.
- Les invitations expirées ou épuisées restent en base tant qu’elles ne sont pas révoquées.
- Aucun plafond sur le nombre de salons d’une guilde.

Sécurité :

- Avis RUSTSEC-2026-0459 ouvert (section 8, choix 18 de J6) : sqlx 0.9 exige de porter le `rust-version` du workspace de 1.89 à 1.94.
- `Cargo.lock` liste encore `sqlx-mysql`, `sqlx-postgres` et `rsa` 0.9.10 (avis RUSTSEC-2023-0071), tirés par les fonctionnalités facultatives de sqlx, sans qu’ils soient dans le graphe résolu que lit cargo-deny (`cargo tree -i rsa --workspace --all-features --target all -e all` vide). Ce n’est pas bloquant tant qu’aucune fonctionnalité MySQL ou PostgreSQL de sqlx n’est activée.
- Les codes de secours sont des empreintes SHA-256 sans sel.
- Limites de débit en mémoire du processus, perdues au redémarrage.
- L’export est construit en mémoire et ne contient pas les fichiers eux-mêmes.
- La CSP de l’interface admet les images `https:` saisies par les utilisateurs.
- L’interface n’a été vérifiée sous la CSP de production que sur les parcours du scénario de J6 (connexion, réglages, sécurité) ; les scénarios de J2 à J5, qui couvrent la messagerie, la voix, la vidéo et la modération, tournent sans CSP.
- `rcord-loadtest` (J8) inscrit 12 comptes par `setup` et leur répartit ses connexions gateway : toutes ses requêtes viennent d’une adresse et passent par le seau général (rafale de 120, 20 par seconde) et celui des messages ; à 200 connexions, 161 raccordements sont d’abord refusés par 429 puis retentés.
- Un `RCORD_VOICE_CONTROL_ADDR` par nom est résolu à chaque connexion et toutes les adresses obtenues sont essayées dans les 800 ms du délai : un nom dont la première adresse ne répond pas peut faire croire le SFU injoignable (vu en test sous Windows, où `localhost` donne d’abord `::1`).
- En `RUST_LOG=debug`, sqlx journalise le texte des requêtes SQL (sans les valeurs liées) ; vérifié sans secret dans le scénario.
- Rien du déploiement n’a tourné : unités systemd (dont le filtre `@system-service`), Caddy, TLS 1.3, HTTP/3, ufw, minuteur de sauvegarde, `install-pi.sh`, image Docker, compilation croisée.

Voix :

- Le chiffrement du média est de saut en saut : le SFU déchiffre et rechiffre chaque trame et pourrait l’écouter.
- Le canal de contrôle serveur ↔ SFU est authentifié mais pas chiffré ; il porte les SDP (identifiants ICE, empreintes DTLS). Il doit rester sur la boucle locale ou un réseau privé.
- Un seul candidat annoncé par le SFU (IPv4 ou IPv6, jamais les deux) ; IPv6 jamais essayé ; pas de TURN (F-VOICE-10). Depuis la refonte, quand l’UDP est bloqué, le son et l’image passent par le relais WebSocket du serveur (navigateurs dotés de WebCodecs seulement).
- Les sessions du SFU vivent en mémoire : un redémarrage de `rcord-voice` coupe les appels ; les navigateurs s’en aperçoivent quand l’ICE échoue, puis refont `/voice/join` (trois reprises au plus).
- Un salon basculé en `p2p` y reste jusqu’à ce qu’il soit vide, même si le SFU revient.
- En pair-à-pair, `server_mute` et `server_deaf` ne sont appliqués que par les clients.
- Les notifications `STATE` et `DISCONNECT` vers un SFU injoignable sont perdues (journalisées).
- Le volume au-delà de 100 % (passage par un `GainNode`) n’a été vérifié ni à l’oreille ni par une mesure dans Chrome, dans aucun des deux modes.
- Le choix de la sortie dépend de `setSinkId` (éléments audio et `AudioContext`) : sans lui, la liste est désactivée. Le retour local du test du micro peut produire de l’écho sans casque.
- Un `POST /voice/join` sans connexion gateway est retiré au bout de 60 à 90 secondes.
- Mesures du jalon J3 sur le Pi (coût du chiffrement, latence de bout en bout) jamais faites : le banc n’a tourné que sur le PC de développement.
- La compilation de `aws-lc-sys` pour le Pi (`aarch64-unknown-linux-gnu` par `cross`) n’a jamais été tentée : le choix de `rust-crypto` plutôt que `wincrypto` repose sur ce point non prouvé.

Appels privés (J10) :

- Jamais essayé dans Chrome par le SFU (seulement par `e2e_dm_calls`, avec des clients `str0m`), ni entre deux machines, ni à travers un vrai tunnel ; dans Chrome, la voix est passée en pair-à-pair direct, et la vidéo, en mode pair-à-pair, ne peut passer que par le relais WebSocket (chemin déduit, `data-route` non relevé).
- La sonnerie et la notification système n’ont jamais été entendues ni vues : le scénario vérifie seulement la décision (« sonnerie coupée » en « Ne pas déranger »).
- Les appels ne vivent qu’en mémoire : un redémarrage du serveur les efface sans `CALL_ENDED` ; un client rétabli relit `READY.calls`.
- Les destinataires d’un message privé sont gardés par le registre au premier appel et jamais oubliés (une entrée par conversation qui a connu un appel) ; ils supposent des groupes figés, ce qui reste vrai tant que F-SOC-04 n’existe pas.
- Pendant une ré-entrée automatique (reprise du gateway, bascule de mode), la scène d’appel cède un instant la place à la bannière « Appel en cours ».
- La modale globale ne présente qu’un appel entrant à la fois ; un destinataire hors ligne n’est pas prévenu (pas de notification poussée).

Vidéo (J4) :

- H.264 est négocié par le SFU mais jamais exercé : tous les tests et le scénario Chrome passent par VP8.
- 6 Mbit/s n’est qu’un plafond configuré ; avec les sources factices, le débit reçu est resté sous 1 Mbit/s, et la cadence décodée à 19 ou 20 i/s (jamais 30 mesurés). Aucune mesure sur le Pi, entre deux machines ni sur un vrai réseau ; le coût CPU du SRTP vidéo dans le SFU n’a pas été mesuré.
- Chrome n’active la couche `high` qu’une fois son estimation de débit montant suffisante ; en mode `auto`, un spectateur commence sur la couche que donne 1 000 kbit/s (`low`). Dans Chrome, le mode `auto` n’a jamais choisi `high` (estimations relevées entre 1 091 et 1 718 kbit/s).
- Pas de vidéo directe en pair-à-pair : depuis la refonte, elle passe par le relais WebSocket du serveur, en une seule qualité.
- Le chiffrement reste de saut en saut pour la vidéo comme pour l’audio : le SFU déchiffre chaque image.
- L’analyseur TWCC brut n’existe plus que dans les tests (`twcc/feedback.rs`, `#[cfg(test)]`) ; `bandwidth::BandwidthEstimator::observe_packet` n’a de ce fait plus d’appelant hors tests.

Modération et administration (J5) :

- Une exclusion temporaire se termine sans événement : le serveur compare `communication_disabled_until` à l’heure courante ; un client qui garde l’échéance en mémoire doit la réévaluer lui-même.
- Les signalements n’ont pas d’événement gateway : un modérateur ne les voit qu’en rouvrant l’onglet.
- Une entrée du journal d’audit qui ne peut pas être écrite (erreur SQLite) est perdue, seulement journalisée par le serveur.
- Les destinataires de `GUILD_BAN_*` et `AUDIT_LOG_ENTRY_CREATE` sont calculés à l’envoi : quelqu’un qui reçoit `VIEW_AUDIT_LOG` après coup ne voit les entrées antérieures qu’en rechargeant le journal.
- Sauvegarde : l’instantané de la base précède l’archive des fichiers ; un fichier supprimé entre les deux manque à l’archive alors que l’instantané le cite encore (il est alors servi en 404 après restauration), un fichier ajouté entre les deux s’y trouve en trop (la purge le retire après restauration). Pas de sauvegarde d’une base en mémoire (`VACUUM INTO` y écrit en mémoire) : la route répond 500. Restauration hors ligne seulement, par le CLI ; minuteur systemd quotidien et `backup.sh` écrits en J6, jamais exécutés.
- Aucun tableau de bord Grafana.
- Un administrateur ne peut pas supprimer le compte d’un autre, seulement le désactiver, révoquer ses sessions, changer son quota ou son mot de passe.
- Le signal `SESSIONS_REVOKED` ne vaut que pour les connexions du même processus `rcord-server` (un seul serveur par instance).
- La mémoire du processus n’est mesurée que sous Linux (`/proc`).

Interface, bureau, exploitation :

- Notifications : celles du navigateur seulement, après autorisation donnée dans le panneau de réglages (réglages par serveur et par salon et « Ne pas déranger » faits en J7).
- Un salon jamais lu affiche le séparateur « Nouveaux messages » avant le premier message chargé.
- Un `@nom` resté en texte brut dans un ancien message n’est plus rendu en pastille : seuls les jetons résolus le sont.
- Les salons se réordonnent par boutons « monter » et « descendre », pas par glisser-déposer.
- L’icône d’un serveur est une URL saisie, pas un fichier envoyé.
- Les aperçus de liens n’interrogent pas le site : carte avec l’hôte et le chemin, ou l’image elle-même quand l’URL finit par une extension d’image.
- `rcord-desktop` n’est pas une application Tauri.
- `rcord-client-core` et le CLI ne couvrent ni les membres, ni les pièces jointes, ni `POST /voice/leave`, ni aucune route sociale, de J1 ou de J2 ; ils lisent les nouveaux champs des messages mais n’en font rien. Depuis J7, ils couvrent la modération, le compte, les sessions, l’export et les réglages.
- Scripts de déploiement, Docker et protocole de mesure jamais essayés sur la cible ; `rcord-loadtest` lancé contre un serveur et un SFU réels en J8, sur le poste Windows seulement.
- Le profil `release-pi` n’est utilisé par aucun script ; `Dockerfile.arm64` compile pour l’architecture de l’hôte.

Depuis J7 :

- Pas d’application de bureau : Tauri désactivé (section 8), donc ni raccourci global d’appuyer-pour-parler, ni notifications natives, ni démarrage avec le système.
- Pas de réglage de notifications pour un salon vocal, une catégorie ou un message privé particulier ; dans l’interface, le réglage par salon ne se fait que sur le salon texte ouvert.
- L’appuyer-pour-parler ne marche que fenêtre au premier plan (pas de raccourci global) ; il n’a été mesuré qu’en pair-à-pair.
- File hors ligne : l’envoi après une reprise `RESUMED` et la file d’un message privé ne sont pas mesurés ; un ancien message identique postérieur au point de repère pourrait être pris pour la copie déjà arrivée ; les pièces jointes d’un message annulé restent en attente jusqu’à la purge.
- Pas de choix de langue ; les textes ne sont pas regroupés dans un catalogue (N-UX-04).
- Les erreurs du serveur s’affichent par un message français générique selon le code HTTP : le détail du serveur (en anglais) n’est plus montré.
- Réglages de notifications d’un serveur quitté ou d’un salon supprimé gardés en base, masqués.
- Contrastes, cibles tactiles et accessibilité mesurés dans Chrome sans interface seulement : jamais avec un vrai lecteur d’écran, un vrai téléphone, Firefox ni Safari ; son et notification du système comptés par instrumentation de la page, jamais entendus ni vus.

Mesures (J8) :

- Toutes les mesures sont faites sur le poste Windows, en boucle locale ; aucune sur le Pi, aucune entre deux machines, aucune sur un vrai réseau. Les cibles de processeur du Pi restent sans valeur.
- Recherche (corrigée à la passe de finition) : un terme présent dans la moitié des 100 000 messages répond en 44 ms de médiane et 48 ms au p95 par pertinence, 18 et 20 ms par date (213 et 450 ms en J8). Le tri par pertinence calcule encore le score de toutes les correspondances ; à mesurer sur le Pi. Les lectures d’historique restent bimodales (p50 vers 1,5 ms, p95 vers 7 ms), cause non cherchée.
- Après la fermeture des 200 connexions gateway, `rcord-server` garde environ 80 Mio de working set (11 Mio au repos avant la charge).
- Les latences des lectures REST sont bimodales (environ 2 ms et 6 à 7 ms), même serveur peu chargé ; le p99 du raccordement gateway monte à 511 ms à 200 connexions, en même temps que les refus 429 du seau par adresse ; aucune des deux causes n’a été recherchée.
- La latence vocale bouche-à-oreille, le partage d’écran à 6 Mbit/s et 30 images par seconde, trois salons vocaux simultanés et la comparaison avec Discord n’ont pas été mesurés.
- `rcord-loadtest voice` lie ses clients `str0m` à `127.0.0.1:0` et n’annonce que ce candidat : il ne joint qu’un SFU de la même machine, et sur le Pi il faudra le lancer sur le Pi lui-même (son coût s’ajoute alors à la charge mesurée). `cross-build.sh` ne compile pas `rcord-loadtest`.
- Passe de finition, limites connues : la purge de conservation prévient les clients connectés depuis J9, sauf lancée par `rcord-cli admin purge` ; `mmap_size` vaut 128 Mio par défaut (réglable depuis J9 par `RCORD_DB_MMAP_MB`) : au-delà, la base repasse par des lectures ordinaires et le ralentissement de la section 8 peut revenir sur une très grosse base ; les écritures sont plus lentes d’environ 20 % avec `mmap` (test A/B du banc : `messages::create` 437 µs avec, 346 à 373 µs sans ; livraison gateway de la campagne `m3` 20 à 35 % au-dessus de J8), cibles toujours tenues d’un facteur dix ; `docker compose config` jamais exécuté (Docker absent du poste) ; résultat de la CI GitHub jamais relevé (dépôt privé, `gh` absent) ; dans le scénario Chrome, le refus 429 de la suppression groupée est simulé par interception, et l’effacement par durée de conservation n’est exercé que par les tests Rust (`e2e_release`, `release_tests`).

Relais média et refonte (branche `refonte-ui`) :

- Jamais essayé à travers un vrai tunnel ni entre deux machines : le scénario du relais coupe l’UDP dans Chrome sur un seul poste. La cause du défaut signalé est déduite (section 8).
- Chrome seulement ; Firefox et Safari jamais essayés (WebCodecs audio requis). L’annulation d’écho du navigateur n’a pas été vérifiée sur le son relayé, joué par un `AudioContext`.
- Le média relayé traverse `rcord-server` en clair (TLS seulement en HTTPS) ; il compte dans le processeur et la bande passante du serveur, jamais mesurés sur le Pi.
- (Corrigé en J11 pour un salon en mode `sfu` : une sonde toutes les 45 s ramène le client vers le SFU dès que l’UDP revient.) Dans un salon en pair-à-pair, un client passé par le relais y reste jusqu’à sa prochaine entrée dans le salon.
- Une seule qualité vidéo par le relais (15 i/s, 1280 × 720 au plus pour l’écran) ; le choix de qualité de réception est désactivé sur un flux relayé.
- Le placement du curseur par `Ctrl+F` est vérifié ; qu’il laisse la recherche du navigateur à l’accueil ne l’est que par lecture du code.

Jalon J9 :

- `/metrics` s’ouvre sans jeton aux clients de la boucle locale ; un redirecteur installé sur la même machine qui n’ajoute pas `X-Forwarded-For` (redirection de ports de VS Code, `ssh -L`) fait passer tout client distant pour local : à travers un tel tunnel, `/metrics` reste lisible (signalé dans `guide-admin.md`).
- Sans `RCORD_TOTP_SECRET` ni `RCORD_VOICE_TOKEN_SECRET`, les secrets TOTP restent en clair. Changer la valeur dont la clé principale est dérivée sans garder l’ancienne dans l’autre variable rend la double authentification illisible (connexion par code de secours ou réinitialisation par l’administrateur).
- `rcord-cli admin purge` n’annonce pas les messages expirés aux clients connectés.
- Service worker et installation seulement en HTTPS ou en boucle locale : une instance ouverte en `http://192.168.…` n’est ni installable ni dotée de la page hors ligne.
- Jamais essayé dans un vrai Microsoft Edge (seul Chrome sans interface a tourné), ni dans Firefox, Safari ou sur un vrai téléphone ; aucune installation de la PWA faite à la main.
- Modifications du `Caddyfile` (cache de `sw.js` et du manifeste, `>Content-Type` différé, CSP élargie) jamais exécutées : Caddy absent du poste.
- La branche « message privé » de `applyBulkDelete` n’a tourné dans aucun navigateur ; seul `e2e_hardening` vérifie l’événement côté serveur.
- `cargo deny check` non relancé en J9 (outil absent du poste) ; analyse à la main de `deny.toml` seulement.
- Le correctif du bandeau couvre l’état reproduit (salon entièrement non lu) ; un autre état qui recouvrirait encore l’icône n’est pas exclu.
- Les icônes PNG et ICO sont des fichiers produits et versionnés : après une modification du dessin dans `scripts/icons.mjs`, relancer `npm run icons`.

## 10. Vérifications

Contrôles de la passe chrono, le 17 novembre 2026, sur l’arbre de travail de cette passe (non committé), sous les règles contre les fuites de mémoire (section 12, point 16) :

| Contrôle (chrono) | Dernier résultat | Remarque |
| --- | --- | --- |
| `cargo tree -i chrono --workspace --all-features --target all -e all` | aucun paquet `chrono` | `Cargo.lock` : retraits seulement (`chrono`, `iana-time-zone`, `iana-time-zone-haiku`, `android_system_properties`, `windows-core`, `windows-implement`, `windows-interface`, `windows-result`, `windows-strings`, entrées `chrono` de sqlx), `time` ajouté à `rcord-server`, aucune version changée, pas de `cargo update` |
| `cargo deny check advisories` | **non lancé** | `cargo-deny` absent du poste. Substitut : la base RustSec locale (`~/.cargo/advisory-dbs`, jusqu’à RUSTSEC-2026-0522, donc sans la 0543) comparée à `Cargo.lock` par un script : RUSTSEC-2026-0459 (ignoré par `deny.toml`) et `rsa` 0.9.10, hors du graphe résolu (section 9). Seul le job `audit` de GitHub le prouvera |
| Test ciblé | `cargo test -p rcord-server --lib maintenance -- --test-threads=2` : 4 sur 4 | dont `backup_stamps_are_utc_with_truncated_milliseconds`, valeur attendue (`20231114-221320123`) recalculée par Python |
| `cargo clippy --workspace --all-targets -- -D warnings` | passe, aucun avertissement | lancé avant que rustfmt ne replie une instruction du test (espaces seulement) |
| Formatage | `cargo fmt --all` puis `cargo fmt --all -- --check` : sortie 0 | `cargo fmt --all -- --check` a d’abord relevé ce repli |
| `cargo test --workspace --no-fail-fast -- --test-threads=4` | **465 passés, 0 échec** | 453 à la troisième passe complète, l’exécutable de test de `rcord-loadtest` refusé (4551) ; ses 12 tests passés ensuite par `cargo test --workspace --bin rcord-loadtest -- --test-threads=4`. Neuf cibles refusées au moins une fois (`rcord-cli` lib et bin, `rcord-desktop`, `rcord-loadtest`, `rcord-server` lib, `e2e_consolidation`, `e2e_moderation_admin`, `e2e_soundboard`, `e2e_voice_relay`), levées en touchant la date de leur source ; `rcord-loadtest` accepté à la septième réédition de liens. Pour une cible refusée, Cargo écrit `error: test failed`, puis `Caused by:`, la ligne « could not execute process … (never executed) » et, juste après, le message 4551 (quatre lignes après `error: test failed`) |
| Interface, `npm test`, scénario Chrome | **non relancés** | aucun fichier de l’interface touché |

Contrôles du jalon J11, le 17 novembre 2026, sur l’arbre de travail final de J11 (non committé), sous les règles contre les fuites de mémoire (aucune tâche de fond, aucune copie du projet hors dépôt, tests ciblés pendant le travail, Clippy et la suite complète une seule fois à la fin, une seule instance de Chrome par passage, processus tués dans un `finally`, données du serveur d’essai supprimées aussitôt) :

| Contrôle (J11) | Dernier résultat | Remarque |
| --- | --- | --- |
| Formatage | `cargo fmt --all` puis `cargo fmt --all -- --check` : sortie 0 | |
| `cargo clippy --workspace --all-targets -- -D warnings` | passe, aucun avertissement | deux passes : la première a relevé `question_mark` dans `storage/media.rs` (une ligne, corrigée), la seconde est propre ; relancé sur l’arbre final après la validation, sans avertissement |
| `cargo test --workspace --no-fail-fast -- --test-threads=4` | **464 passés, 0 échec**, 33 suites | sur l’arbre final, après la validation des choix, aucun blocage 4551 ; une première passe complète, avant les retouches demandées par l’advisor, donnait 463. Répartition : `rcord-cli` 6, `rcord-client-core` 42, `rcord-db` 69, `rcord-desktop` 4, `rcord-loadtest` 12, `rcord-proto` 56, `rcord-server` (unitaires) 150, `e2e_consolidation` 10, `e2e_dm_calls` 3, `e2e_hardening` 5, `e2e_messaging` 7, `e2e_moderation_admin` 8, `e2e_mvp` 4, `e2e_release` 3, `e2e_security` 5, `e2e_social` 7, `e2e_soundboard` 3, `e2e_stream_sfu` 2, `e2e_ux_preferences` 2, `e2e_voice_relay` 5, `e2e_voice_sfu` 7, `rcord-voice` 54 |
| Tests ciblés pendant le jalon | `rcord-voice --lib` 54 sur 54 ; `rcord-db` migrations et soundboard 8 sur 8 ; `rcord-proto` 56 sur 56 ; `rcord-server --lib` (relais, médias, sons, voix, audit) 39 sur 39 ; `e2e_soundboard` 3 et `e2e_voice_relay` 5 au premier passage | `--test-threads=2` |
| `cargo deny check` | **non relancé** | `cargo-deny` absent du poste ; `Cargo.lock` inchangé |
| Interface : `tsc --noEmit`, `svelte-check --fail-on-warnings`, `vite build`, `npm test` | 0 erreur ; 0 erreur et 0 avertissement sur 156 fichiers ; sans avertissement, JavaScript de démarrage 475,03 kB (151,17 kB en gzip) sur l’arbre final, 474,36 kB avant les retouches de l’advisor, CSS 128,85 kB (19,96 kB) ; `node --test` 10 sur 10 (porte, maintien, SDP, sons intégrés) | dans `apps/desktop/ui` même |
| Scénario Chrome de J11 (`puppeteer-core`, hors dépôt, une instance, trois contextes isolés) contre les vrais `rcord-server.exe` et `rcord-voice.exe` release, interface servie par `RCORD_UI_DIR`, micro factice lisant une tonalité continue (`--use-file-for-fake-audio-capture`), `getDisplayMedia` remplacé dans la page par un `<canvas>` à 60 i/s et un oscillateur | **59 sur 59**, trois passages de suite après le correctif, le dernier sur l’arbre final | phase relais (SFU annoncé sur `127.0.0.1`) : relais choisi par les trois, 5 profils, indicateur et coupure VAD (0 trame Opus relayée en 2 s sous le seuil, 100 au-dessus), soundboard (6 sons intégrés, badge chez bob et carol, son mélangé malgré la porte fermée : 120 trames, porte refermée ensuite, badge effacé), son de serveur envoyé par l’interface (durée 800 ms relue par l’API), joué puis supprimé, partage avec son (contraintes sans traitement), curseur de volume retenu, qualités Auto/720p/Pleine qualité, son de l’écran relayé à bob (101 trames en 2 s) et jamais à carol ; sondes `POST /voice/token` relevées (45,0 s entre deux sondes au dernier passage), SFU relancé sur `192.168.1.127` dans une fenêtre sans sonde, trois clients revenus seuls en liaison directe, salon resté en SFU ; par le SFU : son de l’écran relayé à bob et pas à carol, publication audio d’alice, stéréo à 96 kbit/s dans le SDP, offre stéréo de bob acceptée, profil 1080p60 vu par le SFU, couches `[[30, 500000], [60, 3000000], [60, 8000000]]`, piste micro désactivée et DTX active (180 octets en 2 s contre 7 930) ; gateway d’alice fermé de force : tuile de bob en attente, reprise seule, images décodées de nouveau, aucune carte « Regarder » ; arrêt explicite qui ferme la tuile ; aucune erreur JavaScript ni violation de CSP. Passages précédents : 13 sur 14 (soundboard en boucle d’effet, corrigé), 54 sur 55 (débit d’une piste désactivée : DTX ajoutée), 57 sur 57, puis, une fois le scénario porté à 59 contrôles, 58 sur 59 trois fois et 59 sur 59 deux fois sur cinq passages (images d’alice bloquées après la micro-coupure : capture d’écran arrêtée par des `VideoFrame` jamais fermées du relais vidéo, mesuré par un scénario de diagnostic : 1 image envoyée par le nouveau lien ; corrigé par `TrackReader`, l’avertissement de Chrome a disparu). Le dernier passage tourne sur les binaires release et le `dist` de l’arbre final |
| Après la passe complète, sur les remarques de l’advisor : test SFU du profil 1080p60 et du son de l’écran, resynchronisation du lien adopté par la sonde, `require_not_timed_out` à l’envoi d’un son | `cargo test -p rcord-server --test e2e_stream_sfu --test e2e_soundboard -- --test-threads=2` 2 et 3 sur 3 ; `cargo clippy -p rcord-server --all-targets -- -D warnings` sans avertissement ; `cargo fmt --all -- --check` sortie 0 ; `tsc` 0 erreur, `svelte-check` 0 sur 156 fichiers, `npm test` 10 sur 10, `vite build` (475,03 kB, 151,17 kB en gzip) ; scénario Chrome 59 sur 59 | la passe complète finale (464) et Clippy les incluent |
| Scénarios J4 à J10, de la finition et du relais | **non rejoués** | consigne de J11 |

Contrôles du jalon J10, le 16 novembre 2026, sur l’arbre de travail final de J10 (non committé), sous les mêmes règles contre les fuites de mémoire (aucune tâche de fond, aucune copie du projet hors dépôt, tests ciblés pendant le travail, Clippy et la suite complète une seule fois à la fin, une seule instance de Chrome par passage, processus tués dans un `finally`, données du serveur d’essai supprimées aussitôt) :

| Contrôle (J10) | Dernier résultat | Remarque |
| --- | --- | --- |
| Formatage | `cargo fmt --all` puis `cargo fmt --all -- --check` : sortie 0 | |
| `cargo clippy --workspace --all-targets -- -D warnings` | passe, aucun avertissement | une passe complète à la fin ; elle a d’abord relevé `byte_char_slices` dans `e2e_dm_calls.rs` (corrigé en `*b"LMH"`), puis passé |
| `cargo test --workspace --no-fail-fast -- --test-threads=4` | **443 passés, 0 échec**, 32 suites | une seule fois, à la fin, aucun blocage 4551. Répartition : `rcord-cli` 6, `rcord-client-core` 42, `rcord-db` 67, `rcord-desktop` 4, `rcord-loadtest` 12, `rcord-proto` 53, `rcord-server` (unitaires) 145, `e2e_consolidation` 10, `e2e_dm_calls` 3, `e2e_hardening` 5, `e2e_messaging` 7, `e2e_moderation_admin` 8, `e2e_mvp` 4, `e2e_release` 3, `e2e_security` 5, `e2e_social` 7, `e2e_stream_sfu` 1, `e2e_ux_preferences` 2, `e2e_voice_relay` 4, `e2e_voice_sfu` 7, `rcord-voice` 48 |
| Tests ciblés pendant le jalon | `rcord-proto` 53 sur 53 ; `rcord-server --lib` 145 sur 145 ; `e2e_mvp` 4, `e2e_stream_sfu` 1, `e2e_voice_relay` 4, `e2e_voice_sfu` 7 (voix existante après le passage à `guild_id` facultatif) ; `e2e_dm_calls` 3 sur 3 au premier passage | `--test-threads=2` |
| `cargo deny check` | **non relancé** | `cargo-deny` absent du poste ; `Cargo.lock` inchangé |
| Interface : `tsc --noEmit`, `svelte-check --fail-on-warnings`, `vite build` | 0 erreur ; 0 erreur et 0 avertissement sur 150 fichiers ; sans avertissement, JavaScript de démarrage 442,83 kB (141,05 kB en gzip), CSS 125,75 kB (19,47 kB) | dans `apps/desktop/ui` même |
| Scénario Chrome de J10 (`puppeteer-core`, hors dépôt, une instance, trois contextes isolés) contre le vrai `rcord-server.exe` (debug), interface servie par `RCORD_UI_DIR`, SFU injoignable (`RCORD_VOICE_CONTROL_ADDR=127.0.0.1:1`) | **59 sur 59** | appel 1 à 1 (boutons, scène, modale accessible, indicateur, anneau de parole, caméra et écran affichés, raccrocher, avis de fin), groupe (sonnerie de deux membres, refus par `Échap` puis par « Ignorer », fin `declined`), appel vidéo et réponse en vidéo, voix de guilde, scène de guilde, bascules guilde → appel privé et appel privé → guilde, « Ne pas déranger », 375 px, CSP, erreurs JavaScript. Passages précédents sur des états intermédiaires : 14 sur 21 (défaut trouvé : « Rejoindre » depuis la modale lisait sa propriété après son démontage, corrigé), 43 sur 44, 0 sur 3, 54 sur 55, 55 sur 56 et 58 sur 59 (scénario : rechargement de Puppeteer en émulation mobile, ouverture en mode guilde une fois Alice propriétaire d’un serveur, clic avant la connexion) |
| Après la passe complète : caméra par le relais ajoutée à `e2e_dm_calls` | `cargo test -p rcord-server --test e2e_dm_calls -- --test-threads=2` 3 sur 3 ; `cargo clippy -p rcord-server --tests -- -D warnings` sans avertissement ; `cargo fmt --all -- --check` sortie 0 | la passe workspace (443) précède ce seul changement |
| Scénarios J4 à J9, de la finition et du relais | **non rejoués** | consigne de J10 |

Contraintes de la machine Windows :

- `cargo test --workspace` se lance directement sur cette machine à la fin de chaque passe (autorisé par l’utilisateur le 11 novembre).
- **Blocage 4551.** La stratégie de contrôle d’application bloque au hasard des binaires fraîchement liés (« Une stratégie de contrôle d’application a bloqué ce fichier »). Un binaire qui a passé une fois continue de passer ; un binaire bloqué le reste tant qu’il n’est pas relié. Ce qui marche, sans toucher à aucun réglage de sécurité : supprimer seulement l’exécutable refusé dans `target/debug/deps` (artefact de compilation), que Cargo relie seul au passage suivant ; à défaut, changer la date de modification du fichier source de la cible bloquée (aucun changement de contenu, `git status` reste propre), ce qui fait relier aussi tous ses dépendants (changer la date de `main.rs` ou de `lib.rs` relie aussi les exécutables des tests d’intégration), qui peuvent être refusés à leur tour : ne toucher que les cibles bloquées. Un script de compilation refusé se lève par `cargo clean [--release] -p <crate>`. Un exécutable refusé sous Node (`spawn UNKNOWN`) peut passer depuis PowerShell ou au lancement suivant ; copier un exécutable déjà accepté dans un autre dossier n’a jamais été refusé. Relancer ensuite la suite complète avec `--no-fail-fast`. Un blocage n’est jamais un échec de test, et ne se rapporte pas comme tel. Incidents de J2 à J8 : section 10 de l’archive.
- **Macro procédurale bloquée.** En J3, la DLL fraîchement liée de `serde_derive` (crate du registre, sans source à toucher) a été refusée ; le symptôme était trompeur : « can't find crate for `serde` » avant d’afficher l’erreur 4551. Remède sans toucher à la sécurité : `cargo clean -p serde_derive` puis recompiler, ce qui relie la DLL (un essai a suffi).
- **`cargo-fmt.exe`.** Refusé du soir du 11 novembre jusqu’à J9 sans pouvoir être relié, de nouveau accepté en J9 (`cargo fmt --all` passe aussi en J10 et J11). S’il est de nouveau refusé, formater et vérifier en lançant `rustfmt --edition 2021 [--check]` sur le `src_path` de chaque cible de `cargo metadata --no-deps --format-version 1`.
- Chrome est installé dans `C:\Program Files\Google\Chrome\Application\chrome.exe`. Une image déjà affichée n’est pas redemandée au serveur quand on lui réaffecte la même URL : pour éprouver un lien expiré, il faut une URL différente.
- Python 3.13 est disponible avec `sqlite3` et FTS5.

Workflow `.github/workflows/ci.yml` : `cargo fmt --check`, `cargo clippy`, `cargo test --workspace --all-targets`, puis cargo-deny et l’audit RustSec, bloquants depuis J6 (l’audit ignore RUSTSEC-2026-0459 comme `deny.toml`) ; relevé une fois par l’utilisateur le 17 novembre : job `audit` en échec sur RUSTSEC-2026-0543 (`chrono` non maintenu), corrigé par la passe chrono, à relever de nouveau après la poussée. Il ne vérifie pas l’interface. `.github/dependabot.yml` (J6) propose chaque mois les mises à jour Cargo, npm et des actions.

## 11. Prochaines étapes

L’ordre suit les jalons du cahier des charges 2.0 (section 11) ; le contenu exact de chaque jalon y est listé par identifiant d’exigence.

La file nocturne J4 à J8, la passe de finition, le relais média et la refonte de l’interface sont terminés ; les deux derniers sont fusionnés sur `main` sans essai réel à travers un tunnel. J9 et J10 sont committés et poussés sur `origin/main`, les dix choix de J10 validés. Restent, dans cet ordre :

1. Valider les trois choix de la passe chrono (section 8), la committer et la pousser, puis relever le job `audit` de GitHub Actions (`cargo deny check advisories`) : il échouait sur RUSTSEC-2026-0543 et `cargo-deny` n’est pas installé sur le poste. Relever aussi le job `rust` (formatage, Clippy, tests, `cargo deny check bans licenses sources`) du même passage.
2. Essayer le son d’un vrai onglet ou d’un jeu, le 1080p60 et le 1440p60 avec une vraie source entre deux postes, le soundboard et la sonde à travers un vrai tunnel. Puis essayer un appel privé entre deux postes, par le SFU et à travers le tunnel (interface servie par `RCORD_UI_DIR`). Puis faire valider les points 3, 4, 7 et 9 à 12 du bloc de J9 de la section 8, et essayer l’installation de la PWA et la connexion avec double authentification dans un vrai Microsoft Edge (et sur un vrai téléphone).
3. Faire essayer `main` par l’utilisateur avec un second poste à travers le tunnel (interface servie par `RCORD_UI_DIR`, un seul port partagé ; le badge « Relais serveur » du dock confirme le relais), faire valider la refonte et le bloc « Relais et refonte » de la section 8.
4. Faire valider les arbitrages d’exécution de la passe de finition (section 8, bloc « Passe de finition ») : `mmap_size` à 128 Mio, purge de conservation sans événement et messages épinglés compris, analyseur TWCC gardé sous `#[cfg(test)]`, CI et Dependabot. Les 75 choix de J4 à J8 sont validés, dont Tauri désactivé.
5. Exécuter `docker compose config` sur une machine qui a Docker.
6. **Déploiement réel sur le Pi** : compilation croisée (`cross-build.sh`, dont `aws-lc-sys` pour `aarch64`, jamais tentée), `install-pi.sh` ou `deploy-pi.sh`, Caddy et TLS, systemd et son durcissement, ufw (port média lu dans `RCORD_VOICE_PUBLIC_PORT` depuis la passe de finition), minuteur de sauvegarde et restauration, mémoire du processus lue dans `/proc` ; corriger ce que l’exécution révélera.
7. **Mesures sur le Pi** (`docs/benchmarks.md`, section 10.1) : refaire toute la campagne de J8 (`setup` et `seed` sur le Pi, puis le fichier `--state` copié sur le poste de mesure ; `rest` et la diffusion à 100 et 200 connexions depuis un autre poste du réseau local ; salons vocaux de 6 et 10 participants et trois salons de 5 sur le Pi lui-même tant que `rcord-loadtest voice` lie ses clients à `127.0.0.1`, ou après lui avoir appris à se lier à une adresse du réseau local), processeur et mémoire des deux binaires, bancs Criterion, redémarrage après une coupure de courant, première page servie par Caddy sur le réseau local ; latence bouche-à-oreille entre deux PC ; partage d’écran à 720p30 et 1080p30, 6 Mbit/s, 5 spectateurs ; réseau dégradé par `netem.sh`.
8. Comparaison avec Discord selon le protocole du cahier (deux PC, même réseau, même casque, 20 mesures par configuration), puis essai d’une semaine avec un groupe réel et démonstration : c’est ce qui reste du J8 du cahier.
9. Recherche dans les messages privés (F-SRCH-03) ; N-PERF-03 à remesurer sur le Pi.
10. Passer à sqlx 0.9 en portant le `rust-version` du workspace à 1.94, pour lever RUSTSEC-2026-0459.
11. Fin de J3 et J4 : salon de 6 personnes réelles, partage d’écran entre deux machines, H.264 ; rejouer le scénario audio de J3.
12. Reste de J7 : bureau Tauri et raccourci global d’appuyer-pour-parler si l’utilisateur accepte les conditions ci-dessus ; essai avec un vrai lecteur d’écran et un vrai téléphone ; choix de langue et catalogue de textes (F-CLI-05, N-UX-04) ; envoi de la file après `RESUMED` et file d’un message privé à mesurer.
13. TURN (F-VOICE-10) reste à placer : le relais WebSocket de la refonte le remplace pour la traversée des pare-feu et des tunnels, au prix d’un média qui passe en clair par le serveur.

## 12. Consignes de travail

1. Commencer par cette fiche et `git status` ; ne pas écraser les changements locaux.
2. Aucun commentaire dans le code écrit ou modifié (`//`, `/* */`, commentaires de documentation, `--` en SQL, `<!-- -->` en Svelte). Un fichier touché perd ses commentaires ; ceux des fichiers non touchés restent en place.
3. Aucun stub : pas de `todo!`, `unimplemented!` ni fonction factice.
4. Les fonctions préparées pour une phase future sont volontaires : ne pas les supprimer parce qu’elles sont inutilisées, et préférer une exemption Clippy ciblée à un `allow` global.
5. Ne pas activer de dépendance native lourde (Tauri, WebView2, WiX, pile WebRTC native) si la compilation locale risque de casser. N’ajouter que des dépendances en Rust pur. Pour str0m (D1, appliquée en J3) : backend cryptographique Rust pur ou compatible MSVC uniquement, sans installation système externe (ni OpenSSL, ni NASM, ni CMake) ; c’est `rust-crypto`, dont seul `rcgen` tire du C (`aws-lc-sys`, compilé par MSVC).
6. Terminer une tâche par le formatage, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace -- --test-threads=4`, puis `tsc --noEmit`, `svelte-check` et `vite build` dans `apps/desktop/ui` même (section 7), et un essai de l’interface dans Chrome contre le vrai serveur. Noter en section 10 le résultat exact de chaque contrôle. Face à un blocage 4551, suivre la procédure de la section 10 (y compris pour le formatage) et ne jamais toucher aux réglages de sécurité.
7. Écrire le code dans les fichiers, sans le recopier dans la conversation. Ne committer que sur demande, avec le message fourni.
8. Tenir à jour `docs/protocol/` avec le code, et cette fiche selon la section 14.
9. Répondre en français.
10. Le PDF de la version 1.0 n’est plus à rouvrir : `docs/cahier-des-charges.md` (version 2.0) fait foi.
11. Si `CODE_GRAPH.md` existe à la racine, le lire juste après cette fiche, avant d’explorer le code.
12. Interroger le graphe (`graphify query`, `graphify path`, `graphify explain`) plutôt que de parcourir les fichiers ; ne lire un fichier source que pour le modifier. Sur ce poste, `graphify.exe` est bloqué (4551) : lancer `C:/Users/SushAos/AppData/Roaming/uv/tools/graphifyy/Scripts/python.exe -m graphify …`.
13. Après un `git pull` ou un gros changement de structure (nouvelle crate, nouveau module, routes ajoutées), lancer `graphify update .` puis régénérer `CODE_GRAPH.md`.
14. Graphify (`graphify-out/`, `.claude/skills/graphify/`, `.graphifyignore`, hooks) et `CODE_GRAPH.md` sont locaux et non versionnés (exclus par `.git/info/exclude`) ; s’ils sont absents, travailler comme avant.
15. L’essai Chrome de la vidéo se lance sur les exécutables `release` (choix de précaution, `debug` jamais essayé) ; l’état du SFU se lit par `rcord-voice status` avec la configuration du SFU et `RUST_LOG=off`.
16. Règles de l’utilisateur contre les fuites de mémoire sous Windows (J9) : aucune tâche en fond ni sous-agent lourd ; tuer `rcord-server`, `rcord-voice`, `rcord-cli`, `rcord-loadtest` et `chrome` dans un `finally` après chaque essai ; ne jamais copier le projet ni `node_modules` dans `%TEMP%` ; supprimer aussitôt les bases SQLite de test ; regrouper les commandes ; pendant le travail, seulement les tests de la cible modifiée (`--test-threads=2`), Clippy et `cargo test --workspace -- --test-threads=4` une seule fois à la fin ; ne jamais rejouer les anciens scénarios Chrome, une seule instance de Chrome par essai (contextes isolés) fermée dans un `finally`.

## 13. Journal des passes

Le texte détaillé des passes antérieures à la passe sociale reste lisible avec `git show a274303:ETAT_PROJET.md`.

Les passes de J1 à J9, de la passe de finition et du relais média, et celles d’avant J1, sont dans la section 13 de `docs/archive/ETAT_PROJET_J1-J9.md`.

**17 novembre 2026 — passe chrono, avis RUSTSEC-2026-0543 (non committée).** Consigne de l’utilisateur : corriger le job `cargo deny advisories` de GitHub Actions, en échec sur `chrono` non maintenu (aucune version corrigée). `chrono` ne servait qu’une fois (nom du dossier de sauvegarde dans `maintenance.rs`), était déclaré sans usage dans `rcord-db`, et la fonctionnalité `chrono` de sqlx ne servait à rien. Les trois sont retirés ; le nom du dossier est construit par `time`, déjà dans le graphe, au même format, figé par un test. L’avis de l’advisor a été suivi avant d’écrire : retirer plutôt qu’ignorer, `time` sans `macros`, `Cargo.lock` élagué sans `cargo update`, contrôle par `cargo tree --all-features --target all`. `graphify.exe` étant bloqué (4551), la requête initiale au graphe a été sautée au profit de `grep`, alors que le contournement par le module Python (section 12, point 12) existait ; il a servi ensuite pour `graphify update .`. Bilan : 465 tests passés, Clippy et rustfmt propres ; `cargo deny` n’a pas été lancé sur le poste et le job `audit` reste à relever après la poussée.

**17 novembre 2026 — allègement de la fiche (committé et poussé, `cce07c4`).** Consigne de l’utilisateur : réduire ce que coûte une reprise. Lignes de J1 à J9 du tableau de la section 2, choix de J1 à J9, de la passe de finition et du relais (section 8), limites levées (section 9), contrôles de J9 et d’avant (section 10) et journal des passes antérieures à J10 déplacés mot pour mot dans `docs/archive/ETAT_PROJET_J1-J9.md` ; à leur place, trois lignes par jalon en section 2, un résumé des choix en section 8 (ceux qui restent à valider y sont nommés) et la procédure du blocage 4551 regroupée en section 10. Consignes des sections 12 et 14 inchangées. `CODE_GRAPH.md` allégé de même (historique des comptages et mentions de jalons retirés, migration la plus récente corrigée). Puis, sur une seconde consigne : sections 3, 4, 5, 6 et 7 déplacées mot pour mot dans `docs/etat/` (un fichier par section), remplacées par trois lignes de résumé et le chemin du fichier, la section 4 par un renvoi à `CODE_GRAPH.md` et à graphify ; ordre de lecture précisé sous l’introduction ; tableau des symboles retiré de `CODE_GRAPH.md`. Aucun code touché, aucun contrôle relancé.

**17 novembre 2026 — jalon J11, fonctions multimédias « Nitro gratuit » (committé et poussé).** Consigne de l’utilisateur en quatre volets, sous ses règles contre les fuites de mémoire (section 12, point 16).

- **Partage à 60 i/s et son de l’écran** : profils 720p60, 1080p60 et 1440p60, profil annoncé au SFU (`LayerPlan`), hystérésis de 15 % et 3 s de stabilisation (`LayerSelector`), son de l’écran en Opus stéréo à 96 kbit/s par le SFU (piste `track: "audio"`, route propre) et par le relais (trame de type 4), vers les seuls spectateurs, curseur de volume sur la tuile ; maintien de 10 s du visionnage pendant une micro-coupure de l’émetteur (client, relais, reprise sur image clé dans le SFU).
- **Voix** : porte de détection de la voix (worklet, 180 ms de maintien) sur la piste émise, DTX d’Opus vers le SFU ; sonde UDP toutes les 45 s (`POST /voice/token`) qui ramène un client relayé vers le SFU sans couper le relais.
- **Soundboard** : migration `0015`, routes des sons, durée et format vérifiés par `storage/media.rs`, fichiers sauvegardés et purgés, `POST /voice/soundboard` et `VOICE_SOUNDBOARD`, six sons intégrés synthétisés, mélange Web Audio dans le flux sortant, badge animé.
- **Avis de l’advisor** suivis avant d’écrire : son de l’écran comme piste et non comme source, profil annoncé au SFU, maintien couvrant l’état « revenu sans diffuser », porte dans un worklet et forcée ouverte pendant un son. Relecture finale obtenue au troisième essai (trois appels expirés en tout) ; appliqué ensuite : test de bout en bout du profil 1080p60 et du son de l’écran par le vrai SFU dans `e2e_stream_sfu`, troisième passage Chrome, resynchronisation du lien adopté par la sonde (`resyncLink`), `require_not_timed_out` à l’envoi d’un son, contrôle de l’écart entre deux sondes, recettes de la section 7, limite du maintien en section 9, comptes de cette fiche.
- **Défauts trouvés par l’essai Chrome et corrigés** : effet Svelte du soundboard en boucle (une prop calculée depuis `$app` rendait l’effet dépendant du store, d’où des 429) ; piste désactivée encore coûteuse par WebRTC (DTX ajoutée) ; capture d’écran bloquée après un passage relais → SFU, causée par les `VideoFrame` restées dans les `MediaStreamTrackProcessor` annulés de `relay/video.ts` (lecteur unique mis en pause, `TrackReader`).
- **Validation et commit** : les douze choix validés intégralement par l’utilisateur ; sections 8 et 9 relues (aucune phrase tronquée ; cinq limites anciennes levées par J11 marquées corrigées, limite du relais à 15 i/s ajoutée, taille du paquet mise à jour) ; suite complète et Clippy relancés sur l’arbre final ; fichiers temporaires du scratchpad supprimés ; commit `feat(j11): 60fps screen share with audio, voice activity gate, UDP relay-to-SFU probe and soundboard` poussé sur `origin/main`.
- **Bilan** : 464 tests passés à la passe complète finale (443 avant) ; Clippy et rustfmt propres, `npm test` 10 sur 10, 59 contrôles sur 59 dans Chrome trois fois de suite après le correctif ; F-STREAM-05 et 06 relevées dans le cahier ; Pi, deux machines et vraies sources non essayés.

**16 novembre 2026 — jalon J10, appels vocaux et vidéo dans les messages privés (committé et poussé).** Consigne de l’utilisateur en trois volets, sous ses règles contre les fuites de mémoire (section 12, point 16).

- **Protocole et serveur** : `dm_id` comme salle vocale dans le registre, le SFU et le relais ; `guild_id` facultatif dans l’état vocal, les événements vocaux et le jeton ; contrôle destinataire et blocage sur les quatre routes vocales, l’opcode 4 et le relais ; `STREAM` d’office ; nouveau module `gateway/calls.rs` (sonnerie, délai de 45 s, refus, fin, coupure au blocage), `CALL_RINGING`, `CALL_UPDATE`, `CALL_ENDED`, `READY.calls`, `POST /dms/{id}/call/ring` et `/call/decline`.
- **Interface** : boutons d’appel dans l’en-tête de la conversation, `CallBanner.svelte` (bannière et modale globale), sonnerie Web Audio dans `notify.ts`, scène d’appel dans `StreamViewer.svelte` avec les contrôles du dock, indicateur dans la liste, avis de fin d’appel ; bascule guilde ↔ appel privé protégée contre le départ reçu pendant la nouvelle jonction.
- **Après la revue de l’advisor** : bascule de `applyVoiceState` corrigée avant tout essai, contrôle d’accès étendu à `/voice/state`, `/voice/sfu` et au relais, scène de guilde gardée pendant une ré-entrée, focus de la modale sur la fenêtre, sonnerie conditionnée au gateway, fragilités temporelles du test levées, scénario Chrome étendu à la voix de guilde, aux bascules et à « Ne pas déranger ».
- **Défaut trouvé par l’essai Chrome** : « Rejoindre l’appel » depuis la modale globale lisait sa propriété après son démontage et n’entrait pas dans l’appel ; corrigé.
- **Bilan** : 443 tests passés (434 avant), Clippy et rustfmt propres, 59 contrôles sur 59 dans Chrome ; F-SOC-06 relevée dans le cahier ; appel privé par le SFU dans Chrome, Pi et deux machines non essayés.
- **Commit** : l’utilisateur valide intégralement les dix choix de la section 8, fait supprimer le scénario et son lanceur du scratchpad, committer tout le jalon avec son message et pousser sur `origin/main`.

## 14. Tenir cette fiche à jour

Après chaque passe, dans cet ordre :

1. Section 1 : commit, travail non committé, état de la compilation et des tests, ce qui attend l’utilisateur.
2. Section 2 : état de chaque jalon si quelque chose a bougé.
3. Section 3 : nouvelles lignes ou niveau de vérification changé. Ne passer une ligne en A que si le code a réellement été exécuté.
4. Section 4 et section 5 : nouveaux fichiers, routes, opcodes, événements.
5. Section 6 : nouvelle migration.
6. Sections 8 et 9 : décisions prises ou confirmées, limites ajoutées ou levées.
7. Section 10 : chaque contrôle lancé, avec son résultat exact et l’état du code sur lequel il a tourné ; écrire « jamais exécuté » quand c’est le cas.
8. Section 11 : retirer ce qui est fait, réordonner.
9. Section 13 : une entrée de quelques lignes pour la passe.
