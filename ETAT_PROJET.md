# État du projet — point de sauvegarde

Dernière mise à jour : 11 novembre 2026, après le jalon J2 (messagerie complète).

Cette fiche remplace une relecture du dépôt. Pour reprendre : lire les sections 1 et 2, lancer `git status`, puis n’ouvrir que les fichiers que la section 4 désigne pour la tâche. Elle décrit le code réellement présent et les contrôles réellement exécutés ; un module qui compile n’est pas une fonctionnalité terminée. La section 14 dit quoi mettre à jour après chaque passe.

## 1. Point de sauvegarde

| | |
| --- | --- |
| Projet | `rcord`, plateforme de discussion auto-hébergée en Rust pour Raspberry Pi 4. Discord n’est qu’une référence fonctionnelle : le protocole est propre au projet. |
| Branche | `main`, identique à `origin/main` |
| Dernier commit | `feat(j2): complete messaging with attachments, signed URLs, read states, mentions, DM parity and channel permissions UI`, posé sur `6874f16` (dossier `cahier des charges/` ajouté par l’utilisateur) et `fcffbb0` (J1) ; poussé sur `origin/main` |
| Travail non committé | Aucun. |
| Compilation | Sur l’arbre de travail : format vérifié par `rustfmt --check` sur chaque cible (voir section 10, `cargo fmt` ne peut plus se lancer sur ce poste) ; `cargo clippy --workspace --all-targets -- -D warnings` passe ; côté interface, `tsc --noEmit`, `svelte-check` et `vite build` passent. |
| Tests Rust | **284 passés, 0 échec**, `cargo test --workspace` exécuté sur la machine Windows le 11 novembre sur le contenu du commit de J2 (sortie 0). Voir la section 10. |
| Interface | 65 contrôles passés dans Chrome sans interface **contre le vrai serveur**, en trois scénarios (41, 16 et 8), voir la section 10. |
| En attente de l’utilisateur | Rien de bloquant. Le résultat de GitHub Actions sur les commits de J1 et de J2 n’a pas encore été relevé. |

Prochaine action utile : la première ligne de la section 11.

## 2. Avancement global

Le cahier des charges version 2.0 (`docs/cahier-des-charges.md`) découpe le travail en huit jalons J1 à J8 et donne à chaque exigence un identifiant (`F-AUTH-01`, `N-SEC-02`…), une priorité P1 à P3 et un état. Il est validé intégralement, avec ses décisions D1 à D7.

| Jalon | État | Ce qui est acquis | Ce qui manque |
| --- | --- | --- | --- |
| J1 Consolidation | Fait | Tests exécutés ; événements de salon filtrés par `VIEW_CHANNEL` ; D1 à D7 validées ; D4 (identifiants en chaînes) et D5 (rôle « tout le monde » réel) appliquées ; F-SRV-02 à 04, F-CHAN-02, F-ROLE-02 ; événements gateway de membres, serveurs, salons, rôles, profils et réglages de salon ; N-FIAB-01 à 03 ; interface essayée contre le vrai serveur. | Relever GitHub Actions. Essai réel de la voix entre deux pairs et du volume au-delà de 100 % sur l’état actuel. |
| J2 Messagerie complète | Fait | F-MSG-04 à 07 et 09, F-SOC-03, F-NOTIF-01 et 02, F-CHAN-05, F-SRCH-04, N-SEC-05 et 06 : mentions résolues par le serveur, indicateur d’écriture, pièces jointes de bout en bout (envoi en flux, type vérifié, images ré-encodées, miniatures, URL signées), états de lecture et badges, notifications du navigateur avec son, messages privés au niveau des salons, écran de permissions de salon, saut au message trouvé ; présence des membres transmise à l’arrivée dans un serveur. 284 tests ; 65 contrôles de l’interface contre le vrai serveur ; choix validés par l’utilisateur. | Relever GitHub Actions. Les limites listées en section 9. |
| J3 Voix par le SFU | Non commencé | SFU UDP isolé, voix web en pair-à-pair. | str0m (backend cryptographique Rust pur ou compatible MSVC), ICE-lite, DTLS-SRTP, bascule du client web. |
| J4 Partage d’écran | Non commencé | Aperçu local et badge `LIVE`. | Transport du flux. |
| J5 Modération et administration | Non commencé | — | Expulsion, bannissement, journal d’audit, administration de l’instance. |
| J6 Sécurité et déploiement | Partiel | Limites de débit, validation des entrées, métriques ; N-SEC-05 et 06 faites en J2. | Points de la section 9, déploiement sur le Pi, test de charge. |
| J7 Bureau et finition | Non commencé | Pont en ligne de commande `rcord-desktop`. | Tauri, accessibilité, petits écrans, F-NOTIF-03 et 04. |
| J8 Mesures et rapport | Non commencé | `docs/benchmarks.md` décrit le protocole de mesure. | Aucune mesure, aucun rapport. |

Fonctions du MVP de la version 1.0 du cahier des charges, toutes faites : comptes et sessions, serveurs et invitations, salons texte et voix, messages temps réel, vocal Opus entre navigateurs. Restent partiels : le client de bureau (l’interface web fonctionne dans un navigateur, Tauri est désactivé) et le chiffrement du transport (DTLS-SRTP fourni par WebRTC entre navigateurs ; TLS prévu par Caddy, jamais déployé ; le SFU n’a ni l’un ni l’autre).

## 3. Ce qui existe, par domaine

Niveau de vérification :

- **A** — exécuté sur le vrai code : tests lancés ou essai réel. Les 284 tests de `cargo test --workspace` ont passé sur le contenu du commit de J2 le 11 novembre.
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
| Rôles et permissions | Rôle « tout le monde » réel et modifiable, rôles avec couleur, affichage séparé, position et masque ; attribution ; réglages par salon ; permissions effectives appliquées aux messages, réactions, épingles, envois de fichiers, mentions générales et à la voix. | A |
| Réactions et épingles | Ajout, retrait, compteurs par emoji, liste des personnes ayant réagi, épinglage soumis à `MANAGE_MESSAGES` ; les mêmes dans les messages privés (tout destinataire peut épingler). | A |
| Recherche | FTS5 sur les messages, limitée aux salons visibles, tri BM25 ou date, pagination ; chaque résultat est un message complet, ouvrable dans son contexte par `around`. | A |
| Amis | Demande par nom ou identifiant, acceptation, refus, retrait, blocage, liste avec présence. | A |
| Messages privés | Salons 1 à 1 et groupes ; historique dans les deux sens, envoi, édition et suppression par l’auteur, réponses, réactions, épingles, pièces jointes, mentions des destinataires, indicateur d’écriture, compteur de non-lus. | A |
| Gateway | Identification, reprise avec rejeu, présence persistante (transmise aussi dans `GUILD_CREATE` à qui rejoint un serveur), filtrage par guilde, par utilisateur et, pour les événements de salon, par `VIEW_CHANNEL` ; fermeture après deux intervalles sans heartbeat (code 4009) ; session en retard fermée avec `Reconnect` et le code 4010 ; envois bornés à 10 secondes. | A |
| Gateway, événements | Messages (complets, avec pièces jointes et mentions), écriture, acquittement de lecture, réactions, épingles, amis, messages privés (création, modification, suppression, réactions, épingles), voix ; arrivée, départ et rôles d’un membre ; modification et suppression de serveur, de salon et de rôle ; profils ; réglages de salon. | A |
| Voix web | Pair-à-pair entre navigateurs, mute, sourdine, re-jonction après coupure, volume par utilisateur, détection de parole, badge `LIVE`. | A pour le serveur ; l’essai réel entre deux Chrome date de `a274303`, et le volume au-delà de 100 % n’a jamais été essayé |
| SFU `rcord-voice` | Contrôle JSON authentifié, relais RTP par SSRC sans allocation, TWCC. Ni ICE ni DTLS-SRTP. | A, isolément |
| Interface web | Connexion, serveurs avec icône, salons rangés par catégorie et gérables, écran « Serveur », messages riches, membres, rôles, accueil amis et messages privés, voix. Depuis J2 : composeur avec fichiers (bouton, glisser-déposer, collage, progression, aperçu, retrait), autocomplétion des mentions, pastilles de mention au nom et à la couleur du rôle, images en miniature cliquable, lecteurs audio et vidéo, carte de téléchargement, indicateur d’écriture, points de non-lus et compteurs de mentions sur salons, serveurs et messages privés, séparateur « Nouveaux messages », « Marquer comme lu », acquittement automatique en bas de page, notifications du navigateur et son, écran de permissions de salon, saut au message trouvé avec surbrillance, messages privés au niveau des salons. | A pour les parcours de la section 10 (65 contrôles contre le vrai serveur) ; B pour ce qu’ils ne touchent pas : amis, voix, transfert de propriété, groupes privés, invite réelle de permission de notification |
| Client Rust et CLI | REST et gateway de la phase MVP ; le cache suit les guildes, les salons, les messages et le profil de l’utilisateur, y compris après modification ou suppression ; `listen` survit aux coupures et ne s’arrête que sur un jeton refusé. Aucune des routes sociales, de J1 ni de J2. | A |
| Audio natif | Tampon de gigue, RTP Opus, VAD, AGC : testés, appelés par rien ; abandonnés par D2. | A pour les tests seuls |
| Bureau | `rcord-desktop` est un pont en ligne de commande vers `RestClient` (15 commandes), identifiants acceptés en chaînes. | A |
| Exploitation | `/health`, `/metrics`, limites de débit, exemples systemd, Docker, Caddy. | A pour le serveur ; déploiement jamais essayé |

## 4. Carte du code

Workspace Rust 2021, MSRV déclaré 1.84, neuf packages :

| Package | Emplacement | Rôle |
| --- | --- | --- |
| `rcord-proto` | `crates/rcord-proto` | Types partagés REST, gateway, voix, social, permissions, snowflakes. Ne dépend d’aucune autre crate du workspace. |
| `rcord-common` | `crates/rcord-common` | Configuration d’environnement, journaux, temps. |
| `rcord-db` | `crates/rcord-db` | SQLite par sqlx, migrations, un fichier de requêtes par domaine dans `src/repos/`. |
| `rcord-server` | `crates/rcord-server` | API REST Axum 0.8, gateway WebSocket, limites de débit, métriques, stockage local, traitement des images. |
| `rcord-voice` | `crates/rcord-voice` | SFU UDP. |
| `rcord-client-core` | `crates/rcord-client-core` | Client REST et gateway Rust, briques audio et vidéo. |
| `rcord-cli` | `crates/rcord-cli` | CLI de test. |
| `rcord-desktop` | `apps/desktop/src-tauri` | Pont en ligne de commande ; Tauri commenté dans le manifest. |
| `rcord-loadtest` | `tools/loadtest` | Client de charge WebSocket. |

Dépendances ajoutées en J2, toutes en Rust pur : `image` 0.25 (fonctions `png`, `jpeg`, `gif`, `webp` seulement) et `gif` 0.14 dans `rcord-server`, `serde_json` dans `rcord-db`.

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
| Voix | `api/voice.rs`, `gateway/voice_state.rs` (`leave_guild_member`, `close_channel`), `rcord-proto/src/voice.rs` (aussi `hmac_sha256`, réutilisé pour les URL signées), `crates/rcord-voice/src/` |
| Types partagés | `rcord-proto/src/rest.rs` (`Message`, `Attachment`, `AroundMessagesQuery`, `HistoryWindow`), `social.rs` (`DmMessage`, `ReadState`, `AckRequest`, `ReactionUsers`, événements `DM_*`), `gateway.rs` (noms et charges des événements, codes de fermeture), `patch.rs` (`nullable`), `lib.rs` (réexports) |
| Erreurs, état, limites | `error.rs` (`AppError`), `state.rs` (`AppState`, `throttle`, `next_id`, `image_jobs`, `now_secs`), `middleware/rate_limit.rs`, `config.rs`, `metrics.rs` |
| Interface, données | `apps/desktop/ui/src/lib/api.ts`, `store.ts`, `gateway.ts`, `webrtc.ts`, `markdown.ts`, `permissions.ts`, `format.ts`, `notify.ts` |
| Interface, écrans | `App.svelte`, `components/` : `ServerList`, `ChannelList`, `ChannelPermissions`, `GuildSettings`, `MessageList`, `GuildMessage`, `RichMessage`, `MessageInput`, `Composer`, `TypingBar`, `MemberList`, `DmView`, `DmConversation`, `UserPopover`, `RoleManager`, `VoicePanel`, `ScreenShare`, `Settings` |
| Tests | `crates/*/src` (unitaires), `crates/rcord-db/src/repos/database_tests.rs` (requêtes sur une vraie base en mémoire, migrations `0008` et `0009` rejouées sur une base ancienne), `crates/rcord-server/tests/e2e_mvp.rs`, `e2e_social.rs`, `e2e_consolidation.rs`, `e2e_messaging.rs` (intégration), `benches/rtp_router.rs` |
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
| Voix | `POST /voice/join`, `POST /voice/leave` |
| Hors préfixe | `GET /health`, `GET /metrics`, `GET /gateway` (WebSocket) |

Règle des codes d’erreur : non-membre ou ressource inconnue → 404 ; membre sans la permission → 403 ; entrée invalide → 400 ; corps JSON illisible pour la route (champ manquant, identifiant mal écrit) → 422 ; fichier trop gros → 413 ; URL de fichier mal signée ou expirée → 403 ; limite de débit → 429.

Identifiants : snowflakes écrits en chaînes décimales dans tout le JSON. Le serveur émet toujours des chaînes et accepte en entrée une chaîne décimale ou un entier non signé. Les masques de permissions, positions et compteurs restent des nombres.

Formes à connaître :

- Message : `{ id, channel_id, author_id, content, edited, reply_to, pinned, reactions, attachments, mentions, mention_roles, mention_everyone }` ; un message privé a `dm_id` à la place de `channel_id`.
- Pièce jointe : `{ id, message_id, filename, content_type, size_bytes, width, height, url, thumb_url }`, `url` et `thumb_url` étant des chemins relatifs signés.
- État de lecture : `{ channel_id, guild_id, last_read_message_id, last_message_id, mention_count, unread_count }`, `guild_id` nul pour un message privé.
- Contenu canonique : `<@id>` utilisateur, `<@&id>` rôle, `<#id>` salon, `@everyone` et `@here` tels quels.

Gateway — opcodes : 0 Dispatch, 1 Heartbeat, 2 Identify, 3 Presence Update, 4 Voice State Update, 6 Resume, 7 Reconnect, 9 Invalid Session, 10 Hello, 11 Heartbeat ACK, 12 Voice Signal, 13 Voice Speaking. Codes de fermeture : 4009 (deux intervalles sans heartbeat, reprise possible), 4010 (flux de la session interrompu, précédé de `Reconnect`).

Gateway — événements : `READY` (avec `read_states`), `RESUMED`, `GUILD_CREATE` (avec `presences`), `GUILD_UPDATE`, `GUILD_DELETE`, `GUILD_MEMBER_ADD`, `GUILD_MEMBER_REMOVE`, `GUILD_MEMBER_UPDATE`, `GUILD_ROLE_CREATE`, `GUILD_ROLE_UPDATE`, `GUILD_ROLE_DELETE`, `CHANNEL_CREATE`, `CHANNEL_UPDATE`, `CHANNEL_DELETE`, `CHANNEL_OVERWRITE_UPDATE`, `CHANNEL_OVERWRITE_DELETE`, `USER_UPDATE`, `MESSAGE_CREATE`, `MESSAGE_UPDATE`, `MESSAGE_DELETE`, `TYPING_START`, `MESSAGE_ACK`, `PRESENCE_UPDATE`, `VOICE_STATE_UPDATE`, `VOICE_SIGNAL`, `VOICE_SPEAKING`, `REACTION_ADD`, `REACTION_REMOVE`, `CHANNEL_PINS_UPDATE`, `FRIEND_UPDATE`, `DM_MESSAGE_CREATE`, `DM_MESSAGE_UPDATE`, `DM_MESSAGE_DELETE`, `DM_REACTION_ADD`, `DM_REACTION_REMOVE`, `DM_PINS_UPDATE`.

`GET /metrics` expose `http_requests_total`, `ws_connections_active`, `messages_dispatched_total`, `voice_join_total`, `gateway_sessions_lagged_total` et `gateway_heartbeat_timeouts_total` au format Prometheus.

Configuration par variables d’environnement, listées dans `.env.example` : `RCORD_HTTP_BIND`, `RCORD_VOICE_BIND`, `RCORD_PUBLIC_HOST`, `RCORD_VOICE_PUBLIC_PORT`, `DATABASE_URL`, `RCORD_DATA_DIR`, `RCORD_ATTACHMENT_DIR`, `RCORD_SESSION_TTL_SECS`, `RCORD_MAX_WS_CONNECTIONS`, `RCORD_GATEWAY_HEARTBEAT_MS` (1000 à 600 000, 45 000 par défaut), `RCORD_GATEWAY_EVENT_BUFFER` (16 à 65 536, 1024 par défaut), `RCORD_ATTACHMENT_URL_SECRET` (vide ou 32 octets au moins ; vide, un secret aléatoire est tiré à chaque démarrage), `RCORD_ATTACHMENT_URL_TTL_SECS` (60 à 604 800, 3600 par défaut), `RCORD_VOICE_TOKEN_SECRET`, `RCORD_VOICE_TOKEN_TTL_SECS`, `RCORD_STUN_SERVERS`, `RUST_LOG`.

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

## 8. Décisions

Validées par l’utilisateur :

1. `POST /voice/join` répond 200 sans secret vocal, avec `endpoint` et `token` nuls.
2. Le protocole UDP du SFU exige la clé `session` reçue dans `JOINED` pour `LEAVE`, `MUTE` et `PING`.
3. Tauri reste désactivé ; ne pas activer de dépendance native lourde si la compilation locale risque de casser.
4. D1 — la voix des clients web passera par le SFU avec str0m au jalon J3 ; le pair-à-pair, comportement actuel, restera en repli pour deux ou trois personnes. Contrainte posée à la validation : backend cryptographique Rust pur ou compatible MSVC, sans aucune installation système externe (ni OpenSSL, ni NASM, ni CMake), retenu seulement si `cargo check --workspace` passe du premier coup sur le poste Windows.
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

## 9. Défauts et limites connus

Gateway :

- Une requête qui envoie un événement de salon entre l’écriture d’un changement de permission et la diffusion de l’événement de ce changement est jugée avec l’ancienne permission ; l’écart dure le temps d’une requête.
- `VOICE_STATE_UPDATE` et `VOICE_SPEAKING` restent diffusés à toute la guilde, salon vocal visible ou non.
- Un changement de réglage de salon ne retire pas d’un salon vocal un membre qui y est déjà.
- Un membre qui rejoint une guilde après son `READY` ne connaît pas les états vocaux de cette guilde : il ne voit qui est dans un salon vocal qu’au prochain `VOICE_STATE_UPDATE` ou à sa reconnexion. (Le défaut équivalent sur la présence, relevé pendant J2, est corrigé : `GUILD_CREATE` porte désormais `presences`.)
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

- Maillage pair-à-pair, donc petits salons ; pas de TURN ; hors réseau local il faut `RCORD_STUN_SERVERS`.
- Le partage d’écran est un aperçu local.
- SFU : ni ICE ni DTLS-SRTP, RTP en clair autorisé par adresse source et SSRC ; aucun client ne le parle ; l’estimation TWCC ne sert qu’à la réponse `PONG`.
- Un `POST /voice/join` sans connexion gateway est retiré au bout de 60 à 90 secondes.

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

Tous les contrôles de ce tableau ont tourné le 11 novembre 2026 sur le contenu du commit de J2, après la dernière modification du code (correction de la présence dans `GUILD_CREATE` comprise).

| Contrôle | Dernier résultat | Remarque |
| --- | --- | --- |
| `cargo fmt --all` | **ne se lance plus** : `cargo-fmt.exe` est bloqué par la stratégie de contrôle d’application (erreur 4551) | remplacé par `rustfmt --edition 2021 --check` sur le fichier racine de chacune des 16 cibles listées par `cargo metadata`, ce que fait `cargo fmt --all` : sortie 0 |
| `cargo clippy --workspace --all-targets -- -D warnings` | passe, aucun avertissement | compile aussi les tests |
| `cargo test --workspace --no-fail-fast` | **284 passés, 0 échec**, sortie 0 | voir le blocage 4551 ci-dessous |
| `tsc --noEmit` | 0 erreur | copie hors dépôt de `apps/desktop/ui` |
| `svelte-check` | 0 erreur, 0 avertissement sur 108 fichiers | même copie |
| `vite build` | passe ; JavaScript 253,80 ko (81,18 ko compressé), CSS 49,13 ko (7,81 ko compressé) | même copie |
| Interface dans Chrome sans interface, **contre le vrai `rcord-server.exe`** | 41 contrôles sur 41, 16 sur 16 et 8 sur 8 | deux comptes, base SQLite sur disque, `vite preview` ; aucune exception JavaScript ; le troisième scénario tourne avec `RCORD_ATTACHMENT_URL_TTL_SECS=60` |
| Vrai `rcord-server.exe` sur une base disque neuve | migrations 1 à 9 appliquées, `/health` et `/read-states` répondent | — |
| Voix web réelle | 17 contrôles passés entre deux Chrome | `a274303`, une seule machine ; pas refait depuis |
| SFU par UDP direct, bench Criterion | faits une fois | `a274303` |
| GitHub Actions | résultat jamais relevé | — |
| `cargo deny`, test de charge, déploiement Pi, voix entre deux réseaux | jamais exécutés | — |

Répartition des 284 tests : `rcord-cli` 4, `rcord-client-core` 41, `rcord-db` 37 (dont 13 sur une vraie base en mémoire), `rcord-desktop` 4, `rcord-loadtest` 4, `rcord-proto` 31, `rcord-server` 90 unitaires, 10 dans `e2e_consolidation.rs`, 7 dans `e2e_messaging.rs`, 4 dans `e2e_mvp.rs` et 7 dans `e2e_social.rs`, `rcord-voice` 45. Sur le commit de J1 ils étaient 228.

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
- **Blocage 4551.** La stratégie de contrôle d’application bloque au hasard des binaires fraîchement liés (« Une stratégie de contrôle d’application a bloqué ce fichier »). Un binaire qui a passé une fois continue de passer ; un binaire bloqué le reste tant qu’il n’est pas relié. Ce qui marche, sans toucher à aucun réglage de sécurité : changer la date de modification du fichier source de la cible bloquée (aucun changement de contenu, `git status` reste propre) pour forcer une nouvelle édition de liens, puis relancer la suite complète avec `--no-fail-fast`. Pendant J2 ce sont les exécutables de test de `crates/rcord-server/src/main.rs` et `crates/rcord-voice/src/main.rs` (aucun test dedans) qui ont été bloqués ; un seul essai a suffi. Un blocage n’est jamais un échec de test, et ne se rapporte pas comme tel.
- **`cargo-fmt.exe` bloqué.** Depuis le soir du 11 novembre, l’exécutable `cargo-fmt.exe` de la toolchain est lui-même refusé, et il ne peut pas être relié. `rustfmt.exe` passe : formater et vérifier en lançant `rustfmt --edition 2021 [--check]` sur le `src_path` de chaque cible de `cargo metadata --no-deps --format-version 1`.
- Chrome est installé dans `C:\Program Files\Google\Chrome\Application\chrome.exe`. Une image déjà affichée n’est pas redemandée au serveur quand on lui réaffecte la même URL : pour éprouver un lien expiré, il faut une URL différente.
- Python 3.13 est disponible avec `sqlite3` et FTS5.

Workflow `.github/workflows/ci.yml` : `cargo fmt --check`, `cargo clippy`, `cargo test --workspace --all-targets`, puis cargo-deny et l’audit RustSec, ces deux derniers en `continue-on-error`. Il ne vérifie pas l’interface.

## 11. Prochaines étapes

L’ordre suit les jalons du cahier des charges 2.0 (section 11) ; le contenu exact de chaque jalon y est listé par identifiant d’exigence.

1. Relever le résultat de GitHub Actions sur les commits de J1 et de J2.
2. Refaire l’essai réel de la voix entre deux Chrome sur l’état actuel, volume au-delà de 100 % compris.
3. J3 : SFU avec str0m (ICE-lite, DTLS-SRTP) et un backend cryptographique Rust pur ou compatible MSVC, sans OpenSSL, NASM ni CMake ; bascule du client web, choix des périphériques, mesures de chiffrement sur le Pi.
4. J4 à J8 : partage d’écran, modération et administration, sécurité et déploiement sur le Pi, bureau Tauri, mesures et rapport.

## 12. Consignes de travail

1. Commencer par cette fiche et `git status` ; ne pas écraser les changements locaux.
2. Aucun commentaire dans le code écrit ou modifié (`//`, `/* */`, commentaires de documentation, `--` en SQL, `<!-- -->` en Svelte). Un fichier touché perd ses commentaires ; ceux des fichiers non touchés restent en place.
3. Aucun stub : pas de `todo!`, `unimplemented!` ni fonction factice.
4. Les fonctions préparées pour une phase future sont volontaires : ne pas les supprimer parce qu’elles sont inutilisées, et préférer une exemption Clippy ciblée à un `allow` global.
5. Ne pas activer de dépendance native lourde (Tauri, WebView2, WiX, pile WebRTC native) si la compilation locale risque de casser. N’ajouter que des dépendances en Rust pur. Pour str0m (D1, jalon J3) : backend cryptographique Rust pur ou compatible MSVC uniquement, sans installation système externe (ni OpenSSL, ni NASM, ni CMake).
6. Terminer une tâche par le formatage, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, puis `tsc --noEmit`, `svelte-check` et `vite build` sur une copie hors dépôt, et un essai de l’interface dans Chrome contre le vrai serveur. Noter en section 10 le résultat exact de chaque contrôle. Face à un blocage 4551, suivre la procédure de la section 10 (y compris pour le formatage) et ne jamais toucher aux réglages de sécurité.
7. Écrire le code dans les fichiers, sans le recopier dans la conversation. Ne committer que sur demande, avec le message fourni.
8. Tenir à jour `docs/protocol/` avec le code, et cette fiche selon la section 14.
9. Répondre en français.
10. Le PDF de la version 1.0 n’est plus à rouvrir : `docs/cahier-des-charges.md` (version 2.0) fait foi.

## 13. Journal des passes

Le texte détaillé des passes antérieures à la passe sociale reste lisible avec `git show a274303:ETAT_PROJET.md`.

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
