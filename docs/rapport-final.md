# Rapport final — rcord

Ce rapport clôt la file de travail des jalons J1 à J8 du cahier des charges 2.0 (`docs/cahier-des-charges.md`). Il dit ce qui existe, ce qui a été mesuré et vérifié, et ce qui reste à faire. Il distingue toujours ce qui a tourné sur le poste de développement Windows de ce qui reste à exécuter sur le Raspberry Pi 4, sur lequel **rien n’a encore été exécuté**. Les chiffres viennent de `docs/benchmarks.md`, où se trouvent le matériel, les commandes et les journaux bruts ; l’état détaillé du code se lit dans `ETAT_PROJET.md`.

Date : 12 novembre 2026. Commit de départ de J8 : `31ed182` (jalon J7).

## 1. En bref

- **Application.** Serveur Rust (API REST Axum, gateway WebSocket, SQLite en WAL), relais média `rcord-voice` (WebRTC par `str0m`, ICE-lite, DTLS-SRTP sur un port UDP), client web Svelte servi en fichiers statiques, client et commandes d’exploitation `rcord-cli`, générateur de charge `rcord-loadtest`. Comptes et double authentification, serveurs, salons, rôles et permissions, messagerie complète avec pièces jointes et recherche, messages privés, notifications, voix et partage d’écran par le SFU, modération, administration de l’instance, sauvegarde et restauration.
- **Ce qui manque le plus.** L’application de bureau (Tauri désactivé), le relais TURN, la recherche dans les messages privés, les durées de conservation et la page de confidentialité, et surtout **le déploiement réel sur le Pi** : les fichiers (systemd, Caddy, ufw, Docker, scripts) sont écrits mais n’ont jamais été exécutés.
- **Mesures (poste Windows, boucle locale).** Livraison d’un message à 100 connexions gateway : 2,3 ms au p95 ; 200 connexions tenues ; page de 50 messages d’un salon de 10 000 : 5,9 ms au p95 ; recherche sur 100 000 messages : 7 à 99 ms au p95 selon la fréquence du terme, mais 450 ms pour un terme présent dans la moitié des messages ; salon vocal de 10 participants par le SFU sans perte, relais à 1,3 ms au p95 ; mémoire des deux binaires sous 132 Mio ; paquet JavaScript de 141 Kio compressé ; interface affichée en 228 ms à froid. Rien de ceci ne vaut pour le Pi.
- **Vérification.** Suite de tests Rust du workspace, `clippy` sans avertissement, contrôles de l’interface (`tsc`, `svelte-check`, `vite build`), scénarios Chrome contre les vrais exécutables : test de fumée de J8 et scénarios de J4 à J7 rejoués sur l’arbre final (section 5).

## 2. Jalons

| Jalon | État | Résumé |
| --- | --- | --- |
| J1 Consolidation | Fait | identifiants en chaînes, rôle « tout le monde » réel, gestion des serveurs et des salons, robustesse du gateway (reprise, battement, client lent) |
| J2 Messagerie complète | Fait | mentions résolues par le serveur, pièces jointes de bout en bout avec URL signées, états de lecture, notifications du navigateur, messages privés au niveau des salons |
| J3 Voix par le SFU | Fait | `str0m` 0.25 en ICE-lite et DTLS-SRTP, routage audio, repli pair-à-pair, modération vocale, périphériques et qualité réseau |
| J4 Partage d’écran | Fait sauf F-STREAM-03 partiel | écran et caméra en simulcast par le SFU, abonnement sélectif, PLI, NACK, choix de couche ; 6 Mbit/s et 30 images par seconde jamais mesurés |
| J5 Modération et administration | Fait sauf F-MOD-05 partiel | expulsion, bannissement, exclusion temporaire, journal d’audit, signalements, administration de l’instance, sauvegarde et restauration ; pas de sélection multiple de messages dans l’interface |
| J6 Sécurité et déploiement | Fait pour le code ; déploiement écrit, jamais exécuté | sessions hachées, TOTP et codes de secours, export RGPD, CSP, CORS, proxys de confiance, journaux masqués ; systemd, Caddy, ufw, Docker écrits |
| J7 Bureau et finition | Fait sauf le bureau | préférences et notifications par serveur et par salon, « Ne pas déranger », appuyer-pour-parler dans l’application, palette et raccourcis, thèmes clair et sombre, mobile, accessibilité, file hors ligne ; Tauri désactivé |
| J8 Mesures et rapport | Fait pour les mesures sur Windows et la documentation ; non fait sur le Pi | générateur de charge réécrit, bancs Criterion, campagne de mesure, test de fumée Chrome, `docs/benchmarks.md`, ce rapport, guides de l’utilisateur et de l’administrateur ; restent les mesures sur le Pi, la comparaison avec Discord, l’essai d’une semaine et la démonstration |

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
| N-PERF-01 : paquet JavaScript compressé < 500 Kio ; première page < 2 s | 141,15 Kio (gzip) ; 228 ms à froid en boucle locale | paquet atteint ; première page atteinte sur Windows, à mesurer sur le réseau local |
| N-PERF-02 : salon de 10 000 messages ouvert en < 300 ms | API p95 5,9 ms ; interface 34 ms | atteint sur Windows ; à mesurer sur le Pi |
| N-PERF-03 : recherche sur 100 000 messages < 200 ms au p95 | p95 de 7 à 99 ms (termes dans 0,1 à 10 % des messages ; 7 à 107 ms à la seconde campagne) ; **450 ms** (terme dans 50 % des messages ; 465 ms à la seconde campagne) | **non atteint** pour les termes très fréquents, même sur Windows ; à mesurer sur le Pi |
| N-PERF-04 : pas d’allocation par paquet sur le chemin de routage | tests d’allocations nulles passés ; 8,5 ns par recherche de route | atteint dans la portée définie par le cahier |

La comparaison avec Discord demandée par le cahier (mêmes deux PC, même réseau, même casque, 20 mesures par configuration) exige un compte Discord et un second poste : elle est décrite dans `docs/benchmarks.md` et n’a pas été faite. Ce rapport ne contient aucun chiffre de Discord.

## 4. Bilan des exigences

Décompte fait par script sur `docs/cahier-des-charges.md` tel qu’il est à la fin de J8. Le cahier identifie **136 exigences** (99 fonctionnelles, 37 non fonctionnelles), et non 110 comme l’écrit la consigne de J8 ; s’y ajoutent les trois lignes de compatibilité N-COMP, sans identifiant, et les dix cibles mesurables de la section 1, traitées en section 3.

| Famille | Total | Fait | Partiel | À faire | Sans état écrit |
| --- | --- | --- | --- | --- | --- |
| F-AUTH comptes et sécurité du compte | 10 | 10 | 0 | 0 | 0 |
| F-PROF profils et présence | 5 | 1 | 3 | 1 | 0 |
| F-SRV serveurs et invitations | 7 | 5 | 0 | 2 | 0 |
| F-CHAN salons | 7 | 4 | 0 | 3 | 0 |
| F-ROLE rôles et permissions | 6 | 4 | 1 | 1 | 0 |
| F-MSG messages | 12 | 9 | 1 | 2 | 0 |
| F-SRCH recherche | 4 | 2 | 1 | 1 | 0 |
| F-SOC amis et messages privés | 6 | 3 | 0 | 3 | 0 |
| F-NOTIF notifications | 4 | 4 | 0 | 0 | 0 |
| F-VOICE voix | 11 | 9 | 1 | 1 | 0 |
| F-STREAM partage d’écran et vidéo | 6 | 3 | 1 | 2 | 0 |
| F-MOD modération | 7 | 5 | 1 | 1 | 0 |
| F-ADM administration | 7 | 6 | 1 | 0 | 0 |
| F-CLI clients | 7 | 3 | 2 | 2 | 0 |
| N-PERF performance | 4 | 1 | 3 | 0 | 0 |
| N-FIAB fiabilité | 6 | 3 | 0 | 0 | 3 |
| N-SEC sécurité | 12 | 8 | 4 | 0 | 0 |
| N-CONF confidentialité | 4 | 1 | 0 | 0 | 3 |
| N-UX ergonomie et accessibilité | 5 | 2 | 3 | 0 | 0 |
| N-QUAL maintenabilité | 6 | 0 | 0 | 0 | 6 |
| **Total** | **136** | **83** | **22** | **19** | **12** |

Aucune exigence n’est à l’état « Écrit ». Avant J8, le même décompte donnait 82 faites, 18 partielles, 20 à faire et 16 sans état écrit ; J8 a relevé F-PROF-02 (« À faire » → « Partiel », avatar envoyé comme fichier vérifié dans Chrome) et donné un état aux quatre N-PERF d’après les mesures.

- **Partielles (22)** : F-ADM-07, F-CLI-05, F-CLI-06, F-MOD-05, F-MSG-10, F-PROF-02, F-PROF-03, F-PROF-04, F-ROLE-05, F-SRCH-02, F-STREAM-03, F-VOICE-06, N-PERF-01, N-PERF-02, N-PERF-03, N-SEC-01, N-SEC-10, N-SEC-11, N-SEC-12, N-UX-01, N-UX-04, N-UX-05.
- **À faire (19)** : F-CHAN-03 (sujet et mode lent), F-CHAN-06 (limite d’un salon vocal), F-CHAN-07 (fils), F-CLI-02 (bureau Windows), F-CLI-03 (bureau Linux et macOS), F-MOD-07 (filtre automatique), F-MSG-11 (emojis personnalisés), F-MSG-12 (webhooks), F-PROF-05 (note privée), F-ROLE-06 (rôles mentionnables), F-SOC-04 (gestion d’un groupe), F-SOC-05 (confidentialité des demandes), F-SOC-06 (appel en message privé), F-SRCH-03 (recherche dans les messages privés), F-SRV-06 (surnom), F-SRV-07 (écran d’accueil), F-STREAM-05 (audio du système), F-STREAM-06 (1080p60), F-VOICE-10 (TURN).
- **Sans état écrit (12)** : N-CONF-02 (durées de conservation, non faites), N-CONF-03 (page de confidentialité, non faite), N-CONF-04, N-FIAB-04 à 06, N-QUAL-01 à 06 ; le cahier ne leur donne aucun état, et J8 n’en a relevé aucun faute de preuve propre (par exemple N-FIAB-05 suppose systemd sur le Pi, N-QUAL-02 une CI relevée sur GitHub, jamais consultée).

Ce que le poste Windows a vérifié et ce qui reste au Pi :

| Vérifié sur Windows | À exécuter sur le Pi |
| --- | --- |
| tout le code serveur, SFU et client par les tests Rust et les scénarios Chrome | compilation croisée pour `aarch64` (dont `aws-lc-sys`), installation par `install-pi.sh` et `deploy-pi.sh` |
| mesures de la section 3 en boucle locale | les mêmes mesures sur le Pi, client sur un autre poste du réseau local |
| sauvegarde, restauration et purge par `rcord-cli` | minuteur `rcord-backup.timer`, `backup.sh`, `restore.sh` |
| en-têtes, CSP et CORS du serveur ; interface sous la CSP du Caddyfile servie par `vite preview` | Caddy, TLS 1.3, HTTP/3, Let’s Encrypt |
| — | unités systemd durcies, redémarrage après coupure de courant, ufw, fail2ban, SSH par clé, Docker |

## 5. Couverture de tests

Résultats de la passe finale de J8, sur l’arbre final (détail et blocages 4551 dans `ETAT_PROJET.md`, section 10) :

| Contrôle | Résultat |
| --- | --- |
| Formatage (`rustfmt --edition 2021 --check` sur les 24 cibles du workspace) | aucune différence |
| `cargo clippy --workspace --all-targets -- -D warnings` | aucun avertissement |
| `cargo test --workspace --no-fail-fast` | 392 passés, 0 échec (`rcord-server` 129 unitaires et 51 de bout en bout, `rcord-db` 56, `rcord-voice` 48, `rcord-proto` 44, `rcord-client-core` 42, `rcord-loadtest` 12, `rcord-cli` 6, `rcord-desktop` 4) ; aucun test retiré, ignoré ni affaibli |
| Bancs Criterion en mode test (`cargo test --workspace --benches`) | 15 mesures sur 15 exécutées sans erreur |
| `cargo deny check` | `advisories ok, bans ok, licenses ok, sources ok` |
| Interface (`tsc --noEmit`, `svelte-check --fail-on-warnings`, `vite build`) | 0 erreur ; 0 erreur et 0 avertissement sur 132 fichiers ; construit sans avertissement |
| Test de fumée Chrome de J8 (vrais exécutables release, SFU compris, CSP de production) | 18 contrôles sur 18 |
| Scénarios rejoués sur l’arbre final | J7 91 sur 91, J6 39 sur 39, J5 66 sur 66 (exécutables debug), J4 44 sur 44 (release, avec `rcord-voice`, copie adaptée d’une ligne au libellé « Couper le micro ») |

Les tests couvrent : les requêtes SQL sur de vraies bases (dont le rejeu des migrations `0008` à `0013` sur des bases anciennes peuplées), les règles de permissions et de hiérarchie, le protocole (formes JSON), le gateway (reprise, filtres, fermetures), le SFU avec de vrais clients `str0m` et un vrai DTLS-SRTP (en mémoire et par UDP réel), et des tests de bout en bout par domaine contre un vrai serveur (`e2e_mvp`, `e2e_social`, `e2e_consolidation`, `e2e_messaging`, `e2e_voice_sfu`, `e2e_stream_sfu`, `e2e_moderation_admin`, `e2e_security`, `e2e_ux_preferences`). Ne sont couverts par aucun test : le déploiement, les vrais réseaux, les navigateurs autres que Chrome, les vrais périphériques, les lecteurs d’écran, H.264 et l’application de bureau.

## 6. Défauts et limites principaux

- Recherche : un terme présent dans une grande part des messages dépasse 200 ms (comptage et tri de toutes les correspondances) ; pas de recherche dans les messages privés.
- Voix et vidéo : pas de TURN, donc rien ne passe si l’UDP est bloqué ; chiffrement de saut en saut (le SFU déchiffre) ; pas de vidéo en pair-à-pair ; H.264 jamais exercé.
- Bureau : Tauri désactivé, donc ni raccourci global, ni notifications natives (voir `ETAT_PROJET.md`, section 8, pour les conditions d’activation).
- Exploitation : `/metrics` sans authentification (fermé seulement par l’écoute locale et Caddy) ; avis RUSTSEC-2026-0459 ignoré par décision écrite en attendant sqlx 0.9 ; `deploy/ufw-rules.sh` lit `RCORD_VOICE_PORT` et non `RCORD_VOICE_PUBLIC_PORT`.
- Mémoire : le serveur garde environ 80 Mio après la fermeture de 200 connexions.
- Confidentialité : pas de durées de conservation des messages, fichiers et journaux, pas de page de confidentialité.

La liste complète est dans `ETAT_PROJET.md`, section 9.

## 7. Suite

1. Déployer sur un Raspberry Pi 4 réel en suivant `docs/guide-admin.md`, corriger ce que l’exécution révélera, puis refaire sur le Pi toutes les mesures de `docs/benchmarks.md` (section 10.1).
2. Mesurer la latence bouche-à-oreille et le partage d’écran entre deux PC, puis faire la comparaison avec Discord selon le protocole du cahier.
3. Réduire le coût de la recherche sur les termes fréquents, puis la remesurer.
4. Essai d’une semaine avec un groupe réel et démonstration, qui terminent J8 au sens du cahier.
