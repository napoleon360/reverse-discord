# État du projet — point de sauvegarde

Dernière mise à jour : nuit du 12 novembre 2026, au commit du jalon J4 (partage d’écran et vidéo par le SFU), file nocturne J4 à J8.

Cette fiche remplace une relecture du dépôt. Pour reprendre : lire les sections 1 et 2, lancer `git status`, puis n’ouvrir que les fichiers que la section 4 désigne pour la tâche. Elle décrit le code réellement présent et les contrôles réellement exécutés ; un module qui compile n’est pas une fonctionnalité terminée. La section 14 dit quoi mettre à jour après chaque passe.

## 1. Point de sauvegarde

| | |
| --- | --- |
| Projet | `rcord`, plateforme de discussion auto-hébergée en Rust pour Raspberry Pi 4. Discord n’est qu’une référence fonctionnelle : le protocole est propre au projet. |
| Branche | `main`, poussée sur `origin/main` après chaque jalon de la file nocturne |
| Dernier commit | `feat(j4): …`, posé sur `5e6fcbc` (`Etat Projet`) et poussé sur `origin/main`. Il contient tout le jalon J4 : `rcord-proto/src/{voice,gateway}.rs` ; `rcord-voice/src/{engine,client,simulcast,twcc,rtp_router,sfu,main}.rs`, `rcord-voice/Cargo.toml` (description) ; `rcord-server/src/api/{voice,mod}.rs`, `gateway/{voice_state,connection}.rs` ; interface `lib/{webrtc,store,api,gateway}.ts`, `App.svelte`, `components/{ScreenShare,VoicePanel}.svelte` ; `docs/protocol/{voice,rest-api,gateway}.md`, `docs/cahier-des-charges.md`, cette fiche ; créés : `rcord-server/tests/e2e_stream_sfu.rs`, `components/StreamViewer.svelte`. Aucune migration. Avant le commit, l’orchestrateur de la file a refait lui-même tous les contrôles ci-dessous et rejoué le scénario Chrome (44 sur 44). |
| Travail non committé | Aucun. |
| Compilation | Sur l’arbre final de J4 : `rustfmt --edition 2021 --check` sur les 19 cibles (sortie 0) ; `cargo clippy --workspace --all-targets -- -D warnings` sans avertissement ; côté interface, `tsc --noEmit` (0 erreur), `svelte-check --fail-on-warnings` (0 erreur, 0 avertissement sur 109 fichiers) et `vite build` sans avertissement. |
| Tests Rust | **307 passés, 0 échec** sur l’arbre final de J4 (`cargo test --workspace --no-fail-fast`, dernier des trois passages de la nuit, sur l’arbre final, sans aucun blocage 4551 ; voir la section 10) ; bancs en mode test : `rtp_router` 2 sur 2, `srtp_pipeline` 4 sur 4. |
| Interface | **44 contrôles sur 44** dans Chrome sans interface **contre les vrais `rcord-server.exe` et `rcord-voice.exe` (profil release)** : partage d’écran 1080p simulcast, caméra, abonnement sélectif, bascule 720p/1080p/auto, PLI, deux partages simultanés, plein écran, coupure immédiate de la réception, permission `STREAM` (403, retrait), reprise après coupure du gateway. Le scénario de J3 (46 contrôles audio) **n’a pas été rejoué**. Voir la section 10. |
| En attente de l’utilisateur | Valider les douze choix de J4 (section 8), committés dans la file nocturne sur demande de l’utilisateur. Relever GitHub Actions sur J1 à J4. Les mesures sur le Pi (J3 et J4) attendent la carte. |

Prochaine action utile : la première ligne de la section 11.

## 2. Avancement global

Le cahier des charges version 2.0 (`docs/cahier-des-charges.md`) découpe le travail en huit jalons J1 à J8 et donne à chaque exigence un identifiant (`F-AUTH-01`, `N-SEC-02`…), une priorité P1 à P3 et un état. Il est validé intégralement, avec ses décisions D1 à D7.

| Jalon | État | Ce qui est acquis | Ce qui manque |
| --- | --- | --- | --- |
| J1 Consolidation | Fait | Tests exécutés ; événements de salon filtrés par `VIEW_CHANNEL` ; D1 à D7 validées ; D4 (identifiants en chaînes) et D5 (rôle « tout le monde » réel) appliquées ; F-SRV-02 à 04, F-CHAN-02, F-ROLE-02 ; événements gateway de membres, serveurs, salons, rôles, profils et réglages de salon ; N-FIAB-01 à 03 ; interface essayée contre le vrai serveur. | Relever GitHub Actions. Essai réel de la voix entre deux pairs et du volume au-delà de 100 % sur l’état actuel. |
| J2 Messagerie complète | Fait | F-MSG-04 à 07 et 09, F-SOC-03, F-NOTIF-01 et 02, F-CHAN-05, F-SRCH-04, N-SEC-05 et 06 : mentions résolues par le serveur, indicateur d’écriture, pièces jointes de bout en bout (envoi en flux, type vérifié, images ré-encodées, miniatures, URL signées), états de lecture et badges, notifications du navigateur avec son, messages privés au niveau des salons, écran de permissions de salon, saut au message trouvé ; présence des membres transmise à l’arrivée dans un serveur. 284 tests ; 65 contrôles de l’interface contre le vrai serveur ; choix validés par l’utilisateur. | Relever GitHub Actions. Les limites listées en section 9. |
| J3 Voix par le SFU | Fait | F-VOICE-02, 07, 08 et 09 ; DTLS-SRTP sur tout le média (N-SEC-01 pour sa part média) ; `str0m` 0.25 en ICE-lite et DTLS-SRTP sur un port UDP, une instance par participant, routage par `RtpRouter` selon mute et sourdine ; signalisation SDP par `POST /voice/sfu` et canal de contrôle TCP signé ; repli pair-à-pair automatique, décidé par salon ; `voice_states` dans `GUILD_CREATE` ; modération vocale et éviction sur perte de `VIEW_CHANNEL` ou `CONNECT` ; choix des périphériques, test du micro, qualité réseau dans l’interface. 291 tests, 46 contrôles dans Chrome contre les deux vrais exécutables, banc Criterion. | Mesures de chiffrement et relevé de latence sur le Pi ; essai d’un salon de 6 personnes réelles (fait à 3 navigateurs sur une machine) ; TURN (F-VOICE-10). |
| J4 Partage d’écran | Fait sauf F-STREAM-03 partiel | F-STREAM-01, 02 et 04 : écran (profils 720p30 et 1080p30) et caméra publiés en simulcast vers le SFU, abonnement sélectif, vue spectateur (vignettes, plein écran, qualité, statistiques), permission `STREAM` (403, opcode 4, retrait). F-STREAM-03 : trois couches, choix de couche par spectateur (demande explicite ou estimation TWCC de `str0m` par `select_layer`), PLI et NACK vérifiés. Tests unitaires et `e2e_stream_sfu`, scénario Chrome contre les deux vrais exécutables. | 6 Mbit/s et 30 i/s jamais mesurés (sources factices) ; H.264 jamais exercé ; vidéo en pair-à-pair ; analyseur TWCC brut de `twcc.rs` sans appelant ; Pi, deux machines, vrai réseau. |
| J5 Modération et administration | Non commencé | — | Expulsion, bannissement, journal d’audit, administration de l’instance. |
| J6 Sécurité et déploiement | Partiel | Limites de débit, validation des entrées, métriques ; N-SEC-05 et 06 faites en J2. | Points de la section 9, déploiement sur le Pi, test de charge. |
| J7 Bureau et finition | Non commencé | Pont en ligne de commande `rcord-desktop`. | Tauri, accessibilité, petits écrans, F-NOTIF-03 et 04. |
| J8 Mesures et rapport | Non commencé | `docs/benchmarks.md` décrit le protocole de mesure. | Aucune mesure, aucun rapport. |

Fonctions du MVP de la version 1.0 du cahier des charges, toutes faites : comptes et sessions, serveurs et invitations, salons texte et voix, messages temps réel, vocal Opus entre navigateurs. Restent partiels : le client de bureau (l’interface web fonctionne dans un navigateur, Tauri est désactivé) et le chiffrement du transport (DTLS-SRTP sur tout le média depuis J3, par le SFU comme en pair-à-pair ; TLS prévu par Caddy, jamais déployé).

## 3. Ce qui existe, par domaine

Niveau de vérification :

- **A** — exécuté sur le vrai code : tests lancés ou essai réel. Les 307 tests de `cargo test --workspace` ont passé sur l’arbre de travail final de J4 dans la nuit du 12 novembre.
- **B** — vérifié indirectement seulement.
- **C** — compilé ou relu seulement.

| Domaine | Ce qui est fait | Niveau |
| --- | --- | --- |
| Identifiants | Snowflakes de 64 bits, écrits en chaînes décimales dans tout le JSON (REST, gateway, contrôle du SFU) ; chaînes et entiers acceptés en entrée. | A |
| Comptes | Inscription, connexion, déconnexion ; nom de 2 à 32 caractères, mot de passe de 8 à 128 ; Argon2id dans `spawn_blocking`, deux hachages simultanés au plus ; hachage factice pour un nom inconnu. | A |
| Profils | `bio`, `custom_status`, `display_name`, `avatar_url`, `banner_url` ; `PATCH /users/me`, `GET /users/{id}` ; chaque modification est diffusée (`USER_UPDATE`). | A |
| Serveurs | Création atomique (guilde, propriétaire, rôle « tout le monde », deux salons), nom et icône modifiables, transfert de propriété, suppression complète, départ d’un membre. | A |
| Invitations | Création à usages et durée limités, liste des invitations utilisables, révocation par l’auteur ou un gestionnaire. | A |
| Salons | Texte, voix, catégories ; création en fin de liste, renommage, déplacement dans une catégorie, réordonnancement groupé, suppression avec messages, fichiers (miniatures comprises) et index de recherche. | A |
| Messages | Historique paginé dans les deux sens et fenêtre autour d’un message (`before`, `after`, `around`), envoi, édition par l’auteur (renvoie le message complet), suppression logique qui retire aussi les fichiers joints du disque, réponse à un message. Un message porte ses pièces jointes, ses mentions résolues, ses réactions et son état d’épingle. | A |
| Mentions | Résolues par le serveur à l’envoi et à l’édition : `@nom`, `@nom de rôle`, `<@id>`, `<@&id>`, `@everyone`, `@here` ; contenu enregistré sous forme canonique ; rien n’est résolu dans du code ni dans une adresse. Permission `MENTION_EVERYONE` (bit 15) réglable par salon. Compteur de mentions par lecteur, limité à ceux qui voient le salon. | A |
| Pièces jointes | Envoi `multipart` lu en flux jusqu’à 10 Mio, rattaché ensuite à un message par `attachment_ids` ; type déduit des premiers octets ; PNG, JPEG, WebP et GIF ré-encodés sans métadonnées, orientation EXIF appliquée ; miniature de 400 pixels au plus ; URL signées HMAC-SHA256 à durée limitée, utilisables sans en-tête par `<img>`, `<audio>` et `<video>`, avec `Range` ; en-têtes `nosniff`, CSP et `Content-Disposition` (`inline` pour les seuls médias vérifiés) ; envois jamais rattachés purgés au bout de 24 heures. | A |
| États de lecture | Par salon textuel et par message privé : dernier message lu, dernier message, compteur de mentions ou de non-lus ; fournis dans `READY` et par `GET /read-states` ; acquittement total ou jusqu’à un message, diffusé aux autres sessions (`MESSAGE_ACK`) ; la migration marque l’existant comme lu. | A |
| Indicateur d’écriture | `POST …/typing` dans un salon ou un message privé, diffusé en `TYPING_START` à ceux qui voient la conversation, limité à 10 par 10 secondes. | A |
| Rôles et permissions | Rôle « tout le monde » réel et modifiable, rôles avec couleur, affichage séparé, position et masque ; attribution ; réglages par salon ; permissions effectives appliquées aux messages, réactions, épingles, envois de fichiers, mentions générales et à la voix. `DEAFEN_MEMBERS` (bit 16) ajoutée en J3 à côté de `MUTE_MEMBERS` et `MOVE_MEMBERS`. | A |
| Réactions et épingles | Ajout, retrait, compteurs par emoji, liste des personnes ayant réagi, épinglage soumis à `MANAGE_MESSAGES` ; les mêmes dans les messages privés (tout destinataire peut épingler). | A |
| Recherche | FTS5 sur les messages, limitée aux salons visibles, tri BM25 ou date, pagination ; chaque résultat est un message complet, ouvrable dans son contexte par `around`. | A |
| Amis | Demande par nom ou identifiant, acceptation, refus, retrait, blocage, liste avec présence. | A |
| Messages privés | Salons 1 à 1 et groupes ; historique dans les deux sens, envoi, édition et suppression par l’auteur, réponses, réactions, épingles, pièces jointes, mentions des destinataires, indicateur d’écriture, compteur de non-lus. | A |
| Gateway | Identification, reprise avec rejeu, présence persistante (transmise aussi dans `GUILD_CREATE` à qui rejoint un serveur), filtrage par guilde, par utilisateur et, pour les événements de salon, par `VIEW_CHANNEL` ; fermeture après deux intervalles sans heartbeat (code 4009) ; session en retard fermée avec `Reconnect` et le code 4010 ; envois bornés à 10 secondes. | A |
| Gateway, événements | Messages (complets, avec pièces jointes et mentions), écriture, acquittement de lecture, réactions, épingles, amis, messages privés (création, modification, suppression, réactions, épingles), voix ; arrivée, départ et rôles d’un membre ; modification et suppression de serveur, de salon et de rôle ; profils ; réglages de salon. | A |
| Voix web | Mode `sfu` par défaut : une `RTCPeerConnection` vers `rcord-voice`, lot de transceivers `recvonly` réaffectés sans renégociation, Opus seul, négociation sérialisée, reprise par `/voice/join` après un échec (trois fois au plus). Repli `p2p` décidé par le serveur pour tout le salon ; en pair-à-pair, seul le membre d’identifiant le plus petit appelle, avec rappel après 6 s. Mute, sourdine, re-jonction après coupure, volume par utilisateur de 0 à 200 % dans les deux modes, détection de parole, badge `LIVE`. | A : 46 contrôles dans Chrome contre les deux vrais exécutables en J3 (SFU, reprise après coupure du gateway, repli pair-à-pair après arrêt du SFU), **non rejoués en J4** alors que `webrtc.ts` et `store.ts` ont changé et que l’estimation de débit de `str0m` tourne désormais sur les sessions audio ; le scénario de J4 revérifie seulement la voix par le SFU (connexion, trames audio pendant la vidéo, micro coupé, sourdine) ; le volume au-delà de 100 % n’a jamais été vérifié à l’oreille ni par une mesure |
| SFU `rcord-voice` | WebRTC par `str0m` 0.25 (`rust-crypto`) : ICE-lite, DTLS 1.2, SRTP (`SRTP_AEAD_AES_256_GCM` avec Chrome) sur un port UDP ; une instance `Rtc` par participant, démultiplexée par `ufrag` puis par adresse validée ; codecs Opus, VP8 et H.264 ; routage audio par `RtpRouter` selon mute et sourdine, vidéo par deux tables de plus (écran, caméra) limitées aux spectateurs abonnés ; simulcast à trois couches avec choix par spectateur, changement sur image clé, PLI à l’abonnement et relais des PLI des spectateurs, NACK et TWCC par `str0m`, estimation TWCC de `str0m` pour le choix automatique ; horodatage recalé quand un `mid` change de participant, de source ou de couche ; sessions fermées après 30 s sans DTLS ou 10 s d’ICE coupé ; canal de contrôle TCP signé HMAC (`OFFER`, `SUBSCRIBE`, `STATE`, `DISCONNECT`, `STATUS`) ; commande `rcord-voice status` ; journal de charge toutes les 60 s. | A : 48 tests unitaires (clients `str0m` en mémoire, DTLS-SRTP réel, vidéo VP8 synthétique), 8 tests de bout en bout par UDP réel (7 de J3, 1 de J4), scénario Chrome de J4 ; H.264 négocié mais jamais exercé (C) |
| Vidéo, serveur | `PATCH /voice/state` (`self_stream`, `self_video`) soumis à `STREAM` (403) ; opcode 4 qui ne peut activer ces drapeaux qu’avec `STREAM` ; drapeaux remis à `false` au déplacement et à la perte de `STREAM` (réconciliation) ; `self_video` dans `VOICE_STATE_UPDATE` ; publications et abonnements vidéo validés puis relayés au SFU avec les drapeaux. | A : `e2e_stream_sfu`, tests unitaires, scénario Chrome |
| Vidéo, interface | Partage d’écran (`getDisplayMedia`, profils 720p30 et 1080p30 jusqu’à 6 Mbit/s, simulcast `low`/`mid`/`high`, couches réellement envoyées affichées), caméra (`getUserMedia`), badges `LIVE` et `CAM`, boutons « Regarder le stream » et « Regarder la caméra », vue spectateur (vue principale et vignettes, changement de flux actif, qualité Auto/720p/1080p, plein écran, arrêt, statistiques résolution, i/s et kbit/s par `getStats`), reprise du partage après une ré-entrée dans le salon, commandes vidéo désactivées en pair-à-pair. | A dans Chrome sans interface avec sources factices pour tout sauf la reprise, vérifiée seulement après une coupure du gateway ; C (écrit, jamais exécuté) : reprise après échec du lien SFU, après un déplacement par un modérateur, refus 403 à la reprise, arrêt du partage au passage en pair-à-pair, changement de profil pendant un partage ; Firefox, Safari, vraies caméras, vrai écran jamais essayés |
| Modération vocale | `PATCH /guilds/{id}/voice-states/{user_id}` : muet et sourdine serveur enregistrés sur le membre (migration `0010`), déplacement, déconnexion ; permissions évaluées dans le salon de la cible, hiérarchie stricte ; SFU prévenu aussitôt. Éviction automatique d’un membre qui perd `VIEW_CHANNEL` ou `CONNECT`. Actions et badges dans le panneau vocal. | A |
| Réglages audio | Liste des entrées et sorties (`enumerateDevices`), changement à chaud (`replaceTrack`, `setSinkId` sur les éléments audio et l’`AudioContext`), choix gardé dans `localStorage`, test du micro avec jauge (`AnalyserNode`) et retour local facultatif ; indicateur de qualité (ping, perte, gigue par `getStats()` toutes les 2 s). | A dans Chrome avec périphériques factices |
| Interface web | Connexion, serveurs avec icône, salons rangés par catégorie et gérables, écran « Serveur », messages riches, membres, rôles, accueil amis et messages privés, voix. Depuis J2 : composeur avec fichiers (bouton, glisser-déposer, collage, progression, aperçu, retrait), autocomplétion des mentions, pastilles de mention au nom et à la couleur du rôle, images en miniature cliquable, lecteurs audio et vidéo, carte de téléchargement, indicateur d’écriture, points de non-lus et compteurs de mentions sur salons, serveurs et messages privés, séparateur « Nouveaux messages », « Marquer comme lu », acquittement automatique en bas de page, notifications du navigateur et son, écran de permissions de salon, saut au message trouvé avec surbrillance, messages privés au niveau des salons. | A pour les parcours de la section 10 (65 contrôles de J2, 46 de J3, contre les vrais exécutables) ; B pour ce qu’ils ne touchent pas : amis, transfert de propriété, groupes privés, invite réelle de permission de notification |
| Client Rust et CLI | REST et gateway de la phase MVP ; le cache suit les guildes, les salons, les messages et le profil de l’utilisateur, y compris après modification ou suppression ; `listen` survit aux coupures et ne s’arrête que sur un jeton refusé. Aucune des routes sociales, de J1 ni de J2. | A |
| Audio natif | Tampon de gigue, RTP Opus, VAD, AGC : testés, appelés par rien ; abandonnés par D2. | A pour les tests seuls |
| Bureau | `rcord-desktop` est un pont en ligne de commande vers `RestClient` (15 commandes), identifiants acceptés en chaînes. | A |
| Exploitation | `/health`, `/metrics`, limites de débit, exemples systemd, Docker, Caddy. | A pour le serveur ; déploiement jamais essayé |

## 4. Carte du code

Workspace Rust 2021, MSRV déclaré 1.89 depuis J3 (exigé par `str0m`), neuf packages :

| Package | Emplacement | Rôle |
| --- | --- | --- |
| `rcord-proto` | `crates/rcord-proto` | Types partagés REST, gateway, voix, social, permissions, snowflakes. Ne dépend d’aucune autre crate du workspace. |
| `rcord-common` | `crates/rcord-common` | Configuration d’environnement, journaux, temps. |
| `rcord-db` | `crates/rcord-db` | SQLite par sqlx, migrations, un fichier de requêtes par domaine dans `src/repos/`. |
| `rcord-server` | `crates/rcord-server` | API REST Axum 0.8, gateway WebSocket, limites de débit, métriques, stockage local, traitement des images. |
| `rcord-voice` | `crates/rcord-voice` | SFU WebRTC (`str0m`) audio et vidéo simulcast sur un port UDP, canal de contrôle TCP, commande `status`. Dev-dépendance de `rcord-server` pour ses tests de bout en bout. |
| `rcord-client-core` | `crates/rcord-client-core` | Client REST et gateway Rust, briques audio et vidéo. |
| `rcord-cli` | `crates/rcord-cli` | CLI de test. |
| `rcord-desktop` | `apps/desktop/src-tauri` | Pont en ligne de commande ; Tauri commenté dans le manifest. |
| `rcord-loadtest` | `tools/loadtest` | Client de charge WebSocket. |

Dépendances ajoutées en J2, toutes en Rust pur : `image` 0.25 (fonctions `png`, `jpeg`, `gif`, `webp` seulement) et `gif` 0.14 dans `rcord-server`, `serde_json` dans `rcord-db`.

Dépendance ajoutée en J3 : `str0m` 0.25 (dépendance de workspace, `default-features = false`, fonction `rust-crypto`) dans `rcord-voice`. DTLS (`dimpl`), SRTP et les primitives (`aes-gcm`, `p256`, `sha2`…) sont en Rust pur ; `rcgen`, qui génère le certificat DTLS, active `aws-lc-rs` et donc `aws-lc-sys`, compilé par le seul MSVC (ni CMake, ni NASM, ni Clang sur le poste, et le premier `cargo check` a passé). `bytes` n’est plus utilisé par `rcord-voice` et en a été retiré.

Fichiers à ouvrir selon la tâche :

| Sujet | Fichiers |
| --- | --- |
| Montage des routes | `crates/rcord-server/src/app.rs` (`api_routes`, `router`), `api/mod.rs` (`router` : comptes, guildes, salons, messages, invitations, fichiers, voix) |
| Identifiants | `rcord-proto/src/ids.rs` (`Snowflake` : sérialisation en chaîne, `parse_decimal`) |
| Comptes, sessions | `api/auth.rs`, `auth/mod.rs` (`AuthUser`), `repos/users.rs`, `repos/sessions.rs` |
| Guildes | `api/guilds.rs` (`require_member`, `require_permission`, `validated_name`, `owned_guild`, `announce_membership`, `announce_arrival`), `repos/guilds.rs` (`create`, `update`, `transfer_ownership`, `delete`, `remove_member`, `member_permissions`) |
| Salons | `api/channels.rs` (`validated_parent`, `merged_channel`, `planned_layout`), `repos/channels.rs` (`next_position`, `update`, `apply_layout`, `delete`) |
| Invitations | `api/invites.rs`, `repos/invites.rs` (`redeem`, `list_active`, `find`, `delete`) |
| Messages | `api/messages.rs` (`validated_content`, `validated_attachments`, `history_window`, `channel_message`, `hydrate`, `typing`), `repos/messages.rs` (`NewMessage`, `create`, `history`, `around_split`, `edit`, `soft_delete`) |
| Mentions | `api/mentions.rs` (`candidates`, `Directory`, `resolve`, `in_channel`, `in_dm`, `notified`), `repos/mentions.rs` (`attach`, `members_named`, `role_holders`), `repos/roles.rs` (`channel_viewers`) |
| Pièces jointes | `api/uploads.rs` (`upload`, `stage`, `store`, `present`, `serve`, `download`, `download_authenticated`, `cancel`, `sweep_orphans`), `storage/media.rs` (`sniff`, `process`, `is_inline`, miniatures), `storage/signed_url.rs` (`expiry`, `sign`, `verify`, `path`), `storage/local_fs.rs` (`remove_all`, `purge_suffixed`), `repos/attachments.rs` (`StoredAttachment`, `AttachmentScope`, `insert_pending`, liaison, `take_orphans`) |
| États de lecture | `api/read_states.rs` (`snapshot`, `ack_channel`, `ack_dm`), `repos/read_states.rs` (`channels`, `dms`, `ack_channel`, `ack_dm`, compteurs) |
| Rôles, permissions de salon | `api/roles.rs` (`channel_access`, `require_channel_permission`, `managed_channel`, `Authority`, `everyone_spec_allowed`), `repos/roles.rs` (`effective_permissions`), `rcord-proto/src/permissions.rs`, `rcord-proto/src/rest.rs` (`Role::everyone`, `Role::is_everyone`) |
| Réactions, épingles | `api/reactions.rs` (aides partagées avec les messages privés), `repos/reactions.rs` (`Board::Channel`, `Board::Dm`, `users`) |
| Recherche | `api/search.rs`, `repos/search.rs` (`match_expression`) |
| Amis, messages privés | `api/friends.rs`, `api/dms.rs` (`recipient_channel`, `hydrate`, toutes les routes `/dms/...`), `repos/friends.rs`, `repos/dms.rs` (`NewDmMessage`, `create_message`, `history`, `edit_message`, `soft_delete_message`, `list_pinned`) |
| Profils | `api/users.rs` (`web_url`, `announce_profile`), `repos/users.rs` (`update_profile`) |
| Gateway | `gateway/connection.rs` (opcodes, `Closing`, `farewell`, `deliver`, `heartbeat_window`, `READY` avec `read_states`), `dispatcher.rs` (`GatewayEvent`, `Scope`, `Audience`, `can_view`, `changes_permissions`), `presence.rs`, `resume.rs`, `voice_state.rs` |
| Voix, serveur | `api/voice.rs` (`join`, `sfu_offer`, `moderate`, `validated_offer`, `required_for`), `gateway/voice_state.rs` (`VoiceRegistry` : `join`, `mode_of`, `set_mode`, `moderate`, `move_to`, `in_guild` ; `leave`, `close_channel`, `close_guild`, `drop_sfu_session`, `sync_sfu`, `fall_back_to_peers`, `reconcile`), `sfu_link.rs` (`SfuLink` : `request`, `notify`, `reachable`), `repos/voice.rs` (`moderation`, `set_moderation`) |
| Voix, SFU | `crates/rcord-voice/src/engine.rs` (`Engine` : `execute`, `offer`, `resubscribe`, `set_state`, `disconnect`, `receive`, `tick`, `prune`, `next_deadline`, `status`, `rooms_status`, `load` ; vidéo : `Publication`, `Feed`, `forward_video`, `ask_keyframes`, `relay_keyframe`, `greet_viewer` ; `Outbound::rebase`, `MediaFlags`), `simulcast.rs` (`LayerSet`, `select_layer`, `wanted_layer`, `choose_layer`), `sfu.rs` (`SfuConfig::from_env`, `control_target`, `candidate_address`, `serve`, canal de contrôle, `request`), `main.rs` (commande `status`), `client.rs` (`SfuClient` en `str0m` avec vidéo, `Harness` réseau en mémoire, `voice_token`), `rtp_router.rs` (table générique), `signaling.rs` (`TokenValidator`, `SessionKey`), `twcc.rs` (`Downlink` : `on_receiver_report`, `on_congestion_estimate`) |
| Voix, protocole | `rcord-proto/src/voice.rs` (`VoiceMode`, `SfuOfferRequest`, `SfuSubscription`, `SfuPublication`, `VideoSource`, `StreamQuality`, `SimulcastLayer`, `VoiceStreamRequest`, `SfuCommand`, `SfuReply`, `SfuParticipantStatus`, `SfuRoomStatus`, `SfuEnvelope`, `VoiceModeration`, jeton, `hmac_sha256`), `gateway.rs` (`VoiceStateUpdate`, `VoiceStateEvent`, `VoiceModeEvent`) |
| Types partagés | `rcord-proto/src/rest.rs` (`Message`, `Attachment`, `AroundMessagesQuery`, `HistoryWindow`), `social.rs` (`DmMessage`, `ReadState`, `AckRequest`, `ReactionUsers`, événements `DM_*`), `gateway.rs` (noms et charges des événements, codes de fermeture), `patch.rs` (`nullable`), `lib.rs` (réexports) |
| Erreurs, état, limites | `error.rs` (`AppError`), `state.rs` (`AppState`, `throttle`, `next_id`, `image_jobs`, `now_secs`), `middleware/rate_limit.rs`, `config.rs`, `metrics.rs` |
| Interface, données | `apps/desktop/ui/src/lib/api.ts`, `store.ts`, `gateway.ts`, `webrtc.ts`, `markdown.ts`, `permissions.ts`, `format.ts`, `notify.ts` |
| Interface, écrans | `App.svelte`, `components/` : `ServerList`, `ChannelList`, `ChannelPermissions`, `GuildSettings`, `MessageList`, `GuildMessage`, `RichMessage`, `MessageInput`, `Composer`, `TypingBar`, `MemberList`, `DmView`, `DmConversation`, `UserPopover`, `RoleManager`, `VoicePanel`, `ScreenShare` (émission écran et caméra), `StreamViewer` (spectateur), `Settings` |
| Tests | `crates/*/src` (unitaires), `crates/rcord-db/src/repos/database_tests.rs` (requêtes sur une vraie base en mémoire, migrations `0008` et `0009` rejouées sur une base ancienne), `crates/rcord-server/tests/e2e_mvp.rs`, `e2e_social.rs`, `e2e_consolidation.rs`, `e2e_messaging.rs`, `e2e_voice_sfu.rs`, `e2e_stream_sfu.rs` (intégration ; les deux derniers lancent le vrai SFU sur des sockets réelles), `benches/rtp_router.rs`, `crates/rcord-voice/benches/srtp_pipeline.rs` |
| Déploiement | `deploy/`, `tools/scripts/`, `docs/deploy-raspberry-pi.md`, `.env.example` |
| Documentation | `docs/cahier-des-charges.md`, `docs/architecture.md`, `docs/protocol/{rest-api,gateway,voice}.md` |

`tests/e2e/text.rs` et `tests/e2e/voice.rs`, à la racine, ne font partie d’aucun package et ne contiennent que des `unimplemented!` ignorés : ils ne valident rien.

## 5. Protocole en bref

La référence est `docs/protocol/` ; ce résumé évite de l’ouvrir pour une question simple.

Routes sous `/api/v1`, authentifiées par `Authorization: Bearer <jeton>` sauf l’inscription, la connexion et le téléchargement par URL signée :

| Domaine | Routes |
| --- | --- |
| Comptes | `POST /auth/register`, `/auth/login`, `/auth/logout` |
| Profils | `GET` et `PATCH /users/me`, `GET /users/{id}` |
| Guildes | `GET` et `POST /guilds`, `GET`, `PATCH` et `DELETE /guilds/{id}`, `PUT /guilds/{id}/owner`, `GET /guilds/{id}/members`, `DELETE /guilds/{id}/members/me` |
| Invitations | `GET` et `POST /guilds/{id}/invites`, `DELETE /guilds/{id}/invites/{code}`, `POST /invites/{code}` |
| Salons | `GET`, `POST` et `PATCH /guilds/{id}/channels`, `PATCH` et `DELETE /channels/{id}`, `GET /channels/{id}/permissions`, `GET /channels/{id}/overwrites`, `PUT` et `DELETE /channels/{id}/overwrites/{target_id}` |
| Rôles | `GET` et `POST /guilds/{id}/roles`, `PATCH` et `DELETE /guilds/{id}/roles/{role_id}`, `GET /guilds/{id}/member-roles`, `PUT` et `DELETE /guilds/{id}/members/{user_id}/roles/{role_id}` |
| Messages | `GET` (`limit`, `before`, `after`, `around`) et `POST /channels/{id}/messages`, `PATCH` et `DELETE /channels/{id}/messages/{id}`, `POST /channels/{id}/typing` |
| États de lecture | `GET /read-states`, `POST /channels/{id}/ack`, `POST /dms/{id}/ack` |
| Réactions, épingles | `PUT`, `DELETE` et `GET /channels/{id}/messages/{id}/reactions/{emoji}`, `GET /channels/{id}/pins`, `PUT` et `DELETE /channels/{id}/pins/{message_id}` |
| Recherche | `GET /guilds/{id}/search?q=&channel_id=&sort=&limit=&offset=` |
| Pièces jointes | `POST /uploads` (champ `channel_id` ou `dm_id`, puis `file`), `DELETE /uploads/{id}`, `GET /channels/{id}/messages/{id}/attachments`, `GET /dms/{id}/messages/{id}/attachments`, `GET /attachments/{id}/download?exp=&sig=[&thumb=1]` (sans en-tête), `GET /attachments/{id}` (avec en-tête) |
| Amis | `GET` et `POST /friends`, `PUT` et `DELETE /friends/{user_id}`, `PUT /friends/{user_id}/block` |
| Messages privés | `GET` et `POST /dms`, `GET /dms/{id}`, `GET` et `POST /dms/{id}/messages`, `PATCH` et `DELETE /dms/{id}/messages/{id}`, `PUT`, `DELETE` et `GET /dms/{id}/messages/{id}/reactions/{emoji}`, `GET /dms/{id}/pins`, `PUT` et `DELETE /dms/{id}/pins/{message_id}`, `POST /dms/{id}/typing` |
| Voix | `POST /voice/join` (renvoie `mode`), `POST /voice/leave`, `POST /voice/sfu` (offre SDP ou abonnements, publications et abonnements vidéo), `PATCH /voice/state` (écran et caméra, `STREAM`), `PATCH /guilds/{id}/voice-states/{user_id}` (modération) |
| Hors préfixe | `GET /health`, `GET /metrics`, `GET /gateway` (WebSocket) |

Règle des codes d’erreur : non-membre ou ressource inconnue → 404 ; membre sans la permission → 403 ; entrée invalide → 400 ; corps JSON illisible pour la route (champ manquant, identifiant mal écrit) → 422 ; fichier trop gros → 413 ; URL de fichier mal signée ou expirée → 403 ; limite de débit → 429.

Identifiants : snowflakes écrits en chaînes décimales dans tout le JSON. Le serveur émet toujours des chaînes et accepte en entrée une chaîne décimale ou un entier non signé. Les masques de permissions, positions et compteurs restent des nombres.

Formes à connaître :

- Message : `{ id, channel_id, author_id, content, edited, reply_to, pinned, reactions, attachments, mentions, mention_roles, mention_everyone }` ; un message privé a `dm_id` à la place de `channel_id`.
- Pièce jointe : `{ id, message_id, filename, content_type, size_bytes, width, height, url, thumb_url }`, `url` et `thumb_url` étant des chemins relatifs signés.
- État de lecture : `{ channel_id, guild_id, last_read_message_id, last_message_id, mention_count, unread_count }`, `guild_id` nul pour un message privé.
- Contenu canonique : `<@id>` utilisateur, `<@&id>` rôle, `<#id>` salon, `@everyone` et `@here` tels quels.

Gateway — opcodes : 0 Dispatch, 1 Heartbeat, 2 Identify, 3 Presence Update, 4 Voice State Update, 6 Resume, 7 Reconnect, 9 Invalid Session, 10 Hello, 11 Heartbeat ACK, 12 Voice Signal, 13 Voice Speaking. Codes de fermeture : 4009 (deux intervalles sans heartbeat, reprise possible), 4010 (flux de la session interrompu, précédé de `Reconnect`).

Gateway — événements : `READY` (avec `read_states`), `RESUMED`, `GUILD_CREATE` (avec `presences` et `voice_states`), `GUILD_UPDATE`, `GUILD_DELETE`, `GUILD_MEMBER_ADD`, `GUILD_MEMBER_REMOVE`, `GUILD_MEMBER_UPDATE`, `GUILD_ROLE_CREATE`, `GUILD_ROLE_UPDATE`, `GUILD_ROLE_DELETE`, `CHANNEL_CREATE`, `CHANNEL_UPDATE`, `CHANNEL_DELETE`, `CHANNEL_OVERWRITE_UPDATE`, `CHANNEL_OVERWRITE_DELETE`, `USER_UPDATE`, `MESSAGE_CREATE`, `MESSAGE_UPDATE`, `MESSAGE_DELETE`, `TYPING_START`, `MESSAGE_ACK`, `PRESENCE_UPDATE`, `VOICE_STATE_UPDATE` (avec `server_mute`, `server_deaf` et, depuis J4, `self_video`), `VOICE_MODE_UPDATE`, `VOICE_SIGNAL`, `VOICE_SPEAKING`, `REACTION_ADD`, `REACTION_REMOVE`, `CHANNEL_PINS_UPDATE`, `FRIEND_UPDATE`, `DM_MESSAGE_CREATE`, `DM_MESSAGE_UPDATE`, `DM_MESSAGE_DELETE`, `DM_REACTION_ADD`, `DM_REACTION_REMOVE`, `DM_PINS_UPDATE`.

`GET /metrics` expose `http_requests_total`, `ws_connections_active`, `messages_dispatched_total`, `voice_join_total`, `gateway_sessions_lagged_total` et `gateway_heartbeat_timeouts_total` au format Prometheus.

Configuration par variables d’environnement, listées dans `.env.example` : `RCORD_HTTP_BIND`, `RCORD_VOICE_BIND`, `RCORD_PUBLIC_HOST`, `RCORD_VOICE_PUBLIC_PORT`, `DATABASE_URL`, `RCORD_DATA_DIR`, `RCORD_ATTACHMENT_DIR`, `RCORD_SESSION_TTL_SECS`, `RCORD_MAX_WS_CONNECTIONS`, `RCORD_GATEWAY_HEARTBEAT_MS` (1000 à 600 000, 45 000 par défaut), `RCORD_GATEWAY_EVENT_BUFFER` (16 à 65 536, 1024 par défaut), `RCORD_ATTACHMENT_URL_SECRET` (vide ou 32 octets au moins ; vide, un secret aléatoire est tiré à chaque démarrage), `RCORD_ATTACHMENT_URL_TTL_SECS` (60 à 604 800, 3600 par défaut), `RCORD_VOICE_TOKEN_SECRET`, `RCORD_VOICE_TOKEN_TTL_SECS`, `RCORD_STUN_SERVERS`, `RUST_LOG`. Depuis J3 : `RCORD_VOICE_CONTROL_ADDR` (serveur, adresse du canal de contrôle du SFU, `127.0.0.1:50001` par défaut, vide pour désactiver le SFU), `RCORD_VOICE_CONTROL_BIND` (SFU, même défaut) et `RCORD_VOICE_PUBLIC_ADDR` (SFU, `ip:port` annoncé dans la réponse SDP ; sans lui, `RCORD_PUBLIC_HOST` s’il s’agit d’une IP non locale, puis l’adresse de `RCORD_VOICE_BIND`, puis l’IP de l’interface par défaut).

Voix, en bref : `POST /voice/join` → `mode` `sfu` ou `p2p`, fixé pour le salon tant qu’il est occupé. En `sfu`, le client envoie son offre à `POST /voice/sfu` avec le jeton et la liste `subscriptions` (`mid` → `user_id`), reçoit `{ session, sdp }`, puis met à jour ses abonnements sans SDP ou renégocie avec `session`. 503 sur `/voice/sfu` : le SFU est injoignable et le salon bascule en `p2p` (`VOICE_MODE_UPDATE`). Détails : `docs/protocol/voice.md`. Vidéo (J4) : `PATCH /voice/state` `{ self_stream?, self_video? }` (403 sans `STREAM`), puis une offre complète qui déclare `publications: [{ mid, source }]` (transceiver `sendonly` simulcast `low`/`mid`/`high`) ; un spectateur s’abonne par `{ mid, user_id, source, quality }` (`auto`, `720p30`, `1080p30`) et cesse de recevoir dès qu’il retire l’abonnement. Le SFU ne relaie la vidéo qu’aux abonnés et que si le serveur autorise la source.

## 6. Base de données

SQLite en mode WAL, clés étrangères actives, migrations appliquées au démarrage par `Db::connect`. Les migrations publiées ne se modifient pas : on en ajoute une.

| Migration | Contenu |
| --- | --- |
| `0001_users` | `users` |
| `0002_sessions` | `sessions` |
| `0003_guilds_members_roles` | `guilds`, `guild_members`, `roles`, `member_roles` |
| `0004_channels` | `channels` |
| `0005_messages` | `messages` |
| `0006_attachments_invites` | `attachments`, `invites` |
| `0007_discord_features` | colonnes `users.bio`, `custom_status`, `banner_path`, `guilds.icon_path`, `roles.color`, `hoist`, `messages.pinned` ; tables `relationships`, `dm_channels`, `dm_recipients`, `dm_messages`, `message_reactions`, `channel_overwrites` ; table virtuelle FTS5 `messages_fts` et ses trois déclencheurs sur `messages` |
| `0008_everyone_role` | une ligne `roles` par guilde existante pour le rôle « tout le monde » (identifiant de la guilde, nom `@everyone`, permissions 12315, position 0) ; index `idx_invites_guild` |
| `0009_j2_messaging` | tables `channel_read_states` (`user_id`, `channel_id`, `last_read_message_id`, `mention_count`) et `dm_read_states` (`user_id`, `dm_id`, `last_read_message_id`, `unread_count`), remplies de façon que tout l’existant soit lu ; colonnes `messages.mention_everyone`, `dm_messages.reply_to_id`, `pinned`, `mention_everyone` ; tables `dm_message_reactions`, `message_mentions`, `message_role_mentions`, `dm_message_mentions` ; table `attachments` reconstruite : `message_id` devient facultatif, ajout de `dm_message_id`, `uploader_id`, `width`, `height`, `thumb_path`, `created_at` |
| `0010_voice_moderation` | colonnes `guild_members.server_mute` et `server_deaf` (entiers, 0 par défaut) : muet et sourdine imposés par un modérateur, repris à chaque arrivée dans un salon vocal, perdus si le membre quitte la guilde |

J4 n’ajoute aucune migration : `self_stream` et `self_video` vivent dans le registre vocal en mémoire, comme `self_mute`.

`users.avatar_path`, `users.banner_path` et `guilds.icon_path` contiennent des URL et sont exposées sous les noms `avatar_url`, `banner_url` et `icon_url`. Le rôle « tout le monde » est la ligne de `roles` où `id = guild_id` ; il n’a aucune ligne dans `member_roles`.

Pièces jointes : une ligne sans `message_id` ni `dm_message_id` est un envoi en attente, propriété de `uploader_id`. `content_type` est toujours le type déduit par le serveur ; la migration `0009` l’a remis à `NULL` pour les lignes antérieures, dont le type venait du client. `stored_name` est l’identifiant de la pièce jointe, `thumb_path` vaut `<id>_tj` (JPEG) ou `<id>_tp` (PNG). Un état de lecture à 0 signifie « rien lu ».

## 7. Recettes pour modifier le code

Ajouter une route :

1. Types de requête et de réponse dans `rcord-proto/src/rest.rs` ou `social.rs`, réexportés dans `lib.rs` au besoin. Un identifiant se type `Snowflake` (ou un de ses alias) et rien d’autre : la forme JSON en découle. Un champ qui distingue « absent » de « mis à `null` » se déclare `Option<Option<T>>` avec `deserialize_with = "nullable"`.
2. Requêtes SQL dans un fichier de `crates/rcord-db/src/repos/`, déclaré dans `repos/mod.rs`. Une écriture sur plusieurs lignes ouvre sa transaction avec `begin_immediate(pool)` ; une liste d’identifiants se passe avec `id_list` et `json_each`. Réutiliser `users::map_user` et `messages::map_message`. Une suppression qui emporte des messages les supprime explicitement avant leur salon, pour que les déclencheurs FTS5 s’exécutent. Un `INSERT … SELECT … ON CONFLICT` a besoin d’un `WHERE` (au besoin `WHERE true`).
3. Handler dans `crates/rcord-server/src/api/`, déclaré dans `api/mod.rs` et monté dans `api::router` ou par une fonction `routes()` ajoutée à `app::api_routes`.
4. Contrôle d’accès : `require_member` (404), `require_permission` pour un droit de guilde (403), `owned_guild` pour une action réservée au propriétaire, `channel_access(state, channel_id, user_id)` puis `access.require(permission)` pour un droit de salon, `managed_channel` pour une action soumise à `MANAGE_CHANNELS`, `dms::recipient_channel` pour un message privé.
5. Limite de débit : `state.throttle(&clé, limite, fenêtre)?`, après la validation des entrées. Identifiant neuf : `state.next_id().await`.
6. Erreurs : `AppError::{BadRequest, Unauthorized, Forbidden, NotFound, PayloadTooLarge, TooManyRequests, Unavailable}`.
7. Test d’intégration dans `crates/rcord-server/tests/`, sur le modèle de `e2e_messaging.rs` : SQLite en mémoire, serveur sur un port éphémère, dossier de fichiers temporaire, identifiants lus avec `JsonId::snowflake`. Test de requête dans `repos/database_tests.rs` si la route ajoute du SQL.
8. Mettre à jour `docs/protocol/rest-api.md`.

Renvoyer des messages : toute route qui renvoie des messages de salon passe par `messages::hydrate` (réactions, mentions, pièces jointes avec URL signées) ; pour des messages privés, par `hydrate` de `api/dms.rs`. Une URL signée ne se fabrique qu’avec `uploads::present`, après un contrôle d’accès.

Ajouter un événement gateway : nom et charge utile dans `rcord-proto/src/gateway.rs` (ou `social.rs` pour les messages privés), puis `state.events.send(...)` avec :

- `GatewayEvent::guild` : les membres d’une guilde ;
- `GatewayEvent::channel` : les membres d’une guilde qui ont `VIEW_CHANNEL` dans le salon ; tout événement qui concerne le contenu d’un salon doit passer par là ;
- `GatewayEvent::user`, `GatewayEvent::users` : un ou plusieurs utilisateurs (messages privés, acquittements) ;
- `GatewayEvent::joined` : un utilisateur qui entre dans une guilde, admise aussitôt pour ses connexions ;
- `GatewayEvent::left` : un utilisateur qui sort d’une guilde, retirée aussitôt de ses connexions ;
- `GatewayEvent::closed` : tous les membres d’une guilde qui vient d’être supprimée, sans relecture de la base.

`GatewayEvent::payload(&valeur)` sérialise la charge. Un nouvel opcode se traite dans `gateway/connection.rs::on_frame`. Côté interface, l’événement se lit dans `store.ts::applyDispatch` ; côté client Rust, dans `rcord-client-core/src/state.rs::apply_dispatch`. Mettre à jour `docs/protocol/gateway.md`.

Modifier l’interface :

- Tout l’état vit dans le store `app` de `lib/store.ts` ; les composants lisent `$app` et appellent les fonctions exportées, qui passent par `run()` pour afficher les erreurs et gérer une session expirée.
- Les identifiants sont des chaînes de bout en bout : `api.ts` envoie et lit du JSON ordinaire (`JSON.stringify`, `JSON.parse`), sans conversion. `idSegment` les valide avant de les placer dans une URL. Une URL signée reçue du serveur est relative : `absoluteUrl` la préfixe par l’adresse du serveur.
- Une action applique son résultat au store dès la réponse REST, et l’événement gateway correspondant réapplique le même état : chaque fonction d’application doit donc être sans effet la seconde fois (`upsertChannel`, `dropChannel`, `forgetGuild`, `replaceGuild`, `forgetRole`).
- Le contenu des messages passe par `markdown.ts` puis `RichMessage.svelte`, sans `{@html}`. Les jetons de mention ne deviennent des pastilles que s’ils figurent dans les listes résolues du message ; le composeur convertit le texte lisible en jetons à l’envoi et l’inverse à l’édition.
- Les états de lecture vivent dans `readStates` (par salon et par message privé) ; en cas de doute l’interface relit `GET /read-states` plutôt que de deviner. Elle acquitte toujours jusqu’à un message précis.
- `apps/desktop/ui/node_modules` est ignoré par Git et ne contient pas `svelte-check` : pour vérifier, copier `src` et les fichiers de configuration ailleurs, `npm install`, `npm install --no-save svelte-check puppeteer-core` (les deux ensemble), puis `npx tsc --noEmit`, `npx svelte-check --tsconfig ./tsconfig.json` et `npx vite build`.

Toucher à la voix :

- Toute sortie d’un salon vocal passe par `voice_state::leave`, `close_channel` ou `close_guild`, qui ferment aussi la session SFU (`drop_sfu_session`). Ne jamais retirer un état de `state.voice` directement.
- Tout changement d’état vocal d’un membre connecté (mute, sourdine, modération) se termine par `voice_state::sync_sfu`, qui ne fait rien en mode `p2p`.
- Une route qui change des permissions appelle `voice_state::reconcile(&state, guild_id).await` après avoir diffusé son événement : c’est elle qui retire du salon vocal un membre qui a perdu `VIEW_CHANNEL` ou `CONNECT`.
- Une commande nouvelle du SFU : variante de `SfuCommand` et `SfuReply` dans `rcord-proto/src/voice.rs`, traitement dans `Engine::execute`, test dans `engine.rs` avec le `Harness` de `client.rs`, documentation dans `voice.md` (section « Canal de contrôle »).
- Dans le moteur, chaque mutation d’un `Rtc` est suivie de `settle` (vidage complet de `poll_output`, puis des échéances déjà dues) ; les trames reçues sont mises en file (`pending`) puis relayées par `flush`, jamais pendant le vidage de leur propre émetteur.
- Côté interface, `webrtc.ts` ne fait qu’une négociation SFU à la fois (`scheduleSync`) ; un participant qui arrive prend un transceiver libre avant qu’on en ajoute un.
- L’essai Chrome du SFU exige un candidat joignable par Chrome : `RCORD_VOICE_PUBLIC_ADDR` sur l’IP du réseau local, jamais `127.0.0.1`.
- Vidéo : un drapeau d’état qui change ce qu’un participant peut publier passe par `voice_state::apply_flags` (diffusion et `STATE` vers le SFU). Toute activation de `self_stream` ou `self_video` passe par `voice_state::may_stream`. Côté SFU, une mutation des abonnements ou des drapeaux se termine par `recompute` ; une écriture vidéo vers un spectateur ne se fait que sur la couche choisie par `choose_layer`, et une nouvelle couche n’est prise que sur une image clé. Côté interface, `publishVideo`, `watchVideo` et `unwatchVideo` de `webrtc.ts` ne renégocient que si un transceiver a été ajouté ; un transceiver vidéo n’est jamais retiré.
- Le scénario Chrome vidéo tourne sur les exécutables `release`, par précaution : le chiffrement SRTP de `str0m` est bien plus lent en `debug`, mais le scénario n’a jamais été essayé avec les exécutables `debug`.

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

Prises pendant J1, validées par l’utilisateur le 11 novembre :

1. Le rôle « tout le monde » a pour identifiant celui de sa guilde. La migration `0008` peut ainsi le créer en SQL pur pour les guildes existantes, et les réglages de salon déjà posés sur l’identifiant de la guilde désignent ce rôle sans migration de données. Il est listé en dernier, n’est ni supprimable ni attribuable, et seules ses permissions se modifient.
2. Les identifiants sont émis en chaînes et acceptés en chaînes ou en entiers. Un identifiant mal écrit répond 422, comme tout corps que la route ne sait pas lire.
3. Le réordonnancement est une route groupée (`PATCH /guilds/{id}/channels`) qui émet un `CHANNEL_UPDATE` par salon déplacé. Deux salons peuvent partager une position ; l’ordre se départage par identifiant.
4. Supprimer un salon ou une guilde supprime réellement ses messages et ses fichiers. Supprimer une catégorie conserve ses salons.
5. Le propriétaire ne peut pas quitter sa guilde : il transmet la propriété (`PUT /guilds/{id}/owner`) ou la supprime. Après un transfert il redevient un membre ordinaire.
6. `GET /guilds/{id}/invites` ne liste que les invitations encore utilisables ; un membre sans `MANAGE_GUILD` ne voit et ne révoque que les siennes.
7. Fermetures du gateway : code 4009 après deux intervalles sans heartbeat ; `Reconnect` (opcode 7) puis code 4010 quand le flux d’une session est interrompu. Une session en retard sur le flux du serveur est détruite, ce qui force `Identify` et un rechargement complet.
8. Deux réglages nouveaux, `RCORD_GATEWAY_HEARTBEAT_MS` et `RCORD_GATEWAY_EVENT_BUFFER`, nécessaires pour tester ces fermetures.
9. `rcord-client-core` applique les événements de guilde, de salon, de message et de profil ; il ignore ceux de membres, de rôles et de réglages de salon : le client web est le client de référence.
10. Limites de débit : 30 modifications de guilde par minute ; les opérations sur les salons partagent le compteur des rôles (60 par minute) ; 60 révocations d’invitation par minute.
11. Événements de salon (messages, réactions, épingles) filtrés par `VIEW_CHANNEL` dans le gateway, résultat gardé par connexion et oublié à chaque événement qui change des permissions.
12. Ajouts au-delà de la demande : catégories dans l’interface, deux compteurs dans `/metrics`, pont de bureau acceptant les identifiants en chaînes, commande `listen` du CLI qui survit aux coupures, retrait des fichiers joints à la suppression d’un salon ou d’une guilde, salons par défaut créés dans la transaction de la guilde.

Prises pendant J2, validées intégralement par l’utilisateur le 11 novembre :

1. Le contenu d’un message est enregistré sous forme canonique : `@nom` devient `<@id>`, `@nom de rôle` devient `<@&id>`. Un renommage ne casse donc pas les anciennes mentions. `mentions` contient des objets utilisateur complets. Un rôle l’emporte sur un utilisateur de même nom. `<#id>` n’est ni vérifié ni listé par le serveur : c’est le client qui l’affiche.
2. Nouvelle permission `MENTION_EVERYONE` (bit 15), réglable par salon et **absente des permissions de départ** : seuls le propriétaire et les administrateurs peuvent `@everyone` tant qu’elle n’est pas accordée. Les mentions de rôle, elles, sont ouvertes à quiconque peut écrire. `@here` vise les membres qui ont une connexion gateway ouverte, quel que soit leur statut affiché.
3. Compteur de mentions : incrémenté à l’envoi seulement (une modification met les listes à jour sans notifier), remis à zéro quand l’intéressé écrit dans le salon, recompté par un acquittement sur les messages qui restent non lus, diminué de 1 quand un message qui mentionnait nommément l’utilisateur est supprimé avant lecture.
4. Les fichiers s’envoient en deux temps : `POST /uploads` avec `channel_id` ou `dm_id`, puis `attachment_ids` à l’envoi du message. L’ancien champ `message_id` de `POST /uploads` disparaît. 20 envois en attente au plus par utilisateur, purge au bout de 24 heures, 10 pièces jointes par message.
5. Une image reconnue est toujours ré-encodée ou refusée : il n’existe pas d’image servie telle que reçue. WebP est ré-encodé sans perte (seul encodeur Rust pur disponible), ce qui peut grossir le fichier ; une animation WebP est réduite à sa première image ; un GIF est recopié image par image au niveau des index de palette, donc sans perte et avec son animation. Miniature en JPEG, ou en PNG quand l’image a de la transparence. Les types enregistrés avant la migration `0009` venaient du client : ils sont remis à `NULL` et ces fichiers ne sont plus servis qu’en téléchargement.
6. Une URL signée n’est liée à aucun utilisateur : c’est un droit d’accès temporaire, délivré après contrôle de `VIEW_CHANNEL` ou de l’appartenance au message privé. Elle vaut entre une et deux fois `RCORD_ATTACHMENT_URL_TTL_SECS` et reste identique pendant une période pour profiter du cache du navigateur. Sans `RCORD_ATTACHMENT_URL_SECRET`, le secret est aléatoire et les liens meurent au redémarrage ; l’interface en redemande.
7. `PATCH` sur un message renvoie le message complet au lieu de `ok`, parce que le serveur réécrit le contenu.
8. La migration marque tout l’existant comme lu. Un nouveau membre voit non lus les salons qui contiennent déjà des messages.
9. Supprimer un message supprime ses fichiers du disque, et l’URL signée encore valide répond alors 404.
10. Dans un message privé, tout destinataire peut épingler ; seul l’auteur modifie ou supprime son message ; `@everyone` y est toujours accepté.
11. L’interface convertit elle-même en jetons les mentions choisies par autocomplétion, acquitte toujours jusqu’à un message précis, et n’affiche le compteur de mentions que sur un salon non lu.
12. Limites de débit nouvelles : 10 indicateurs d’écriture par 10 secondes, 60 acquittements par 10 secondes ; la modification d’un message partage le compteur des envois.
13. Ajouts au-delà de la demande : `DELETE /uploads/{id}` (retrait d’un fichier avant l’envoi), `GET /attachments/{id}` conservé avec en-tête et contrôle d’accès, routes `…/attachments` pour renouveler des liens, `after` en plus de `around` et `before`, épingles et indicateur d’écriture dans les messages privés, ouverture d’un lien expiré par un lien neuf au clic, `docs/architecture.md` complété.

Prises pendant J3, validées intégralement par l’utilisateur le 12 novembre :

1. Backend cryptographique : `str0m` 0.25 avec la fonction `rust-crypto`. DTLS, SRTP et leurs primitives sont en Rust pur, mais `rcgen`, qui génère le certificat DTLS, tire `aws-lc-sys` (C). Il est compilé par MSVC seul : le poste n’a ni CMake, ni NASM, ni Clang, et le premier `cargo check -p rcord-voice` a passé. C’est le cas « aws-lc-rs sans NASM » admis par la consigne ; `wincrypto` n’a pas été retenu parce qu’il ne tournerait pas sur le Pi.
2. MSRV du workspace porté de 1.84 à 1.89, minimum exigé par `str0m`. La CI utilise la toolchain stable et n’est pas touchée.
3. Le protocole UDP en clair du SFU (paquets JSON `JOIN`, `LEAVE`, `MUTE`, `PING`, RTP non chiffré, feedback TWCC lu par le SFU) est **supprimé**, comme `peer.rs` et `room.rs` : un chemin média en clair contredisait N-SEC-01 et aucun client ne le parlait. Les tests de `sfu.rs`, `peer.rs`, `room.rs` et du protocole UDP ont été remplacés par des tests du nouveau moteur avec de vrais clients `str0m` : `rcord-voice` passe de 45 à 36 tests unitaires, mais la couverture est désormais de bout en bout (DTLS-SRTP compris).
4. `twcc.rs` et `bandwidth.rs` restent : l’estimateur de débit descendant de chaque participant est nourri par les rapports de réception que `str0m` remonte (pertes, temps aller-retour) et publié par `STATUS`. Le TWCC lui-même est géré par `str0m`. `Downlink::stamp`, `Downlink::on_feedback`, `TransportFeedback::parse`, `is_rtcp_feedback`, `transport_sequence_offset` et `simulcast::select_layer` n’ont donc plus d’appelant en production : gardés et testés pour la vidéo de J4. Sont aussi publiques sans appelant hors tests et banc : `rcord_voice::sfu::request` (client du canal de contrôle, le serveur ayant le sien dans `sfu_link.rs`), `Engine::routes`, `Engine::room_stats`, `Engine::participant_count`, `RtpRouter::len`, `is_empty` et `source_of`. Validé : ces fonctions sont gardées, la partie TWCC et `select_layer` étant destinées au simulcast vidéo de J4.
5. N-PERF-04 est validé tel quel : il n’est tenu que par la couche de routage (table `RtpRouter` et tampons réutilisés du moteur, test d’allocations à zéro) : `str0m` alloue pour déchiffrer et rechiffrer chaque paquet. Le coût mesuré est dans la section 10.
6. Signalisation : le client envoie son offre à `rcord-server` (`POST /voice/sfu`), qui la relaie au SFU par un canal TCP local signé HMAC-SHA256 avec le secret vocal, une ligne JSON par requête et par réponse, la réponse étant liée à sa requête. Pas d’échange de candidats au fil de l’eau, pas de canal de données, pas de route HTTP exposée par le SFU. Toutes les requêtes du serveur vers le SFU, réponses attendues comprises, passent par une seule file ordonnée : un `DISCONNECT` mis en file avant un `OFFER` (quitter puis rejoindre aussitôt) ne peut plus fermer la session que l’`OFFER` vient d’ouvrir.
7. Le client émet toujours l’offre. Il garde un lot de transceivers `recvonly`, en réaffecte un libre à chaque arrivée (`POST /voice/sfu` sans `sdp`, commande `SUBSCRIBE`) et n’en ajoute (offre complète) que s’il n’en a plus ; il n’en retire jamais. Les m-lines sont limitées à Opus par `setCodecPreferences`. Offres mesurées dans Chrome : 7 441 octets à 10 participants, 46 269 à 64 ; plafond porté à 98 304 octets pour le SDP et 262 144 pour une ligne de contrôle.
8. Le mode `sfu` ou `p2p` appartient au salon : fixé à la première arrivée selon que le SFU répond (santé mise en cache 5 s), gardé tant que le salon est occupé. Un SFU injoignable pendant une négociation fait répondre 503 et bascule le salon en `p2p` (`VOICE_MODE_UPDATE`) ; il ne revient en `sfu` qu’une fois vidé.
9. `endpoint` et `token` restent renvoyés dès que le secret est posé, même en mode `p2p` (compatibilité avec la décision 1 et le test `e2e_mvp`) ; c’est `mode` qui décide du chemin.
10. `server_mute` et `server_deaf` sont enregistrés sur le membre (migration `0010`), même absent d’un salon vocal, et perdus s’il quitte la guilde. La sourdine serveur ne coupe pas le micro : le membre peut encore parler, comme le SFU l’applique.
11. Modération : permissions évaluées dans le salon où se trouve la cible (au niveau de la guilde si elle n’est dans aucun) ; hiérarchie stricte par rôle le plus haut, le propriétaire n’étant visé par personne ; on peut se viser soi-même ; un déplacement exige `MOVE_MEMBERS` dans le salon actuel, `VIEW_CHANNEL` et `MOVE_MEMBERS` dans la destination, et que la cible puisse y voir et s’y connecter (403 sinon) ; déplacer ou déconnecter un membre absent répond 400 ; `disconnect: false` seul ne fait rien et répond 200.
12. Éviction sur perte de `VIEW_CHANNEL` ou `CONNECT` : une fonction `reconcile` par guilde, appelée explicitement par les routes qui changent des permissions (rôle modifié, supprimé, attribué, retiré ; réglage de salon posé ou retiré ; transfert de propriété), plutôt qu’une tâche de fond abonnée aux événements.
13. Pair-à-pair : seul le membre d’identifiant le plus petit appelle, à son arrivée et à chaque arrivée d’un membre d’identifiant plus grand, avec rappel après 6 s sans connexion (cinq fois au plus). Avant J3, seul l’arrivant appelait ; le changement corrige la collision d’offres constatée dans Chrome quand tout un salon passe en même temps de `sfu` à `p2p`. Les offres reçues pendant une entrée dans le salon sont mises en file au lieu d’être perdues.
14. Le SFU ne retient aucun paquet pour le réordonnancement (`set_reordering_size_audio(0)`) : le navigateur a son propre tampon de gigue.
15. Interface : les actions de modération s’affichent d’après les permissions de guilde et la hiérarchie, et seulement pour des participants de la guilde affichée ; un droit accordé seulement par un réglage de salon n’affiche pas les boutons, même si le serveur l’accepterait. Réglages audio dans le panneau vocal (pas dans `Settings.svelte`). Reprise automatique après un échec du lien SFU : trois fois au plus, puis message d’erreur.
16. Ajouts au-delà de la demande : commande et route d’abonnements sans SDP, `VOICE_MODE_UPDATE`, commande `STATUS`, module `rcord_voice::client` (client `str0m` et réseau en mémoire, utilisés par les tests et le banc), recalage de l’horodatage quand un `mid` change de participant, `AbortOnDrop` qui ferme le canal de contrôle quand la boucle du SFU s’arrête.

Prises pendant J4, **à valider par l’utilisateur** (nuit du 12 novembre, exécution autonome) :

1. `STREAM` reste absente des permissions de départ du rôle « tout le monde », comme `MENTION_EVERYONE` : seuls le propriétaire, les administrateurs et les membres à qui un rôle ou un réglage de salon l’accorde peuvent partager leur écran ou leur caméra. Aucune migration.
2. La vérification de `STREAM` porte sur la route REST `PATCH /voice/state` (403) et sur l’opcode 4, qui ne peut pas répondre 403 : sans `STREAM`, l’opcode 4 garde silencieusement la valeur précédente du drapeau. Le SFU ne relaie la vidéo d’une source que si le serveur l’y autorise (troisième barrière).
3. Le serveur remet `self_stream` et `self_video` à `false` à chaque arrivée dans un salon (y compris un déplacement par un modérateur) et quand le membre perd `STREAM` (même réconciliation que pour `VIEW_CHANNEL` et `CONNECT`). Le client, lui, redemande ses drapeaux par `PATCH /voice/state` à chaque ré-entrée (reprise du lien SFU, reconnexion du gateway, déplacement) : le partage suit le membre si `STREAM` est accordé dans le salon d’arrivée, sinon il s’arrête.
4. L’analyseur TWCC brut de `twcc.rs` (`TransportFeedback::parse`, `is_rtcp_feedback`, `transport_sequence_offset`, `Downlink::stamp`, `Downlink::on_feedback`, `SendHistory`) reste **sans appelant en production** : `str0m` déchiffre et consomme lui-même le SRTCP, et ne livre le RTCP en clair que par `Event::RawPacket`, réservé au débogage (copie de chaque paquet). Le TWCC réel passe par l’estimation de `str0m` (`enable_bwe`, `EgressBitrateEstimate`), qui alimente `Downlink` et `select_layer`. À décider : garder ces fonctions et leurs tests, ou les supprimer.
5. L’estimation de débit de `str0m` est activée sur toutes les sessions, audio seul compris (départ à 1 000 kbit/s, débit souhaité réglé selon les abonnements vidéo) ; elle prime sur l’estimateur des rapports de réception quand elle existe.
6. Profils d’émission : 1080p30 = 360p à 300 kbit/s, 720p à 2,5 Mbit/s, 1080p à 6 Mbit/s ; 720p30 = 360p à 300 kbit/s et 720p à 2,5 Mbit/s, troisième couche inactive ; la caméra utilise le profil 720p30. Seuils de `select_layer` inchangés (`high` dès 4 000 kbit/s, `mid` dès 1 200). VP8 préféré, puis H.264.
7. Abonnement vidéo : un transceiver `recvonly` par flux regardé, réutilisé ensuite ; qualité `auto` par défaut ; mémoire de la dernière heure RTP par `mid` pour qu’un emplacement réutilisé garde une chronologie continue.
8. Changement de couche seulement sur image clé ; PLI à l’abonnement, au changement de qualité ou de couche, répété toutes les 500 ms tant que l’image clé manque ; PLI d’un spectateur relayé au plus une fois par 500 ms et par couche.
9. En pair-à-pair, la vidéo n’est pas transmise : les boutons de partage, de caméra et de visionnage sont désactivés, et un salon qui bascule en pair-à-pair arrête les partages en cours. La compatibilité demandée avec le repli pair-à-pair se limite donc à ne pas casser la voix.
10. Ajouts au-delà de la demande : commande d’exploitation `rcord-voice status`, `rooms` et champs vidéo (`twcc_kbps`, `nacks`, `publishing`, `watching`…) dans `STATUS`, journal de charge du SFU toutes les 60 s, couches réellement envoyées affichées chez l’émetteur.
11. Infrastructure de test : `Harness::pump` traite désormais les échéances dues des clients et du moteur pendant le pompage, comme une vraie boucle d’événements ; aucune assertion existante n’a été retirée ni affaiblie (les tests de J3 ont seulement suivi les nouvelles signatures : `SfuCommand::State` et `Offer` à deux champs de plus, `Outbound::rebase` avec l’origine et le pas, `SfuReply::Status` avec `rooms`).
12. Le scénario Chrome de J4 tourne sur les exécutables `release`, par précaution (jamais essayé en `debug`) ; les sources vidéo sont les sources factices de Chrome (`--use-fake-device-for-media-stream`, sélection automatique de l’écran).

## 9. Défauts et limites connus

Gateway :

- Une requête qui envoie un événement de salon entre l’écriture d’un changement de permission et la diffusion de l’événement de ce changement est jugée avec l’ancienne permission ; l’écart dure le temps d’une requête.
- `VOICE_STATE_UPDATE`, `VOICE_MODE_UPDATE` et `VOICE_SPEAKING` restent diffusés à toute la guilde, salon vocal visible ou non.
- (Corrigés en J3 : un membre privé de `VIEW_CHANNEL` ou `CONNECT` est retiré du salon vocal ; `GUILD_CREATE` porte `voice_states`.)
- Un événement rejoué par `Resume` peut porter une URL signée périmée ; l’interface la renouvelle.

API et persistance :

- Pas de route pour expulser ou bannir un membre (jalon J5).
- Les permissions d’une catégorie ne sont pas héritées par ses salons.
- Compteur de mentions : un acquittement partiel compte un `@here` comme un `@everyone` ; supprimer un message qui mentionnait un rôle ou tout le monde ne retire rien aux compteurs ; un membre qui perd puis retrouve l’accès à un salon garde l’ancien compteur.
- Une URL signée reste utilisable jusqu’à son expiration par qui la détient, même s’il a perdu l’accès au salon entre-temps (deux heures au plus par défaut).
- Les fichiers audio, vidéo et tous les fichiers non reconnus comme image sont stockés tels quels, métadonnées comprises. Les images HEIC et AVIF ne sont pas ré-encodées : elles ne se téléchargent que comme fichiers.
- Une image de plus de 40 millions de pixels est refusée. Un WebP ré-encodé sans perte peut dépasser la taille du fichier envoyé.
- Aucun quota de stockage par utilisateur ni global au-delà de la limite de débit des envois et des 20 envois en attente.
- Les miniatures passent par la limite de débit par adresse IP (120 requêtes en rafale) : un salon très chargé en images se charge par vagues.
- Les mentions de salon `<#id>` ne sont pas vérifiées par le serveur.
- Dix tentatives de connexion en cinq minutes bloquent ce nom d’utilisateur, titulaire compris. L’inscription n’a pas de limite propre.
- Les invitations expirées ou épuisées restent en base tant qu’elles ne sont pas révoquées.
- Aucun plafond sur le nombre de salons d’une guilde.

Sécurité, laissée en l’état :

- Jetons de session stockés en clair dans SQLite ; sessions expirées jamais purgées.
- CORS permissif ; l’authentification passe par un en-tête, pas par un cookie.
- `request_log` et `TraceLayer` journalisent les URL, donc les codes d’invitation, les termes de recherche et les signatures des URL de fichiers.
- `GET /metrics` est public.
- Derrière un proxy distant, tous les clients partagent le seau de limite de débit du proxy.

Voix :

- Le chiffrement du média est de saut en saut : le SFU déchiffre et rechiffre chaque trame et pourrait l’écouter.
- Le canal de contrôle serveur ↔ SFU est authentifié mais pas chiffré ; il porte les SDP (identifiants ICE, empreintes DTLS). Il doit rester sur la boucle locale ou un réseau privé.
- Un seul candidat annoncé par le SFU (IPv4 ou IPv6, jamais les deux) ; IPv6 jamais essayé ; pas de TURN (F-VOICE-10), donc rien ne passe si l’UDP est bloqué.
- Les sessions du SFU vivent en mémoire : un redémarrage de `rcord-voice` coupe les appels ; les navigateurs s’en aperçoivent quand l’ICE échoue, puis refont `/voice/join` (trois reprises au plus).
- Un salon basculé en `p2p` y reste jusqu’à ce qu’il soit vide, même si le SFU revient.
- En pair-à-pair, `server_mute` et `server_deaf` ne sont appliqués que par les clients.
- Les notifications `STATE` et `DISCONNECT` vers un SFU injoignable sont perdues (journalisées).
- Le volume au-delà de 100 % (passage par un `GainNode`) n’a été vérifié ni à l’oreille ni par une mesure dans Chrome, dans aucun des deux modes.
- Le choix de la sortie dépend de `setSinkId` (éléments audio et `AudioContext`) : sans lui, la liste est désactivée. Le retour local du test du micro peut produire de l’écho sans casque.
- Un `POST /voice/join` sans connexion gateway est retiré au bout de 60 à 90 secondes.
- Mesures du jalon J3 sur le Pi (coût du chiffrement, latence de bout en bout) jamais faites : le banc n’a tourné que sur le PC de développement.
- La compilation de `aws-lc-sys` pour le Pi (`aarch64-unknown-linux-gnu` par `cross`) n’a jamais été tentée : le choix de `rust-crypto` plutôt que `wincrypto` repose sur ce point non prouvé.
- `deploy/docker/docker-compose.yml` place serveur et SFU dans deux conteneurs : avec `RCORD_VOICE_CONTROL_ADDR` et `RCORD_VOICE_CONTROL_BIND` par défaut (`127.0.0.1:50001`), le serveur ne joint pas le SFU et tous les salons restent en pair-à-pair sans erreur visible. Ni les unités systemd, ni Docker, ni `docs/deploy-raspberry-pi.md` ne mentionnent encore `RCORD_VOICE_CONTROL_*` et `RCORD_VOICE_PUBLIC_ADDR` (jalon J6).

Vidéo (J4) :

- H.264 est négocié par le SFU mais jamais exercé : tous les tests et le scénario Chrome passent par VP8.
- 6 Mbit/s n’est qu’un plafond configuré ; avec les sources factices, le débit reçu est resté sous 1 Mbit/s, et la cadence décodée à 19 ou 20 i/s (jamais 30 mesurés). Aucune mesure sur le Pi, entre deux machines ni sur un vrai réseau ; le coût CPU du SRTP vidéo dans le SFU n’a pas été mesuré.
- Chrome n’active la couche `high` qu’une fois son estimation de débit montant suffisante ; en mode `auto`, un spectateur commence sur la couche que donne 1 000 kbit/s (`low`). Dans Chrome, le mode `auto` n’a jamais choisi `high` (estimations relevées entre 1 091 et 1 718 kbit/s).
- Aucune hystérésis aux seuils de `select_layer` : une estimation qui oscille autour de 1 200 ou 4 000 kbit/s peut faire changer de couche à chaque image clé, avec un PLI toutes les 500 ms.
- Pas de vidéo en pair-à-pair ; pas d’audio du système (F-STREAM-05) ; pas de 1080p60 (F-STREAM-06).
- Après une reconnexion du gateway, le serveur retire puis recrée l’état vocal du membre : ses spectateurs voient leur lecteur se fermer et doivent cliquer de nouveau sur « Regarder ».
- Le chiffrement reste de saut en saut pour la vidéo comme pour l’audio : le SFU déchiffre chaque image.
- L’analyseur TWCC brut de `twcc.rs` n’est pas utilisé en production (section 8, choix 4).

Interface, bureau, exploitation :

- Notifications : celles du navigateur seulement, après autorisation donnée dans le panneau de réglages ; pas de réglage par serveur ou par salon ni de mode « ne pas déranger » (F-NOTIF-03 et 04, jalon J7).
- Un salon jamais lu affiche le séparateur « Nouveaux messages » avant le premier message chargé.
- Un `@nom` resté en texte brut dans un ancien message n’est plus rendu en pastille : seuls les jetons résolus le sont.
- Les salons se réordonnent par boutons « monter » et « descendre », pas par glisser-déposer.
- L’icône d’un serveur est une URL saisie, pas un fichier envoyé.
- Le projet de l’interface n’a pas de `favicon.ico` : le navigateur journalise un 404 au chargement.
- Les aperçus de liens n’interrogent pas le site : carte avec l’hôte et le chemin, ou l’image elle-même quand l’URL finit par une extension d’image.
- `rcord-desktop` n’est pas une application Tauri.
- `rcord-client-core` et le CLI ne couvrent ni les membres, ni les pièces jointes, ni `POST /voice/leave`, ni aucune route sociale, de J1 ou de J2 ; ils lisent les nouveaux champs des messages mais n’en font rien.
- Scripts de déploiement, Docker et protocole de mesure jamais essayés sur la cible ; `rcord-loadtest` jamais lancé contre un serveur.

## 10. Vérifications

Les contrôles de ce tableau ont tourné dans la nuit du 12 novembre 2026 sur l’arbre de travail final de J4, après la dernière modification du code, sauf mention contraire.

| Contrôle | Dernier résultat | Remarque |
| --- | --- | --- |
| `cargo fmt --all` | **ne se lance plus** (`cargo-fmt.exe` bloqué, erreur 4551) | remplacé par `rustfmt --edition 2021 --check` sur le fichier racine de chacune des 19 cibles de `cargo metadata` (18 en J3, plus `e2e_stream_sfu`) : sortie 0 |
| `cargo clippy --workspace --all-targets -- -D warnings` | passe, aucun avertissement | une remarque corrigée en cours de route (durée de vie explicite inutile dans un test) |
| `cargo test --workspace --no-fail-fast` | **307 passés, 0 échec** | dernier des trois passages de la nuit, sur l’arbre final, sans aucun blocage 4551 ; blocages 4551 : au 1er passage, exécutables de test de `rcord-cli`, `rcord-db`, `rcord-desktop` et `e2e_voice_sfu` ; au 2e (après changement de date de leurs sources), `rcord-db`, `e2e_mvp` et `e2e_stream_sfu` ; au 3e, sur l’arbre final, aucun. Chaque fois relié en changeant la date du fichier source de la cible, sans changer son contenu |
| `cargo test -p rcord-voice --benches` | `rtp_router` 2 sur 2, `srtp_pipeline` 4 sur 4 | mode test des bancs, celui que lance `--all-targets` dans la CI |
| `cargo bench -p rcord-voice --bench srtp_pipeline` | **pas remesuré en J4** : les chiffres de J3 (14,2 µs côté SFU pour 6 participants, 28,5 µs pour 10) datent d’avant l’estimation de débit et le pacer de `str0m` dans le chemin | profil `release`, PC de développement ; **pas une mesure sur le Pi** |
| `tsc --noEmit` | 0 erreur | copie hors dépôt de `apps/desktop/ui` |
| `svelte-check --fail-on-warnings` | 0 erreur, 0 avertissement sur 109 fichiers | même copie |
| `vite build` | passe sans avertissement ; JavaScript 292,49 ko (92,90 ko compressé), CSS 52,37 ko (8,32 ko compressé) | même copie |
| Spike Chrome préalable | `getDisplayMedia` fonctionne sans interface (écran factice 1920×1080 à 30 i/s, caméra factice 1280×720 à 20 i/s) ; le simulcast ne se vérifie pas en boucle locale (un `RTCPeerConnection` récepteur refuse `a=simulcast`) | script jetable hors dépôt |
| Vidéo dans Chrome sans interface, **contre les vrais `rcord-server.exe` et `rcord-voice.exe` (release)** | **44 contrôles sur 44**, trois passages consécutifs | trois navigateurs isolés, base SQLite sur disque, `vite preview`, candidat SFU sur l’IP du réseau local, état du SFU lu par `rcord-voice status` ; détail ci-dessous ; aucune exception JavaScript ; scénario et `RUN.md` hors dépôt (dossier de travail de la nuit) |
| Voix dans Chrome, scénario de J3 (46 contrôles) | **non rejoué en J4** | le résultat de J3 portait sur l’arbre de J3 |
| Interface dans Chrome contre le vrai serveur, parcours de J2 | 41, 16 et 8 contrôles | sur le commit de J2, pas refaits depuis |
| GitHub Actions | résultat jamais relevé | — |
| `cargo deny`, test de charge, déploiement Pi, voix ou vidéo entre deux réseaux, mesures sur le Pi | jamais exécutés | — |

Répartition des 307 tests : `rcord-cli` 4, `rcord-client-core` 41, `rcord-db` 38 (dont 14 sur une vraie base en mémoire), `rcord-desktop` 4, `rcord-loadtest` 4, `rcord-proto` 33, `rcord-server` 99 unitaires, 10 dans `e2e_consolidation.rs`, 7 dans `e2e_messaging.rs`, 4 dans `e2e_mvp.rs`, 7 dans `e2e_social.rs`, 7 dans `e2e_voice_sfu.rs` et 1 dans `e2e_stream_sfu.rs`, `rcord-voice` 48 (36 en J3).

Ce que couvrent les tests ajoutés en J4 :

| Sujet | Tests |
| --- | --- |
| Moteur SFU, vidéo (`engine.rs`, clients `str0m` en mémoire, VP8 synthétique, DTLS-SRTP réel) | `a_screen_share_reaches_only_the_viewers_who_watch_it` (abonnement sélectif, PLI à l’abonnement, attente de l’image clé, désabonnement, chronologie +3 000) ; `video_is_dropped_unless_the_server_allows_the_source` ; `simultaneous_screen_shares_are_routed_to_their_own_viewers` ; `simulcast_layers_follow_the_requested_quality_with_keyframe_requests` (1080p → `high`, 720p → `mid` après PLI et image clé, auto → `select_layer` de l’estimation) ; `an_automatic_viewer_follows_its_downlink_estimate` (estimation TWCC de `str0m` présente) ; `viewer_keyframe_requests_are_relayed_to_the_publisher_and_throttled` ; `video_lost_towards_a_viewer_is_recovered_by_nack_retransmission` (un paquet média perdu, NACK reçu par le SFU, toutes les images arrivent) ; `a_video_mid_reused_for_another_source_keeps_a_continuous_timeline` |
| Choix de couche et allocations | `simulcast.rs` : `explicit_quality_and_estimates_are_bounded_by_the_layers_on_offer` ; `rtp_router.rs` : `video_layer_decisions_on_the_routing_path_do_not_allocate` (N-PERF-04) ; `twcc.rs` : `the_congestion_controller_estimate_takes_precedence_while_it_lasts` |
| Boucle du SFU | `the_status_command_reaches_the_control_channel_on_the_loopback` ; `STATUS` porte `rooms` |
| Protocole | `video_subscriptions_publications_and_layers_have_stable_json_shapes` ; `self_video` dans `VoiceStateEvent` et `VoiceStateUpdate` |
| Serveur | `video_publications_are_bounded_and_unique` ; `video_flags_are_tracked_and_reset_by_a_move` |
| De bout en bout (`e2e_stream_sfu.rs`, vrai SFU par UDP et TCP, vrai serveur) | `screen_shares_and_cameras_reach_only_their_viewers_through_the_sfu` : 400 hors salon et sans champ ; 403 pour `self_stream`, `self_video` sans `STREAM` ; opcode 4 qui n’active rien sans `STREAM` ; rôle `STREAM` accordé ; publication simulcast et deux sources ; aucun paquet vidéo vers un non-abonné ; PLI à l’abonnement ; deux partages simultanés ; caméra ; bascule 1080p → 720p avec PLI sur `mid` ; auto selon l’estimation ; désabonnement ; arrêt du partage ; retrait de `STREAM` qui coupe la vidéo et répond 403 ensuite |

Scénario Chrome de J4 (`puppeteer-core`, non conservé dans le dépôt), 44 contrôles sur 44 : trois comptes (Alice propriétaire, Bob avec un rôle `STREAM`, Carol sans) rejoignent le salon par le SFU ; Carol voit le partage désactivé et reçoit 403 ; Alice partage son écran en 1080p, son navigateur envoie plusieurs couches simulcast (`low` 640×360, `mid` 1280×720, `high` quand l’estimation le permet) et le SFU en reçoit trois ; badges `LIVE` ; avant de regarder, Bob ne reçoit aucune trame vidéo (`video_frames_out` à 0 dans `STATUS`) ; il regarde : vraies trames décodées (variance de luminance non nulle), statistiques affichées, PLI émis ; 720p → couche `mid` et 1280×720 décodé ; 1080p → couche `high` et 1920×1080 décodé ; auto → la couche que donne `select_layer` pour l’estimation TWCC ; caméra d’Alice regardée en même temps (deux lecteurs), changement de flux actif, plein écran ; micro coupé chez Alice et sourdine chez Bob sans effet sur la vidéo ; Bob partage aussi : Carol regarde les deux écrans, Alice celui de Bob, et le SFU ne route vers Carol que ces deux flux ; la voix circule pendant la vidéo ; Bob arrête de regarder : `video_frames_out` cesse aussitôt d’augmenter ; le gateway d’Alice est coupé : elle rentre seule dans le salon et reprend écran et caméra, Carol la regarde de nouveau ; Alice arrête : badge et lecteur disparaissent ; Bob perd `STREAM` : son partage s’arrête de lui-même, les lecteurs se ferment, le SFU lui retire le droit ; Alice coupe sa caméra.

Non vérifié en J4 : H.264 ; vraie caméra et vrai écran ; Firefox et Safari ; deux machines, vrai réseau, perte réelle ; débit de 6 Mbit/s et cadence de 30 i/s ; le Pi ; le scénario audio de J3 ; le scénario en exécutables `debug` ; dans l’interface, la reprise du partage après un échec du lien SFU, après un déplacement par un modérateur, le refus 403 à la reprise, l’arrêt du partage au passage en pair-à-pair et le changement de profil pendant un partage (code écrit, jamais exécuté) ; le choix de la couche `high` par le mode `auto`.

Contrôles de J3, sur l’arbre de J3 (nuit du 11 au 12 novembre), gardés pour mémoire : 291 tests passés ; 46 contrôles dans Chrome (voix par le SFU entre trois navigateurs, reprise après coupure du gateway, qualité réseau, périphériques, test du micro, modération, repli pair-à-pair) ; banc Criterion ci-dessus.

Répartition des 291 tests de J3 : `rcord-cli` 4, `rcord-client-core` 41, `rcord-db` 38 (dont 14 sur une vraie base en mémoire), `rcord-desktop` 4, `rcord-loadtest` 4, `rcord-proto` 32, `rcord-server` 97 unitaires, 10 dans `e2e_consolidation.rs`, 7 dans `e2e_messaging.rs`, 4 dans `e2e_mvp.rs`, 7 dans `e2e_social.rs` et 7 dans `e2e_voice_sfu.rs`, `rcord-voice` 36. Sur le commit de J2 ils étaient 284.

Ce que couvrent les tests ajoutés ou réécrits en J3 :

| Sujet | Tests |
| --- | --- |
| Moteur SFU (`engine.rs`, clients `str0m` en mémoire, DTLS-SRTP réel) | relais vers les autres participants avec charge utile identique ; mute et sourdine retirés des routes ; déconnexion ; jeton faux, d’un autre utilisateur ou salon, rejoué, conflit de SSRC, clé de session fausse, SDP illisible ; renégociation vers un arrivant ; `mid` réaffecté avec ligne de temps continue (+960) ; nouvelle session qui remplace l’ancienne ; purge des sessions jamais connectées ; recalage de l’horodatage |
| Boucle et canal de contrôle (`sfu.rs`) | négociation par TCP signé puis DTLS-SRTP par UDP réel, `STATUS`, `DISCONNECT`, secret faux refusé ; choix du candidat annoncé |
| Table de routage | routage par SSRC avec source épinglée ; 1 000 recherches sans aucune allocation |
| Enveloppe de contrôle (`rcord-proto`) | signature, falsification, décalage d’horloge, réponse liée à sa requête ; formes JSON des commandes ; `VoiceStateEvent` avec ou sans drapeaux serveur ; `VOICE_MODE_UPDATE` |
| Lien serveur → SFU (`sfu_link.rs`) | réponses authentifiées, réponse signée par un autre secret ignorée, refus remonté, SFU absent ou non configuré |
| Registre vocal | mode figé tant que le salon est occupé ; drapeaux serveur gardés ; déplacement qui hérite du mode ; évictions |
| Migration `0010` | `server_mute_and_deafen_flags_persist_per_member` |
| De bout en bout (`e2e_voice_sfu.rs`, vrai SFU par UDP et TCP) | `sfu_sessions_relay_srtp_audio_between_participants` (trois clients, jetons d’autrui et faux refusés, jeton rejoué, mute et sourdine volontaires, départ, récepteur réaffecté par `POST /voice/sfu` sans SDP) ; `losing_the_sfu_mid_call_switches_the_room_to_peer_to_peer` (503, `VOICE_MODE_UPDATE`, arrivées suivantes en `p2p`) ; `an_unreachable_sfu_leaves_voice_in_peer_to_peer_mode` ; `guild_create_carries_the_voice_states_of_the_guild` ; `voice_moderation_mutes_deafens_moves_and_disconnects_within_the_hierarchy` (403 sans permission, sur le propriétaire, sur un rôle plus haut, vers un salon interdit ; 404 ; 400 ; effet réel sur le média ; persistance) ; `members_losing_view_or_connect_are_evicted_from_voice` (réglage de salon, puis permissions du rôle « tout le monde ») ; `leaving_and_rejoining_at_once_keeps_the_new_sfu_session` (quitter puis rejoindre aussitôt le même salon) |

Scénario Chrome de J3 (`puppeteer-core`, non conservé dans le dépôt), 46 contrôles : Alice et Bob rejoignent en mode SFU (une seule `RTCPeerConnection`, DTLS connecté, `SRTP_AEAD_AES_256_GCM`, offre avec jeton acceptée), l’audio circule dans les deux sens avec de l’énergie ; qualité réseau affichée (ping, perte, gigue) ; micro coupé par Bob puis réactivé : le flux s’arrête puis revient chez Alice ; le WebSocket du gateway de Bob est fermé de force : il rouvre seul une session SFU avec un jeton neuf et l’audio reprend dans les deux sens ; Carol arrive (deux récepteurs chez chacun), part et revient : Alice réaffecte le récepteur libéré par une mise à jour sans SDP, sans nouveau transceiver, et l’entend de nouveau ; actions de modération visibles pour la propriétaire et non pour Bob ; muet serveur (badges, bouton désactivé, flux coupé par le SFU, puis rendu), sourdine serveur (Bob n’entend plus mais parle encore), déconnexion forcée, déplacement vers « Scène » où Bob se reconnecte de lui-même ; réglages audio : jauge du test du micro, listes d’entrées et de sorties, sortie modifiable, choix gardés dans `localStorage`, micro remplacé en plein appel sans interrompre l’envoi, micro choisi entendu dans « Scène » ; taille des offres de Chrome mesurée ; enfin `rcord-voice` est arrêté en plein appel : le salon bascule en pair-à-pair chez tous, et l’audio circule entre Alice et Carol.

Non vérifié en J3 : volume au-delà de 100 % ; vraie carte son et vrai changement de sortie audible ; deux machines ou deux réseaux ; Firefox et Safari ; six personnes réelles ; le Pi, y compris la compilation croisée de `aws-lc-sys` ; la reprise du client après un échec ICE (`connectionState` à `failed`, par exemple SFU redémarré) : dans le scénario, le repli est venu du 503 et de `VOICE_MODE_UPDATE` ; la fermeture côté SFU d’une session dont l’ICE reste coupé 10 secondes (seule la purge des sessions jamais connectées est testée).

Ce que couvrent les tests ajoutés en J2 :

| Sujet | Tests |
| --- | --- |
| Migration `0009` | `migration_0009_keeps_attachments_and_marks_existing_history_as_read` : rejouée sur une base au schéma `0008` peuplée (messages, pièce jointe, message privé) |
| N-SEC-05 | `storage/media.rs` : types déduits des octets, EXIF retiré et orientation appliquée (JPEG), données de fin de fichier retirées (PNG), WebP, GIF animé sans son commentaire, images cassées ou trop grandes refusées ; `e2e_messaging::uploads_are_verified_reencoded_and_served_through_signed_links` (HTML annoncé comme PNG servi en téléchargement, faux PNG refusé, 413 au-delà de 10 Mio, aucun fichier temporaire laissé) ; `pending_uploads_are_capped_per_user` |
| N-SEC-06 | `storage/signed_url.rs` (signature liée à l’identifiant, à la variante et à l’expiration) ; dans `e2e_messaging` : téléchargement sans en-tête, `Range`, signature falsifiée, expirée ou d’une autre variante refusée, accès retiré après masquage du salon, 404 après suppression du message |
| F-MSG-04 | `api/mentions.rs` (noms, rôles à espaces, ponctuation, code, adresses, jetons, `@everyone`) ; `mentions_are_resolved_by_the_server_and_counted_per_reader` (compteurs par lecteur, salon masqué, `@here`, permission par réglage de salon, édition, suppression) ; `partial_acknowledgements_recount_the_mentions_that_remain` |
| F-MSG-05 | `typing_indicators_reach_only_those_who_can_see_the_conversation` (salon masqué, permission d’écrire, limite de débit, message privé sans écho à l’auteur) |
| F-MSG-07 | liste des personnes ayant réagi, salons et messages privés |
| F-MSG-09 | `read_states_follow_messages_acks_and_other_sessions` (`READY`, acquittement partiel, total, borné, sans corps, autres sessions, salon vocal, salon masqué, messages privés) |
| F-SOC-03 | `direct_messages_match_channels_feature_for_feature` et, côté requêtes, `direct_messages_have_replies_reactions_pins_files_and_unread_counts` |
| F-SRCH-04 | `search_results_can_be_opened_in_their_context` (`around`, `after`, `before`, bornes, message supprimé, salon masqué) ; `history_windows_page_before_after_and_around_a_message` |
| Présence à l’arrivée | `e2e_consolidation::members_leave_and_arrivals_and_departures_are_announced` vérifie désormais que `GUILD_CREATE` porte la présence du membre déjà connecté ; `ready_accepts_payloads_without_the_optional_snapshots` qu’un `GUILD_CREATE` sans `presences` reste lisible |

Scénarios Chrome contre le vrai serveur (scripts `puppeteer-core`, non conservés dans le dépôt) :

- **Principal, 41 contrôles** : inscription de deux comptes, serveur et invitation ; celui qui rejoint voit aussitôt en ligne le membre déjà connecté ; image envoyée par le composeur avec progression, miniature chez l’auteur et chez l’autre en direct, original téléchargé sans en-tête ; indicateur d’écriture ; point de non-lu sur le salon et le serveur ; mention par autocomplétion, pastille, badge rouge, notification et son en arrière-plan ; séparateur « Nouveaux messages », acquittement automatique, « Marquer comme lu » ; `@everyone` et `#salon` par autocomplétion ; liste des personnes ayant réagi ; message privé (non-lu sur l’accueil et la conversation, écriture, réponse, édition, réaction, épingle et panneau, fichier joint, suppression) ; écran de permissions de salon (refus d’écrire constaté chez l’autre sans recharger, puis retour à l’héritage) ; recherche, « Aller au message » avec bascule de salon, contexte et surbrillance, puis chargement jusqu’au présent.
- **Complémentaire, 16 contrôles** : mention d’un rôle au nom à espaces, pastille à la couleur du rôle, compteur sur un serveur que l’autre n’affiche pas, `@here` ; vidéo WebM enregistrée dans la page puis collée, lue chez l’autre par l’URL signée ; fichier audio glissé-déposé et lu ; zone de dépôt signalée ; retrait d’un envoi avant le message ; fausse image refusée par le serveur et signalée dans le composeur.
- **Expiration, 8 contrôles** : liens d’une durée de 60 secondes, attente réelle de leur expiration, refus du serveur (403), puis renouvellement par l’interface quand l’image échoue et quand on clique sur le lien.

Non vérifié : l’invite de permission réelle du navigateur pour les notifications (le script remplace `Notification`), les notifications dans une application de bureau, les animations WebP, les très grandes images sur le Pi (temps et mémoire de ré-encodage).

Contraintes de la machine Windows :

- `cargo test --workspace` se lance directement sur cette machine à la fin de chaque passe (autorisé par l’utilisateur le 11 novembre).
- **Blocage 4551.** La stratégie de contrôle d’application bloque au hasard des binaires fraîchement liés (« Une stratégie de contrôle d’application a bloqué ce fichier »). Un binaire qui a passé une fois continue de passer ; un binaire bloqué le reste tant qu’il n’est pas relié. Ce qui marche, sans toucher à aucun réglage de sécurité : changer la date de modification du fichier source de la cible bloquée (aucun changement de contenu, `git status` reste propre) pour forcer une nouvelle édition de liens, puis relancer la suite complète avec `--no-fail-fast`. Pendant J2 ce sont les exécutables de test de `crates/rcord-server/src/main.rs` et `crates/rcord-voice/src/main.rs` (aucun test dedans) qui ont été bloqués ; un seul essai a suffi. Pendant J3 : les exécutables de test de `rcord-proto`, `rcord-server`, `e2e_voice_sfu`, `rcord-client-core` et du banc `srtp_pipeline`, chaque fois relié du premier coup. Un blocage n’est jamais un échec de test, et ne se rapporte pas comme tel.
- **Pendant J4** : en `release`, le script de compilation de `icu_properties_data` a été refusé dans un répertoire cible neuf, levé par `cargo clean --release -p icu_properties_data` (un essai) ; en test, aux deux premiers passages, les exécutables de `rcord-cli`, `rcord-db`, `rcord-desktop`, `e2e_voice_sfu`, puis `rcord-db`, `e2e_mvp` et `e2e_stream_sfu`, reliés en changeant la date de leur fichier source ou par la recompilation qui a suivi les modifications du code ; dernier passage sans blocage.
- **Macro procédurale bloquée.** En J3, la DLL fraîchement liée de `serde_derive` (crate du registre, sans source à toucher) a été refusée ; le symptôme était trompeur : « can't find crate for `serde` » avant d’afficher l’erreur 4551. Remède sans toucher à la sécurité : `cargo clean -p serde_derive` puis recompiler, ce qui relie la DLL (un essai a suffi).
- **`cargo-fmt.exe` bloqué.** Depuis le soir du 11 novembre, l’exécutable `cargo-fmt.exe` de la toolchain est lui-même refusé, et il ne peut pas être relié. `rustfmt.exe` passe : formater et vérifier en lançant `rustfmt --edition 2021 [--check]` sur le `src_path` de chaque cible de `cargo metadata --no-deps --format-version 1`.
- Chrome est installé dans `C:\Program Files\Google\Chrome\Application\chrome.exe`. Une image déjà affichée n’est pas redemandée au serveur quand on lui réaffecte la même URL : pour éprouver un lien expiré, il faut une URL différente.
- Python 3.13 est disponible avec `sqlite3` et FTS5.

Workflow `.github/workflows/ci.yml` : `cargo fmt --check`, `cargo clippy`, `cargo test --workspace --all-targets`, puis cargo-deny et l’audit RustSec, ces deux derniers en `continue-on-error`. Il ne vérifie pas l’interface.

## 11. Prochaines étapes

L’ordre suit les jalons du cahier des charges 2.0 (section 11) ; le contenu exact de chaque jalon y est listé par identifiant d’exigence.

1. Faire valider les douze choix de J4 (section 8), en particulier le sort de l’analyseur TWCC brut et l’absence de `STREAM` dans les permissions de départ, puis committer.
2. Relever le résultat de GitHub Actions sur les commits de J1 à J4.
3. Fin de J3 et J4 sur le Pi : `cargo bench -p rcord-voice --bench srtp_pipeline` (à remesurer de toute façon avec l’estimation de débit), coût du SRTP vidéo, relevé de latence, salon de 6 personnes réelles, partage d’écran entre deux machines avec un vrai écran et une vraie caméra, débit de 6 Mbit/s et cadence de 30 i/s mesurés ; H.264 avec un navigateur qui le préfère ; rejouer le scénario audio de J3.
4. J5 à J8 : modération et administration, sécurité et déploiement sur le Pi (Caddy, pare-feu UDP, `RCORD_VOICE_PUBLIC_ADDR`), bureau Tauri, mesures et rapport. TURN (F-VOICE-10) et la vidéo en pair-à-pair restent à placer.

## 12. Consignes de travail

1. Commencer par cette fiche et `git status` ; ne pas écraser les changements locaux.
2. Aucun commentaire dans le code écrit ou modifié (`//`, `/* */`, commentaires de documentation, `--` en SQL, `<!-- -->` en Svelte). Un fichier touché perd ses commentaires ; ceux des fichiers non touchés restent en place.
3. Aucun stub : pas de `todo!`, `unimplemented!` ni fonction factice.
4. Les fonctions préparées pour une phase future sont volontaires : ne pas les supprimer parce qu’elles sont inutilisées, et préférer une exemption Clippy ciblée à un `allow` global.
5. Ne pas activer de dépendance native lourde (Tauri, WebView2, WiX, pile WebRTC native) si la compilation locale risque de casser. N’ajouter que des dépendances en Rust pur. Pour str0m (D1, appliquée en J3) : backend cryptographique Rust pur ou compatible MSVC uniquement, sans installation système externe (ni OpenSSL, ni NASM, ni CMake) ; c’est `rust-crypto`, dont seul `rcgen` tire du C (`aws-lc-sys`, compilé par MSVC).
6. Terminer une tâche par le formatage, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, puis `tsc --noEmit`, `svelte-check` et `vite build` sur une copie hors dépôt, et un essai de l’interface dans Chrome contre le vrai serveur. Noter en section 10 le résultat exact de chaque contrôle. Face à un blocage 4551, suivre la procédure de la section 10 (y compris pour le formatage) et ne jamais toucher aux réglages de sécurité.
7. Écrire le code dans les fichiers, sans le recopier dans la conversation. Ne committer que sur demande, avec le message fourni.
8. Tenir à jour `docs/protocol/` avec le code, et cette fiche selon la section 14.
9. Répondre en français.
10. Le PDF de la version 1.0 n’est plus à rouvrir : `docs/cahier-des-charges.md` (version 2.0) fait foi.
11. Si `CODE_GRAPH.md` existe à la racine, le lire juste après cette fiche, avant d’explorer le code.
12. Interroger le graphe (`graphify query`, `graphify path`, `graphify explain`) plutôt que de parcourir les fichiers ; ne lire un fichier source que pour le modifier. Sur ce poste, `graphify.exe` est bloqué (4551) : lancer `C:/Users/SushAos/AppData/Roaming/uv/tools/graphifyy/Scripts/python.exe -m graphify …`.
13. Après un `git pull` ou un gros changement de structure (nouvelle crate, nouveau module, routes ajoutées), lancer `graphify update .` puis régénérer `CODE_GRAPH.md`.
14. Graphify (`graphify-out/`, `.claude/skills/graphify/`, `.graphifyignore`, hooks) et `CODE_GRAPH.md` sont locaux et non versionnés (exclus par `.git/info/exclude`) ; s’ils sont absents, travailler comme avant.
15. L’essai Chrome de la vidéo se lance sur les exécutables `release` (choix de précaution, `debug` jamais essayé) ; l’état du SFU se lit par `rcord-voice status` avec la configuration du SFU et `RUST_LOG=off`.

## 13. Journal des passes

Le texte détaillé des passes antérieures à la passe sociale reste lisible avec `git show a274303:ETAT_PROJET.md`.

**Nuit du 12 novembre 2026 — jalon J4, partage d’écran et vidéo par le SFU (non committé).** Exécution autonome lancée par l’orchestrateur de la file nocturne. Bascule d’abord isolée : VP8, H.264 et l’estimation de débit de `str0m` activés sans casser les 36 tests du SFU ni les 7 de `e2e_voice_sfu`. Constat bloquant pour la consigne « brancher `twcc.rs` » : `str0m` ne livre pas le RTCP déchiffré, l’analyseur TWCC brut reste donc sans appelant en production (déclaré, à valider) ; le TWCC réel passe par l’estimation de `str0m`, qui alimente `select_layer`. SFU : publications vidéo, abonnements sélectifs, routes par source, simulcast avec choix de couche par spectateur, PLI à l’abonnement et relais des PLI, compteur NACK, `STATUS` enrichi, commande `rcord-voice status`, journal de charge. Serveur : `PATCH /voice/state` (403 sans `STREAM`), opcode 4 filtré, `self_video`, réconciliation sur perte de `STREAM`. Interface : profils 720p30 et 1080p30 en simulcast, caméra, vue spectateur avec qualité, plein écran et statistiques. Défauts trouvés et corrigés en route : délai artificiel du harnais (échéances non traitées pendant le pompage) ; minuteurs de statistiques remis à zéro à chaque mise à jour du store ; chronologie RTP rompue quand un emplacement vidéo est réutilisé pour une autre source ; partage arrêté à tort lors d’une reprise du gateway (le départ rejoué était pris pour un retrait de permission). Après la revue de l’advisor : fonctions sans appelant retirées, commandes vidéo désactivées en pair-à-pair, contrôles Chrome du micro coupé, de la sourdine et de la reprise ajoutés. 307 tests passés (291 en J3) ; 44 contrôles sur 44 dans Chrome contre les deux vrais exécutables. Les mesures sur le Pi restent à faire.

**11 et 12 novembre 2026 — jalon J3, voix par le SFU (`feat(j3): …`, poussé).** Essai préalable bloquant, fait avant tout le reste : `str0m` 0.25 avec `rust-crypto` compile sous Windows du premier coup, et un vrai Chrome établit ICE-lite et DTLS-SRTP avec lui, reçoit de l’audio décodé sur un m-line `recvonly` et accepte une ré-offre ; c’est là qu’est apparu qu’un candidat `127.0.0.1` est injoignable pour Chrome. `rcord-voice` réécrit autour d’un moteur sans E/S (`engine.rs`), d’une boucle à un port UDP et d’un canal de contrôle TCP signé (`sfu.rs`) ; protocole UDP en clair, `peer.rs` et `room.rs` supprimés ; `RtpRouter` rendu générique ; client `str0m` et réseau en mémoire pour les tests et le banc (`client.rs`). Serveur : `POST /voice/sfu`, mode par salon avec repli pair-à-pair, `voice_states` dans `GUILD_CREATE`, `DEAFEN_MEMBERS`, route de modération, migration `0010`, éviction sur perte de permission, lien vers le SFU. Interface : SFU avec lot de transceivers réaffectés, réglages audio, test du micro, qualité réseau, modération et badges. Après revue de l’advisor : réaffectation d’un `mid` sans renégociation (`SUBSCRIBE`), plafonds de SDP mesurés sur Chrome, test du repli en cours d’appel. Deux défauts trouvés par l’essai Chrome puis corrigés : collision d’offres en pair-à-pair quand tout un salon change de mode (règle de l’appelant d’identifiant le plus petit, rappel à 6 s, file des offres reçues pendant l’entrée) et un contrôle du scénario qui lisait la liste des périphériques trop tôt. Après la relecture finale de l’advisor : file unique et ordonnée pour toutes les requêtes vers le SFU (un `DISCONNECT` en retard ne ferme plus la session d’un `OFFER` suivant), droits de modération affichés seulement pour la guilde affichée, contrôle de la reprise après coupure du gateway. 291 tests passés (284 en J2) ; 46 contrôles sur 46 dans Chrome contre les deux vrais exécutables ; banc Criterion. Les mesures sur le Pi restent à faire. L’utilisateur a validé les seize choix de la section 8 le 12 novembre, puis demandé le commit et la poussée sur `origin/main`.

**11 novembre 2026 — jalon J2, messagerie complète (`feat(j2): …`, poussé).** Migration `0009` (états de lecture, parité des messages privés, mentions, table des pièces jointes reconstruite). Protocole : messages complets, pièces jointes, états de lecture ; sept événements gateway nouveaux, `READY`, `MESSAGE_CREATE` et `MESSAGE_UPDATE` enrichis. Serveur : envoi de fichiers en flux, type déduit des octets, images ré-encodées avec `image` et `gif` (Rust pur), miniatures, URL signées HMAC-SHA256 servies avec `Range`, mentions résolues et contenu canonique, permission `MENTION_EVERYONE`, indicateur d’écriture, états de lecture et acquittements, liste des personnes ayant réagi, historique `around` et `after`, messages privés au niveau des salons. Interface, écrite par un agent parallèle contre un contrat écrit puis vérifiée ici : composeur à fichiers et autocomplétion, médias, badges, séparateur, notifications et son, écran de permissions de salon, saut depuis la recherche, messages privés riches. 56 tests ajoutés, 284 passés ; 65 contrôles de l’interface contre le vrai serveur. Corrections en cours de route : un acquittement parti en retard effaçait une mention plus récente (le serveur recompte désormais les mentions restantes) ; un lien signé expiré s’ouvrait sur une erreur au clic (l’interface en redemande un) ; `cargo-fmt.exe` bloqué par la stratégie 4551, contourné par `rustfmt` direct. L’utilisateur a validé les treize choix de la section 8 et demandé, avant le commit, la correction du défaut de présence relevé pendant l’essai (un membre arrivé après sa connexion voyait hors ligne ceux qui étaient déjà là) : `GUILD_CREATE` porte maintenant `presences`, lu par l’interface ; vérifié par un test d’intégration et un contrôle Chrome de plus.

**11 novembre 2026 — jalon J1, consolidation (`fcffbb0`, poussé).** Identifiants en chaînes dans tout le JSON (D4) et `api.ts` simplifié. Migration `0008` et rôle « tout le monde » réel (D5). Serveurs : nom, icône, transfert, suppression, départ ; invitations listées et révoquées. Salons : modification, catégories, réordonnancement, suppression. Treize événements gateway nouveaux, traités par l’interface et, pour ceux qui le concernent, par le client Rust. Fermeture des connexions sans heartbeat, sessions en retard fermées proprement, rechargement de l’état par l’interface après une reprise refusée. Interface : liste des salons par catégorie avec édition, écran « Serveur », rôle de base dans l’éditeur de rôles. 54 tests ajoutés, 228 passés ; 51 contrôles de l’interface contre le vrai serveur. Un test existant (`roles_hierarchy_and_overwrites_shape_effective_permissions`) a d’abord échoué parce qu’il n’attendait pas le rôle « tout le monde » dans les listes ; ses trois assertions ont été mises à jour. Défaut relevé pendant le jalon puis corrigé avant le commit : les événements de message, de réaction et d’épingle partaient vers toute la guilde ; ils passent désormais par `GatewayEvent::channel` et ne vont qu’aux membres qui ont `VIEW_CHANNEL`. L’utilisateur a validé les choix de la section 8.

**11 novembre 2026 — validation du cahier des charges 2.0 (`09d05cd`).** L’utilisateur valide intégralement le cahier des charges 2.0 et les décisions D1 à D7, dont les huit choix de la passe sociale. Il a exécuté `cargo test --workspace` sur `fb242d9` dans son terminal Windows : 174 passés, 0 échec ; il autorise désormais ce lancement à la fin de chaque passe. Contrainte ajoutée à D1 : backend cryptographique de str0m en Rust pur ou compatible MSVC, sans OpenSSL, NASM ni CMake. Aucun code modifié.

**11 novembre 2026 — cahier des charges 2.0.** Réécriture de `docs/cahier-des-charges.md` à partir du PDF 1.0 et de l’existant : objectif d’application complète et exploitable, 14 sections, exigences identifiées avec priorité P1 à P3 et état de départ, exigences non fonctionnelles, décisions structurantes D1 à D7, jalons J1 à J8 avec ligne de coupe.

**11 novembre 2026 — fonctionnalités sociales (`fb242d9`).** Migration 0007, `social.rs`, amis, messages privés, profils, réactions, épingles, rôles, permissions par salon, recherche FTS5, refonte de l’interface (messages riches, accueil, carte de profil, éditeur de rôles). Tests écrits et compilés pendant la passe, exécutés ensuite par l’utilisateur : 174 passés.

**11 novembre 2026 — temps réel, client, SFU, audio, interface, exploitation (`a274303`).** Reprise de session et présence du gateway, états vocaux, signalisation WebRTC, voix web en pair-à-pair, durcissement du SFU (clé de session, TWCC, datagrammes trop gros), briques audio du client, interface Svelte fonctionnelle, métriques, limite de débit par adresse IP, CLI étendu. 136 tests passés sous Windows. Retirés pour changement de conception : `RtpRouter::set_destinations`, `signaling::decode_join`, `shareScreenOn`.

**11 novembre 2026 — correctifs transverses et durcissement (dans `a274303`).** Jeton vocal signé et secret configurable (`RCORD_VOICE_TOKEN_SECRET` vide ou d’au moins 32 octets, durée de 10 à 3600 secondes, 120 par défaut), options d’invitation, liste des membres, `Identify` obligatoire en 10 secondes, revérification du jeton toutes les 60 secondes, trames limitées à 64 Kio, compteurs de débit par action, règles de nom et de mot de passe, Argon2 borné.

**10 novembre 2026 — contrat de protocole, guildes et invitations, messages et pièces jointes (dans `a274303`).** Types du gateway et de la voix, jeton vocal de 138 caractères hexadécimaux signé par HMAC-SHA256 écrit avec la seule bibliothèque standard, gardes d’appartenance et de permission, transaction d’utilisation d’une invitation, règles des messages, envoi et téléchargement de fichiers. Ces passes ont été écrites dans un bac à sable sans accès à crates.io et validées plus tard sous Windows.

**Avant — correctifs CI (`eb71223`).** `SnowflakeGenerator::next` renommée `generate`, `max_ws_connections` réellement appliquée, helpers de stockage utilisés. Ne pas les refaire sans nouvelle erreur.

Un défaut signalé puis non retrouvé : une ancienne version de cette fiche disait que `RestClient::headers()` plaçait `******` dans l’en-tête `Authorization`. Le fichier construit bien `Bearer {token}` ; la chaîne venait d’un masquage à l’affichage.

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
