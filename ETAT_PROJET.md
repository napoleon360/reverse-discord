# État du projet — point de sauvegarde

Dernière mise à jour : 11 novembre 2026, après la passe « fonctionnalités sociales ».

Cette fiche remplace une relecture du dépôt. Pour reprendre : lire les sections 1 et 2, lancer `git status`, puis n’ouvrir que les fichiers que la section 4 désigne pour la tâche. Elle décrit le code réellement présent et les contrôles réellement exécutés ; un module qui compile n’est pas une fonctionnalité terminée. La section 14 dit quoi mettre à jour après chaque passe.

## 1. Point de sauvegarde

| | |
| --- | --- |
| Projet | `rcord`, plateforme de discussion auto-hébergée en Rust pour Raspberry Pi 4. Discord n’est qu’une référence fonctionnelle : le protocole est propre au projet. |
| Branche | `main`, identique à `origin/main` |
| Dernier commit | `a274303` — `feat: real-time gateway, voice signalling, SFU hardening and functional UI` |
| Travail non committé | Toute la passe « fonctionnalités sociales » : 33 fichiers modifiés et 22 nouveaux dans l’arbre de travail. Rien n’est indexé ni poussé. |
| Compilation | `cargo fmt` et `cargo clippy --workspace --all-targets -- -D warnings` passent sur l’arbre de travail ; côté interface, `tsc --noEmit`, `svelte-check` et `vite build` passent. |
| Tests Rust | **Aucun test n’a tourné sur l’arbre de travail.** 136 tests passaient sur `a274303` ; depuis, 38 tests ont été ajoutés et plusieurs chemins déjà testés ont changé. Voir la section 10. |
| En attente de l’utilisateur | Confirmer les huit choix de la section 8 ; exécuter `cargo test --workspace` là où les binaires de test se lancent ; décider du commit. |

Prochaine action utile : la première ligne de la section 11.

## 2. Avancement global

Le cahier des charges (`docs/cahier-des-charges.md`) fixe sept phases.

| Phase | État | Ce qui est acquis | Ce qui manque |
| --- | --- | --- | --- |
| 0 Cadrage | Fait | Workspace de neuf packages, documentation d’architecture et de protocole, CI GitHub Actions. | Le PDF source n’a jamais été comparé à la documentation Markdown. |
| 1 Socle API | Fait | Comptes Argon2id, sessions opaques, guildes, salons, invitations, messages, pièces jointes. | Modifier ou supprimer un salon, quitter une guilde, expulser un membre. |
| 2 Gateway et client texte | Fait | Gateway WebSocket avec reprise de session et présence ; interface web, client Rust et CLI. | Fermeture des connexions sans heartbeat, annonce d’arrivée d’un membre. |
| 3 Voix | Partiel | Voix entre navigateurs en pair-à-pair, signalisation relayée par le gateway ; SFU UDP qui fonctionne isolément. | Aucun client ne parle au SFU ; pas de relais TURN ; audio natif non branché ; essai sur une seule machine. |
| 4 Stream | Non fait | Aperçu local du partage d’écran et drapeau `LIVE` diffusé aux autres. | Le flux vidéo n’est pas transmis ; modules vidéo squelettiques. |
| 5 Durcissement | Partiel | Limites de débit, validation des entrées, bornes Argon2, revérification des sessions, métriques Prometheus. | Points de sécurité laissés en l’état (section 9), `cargo deny`, test de charge, déploiement sur la cible. |
| 6 Rapport | Non commencé | `docs/benchmarks.md` décrit le protocole de mesure. | Aucune mesure, aucun rapport. |

Fonctions du MVP :

| Fonction | État |
| --- | --- |
| Comptes et sessions | Fait |
| Serveurs et invitations | Fait |
| Salons texte et voix | Fait |
| Messages temps réel | Fait |
| Vocal Opus | Fait entre navigateurs (Opus de WebRTC) ; pas de client natif |
| Client bureau | L’interface web fonctionne dans un navigateur ; Tauri est désactivé |
| TLS et DTLS-SRTP | DTLS-SRTP fourni par WebRTC entre navigateurs ; TLS prévu par Caddy, jamais déployé ; le SFU n’a ni l’un ni l’autre |

Fonctions faites en avance sur le cahier des charges : rôles fins et permissions par salon (prévus en V2), pièces jointes côté serveur (V2), recherche FTS5 (V3). Hors cahier des charges : amis, messages privés, réactions, épingles, profils.

## 3. Ce qui existe, par domaine

Niveau de vérification :

- **A** — exécuté sur le vrai code : tests lancés ou essai réel, sur `a274303`.
- **B** — écrit pendant la passe sociale : compilé, tests Rust écrits mais jamais lancés, vérifié indirectement (SQL rejoué sous Python, interface contre un faux serveur).
- **C** — compilé ou relu seulement.

| Domaine | Ce qui est fait | Niveau |
| --- | --- | --- |
| Comptes | Inscription, connexion, déconnexion ; nom de 2 à 32 caractères, mot de passe de 8 à 128 ; Argon2id dans `spawn_blocking`, deux hachages simultanés au plus ; hachage factice pour un nom inconnu. | A |
| Profils | `bio`, `custom_status`, `display_name`, `avatar_url`, `banner_url` ; `PATCH /users/me`, `GET /users/{id}` ; `POST /auth/login` renvoie le profil complet. | B |
| Guildes, salons, invitations | Création, liste, membres, invitations à usages et durée limités, salons texte, voix et catégorie. | A |
| Messages | Historique paginé, envoi, édition par l’auteur, suppression logique, réponse à un message. | A, puis modifié en B |
| Pièces jointes | Envoi `multipart` jusqu’à 10 Mio, liste, téléchargement. L’interface ne les utilise pas. | A |
| Rôles et permissions | Rôles avec couleur, affichage séparé, position et masque ; attribution ; réglages par salon ; permissions effectives appliquées aux messages, réactions, épingles, envois de fichiers et à la voix. | B |
| Réactions et épingles | Ajout, retrait, compteurs par emoji, épinglage soumis à `MANAGE_MESSAGES`. | B |
| Recherche | FTS5 sur les messages, limitée aux salons visibles, tri BM25 ou date, pagination. | B |
| Amis | Demande par nom ou identifiant, acceptation, refus, retrait, blocage, liste avec présence. | B |
| Messages privés | Salons 1 à 1 et groupes, historique paginé, envoi. | B |
| Gateway | Identification, reprise avec rejeu, présence persistante, filtrage par guilde ou par utilisateur. | A |
| Gateway, ajouts sociaux | Opcode 13, `self_stream`, événements de réaction, d’épingle, d’ami et de message privé, présence envoyée aux amis. | B |
| Voix web | Pair-à-pair entre navigateurs, mute, sourdine, re-jonction après coupure. | A |
| Voix web, ajouts | Volume par utilisateur de 0 à 200 %, détection de parole, badge `LIVE`. | B ; le volume au-delà de 100 % n’a pas été essayé |
| SFU `rcord-voice` | Contrôle JSON authentifié, relais RTP par SSRC sans allocation, TWCC. Ni ICE ni DTLS-SRTP. | A, isolément |
| Interface web | Connexion, guildes, salons, messages, membres, voix. | A pour la session, les salons et la voix ; C pour le reste |
| Interface web, ajouts | Messages riches, accueil amis et messages privés, carte de profil, éditeur de rôles, tiroir des épinglés, recherche. | B, 56 contrôles dans Chrome contre un faux serveur |
| Client Rust et CLI | REST et gateway de la phase MVP. Aucune des routes sociales. | A |
| Audio natif | Tampon de gigue, RTP Opus, VAD, AGC : testés, appelés par rien ; ni `cpal` ni Opus en dépendance. | A pour les tests seuls |
| Bureau | `rcord-desktop` est un pont en ligne de commande vers `RestClient` (15 commandes). | A |
| Exploitation | `/health`, `/metrics`, limites de débit, exemples systemd, Docker, Caddy. | A pour le serveur ; déploiement jamais essayé |

## 4. Carte du code

Workspace Rust 2021, MSRV déclaré 1.84, neuf packages :

| Package | Emplacement | Rôle |
| --- | --- | --- |
| `rcord-proto` | `crates/rcord-proto` | Types partagés REST, gateway, voix, social, permissions, snowflakes. Ne dépend d’aucune autre crate du workspace. |
| `rcord-common` | `crates/rcord-common` | Configuration d’environnement, journaux, temps. |
| `rcord-db` | `crates/rcord-db` | SQLite par sqlx, migrations, un fichier de requêtes par domaine dans `src/repos/`. |
| `rcord-server` | `crates/rcord-server` | API REST Axum 0.8, gateway WebSocket, limites de débit, métriques, stockage local. |
| `rcord-voice` | `crates/rcord-voice` | SFU UDP. |
| `rcord-client-core` | `crates/rcord-client-core` | Client REST et gateway Rust, briques audio et vidéo. |
| `rcord-cli` | `crates/rcord-cli` | CLI de test. |
| `rcord-desktop` | `apps/desktop/src-tauri` | Pont en ligne de commande ; Tauri commenté dans le manifest. |
| `rcord-loadtest` | `tools/loadtest` | Client de charge WebSocket. |

Fichiers à ouvrir selon la tâche :

| Sujet | Fichiers |
| --- | --- |
| Montage des routes | `crates/rcord-server/src/app.rs` (`api_routes`, `router`), `api/mod.rs` (`router` : routes d’origine) |
| Comptes, sessions | `api/auth.rs`, `auth/mod.rs` (`AuthUser`), `repos/users.rs`, `repos/sessions.rs` |
| Guildes, salons, invitations | `api/guilds.rs` (`require_member`, `require_permission`, `validated_name`), `api/channels.rs`, `api/invites.rs`, `repos/guilds.rs`, `repos/channels.rs`, `repos/invites.rs` |
| Messages, pièces jointes | `api/messages.rs` (`validated_content`, `channel_message`), `api/uploads.rs`, `repos/messages.rs`, `repos/attachments.rs`, `storage/local_fs.rs` |
| Rôles, permissions de salon | `api/roles.rs` (`channel_access`, `require_channel_permission`, `Authority`), `repos/roles.rs` (`effective_permissions`), `rcord-proto/src/permissions.rs` |
| Réactions, épingles | `api/reactions.rs`, `repos/reactions.rs` |
| Recherche | `api/search.rs`, `repos/search.rs` (`match_expression`) |
| Amis, messages privés | `api/friends.rs`, `api/dms.rs`, `repos/friends.rs`, `repos/dms.rs` |
| Profils | `api/users.rs`, `repos/users.rs` (`update_profile`) |
| Gateway | `gateway/connection.rs` (opcodes), `dispatcher.rs` (`GatewayEvent`, `Scope`, `Audience`), `presence.rs`, `resume.rs`, `voice_state.rs` |
| Voix | `api/voice.rs`, `gateway/voice_state.rs`, `rcord-proto/src/voice.rs`, `crates/rcord-voice/src/` (`sfu.rs`, `signaling.rs`, `rtp_router.rs`, `twcc.rs`, `bandwidth.rs`) |
| Types partagés | `rcord-proto/src/rest.rs`, `social.rs`, `gateway.rs`, `lib.rs` (réexports) |
| Erreurs, état, limites | `error.rs` (`AppError`), `state.rs` (`AppState`, `throttle`, `next_id`), `middleware/rate_limit.rs`, `config.rs` |
| Interface, données | `apps/desktop/ui/src/lib/api.ts`, `store.ts`, `gateway.ts`, `webrtc.ts`, `markdown.ts`, `permissions.ts`, `format.ts` |
| Interface, écrans | `App.svelte`, `components/` : `ServerList`, `ChannelList`, `MessageList`, `GuildMessage`, `RichMessage`, `MessageInput`, `Composer`, `MemberList`, `DmView`, `UserPopover`, `RoleManager`, `VoicePanel`, `ScreenShare`, `Settings` |
| Tests | `crates/*/src` (unitaires), `crates/rcord-server/tests/e2e_mvp.rs` et `e2e_social.rs` (intégration), `benches/rtp_router.rs` |
| Déploiement | `deploy/`, `tools/scripts/`, `docs/deploy-raspberry-pi.md`, `.env.example` |
| Documentation | `docs/cahier-des-charges.md`, `docs/architecture.md`, `docs/protocol/{rest-api,gateway,voice}.md` |

`tests/e2e/text.rs` et `tests/e2e/voice.rs`, à la racine, ne font partie d’aucun package et ne contiennent que des `unimplemented!` ignorés : ils ne valident rien.

## 5. Protocole en bref

La référence est `docs/protocol/` ; ce résumé évite de l’ouvrir pour une question simple.

Routes sous `/api/v1`, authentifiées par `Authorization: Bearer <jeton>` sauf l’inscription et la connexion :

| Domaine | Routes |
| --- | --- |
| Comptes | `POST /auth/register`, `/auth/login`, `/auth/logout` |
| Profils | `GET` et `PATCH /users/me`, `GET /users/{id}` |
| Guildes | `GET` et `POST /guilds`, `GET /guilds/{id}`, `/guilds/{id}/members`, `GET` et `POST /guilds/{id}/channels`, `POST /guilds/{id}/invites`, `POST /invites/{code}` |
| Rôles | `GET` et `POST /guilds/{id}/roles`, `PATCH` et `DELETE /guilds/{id}/roles/{role_id}`, `GET /guilds/{id}/member-roles`, `PUT` et `DELETE /guilds/{id}/members/{user_id}/roles/{role_id}` |
| Salons | `GET /channels/{id}/permissions`, `GET /channels/{id}/overwrites`, `PUT` et `DELETE /channels/{id}/overwrites/{target_id}` |
| Messages | `GET` et `POST /channels/{id}/messages`, `PATCH` et `DELETE /channels/{id}/messages/{id}` |
| Réactions, épingles | `PUT` et `DELETE /channels/{id}/messages/{id}/reactions/{emoji}`, `GET /channels/{id}/pins`, `PUT` et `DELETE /channels/{id}/pins/{message_id}` |
| Recherche | `GET /guilds/{id}/search?q=&channel_id=&sort=&limit=&offset=` |
| Pièces jointes | `POST /uploads`, `GET /channels/{id}/messages/{id}/attachments`, `GET /attachments/{id}` |
| Amis | `GET` et `POST /friends`, `PUT` et `DELETE /friends/{user_id}`, `PUT /friends/{user_id}/block` |
| Messages privés | `GET` et `POST /dms`, `GET /dms/{id}`, `GET` et `POST /dms/{id}/messages` |
| Voix | `POST /voice/join`, `POST /voice/leave` |
| Hors préfixe | `GET /health`, `GET /metrics`, `GET /gateway` (WebSocket) |

Règle des codes d’erreur : non-membre ou ressource inconnue → 404 ; membre sans la permission → 403 ; entrée invalide → 400 ; limite de débit → 429.

Gateway — opcodes : 0 Dispatch, 1 Heartbeat, 2 Identify, 3 Presence Update, 4 Voice State Update, 6 Resume, 7 Reconnect, 9 Invalid Session, 10 Hello, 11 Heartbeat ACK, 12 Voice Signal, 13 Voice Speaking.

Gateway — événements : `READY`, `RESUMED`, `GUILD_CREATE`, `CHANNEL_CREATE`, `MESSAGE_CREATE`, `MESSAGE_UPDATE`, `MESSAGE_DELETE`, `PRESENCE_UPDATE`, `VOICE_STATE_UPDATE`, `VOICE_SIGNAL`, `VOICE_SPEAKING`, `REACTION_ADD`, `REACTION_REMOVE`, `CHANNEL_PINS_UPDATE`, `FRIEND_UPDATE`, `DM_MESSAGE_CREATE`.

Les identifiants sont des snowflakes sérialisés en nombres JSON, trop grands pour un `Number` JavaScript. Un client JavaScript doit les lire comme des chaînes : `api.ts` s’en charge (`parseJson`, `encodeBody`).

`GET /metrics` expose `http_requests_total`, `ws_connections_active`, `messages_dispatched_total` et `voice_join_total` au format Prometheus.

Configuration par variables d’environnement, listées dans `.env.example` : `RCORD_HTTP_BIND`, `RCORD_VOICE_BIND`, `RCORD_PUBLIC_HOST`, `RCORD_VOICE_PUBLIC_PORT`, `DATABASE_URL`, `RCORD_DATA_DIR`, `RCORD_ATTACHMENT_DIR`, `RCORD_SESSION_TTL_SECS`, `RCORD_MAX_WS_CONNECTIONS`, `RCORD_VOICE_TOKEN_SECRET`, `RCORD_VOICE_TOKEN_TTL_SECS`, `RCORD_STUN_SERVERS`, `RUST_LOG`.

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

`users.avatar_path` et `users.banner_path` contiennent des URL et sont exposées sous les noms `avatar_url` et `banner_url`.

## 7. Recettes pour modifier le code

Ajouter une route :

1. Types de requête et de réponse dans `rcord-proto/src/rest.rs` ou `social.rs`, réexportés dans `lib.rs` au besoin.
2. Requêtes SQL dans un fichier de `crates/rcord-db/src/repos/`, déclaré dans `repos/mod.rs`. Une écriture sur plusieurs lignes ouvre sa transaction avec `begin_immediate(pool)` ; une liste d’identifiants se passe avec `id_list` et `json_each`. Réutiliser `users::map_user` et `messages::map_message`.
3. Handler dans `crates/rcord-server/src/api/`, déclaré dans `api/mod.rs`, avec une fonction `routes()` montée dans `app::api_routes`.
4. Contrôle d’accès : `require_member` (404), `require_permission` pour un droit de guilde (403), `channel_access(state, channel_id, user_id)` puis `access.require(permission)` pour un droit de salon.
5. Limite de débit : `state.throttle(&clé, limite, fenêtre)?`. Identifiant neuf : `state.next_id().await`.
6. Erreurs : `AppError::{BadRequest, Unauthorized, Forbidden, NotFound, PayloadTooLarge, TooManyRequests, Unavailable}`.
7. Test d’intégration dans `crates/rcord-server/tests/`, sur le modèle de `e2e_social.rs` : SQLite en mémoire, serveur sur un port éphémère.
8. Mettre à jour `docs/protocol/rest-api.md`.

Ajouter un événement gateway : charge utile et nom dans `rcord-proto`, puis `state.events.send(...)` avec `GatewayEvent::guild` (membres d’une guilde), `GatewayEvent::user` (un utilisateur), `GatewayEvent::users` (plusieurs) ou `GatewayEvent::joined` (admet aussitôt la guilde pour l’utilisateur). Un nouvel opcode se traite dans `gateway/connection.rs::on_frame`. Côté interface, l’événement se lit dans `store.ts::applyDispatch`. Mettre à jour `docs/protocol/gateway.md`.

Modifier l’interface :

- Tout l’état vit dans le store `app` de `lib/store.ts` ; les composants lisent `$app` et appellent les fonctions exportées, qui passent par `run()` pour afficher les erreurs et gérer une session expirée.
- Un nouveau champ d’identifiant envoyé dans un corps de requête doit être ajouté à `ID_FIELD` ou `ID_LIST_FIELD` dans `api.ts`, sinon il part en chaîne et le serveur le refuse.
- Le contenu des messages passe par `markdown.ts` puis `RichMessage.svelte`, sans `{@html}`.
- `apps/desktop/ui` n’a pas de `node_modules` dans le dépôt : pour vérifier, copier le dossier ailleurs, `npm install`, puis `npx tsc --noEmit` et `npx vite build`.

## 8. Décisions

Validées par l’utilisateur le 11 novembre :

1. La voix des clients web est en pair-à-pair, signalisation relayée par le gateway. Le SFU reste le chemin prévu pour les clients natifs.
2. `POST /voice/join` répond 200 sans secret vocal, avec `endpoint` et `token` nuls.
3. Le protocole UDP du SFU exige la clé `session` reçue dans `JOINED` pour `LEAVE`, `MUTE` et `PING`.
4. Tauri reste désactivé ; ne pas activer de dépendance native lourde si la compilation locale risque de casser.

Prises pendant la passe sociale, à confirmer :

1. `Permissions::everyone_default()` contient `ADD_REACTIONS` ; sans cela, seul le propriétaire pouvait réagir.
2. Les permissions de salon s’appliquent aux routes existantes : lecture et envoi de messages, suppression par un modérateur, envoi de fichiers, `POST /voice/join`. Un membre privé de `VIEW_CHANNEL` reçoit 403.
3. Un réglage de salon de type `role` dont la cible est l’identifiant de la guilde vaut pour tous les membres ; il n’existe pas de rôle « everyone » en base.
4. Les rôles se gèrent avec `MANAGE_GUILD` et une hiérarchie stricte par `position` ; le propriétaire y échappe.
5. Un message privé 1 à 1 s’ouvre entre amis ou membres d’une même guilde ; un groupe ne réunit que des amis du créateur, dix personnes au plus.
6. La recherche traite chaque mot comme un préfixe et exige tous les mots.
7. `self_stream` et le badge `LIVE` signalent le partage d’écran sans le transporter.
8. Ajouts au-delà de la demande : événement `CHANNEL_PINS_UPDATE`, champ `banner_url`, routes de réglages de salon, `GET /channels/{id}/permissions`, saisie multiligne, édition de son profil dans la carte.

## 9. Défauts et limites connus

API et persistance :

- Pas de route pour modifier ou supprimer un salon, quitter une guilde ou en retirer un membre.
- `guilds::create` insère les deux salons par défaut hors de la transaction de la guilde.
- `guilds.icon_path` existe en base mais aucune route ne s’en sert.
- Les messages privés ne peuvent être ni modifiés ni supprimés, et n’ont ni réactions ni épingles.
- `GET /channels/{id}/messages/{id}/attachments` et `GET /attachments/{id}` vérifient l’appartenance à la guilde, pas `VIEW_CHANNEL`. Le téléchargement exige l’en-tête `Authorization` : une balise `<img>` ne peut pas l’appeler.
- `Message` n’expose pas ses pièces jointes et aucun événement ne les annonce.
- Dix tentatives de connexion en cinq minutes bloquent ce nom d’utilisateur, titulaire compris. L’inscription n’a pas de limite propre.

Sécurité, laissée en l’état :

- Jetons de session stockés en clair dans SQLite ; sessions expirées jamais purgées.
- CORS permissif ; l’authentification passe par un en-tête, pas par un cookie.
- Pièces jointes lues en entier en mémoire, sans quota ni filtrage de type.
- `request_log` et `TraceLayer` journalisent les URL, donc les codes d’invitation et les termes de recherche.
- `GET /metrics` est public.
- Derrière un proxy distant, tous les clients partagent le seau de limite de débit du proxy.

Gateway :

- Une connexion identifiée qui n’envoie jamais de heartbeat n’est pas fermée.
- Si le canal de diffusion de 1024 événements déborde pour une connexion lente, la perte ne laisse aucune trace.
- Aucun événement n’annonce l’arrivée d’un membre, un changement de rôle, d’attribution, de profil ou de réglage de salon : les autres clients les voient à la prochaine ouverture de la guilde.
- Après une reprise refusée, l’interface refait `Identify` sans recharger l’historique.
- Relevé à la lecture, non vérifié : la commande `listen` du CLI s’arrête sur une erreur de transport, et une trame illisible interrompt `GatewayClient`.

Voix :

- Maillage pair-à-pair, donc petits salons ; pas de TURN ; hors réseau local il faut `RCORD_STUN_SERVERS`.
- Le partage d’écran est un aperçu local.
- Un changement de réglage de salon ne retire pas d’un salon vocal un membre qui y est déjà.
- SFU : ni ICE ni DTLS-SRTP, RTP en clair autorisé par adresse source et SSRC ; aucun client ne le parle ; l’estimation TWCC ne sert qu’à la réponse `PONG`.
- Un `POST /voice/join` sans connexion gateway est retiré au bout de 60 à 90 secondes.

Interface, bureau, exploitation :

- Pas d’écran pour les réglages de salon ni pour les pièces jointes.
- Les aperçus de liens n’interrogent pas le site : carte avec l’hôte et le chemin, ou l’image elle-même quand l’URL finit par une extension d’image.
- `rcord-desktop` n’est pas une application Tauri.
- `rcord-client-core` et le CLI ne couvrent ni les membres, ni les pièces jointes, ni `POST /voice/leave`, ni aucune route sociale.
- Scripts de déploiement, Docker et protocole de mesure jamais essayés sur la cible ; `rcord-loadtest` jamais lancé contre un serveur.

## 10. Vérifications

| Contrôle | Dernier résultat | État du code concerné |
| --- | --- | --- |
| `cargo fmt --all -- --check` | passe | arbre de travail, 11 novembre |
| `cargo clippy --workspace --all-targets -- -D warnings` | passe, aucun avertissement ; compile aussi les tests | arbre de travail, 11 novembre |
| `cargo test --workspace --all-targets` | 136 passés, 0 échec | `a274303` seulement |
| `cargo test` sur l’arbre de travail | **jamais exécuté** | 174 tests attendus : les 136 précédents, 31 unitaires et 7 d’intégration nouveaux |
| SQL des requêtes | 86 requêtes préparées, scénario FTS5, rôles, amis, messages privés | script Python hors dépôt, SQLite 3.49 ; ni sqlx ni le SQLite embarqué |
| `tsc --noEmit`, `svelte-check`, `vite build` | 0 erreur, 0 avertissement (104 fichiers) | copie hors dépôt de l’arbre de travail |
| Interface sous Node | 50 vérifications passées : analyse Markdown, entrées hostiles, rendu de `RichMessage` | scripts hors dépôt |
| Interface dans Chrome sans interface | 56 vérifications passées, aucune erreur console | contre un faux serveur Node qui imite l’API |
| Voix web réelle | 17 contrôles passés entre deux Chrome | `a274303`, une seule machine |
| SFU par UDP direct, bench Criterion | faits une fois | `a274303` |
| GitHub Actions | résultat jamais relevé | — |
| `cargo deny`, test de charge, déploiement Pi, voix entre deux réseaux | jamais exécutés | — |

Répartition des 136 tests de `a274303` : `rcord-cli` 2, `rcord-client-core` 37, `rcord-db` 3, `rcord-desktop` 3, `rcord-loadtest` 4, `rcord-proto` 8, `rcord-server` 30 et 4 d’intégration, `rcord-voice` 45. Tests ajoutés depuis : `rcord-proto` 7, `rcord-db` 11, `rcord-server` 13 et 7 d’intégration (`e2e_social.rs` : profils, amis, messages privés, réactions et épingles, rôles et réglages de salon, recherche, activité vocale).

Les scripts de vérification hors dépôt (SQL sous Python, contrôles Node, scénario Chrome et faux serveur) vivaient dans un dossier temporaire de session et ne sont pas conservés ; ils sont à réécrire si on veut rejouer ces contrôles.

Contraintes de la machine Windows :

- La stratégie de contrôle d’application bloque par intermittence les binaires fraîchement compilés (erreur 4551). L’utilisateur a demandé le 11 novembre de ne plus y lancer les binaires de test. Ne pas toucher aux réglages de sécurité.
- Chrome est installé dans `C:\Program Files\Google\Chrome\Application\chrome.exe`.
- Python 3.13 est disponible avec `sqlite3` et FTS5.

Workflow `.github/workflows/ci.yml` : `cargo fmt --check`, `cargo clippy`, `cargo test --workspace --all-targets`, puis cargo-deny et l’audit RustSec, ces deux derniers en `continue-on-error`.

## 11. Prochaines étapes

1. Exécuter `cargo test --workspace` en CI ou sous Linux, corriger ce qui échoue, puis committer la passe sociale et relever le résultat de GitHub Actions.
2. Faire confirmer les huit choix de la section 8.
3. Essayer l’interface contre le vrai serveur : parcours social complet, volume au-delà de 100 %, voix entre deux pairs.
4. Gateway : fermer les connexions sans heartbeat, annoncer l’arrivée d’un membre et les changements de rôle, signaler un débordement du canal de diffusion.
5. Voix : essai entre deux réseaux avec `RCORD_STUN_SERVERS`, décision sur un relais TURN, puis décision sur la voix native (brancher l’audio de `rcord-client-core` sur le SFU, ou y renoncer).
6. Phase 4 : transmettre le partage d’écran, ce qui demande une renégociation WebRTC par pair.
7. Phase 5 : traiter les points de sécurité de la section 9, lancer `cargo deny` et le test de charge, déployer sur le Raspberry Pi.
8. Phase 6 : mesures de `docs/benchmarks.md` et rapport.

## 12. Consignes de travail

1. Commencer par cette fiche et `git status` ; ne pas écraser les changements locaux.
2. Aucun commentaire dans le code écrit ou modifié (`//`, `/* */`, commentaires de documentation, `--` en SQL, `<!-- -->` en Svelte). Les commentaires de fichiers non touchés, par exemple `crates/rcord-proto/src/ids.rs`, restent en place.
3. Aucun stub : pas de `todo!`, `unimplemented!` ni fonction factice.
4. Les fonctions préparées pour une phase future sont volontaires : ne pas les supprimer parce qu’elles sont inutilisées, et préférer une exemption Clippy ciblée à un `allow` global.
5. Ne pas activer de dépendance native lourde (Tauri, WebView2, WiX, pile WebRTC native) si la compilation locale risque de casser.
6. Terminer une tâche par `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, puis `tsc --noEmit` et `vite build` sur une copie hors dépôt. Sur la machine Windows, ne pas lancer les binaires de test tant que l’utilisateur ne le redemande pas : écrire les tests, les faire compiler par Clippy, et noter ici qu’ils n’ont pas tourné.
7. Tenir à jour `docs/protocol/` avec le code, et cette fiche selon la section 14.
8. Répondre en français.
9. Le PDF du cahier des charges n’a pas été extrait ; ne le rouvrir que si une tâche dépend de son contenu.

## 13. Journal des passes

Le texte détaillé des passes antérieures à la passe sociale reste lisible avec `git show a274303:ETAT_PROJET.md`.

**11 novembre 2026 — fonctionnalités sociales (non committé).** Migration 0007, `social.rs`, amis, messages privés, profils, réactions, épingles, rôles, permissions par salon, recherche FTS5, refonte de l’interface (messages riches, accueil, carte de profil, éditeur de rôles). Tests écrits et compilés, jamais exécutés.

**11 novembre 2026 — temps réel, client, SFU, audio, interface, exploitation (`a274303`).** Reprise de session et présence du gateway, états vocaux, signalisation WebRTC, voix web en pair-à-pair, durcissement du SFU (clé de session, TWCC, datagrammes trop gros), briques audio du client, interface Svelte fonctionnelle, métriques, limite de débit par adresse IP, CLI étendu. 136 tests passés sous Windows. Retirés pour changement de conception : `RtpRouter::set_destinations`, `signaling::decode_join`, `shareScreenOn`.

**11 novembre 2026 — correctifs transverses et durcissement (dans `a274303`).** Jeton vocal signé et secret configurable (`RCORD_VOICE_TOKEN_SECRET` vide ou d’au moins 32 octets, durée de 10 à 3600 secondes, 120 par défaut), options d’invitation, liste des membres, `Identify` obligatoire en 10 secondes, revérification du jeton toutes les 60 secondes, trames limitées à 64 Kio, compteurs de débit par action, règles de nom et de mot de passe, Argon2 borné.

**10 novembre 2026 — contrat de protocole, guildes et invitations, messages et pièces jointes (dans `a274303`).** Types du gateway et de la voix, jeton vocal de 138 caractères hexadécimaux signé par HMAC-SHA256 écrit avec la seule bibliothèque standard, gardes d’appartenance et de permission, transaction d’utilisation d’une invitation, règles des messages, envoi et téléchargement de fichiers. Ces passes ont été écrites dans un bac à sable sans accès à crates.io et validées plus tard sous Windows.

**Avant — correctifs CI (`eb71223`).** `SnowflakeGenerator::next` renommée `generate`, `max_ws_connections` réellement appliquée, helpers de stockage utilisés. Ne pas les refaire sans nouvelle erreur.

Un défaut signalé puis non retrouvé : une ancienne version de cette fiche disait que `RestClient::headers()` plaçait `******` dans l’en-tête `Authorization`. Le fichier construit bien `Bearer {token}` ; la chaîne venait d’un masquage à l’affichage.

## 14. Tenir cette fiche à jour

Après chaque passe, dans cet ordre :

1. Section 1 : commit, travail non committé, état de la compilation et des tests, ce qui attend l’utilisateur.
2. Section 2 : état de chaque phase si quelque chose a bougé.
3. Section 3 : nouvelles lignes ou niveau de vérification changé. Ne passer une ligne en A que si le code a réellement été exécuté.
4. Section 4 et section 5 : nouveaux fichiers, routes, opcodes, événements.
5. Section 6 : nouvelle migration.
6. Sections 8 et 9 : décisions prises ou confirmées, limites ajoutées ou levées.
7. Section 10 : chaque contrôle lancé, avec son résultat exact et l’état du code sur lequel il a tourné ; écrire « jamais exécuté » quand c’est le cas.
8. Section 11 : retirer ce qui est fait, réordonner.
9. Section 13 : une entrée de quelques lignes pour la passe.
