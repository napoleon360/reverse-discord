# Rapport final — rcord

Ce rapport clôt la file de travail des jalons J1 à J8 du cahier des charges 2.0 (`docs/cahier-des-charges.md`). Il dit ce qui existe, ce qui a été mesuré et vérifié, et ce qui reste à faire. Il distingue toujours ce qui a tourné sur le poste de développement Windows de ce qui reste à exécuter sur le Raspberry Pi 4, sur lequel **rien n’a encore été exécuté**. Les chiffres viennent de `docs/benchmarks.md`, où se trouvent le matériel, les commandes et les journaux bruts ; l’état détaillé du code se lit dans `ETAT_PROJET.md`.

Date : 12 novembre 2026. Commit de départ de J8 : `31ed182` (jalon J7). Mis à jour le même jour par la passe de finition qui a suivi J8 (commit de départ `206a5ad`) : recherche corrigée, sélection multiple de messages, durées de conservation, page de confidentialité, présence enregistrée en base, CI et fichiers de déploiement corrigés.

## 1. En bref

- **Application.** Serveur Rust (API REST Axum, gateway WebSocket, SQLite en WAL), relais média `rcord-voice` (WebRTC par `str0m`, ICE-lite, DTLS-SRTP sur un port UDP), client web Svelte servi en fichiers statiques, client et commandes d’exploitation `rcord-cli`, générateur de charge `rcord-loadtest`. Comptes et double authentification, serveurs, salons, rôles et permissions, messagerie complète avec pièces jointes et recherche, messages privés, notifications, voix et partage d’écran par le SFU, modération, administration de l’instance, sauvegarde et restauration.
- **Ce qui manque le plus.** L’application de bureau (Tauri désactivé), le relais TURN, la recherche dans les messages privés, et surtout **le déploiement réel sur le Pi** : les fichiers (systemd, Caddy, ufw, Docker, scripts) sont écrits mais n’ont jamais été exécutés.
- **Mesures (poste Windows, boucle locale).** Livraison d’un message à 100 connexions gateway : 2,3 à 3,2 ms au p95 selon la campagne ; 200 connexions tenues ; page de 50 messages d’un salon de 10 000 : 5,9 à 7,2 ms au p95 ; recherche sur 100 000 messages, après la correction de la passe de finition : 6 à 19 ms au p95 selon la fréquence du terme, 48 ms par pertinence et 20 ms par date pour un terme présent dans la moitié des messages (450 ms en J8) ; salon vocal de 10 participants par le SFU sans perte, relais à 1,4 ms au p95 ; mémoire des deux binaires sous 132 Mio ; paquet JavaScript de 148 Kio compressé ; interface affichée en 259 ms à froid. Rien de ceci ne vaut pour le Pi.
- **Vérification.** Suite de tests Rust du workspace (406 tests), `clippy` sans avertissement, `cargo deny`, contrôles de l’interface (`tsc`, `svelte-check`, `vite build`), scénarios Chrome contre les vrais exécutables : scénario de la passe de finition, test de fumée de J8 et scénarios de J4 à J7 rejoués sur l’arbre final (section 5).

## 2. Jalons

| Jalon | État | Résumé |
| --- | --- | --- |
| J1 Consolidation | Fait | identifiants en chaînes, rôle « tout le monde » réel, gestion des serveurs et des salons, robustesse du gateway (reprise, battement, client lent) |
| J2 Messagerie complète | Fait | mentions résolues par le serveur, pièces jointes de bout en bout avec URL signées, états de lecture, notifications du navigateur, messages privés au niveau des salons |
| J3 Voix par le SFU | Fait | `str0m` 0.25 en ICE-lite et DTLS-SRTP, routage audio, repli pair-à-pair, modération vocale, périphériques et qualité réseau |
| J4 Partage d’écran | Fait sauf F-STREAM-03 partiel | écran et caméra en simulcast par le SFU, abonnement sélectif, PLI, NACK, choix de couche ; 6 Mbit/s et 30 images par seconde jamais mesurés |
| J5 Modération et administration | Fait | expulsion, bannissement, exclusion temporaire, journal d’audit, signalements, administration de l’instance, sauvegarde et restauration ; sélection multiple de messages dans l’interface ajoutée par la passe de finition |
| J6 Sécurité et déploiement | Fait pour le code ; déploiement écrit, jamais exécuté | sessions hachées, TOTP et codes de secours, export RGPD, CSP, CORS, proxys de confiance, journaux masqués ; systemd, Caddy, ufw, Docker écrits |
| J7 Bureau et finition | Fait sauf le bureau | préférences et notifications par serveur et par salon, « Ne pas déranger », appuyer-pour-parler dans l’application, palette et raccourcis, thèmes clair et sombre, mobile, accessibilité, file hors ligne ; Tauri désactivé |
| J8 Mesures et rapport | Fait pour les mesures sur Windows et la documentation ; non fait sur le Pi | générateur de charge réécrit, bancs Criterion, campagne de mesure, test de fumée Chrome, `docs/benchmarks.md`, ce rapport, guides de l’utilisateur et de l’administrateur ; restent les mesures sur le Pi, la comparaison avec Discord, l’essai d’une semaine et la démonstration |
| Passe de finition | Fait sur Windows | recherche sous 50 ms au p95 pour 50 000 correspondances, sélection multiple et suppression groupée, durées de conservation, page « Confidentialité & Données », statut de présence enregistré en base, analyseur TWCC brut restreint aux tests, job d’audit de la CI remplacé, fichiers de déploiement corrigés |

## 3. Mesures et cibles

Détail, commandes et conditions dans `docs/benchmarks.md`. « Atteint sur Windows » : la valeur mesurée sur le poste de développement, en boucle locale, respecte le seuil, ce qui ne dit rien du Pi. Les valeurs sont celles de la campagne de référence ; une seconde campagne, machine au repos (`docs/benchmarks.md`, section 2.3), a donné des valeurs voisines et les mêmes verdicts.

| Cible du cahier | Valeur mesurée | Verdict |
| --- | --- | --- |
| Latence vocale bouche-à-oreille ≤ 80 ms (réseau local) et ≤ 120 ms (Internet) | non mesurée ; relais du SFU seul : p95 0,6 ms (6 participants) et 1,3 ms (10) | à mesurer (deux PC, puis sur le Pi) |
| Livraison d’un message ≤ 50 ms au p95, 100 clients | p95 2,320 ms (100 connexions), 3,332 ms (200) | atteint sur Windows ; à mesurer sur le Pi |
| 200 connexions gateway, processeur du Pi < 50 % | 200 sur 200, aucune livraison perdue ; 6,5 % d’un fil du poste | processeur à mesurer sur le Pi |
| Salon vocal de 10 participants, processeur du Pi < 40 % | 135 000 trames reçues sur 135 000 ; 9,2 % d’un fil du poste | à mesurer sur le Pi |
| 3 salons de 5 participants ; partage d’écran 1080p30 à 6 Mbit/s pour 5 spectateurs | non mesurés | à mesurer sur le Pi |
| Mémoire < 300 Mo pour les deux binaires | 131,2 Mio au plus (working set) | atteint sur Windows ; à mesurer sur le Pi |
| Service rétabli en < 30 s après une coupure de courant | non mesuré (processus seul : `/health` en 31 à 72 ms) | à mesurer sur le Pi |
| Aucun message perdu ni dupliqué après une coupure réseau < 2 min | arrêt et relance du serveur sans perte ni doublon (scénario de J7, rejoué en J8) ; pas de vraie coupure réseau | à mesurer sur le Pi |
| N-PERF-01 : paquet JavaScript compressé < 500 Kio ; première page < 2 s | 148,01 Kio (gzip) ; 259 ms à froid en boucle locale | paquet atteint ; première page atteinte sur Windows, à mesurer sur le réseau local |
| N-PERF-02 : salon de 10 000 messages ouvert en < 300 ms | API p95 5,9 ms ; interface 34 ms | atteint sur Windows ; à mesurer sur le Pi |
| N-PERF-03 : recherche sur 100 000 messages < 200 ms au p95 | après correction (campagne `m3`) : p95 de 6 à 19 ms (termes dans 0,1 à 10 % des messages), **48 ms** par pertinence et **20 ms** par date pour un terme dans 50 % des messages ; 450 et 462 ms en J8 | **atteint sur Windows** ; à mesurer sur le Pi |
| N-PERF-04 : pas d’allocation par paquet sur le chemin de routage | tests d’allocations nulles passés ; 8,5 ns par recherche de route | atteint dans la portée définie par le cahier |

La comparaison avec Discord demandée par le cahier (mêmes deux PC, même réseau, même casque, 20 mesures par configuration) exige un compte Discord et un second poste : elle est décrite dans `docs/benchmarks.md` et n’a pas été faite. Ce rapport ne contient aucun chiffre de Discord.

## 4. Bilan des exigences

Décompte fait par script sur `docs/cahier-des-charges.md` tel qu’il est à la fin de la passe de finition. Le cahier identifie **136 exigences** (99 fonctionnelles, 37 non fonctionnelles), et non 110 comme l’écrit la consigne de J8 ; s’y ajoutent les trois lignes de compatibilité N-COMP, sans identifiant, et les dix cibles mesurables de la section 1, traitées en section 3.

| Famille | Total | Fait | Partiel | À faire | Sans état écrit |
| --- | --- | --- | --- | --- | --- |
| F-AUTH comptes et sécurité du compte | 10 | 10 | 0 | 0 | 0 |
| F-PROF profils et présence | 5 | 2 | 2 | 1 | 0 |
| F-SRV serveurs et invitations | 7 | 5 | 0 | 2 | 0 |
| F-CHAN salons | 7 | 4 | 0 | 3 | 0 |
| F-ROLE rôles et permissions | 6 | 4 | 1 | 1 | 0 |
| F-MSG messages | 12 | 9 | 1 | 2 | 0 |
| F-SRCH recherche | 4 | 2 | 1 | 1 | 0 |
| F-SOC amis et messages privés | 6 | 3 | 0 | 3 | 0 |
| F-NOTIF notifications | 4 | 4 | 0 | 0 | 0 |
| F-VOICE voix | 11 | 9 | 1 | 1 | 0 |
| F-STREAM partage d’écran et vidéo | 6 | 3 | 1 | 2 | 0 |
| F-MOD modération | 7 | 6 | 0 | 1 | 0 |
| F-ADM administration | 7 | 6 | 1 | 0 | 0 |
| F-CLI clients | 7 | 3 | 2 | 2 | 0 |
| N-PERF performance | 4 | 1 | 3 | 0 | 0 |
| N-FIAB fiabilité | 6 | 3 | 0 | 0 | 3 |
| N-SEC sécurité | 12 | 8 | 4 | 0 | 0 |
| N-CONF confidentialité | 4 | 3 | 0 | 0 | 1 |
| N-UX ergonomie et accessibilité | 5 | 2 | 3 | 0 | 0 |
| N-QUAL maintenabilité | 6 | 0 | 0 | 0 | 6 |
| **Total** | **136** | **87** | **20** | **19** | **10** |

Aucune exigence n’est à l’état « Écrit ». Avant J8, le même décompte donnait 82 faites, 18 partielles, 20 à faire et 16 sans état écrit ; J8 a relevé F-PROF-02 (« À faire » → « Partiel », avatar envoyé comme fichier vérifié dans Chrome) et donné un état aux quatre N-PERF d’après les mesures : 83 faites, 22 partielles, 19 à faire, 12 sans état. La passe de finition a fait passer F-MOD-05 et F-PROF-03 de « Partiel » à « Fait » et donné l’état « Fait » à N-CONF-02 et N-CONF-03 ; N-PERF-03 reste « Partiel » parce qu’il n’est mesuré que sur Windows.

- **Partielles (20)** : F-ADM-07, F-CLI-05, F-CLI-06, F-MSG-10, F-PROF-02, F-PROF-04, F-ROLE-05, F-SRCH-02, F-STREAM-03, F-VOICE-06, N-PERF-01, N-PERF-02, N-PERF-03, N-SEC-01, N-SEC-10, N-SEC-11, N-SEC-12, N-UX-01, N-UX-04, N-UX-05.
- **À faire (19)** : F-CHAN-03 (sujet et mode lent), F-CHAN-06 (limite d’un salon vocal), F-CHAN-07 (fils), F-CLI-02 (bureau Windows), F-CLI-03 (bureau Linux et macOS), F-MOD-07 (filtre automatique), F-MSG-11 (emojis personnalisés), F-MSG-12 (webhooks), F-PROF-05 (note privée), F-ROLE-06 (rôles mentionnables), F-SOC-04 (gestion d’un groupe), F-SOC-05 (confidentialité des demandes), F-SOC-06 (appel en message privé), F-SRCH-03 (recherche dans les messages privés), F-SRV-06 (surnom), F-SRV-07 (écran d’accueil), F-STREAM-05 (audio du système), F-STREAM-06 (1080p60), F-VOICE-10 (TURN).
- **Sans état écrit (10)** : N-CONF-04, N-FIAB-04 à 06, N-QUAL-01 à 06 ; le cahier ne leur donne aucun état, et aucune passe n’en a relevé faute de preuve propre (par exemple N-FIAB-05 suppose systemd sur le Pi, N-QUAL-02 une CI relevée sur GitHub, jamais consultée).

Ce que le poste Windows a vérifié et ce qui reste au Pi :

| Vérifié sur Windows | À exécuter sur le Pi |
| --- | --- |
| tout le code serveur, SFU et client par les tests Rust et les scénarios Chrome | compilation croisée pour `aarch64` (dont `aws-lc-sys`), installation par `install-pi.sh` et `deploy-pi.sh` |
| mesures de la section 3 en boucle locale | les mêmes mesures sur le Pi, client sur un autre poste du réseau local |
| sauvegarde, restauration et purge par `rcord-cli` | minuteur `rcord-backup.timer`, `backup.sh`, `restore.sh` |
| en-têtes, CSP et CORS du serveur ; interface sous la CSP du Caddyfile servie par `vite preview` | Caddy, TLS 1.3, HTTP/3, Let’s Encrypt |
| — | unités systemd durcies, redémarrage après coupure de courant, ufw, fail2ban, SSH par clé, Docker |

## 5. Couverture de tests

Résultats de la passe de finition, sur son arbre final (détail et blocages 4551 dans `ETAT_PROJET.md`, section 10) :

| Contrôle | Résultat |
| --- | --- |
| Formatage (`rustfmt --edition 2021 --check` sur les 25 cibles du workspace) | aucune différence |
| `cargo clippy --workspace --all-targets -- -D warnings` | aucun avertissement |
| `cargo test --workspace --no-fail-fast` | 406 passés, 0 échec (392 en J8 ; en plus : `rcord-db` 8, `rcord-proto` 3, `e2e_release` 3) ; les 11 tests de l’analyseur TWCC brut ont suivi leur code dans `twcc/feedback.rs` ; aucun test retiré, ignoré ni affaibli |
| Bancs Criterion en mode test (`cargo test --workspace --benches`) | 15 mesures sur 15 exécutées sans erreur, relancé à la passe de finition |
| `cargo deny check` | `advisories ok, bans ok, licenses ok, sources ok` (aussi en deux commandes, comme dans la CI : `check advisories`, puis `check bans licenses sources`) |
| Interface (`tsc --noEmit`, `svelte-check --fail-on-warnings`, `vite build`) | 0 erreur ; 0 erreur et 0 avertissement sur 135 fichiers ; construit sans avertissement |
| Test de fumée Chrome de J8 (vrais exécutables release, SFU compris, CSP de production) | 18 contrôles sur 18 |
| Scénario Chrome de la passe de finition (sélection multiple, conservation, confidentialité, présence après un vrai redémarrage du serveur) | 42 contrôles sur 42 |
| Scénarios rejoués sur l’arbre final | J7 91 sur 91, J6 39 sur 39, J5 66 sur 66 (exécutables debug), J4 44 sur 44 (release, avec `rcord-voice`, copie adaptée d’une ligne au libellé « Couper le micro ») |

Les tests couvrent : les requêtes SQL sur de vraies bases (dont le rejeu des migrations `0008` à `0014` sur des bases anciennes peuplées, et l’équivalence de la recherche optimisée avec les requêtes d’origine), les règles de permissions et de hiérarchie, le protocole (formes JSON), le gateway (reprise, filtres, fermetures), le SFU avec de vrais clients `str0m` et un vrai DTLS-SRTP (en mémoire et par UDP réel), et des tests de bout en bout par domaine contre un vrai serveur (`e2e_mvp`, `e2e_social`, `e2e_consolidation`, `e2e_messaging`, `e2e_voice_sfu`, `e2e_stream_sfu`, `e2e_moderation_admin`, `e2e_security`, `e2e_ux_preferences`, `e2e_release`). Ne sont couverts par aucun test : le déploiement, les vrais réseaux, les navigateurs autres que Chrome, les vrais périphériques, les lecteurs d’écran, H.264 et l’application de bureau.

## 6. Défauts et limites principaux

- Recherche : pas de recherche dans les messages privés ; le tri par pertinence calcule encore le score de toutes les correspondances (48 ms au p95 pour 50 000 sur Windows), ce qui reste à mesurer sur le Pi.
- Voix et vidéo : pas de TURN ; depuis la refonte qui a suivi ce rapport, quand l’UDP est bloqué, le média passe par un relais WebSocket du serveur, en clair dans le serveur et en une seule qualité vidéo ; chiffrement de saut en saut (le SFU déchiffre) ; en pair-à-pair, la vidéo passe par ce relais ; H.264 jamais exercé.
- Bureau : Tauri désactivé, donc ni raccourci global, ni notifications natives (voir `ETAT_PROJET.md`, section 8, pour les conditions d’activation).
- Exploitation : `/metrics` sans authentification (fermé seulement par l’écoute locale et Caddy) ; avis RUSTSEC-2026-0459 ignoré par décision écrite tant que le `rust-version` du workspace (1.89) bloque sqlx 0.9 ; résultat de la CI GitHub jamais relevé depuis ce poste (dépôt privé).
- Mémoire : le serveur garde environ 80 Mio après la fermeture de 200 connexions.
- Écritures : la lecture de la base par projection mémoire, qui a réglé la recherche, coûte environ 20 % sur l’écriture d’un message (437 µs contre 346 à 373 µs au banc) ; les cibles restent tenues d’un facteur dix.
- Confidentialité : les durées de conservation suppriment sans prévenir les clients connectés (la disparition se voit au prochain chargement) ; les journaux du processus ne sont pas couverts (journald).

La liste complète est dans `ETAT_PROJET.md`, section 9.

## 7. Suite

1. Déployer sur un Raspberry Pi 4 réel en suivant `docs/guide-admin.md`, corriger ce que l’exécution révélera, puis refaire sur le Pi toutes les mesures de `docs/benchmarks.md` (section 10.1).
2. Mesurer la latence bouche-à-oreille et le partage d’écran entre deux PC, puis faire la comparaison avec Discord selon le protocole du cahier.
3. Relever le résultat des workflows GitHub (job `audit` remplacé par `cargo deny check advisories`) et exécuter `docker compose config`, que ce poste sans Docker n’a pas pu lancer.
4. Essai d’une semaine avec un groupe réel et démonstration, qui terminent J8 au sens du cahier.
