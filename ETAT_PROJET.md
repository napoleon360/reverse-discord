# État du projet — point de reprise IA

Dernière vérification : 11 novembre 2026. Lire cette fiche avant de reprendre le travail. Elle décrit le code réellement présent et les contrôles effectivement exécutés ; un module compilable n’est pas nécessairement une fonctionnalité terminée.

## État immédiat

- Projet `rcord`, plateforme de discussion auto-hébergée, principalement Rust, ciblant notamment Raspberry Pi 4. Discord est une référence fonctionnelle uniquement : le protocole est propre au projet.
- Le cahier des charges définit les phases 0 à 6. Le parcours MVP texte (inscription, guilde, invitation, messages, temps réel) et la signalisation vocale sont couverts par des tests d’intégration exécutés ; la voix entre deux navigateurs a été vérifiée de bout en bout, sur une seule machine. Le reste (voix native, vidéo, application de bureau, déploiement sur cible) n’est pas fait : voir « Défauts et limites ». Les fonctions préparées pour ces phases sont volontaires ; ne pas les supprimer simplement parce qu’elles sont inutilisées.
- Tout ce que décrit cette fiche est committé le 11 novembre sur la branche locale `feat/realtime-voice`, créée depuis `main` à `eb71223` (`fix: command and test`). Rien n’est poussé : `main` et `origin/main` restent à `eb71223` tant que la branche n’est pas fusionnée.
- GitHub Actions n’a pas tourné sur ce commit ; les contrôles listés dans cette fiche sont locaux (Windows).
- Les correctifs CI décrits en fin de fiche sont déjà dans `eb71223` : ne pas les refaire sans nouvelle erreur ou changement de besoin.

## Passe du 11 novembre 2026 — temps réel, client, SFU, audio, interface, exploitation

Six missions ont été réalisées dans la journée, puis auditées ; les écarts relevés et plusieurs défauts trouvés en route ont été corrigés dans la même passe. Cette section fait foi quand elle contredit une section « Historique » plus bas.

### Ce que le code fait maintenant

Gateway (`crates/rcord-server/src/gateway/`) :

- `resume.rs` : sessions en mémoire, séquence `s` propre à chaque session à partir de 1, 256 derniers événements rejouables, reprise possible 120 secondes après la coupure, huit sessions au plus par utilisateur.
- `presence.rs` : table globale des statuts. Le statut choisi (`idle`, `dnd`, `offline`) survit à une reconnexion, et `READY` porte un instantané des membres connectés.
- `dispatcher.rs` : `GatewayEvent { scope, frame }` avec `Scope::Guild`, `Scope::User` et `Scope::Joined`. Un événement adressé à un utilisateur ne passe pas par le filtre de guilde ; `Scope::Joined` admet aussitôt la nouvelle guilde dans le cache d’appartenance de la connexion.
- `voice_state.rs` (nouveau) : registre des états vocaux, porté par `AppState.voice`. Un état est retiré à la fermeture de la dernière connexion gateway de l’utilisateur, et au bout de 60 à 90 secondes s’il a été créé sans aucune connexion gateway (`sweep_orphans`, lancé par `app::serve`).
- `connection.rs` : `READY` contient `guilds`, `channels`, `presences` et `voice_states`. Opcodes traités : `Heartbeat`, `Identify`, `Presence Update`, `Voice State Update` (4), `Resume` et `Voice Signal` (12, relais d’offre, de réponse et de candidats ICE entre deux membres du même salon vocal).
- Événements émis : `READY`, `RESUMED`, `GUILD_CREATE`, `CHANNEL_CREATE`, `MESSAGE_CREATE`, `MESSAGE_UPDATE`, `MESSAGE_DELETE`, `PRESENCE_UPDATE`, `VOICE_STATE_UPDATE`, `VOICE_SIGNAL`.

REST et exploitation (`crates/rcord-server/src/`) :

- `api/voice.rs` : `POST /voice/join` inscrit l’utilisateur dans le salon et renvoie `participants` et `ice_servers` ; `endpoint` et `token` valent `null` quand `RCORD_VOICE_TOKEN_SECRET` est vide. `POST /voice/leave` le retire.
- `api/channels.rs`, `api/guilds.rs`, `api/invites.rs` : émission de `CHANNEL_CREATE` vers la guilde et de `GUILD_CREATE` vers l’utilisateur qui crée ou rejoint une guilde.
- `metrics.rs` : `GET /metrics` au format texte Prometheus (`http_requests_total`, `ws_connections_active`, `messages_dispatched_total`, `voice_join_total`), public.
- `middleware/rate_limit.rs` : seau à jetons par adresse IP sur toutes les routes sauf `/health` (rafale de 120, recharge de 20 par seconde, 429 avec `Retry-After`), en plus des compteurs par fenêtre fixe par action. Les deux tables sont bornées à 10 000 clés ; pleines, elles évincent les entrées les moins sollicitées au lieu de refuser toute nouvelle clé (fenêtres) ou de ne plus limiter (seaux).
- `api/auth.rs` : `POST /auth/login` répond 401 d’emblée pour un nom hors format, sans créer de compteur.
- `config.rs` : `RCORD_STUN_SERVERS`, au plus quatre URL `stun:` ou `stuns:`.
- `lib.rs` (nouveau) expose les modules du serveur aux tests d’intégration.

Client Rust (`crates/rcord-client-core/`, `crates/rcord-cli/`) :

- `api.rs` : `RestClient` couvre `register`, `login`, `logout`, `me`, `list_guilds`, `create_guild`, `get_guild`, `list_channels`, `create_channel`, `create_invite`, `join_invite`, `list_messages`, `send_message`, `edit_message`, `delete_message` et `join_voice`. Son `Debug` masque le jeton. Pas de méthode pour les membres, les pièces jointes ni `POST /voice/leave`.
- `gateway.rs` : heartbeat périodique calé sur `HELLO`, `Resume` quand une session existe, `run_with_state`.
- `state.rs` : `ClientState::apply_dispatch` tient à jour `user`, `guilds`, `channels` et `messages` à partir de `READY`, `GUILD_CREATE`, `CHANNEL_CREATE` et des trois événements de message.
- CLI : `guilds`, `channels`, `create-channel`, `invite`, `join`, `history`, `edit`, `delete`, `voice-join` et `listen` s’ajoutent à `register`, `login`, `guild` et `send`.

SFU (`crates/rcord-voice/`) :

- Un seul port UDP, lu par `sfu::serve` ; `Sfu::handle` démultiplexe contrôle JSON, feedback RTCP et RTP. Un datagramme de plus de 2048 octets est ignoré ; avant ce correctif, un seul suffisait à arrêter le SFU sous Windows (erreur 10040).
- Contrôle : `JOIN` validé par le jeton signé à usage unique, puis `LEAVE`, `MUTE` et `PING` authentifiés par une clé de session de 128 bits remise dans `JOINED`. Un `JOIN` ne peut pas reprendre l’adresse d’un autre utilisateur (`address_in_use`) ni le SSRC d’un pair, même muet (`ssrc_conflict`).
- RTP : `Sfu::on_rtp` passe par `RtpRouter::route()` ; un test compte zéro allocation sur 800 datagrammes relayés.
- TWCC (`twcc.rs`, nouveau) : réécriture du numéro de séquence de transport par destinataire, lecture du feedback RTCP transport-cc, un estimateur (`bandwidth.rs`) par pair, renvoyé dans `PONG`. `stats.rs` calcule pertes et gigue RFC 3550.
- Ni ICE ni DTLS-SRTP : le RTP circule en clair et n’est autorisé que par le couple adresse source + SSRC.

Audio client (`crates/rcord-client-core/src/audio/`) : tampon de gigue, en-têtes RTP pour Opus, repli µ-law, masquage de perte, détection d’activité vocale, filtre passe-haut et AGC, anneaux sans verrou. Ces modules sont testés mais aucun autre code ne les appelle, et ni `cpal` ni Opus ne sont dans les dépendances.

Interface (`apps/desktop/ui/`) : Svelte 5, fonctionnelle. Connexion et inscription, guildes, invitations, salons, messages (envoi, édition, suppression, temps réel), membres avec présence, voix entre navigateurs (une `RTCPeerConnection` par participant, re-jonction automatique après une coupure du gateway). Le partage d’écran est un aperçu local, non transmis.

Bureau (`apps/desktop/src-tauri/`) : `rcord-desktop` est un pont en ligne de commande vers `RestClient` (15 commandes). Tauri reste désactivé.

Charge (`tools/loadtest/`) : inscrit un utilisateur, ouvre les connexions, s’identifie, maintient les heartbeats, mesure les latences p50 et p95 et réessaie une connexion refusée par 429.

### Décisions validées par l’utilisateur le 11 novembre

1. **La voix des clients web est en pair-à-pair**, signalisation relayée par le gateway. Le SFU ne parle ni ICE ni DTLS-SRTP, qu’un navigateur exige ; les lui ajouter demandait une dépendance native lourde. Le SFU reste le chemin prévu pour les clients natifs.
2. **`POST /voice/join` ne répond plus 503 sans secret vocal** : `endpoint` et `token` valent `null` et la voix web fonctionne quand même.
3. **Le protocole UDP du SFU a changé** : `LEAVE`, `MUTE` et `PING` doivent porter la clé `session` reçue dans `JOINED`.
4. **Tauri reste désactivé.** Il n’y a ni icônes ni `build.rs`, et la consigne est de ne pas activer de dépendance native lourde si la compilation locale risque de casser.

Le détail des protocoles est dans `docs/protocol/{gateway,rest-api,voice}.md`, à jour.

### Fonctions retirées pendant cette passe

- `RtpRouter::set_destinations` et `signaling::decode_join`, remplacées par `set_route` / `register_room_peers` et par `decode_control` suivi de `TokenValidator::admit`. Une route sans adresse source épinglée n’existe plus.
- `shareScreenOn` dans `apps/desktop/ui/src/lib/webrtc.ts` : elle ajoutait la vidéo à l’unique connexion d’alors, et il y a maintenant une connexion par participant. La transmettre demanderait une renégociation qui n’est pas écrite.

Ces retraits tiennent à un changement de conception, pas à la seule inutilité de ces fonctions. `RtpRouter::source_of`, qui n’est plus appelée que par des tests, a été conservée.

### Contrôles réellement exécutés

Sur Windows 11, `rustc` 1.99.1, `clippy` 0.1.99, Node 24.12, le 11 novembre, sur l’arbre committé :

- `cargo fmt --all -- --check` : passe.
- `cargo clippy --workspace --all-targets -- -D warnings` : passe, aucun avertissement.
- `cargo test --workspace --all-targets` : 136 tests passés, 0 échec. Par package : `rcord-cli` 2, `rcord-client-core` 37, `rcord-db` 3, `rcord-desktop` 3, `rcord-loadtest` 4, `rcord-proto` 8, `rcord-server` 30 plus 4 tests d’intégration (`tests/e2e_mvp.rs`), `rcord-voice` 45. Le bench `rtp_router` s’exécute en mode test (deux « Success »).
- Politique de contrôle d’application de Windows (erreur 4551) : elle a bloqué par moments un binaire de test fraîchement compilé pendant la journée (`e2e_mvp`, `rcord_server`, `rcord_desktop`, `rcord_voice`), le même binaire passant à la relance. Les deux derniers passages complets n’ont eu aucun blocage. En cas de blocage, relancer avec `--no-fail-fast` ; ne pas toucher aux réglages de sécurité.
- Interface : `apps/desktop/ui` n’a pas de `node_modules` dans le dépôt. Sur une copie hors dépôt, après `npm install` : `tsc --noEmit`, `vite build` et `svelte-check` (94 fichiers) sans erreur ni avertissement. `svelte-check` n’est pas une dépendance du projet.
- Voix web, essai réel : script hors dépôt (`puppeteer-core`, deux Chrome sans interface, microphone simulé) contre `rcord-server` en debug et `vite preview`. 17 contrôles passés : connexion des deux pairs, paquets RTP audio émis et reçus des deux côtés, énergie audio non nulle, mute et sourdine publiés, départ, re-jonction, fermeture forcée du WebSocket gateway suivie d’une re-jonction automatique, fermeture d’onglet. Une seule machine, donc ni NAT ni STUN.
- SFU : un essai UDP direct contre `rcord-voice.exe` (réécriture du numéro de séquence, refus d’une clé de session fausse, feedback faisant bouger l’estimation) et un passage du bench Criterion (environ 5,5 ns pour un SSRC inconnu, 10,9 ns vers dix pairs) ont été faits une fois, sans répétition.
- Le test `the_live_loop_survives_an_oversized_datagram` échoue avec l’ancien tampon de réception de 2048 octets et passe avec le correctif.
- Non exécuté : GitHub Actions sur ce commit ; `cargo deny` ; voix entre deux réseaux ; un client natif contre le SFU (il n’en existe pas dans le dépôt) ; `rcord-loadtest` contre un serveur ; tout déploiement sur Raspberry Pi.

## Historique — correctifs transverses et durcissement (11 novembre 2026, avant la passe ci-dessus)

Les quatre sections « Historique » décrivent des passes antérieures, telles qu’elles ont été rédigées : leurs mentions « sans commit », « arbre de travail » ou « non exécuté » valent pour leur date, et tout leur contenu est dans le même commit que la passe ci-dessus. Affirmations remplacées depuis :

- `/voice/join` « répond 503 » sans secret : il répond 200 avec `endpoint` et `token` nuls.
- `RCORD_VOICE_TOKEN_TTL_SECS` vaut 120 par défaut, pas 60.
- `GatewayEvent { guild_id, frame }` et « un événement sans `guild_id` n’est envoyé à personne » : voir `Scope` plus haut.
- Le limiteur n’est plus seulement un compteur par fenêtre fixe, et il existe une limite par adresse IP.
- `listen_control` n’existe plus : le SFU traite `JOIN`, `LEAVE`, `MUTE` et `PING`.
- `tools/loadtest` envoie `IDENTIFY`.

Cette passe corrigeait les défauts signalés dans les trois sections suivantes et durcissait le serveur. Vingt-cinq fichiers sont modifiés dans l’arbre de travail, sans commit ni push. **Aucune erreur de compilation connue ne subsiste, mais rien n’a encore été compilé contre les vraies dépendances** : lancer `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings` et `cargo test --workspace --all-targets --no-run` avant de committer.

Compilation et défauts corrigés :

- `crates/rcord-server/src/api/voice.rs` : le littéral `VoiceServerUpdate` est complet (`ssrc`). `join` exige un salon vocal de la guilde indiquée, l’appartenance et `CONNECT`, tire un `ssrc` aléatoire non nul et renvoie un jeton signé par `VoiceTokenClaims::encode_signed`. Sans secret configuré il répond 503.
- `crates/rcord-server/src/config.rs` : `RCORD_VOICE_TOKEN_SECRET` (vide, ou au moins 32 octets, sinon le démarrage échoue) et `RCORD_VOICE_TOKEN_TTL_SECS` (10 à 3600, 60 par défaut). `Config` ne dérive plus `Debug`, pour ne pas imprimer le secret. `app.rs` journalise un avertissement quand le secret est vide.
- `crates/rcord-server/src/error.rs` : variantes `PayloadTooLarge` (413) et `Unavailable` (503) ; les deux `#[allow(dead_code)]` ont disparu, toutes les variantes sont construites.
- `crates/rcord-server/src/api/invites.rs` et `crates/rcord-db/src/repos/invites.rs` : `POST /guilds/{id}/invites` accepte un corps facultatif `CreateInviteRequest` (`max_uses` 1 à 10000, `ttl_secs` 1 à 2592000) écrit par `insert_with_limits` ; le code passe de 8 à 16 caractères hexadécimaux. `insert` reste dans le dépôt mais le serveur ne l’appelle plus.
- `crates/rcord-server/src/api/guilds.rs` : route `GET /guilds/{id}/members` (membres uniquement). `repos/guilds.rs::insert` écrit la guilde et l’appartenance du propriétaire dans une seule transaction.
- `crates/rcord-proto/src/gateway.rs` : `MessageCreate.reply_to` (`#[serde(default)]`), renseigné par `api/messages.rs`.
- `crates/rcord-server/src/api/uploads.rs` : dépassement de taille → 413 ; route `GET /channels/{id}/messages/{id}/attachments` (`repos/attachments.rs::list_for_message`) ; 10 pièces jointes au plus par message.
- `crates/rcord-server/src/gateway/` : `state.events` transporte des `GatewayEvent { guild_id, frame }` et chaque connexion ne reçoit que les événements des guildes dont son utilisateur est membre (`dispatcher::Audience`, cache de 30 secondes par connexion ; un événement sans `guild_id` n’est envoyé à personne). `READY.user.username` est le vrai nom. `IDENTIFY` invalide → `INVALID_SESSION` puis fermeture.

Durcissement :

- Gateway : `IDENTIFY` obligatoire dans les 10 secondes, sinon `INVALID_SESSION` et fermeture — un socket anonyme ne peut plus occuper indéfiniment une des `RCORD_MAX_WS_CONNECTIONS` places. Le jeton est revérifié toutes les 60 secondes : `POST /auth/logout` ou l’expiration ferme le socket. Trames et messages limités à 64 Kio.
- `crates/rcord-server/src/middleware/rate_limit.rs` : `RateLimiter`, compteur en mémoire par fenêtre fixe, borné à 10 000 clés actives ; `AppState::throttle` renvoie `AppError::TooManyRequests`. Limites : connexion 10 par 5 minutes et par nom d’utilisateur, messages 20 par 10 secondes, envois de fichiers 30 par 10 minutes, création d’invitations 20 par 10 minutes, essais de code d’invitation 20 par minute (les quatre dernières par utilisateur).
- `crates/rcord-server/src/api/auth.rs` : nom d’utilisateur de 2 à 32 caractères (alphanumériques Unicode, `_`, `-`, `.`), mot de passe de 8 à 128 caractères ; un nom déjà pris répond 400 au lieu de 500. Argon2 s’exécute dans `spawn_blocking`, deux hachages à la fois au plus, 503 après 10 secondes d’attente : sans cette borne, des requêtes simultanées pouvaient réserver chacune la mémoire d’un hachage sur un Raspberry Pi. Un nom inconnu déclenche quand même la vérification d’un hachage factice, pour que le temps de réponse ne révèle pas l’existence d’un compte.
- `crates/rcord-voice/src/signaling.rs` : `TokenValidator::admit` vérifie signature et expiration et refuse un jeton déjà présenté. `listen_control` reste un stub et ne l’appelle pas.
- `.env.example` et `docs/protocol/{rest-api,gateway,voice}.md` sont à jour.

Effets de bord à connaître :

- `tools/loadtest` n’envoie jamais `IDENTIFY` : ses connexions sont maintenant fermées au bout de 10 secondes. `rcord-client-core::GatewayClient` s’identifie et n’est pas concerné.
- Dix tentatives de connexion en 5 minutes, réussies ou non, bloquent ce nom d’utilisateur jusqu’à la fin de la fenêtre, y compris pour son titulaire. Il n’y a pas de limite par adresse IP : le serveur ne connaît pas l’adresse réelle derrière Caddy.
- L’inscription n’a pas de limite de débit propre ; seule la borne de deux hachages simultanés la protège.
- Les comptes créés avant cette passe avec un nom hors du nouveau format peuvent toujours se connecter.

Points de sécurité examinés et laissés en l’état : CORS permissif (l’authentification passe par un en-tête, pas par un cookie) ; jetons de session stockés en clair dans SQLite ; sessions expirées jamais purgées ; pièces jointes lues en entier en mémoire, sans quota par utilisateur ni filtrage de type ; `request_log` et `TraceLayer` journalisent les URL, donc les codes d’invitation ; `POST /channels/{id}/messages` ne vérifie pas `SEND_MESSAGES` ; `guilds::create` insère les deux salons par défaut hors de la transaction de la guilde.

Contrôles réellement exécutés (bac à sable Linux, toolchain stable 1.97, sans accès à crates.io) :

- `rustfmt --check --edition 2021` : passe sur les vingt fichiers Rust modifiés.
- Les fichiers réels suivants ont été compilés ensemble contre des substituts de sqlx, axum (dont `ws` et `Multipart`), tokio (`select!`, `time`, `sync`, `task`), futures-util, serde, serde_json, rand, uuid, anyhow et thiserror écrits pour l’occasion : tout `api/`, `gateway/`, `state.rs`, `config.rs`, `error.rs`, `middleware/rate_limit.rs`, `storage/local_fs.rs`, tous les dépôts SQL, `rcord-proto` et `rcord-voice/src/signaling.rs`. `cargo clippy --all-targets -- -D warnings` passe sur ce montage. `app.rs`, `main.rs` et `auth/` n’en font pas partie.
- Scénario bout en bout sur ce montage (SQLite 3.45.1 du système, six migrations du dépôt), 39 étapes passées à chacune de sept exécutions : les 15 étapes de la section « messages et pièces jointes », puis inscription, connexion, limites de débit, borne des hachages, `voice::join` et vérification du jeton émis, options d’invitation, liste des membres, annulation de la transaction de création de guilde, liste et plafond des pièces jointes, 413, et la boucle gateway (`HELLO`, `READY`, filtrage par guilde, délai d’identification, session révoquée, saturation des connexions).
- Les requêtes de `insert_with_limits`, `list_for_message` et `guilds::insert`, extraites telles quelles des fichiers Rust, passent aussi sur SQLite 3.53.1 via Python. Les onze tests unitaires déjà présents dans les fichiers compilés par ce montage passent.
- `TokenValidator` : première présentation acceptée ; rejeu, mauvais secret, expiration et jeton altéré refusés.
- Exécuté ensuite par l’utilisateur sur Windows (clippy 1.99), le 11 novembre : `cargo fmt --all -- --check` passe ; `cargo test --workspace --all-targets --no-run` compile les neuf packages contre les vraies dépendances ; `cargo clippy --workspace --all-targets -- -D warnings` échouait sur trois `chunks_exact` de `crates/rcord-proto/src/voice.rs` (lint `chunks_exact_to_as_chunks`), réécrits depuis en boucles indexées ; relancé après cette correction, clippy passe sur les neuf packages. `cargo fmt` et `cargo test --no-run` n’ont pas été relancés après la modification de `voice.rs`, et aucun test n’a été exécuté sur Windows (politique 4551). Les lignes « non exécuté » ci-dessous datent d’avant ce passage.
- Non exécuté : compilation et tests contre les vrais axum 0.8.9, tokio, sqlx 0.8.6, serde et argon2 — en particulier `tokio::select!`, `Semaphore::const_new`, `WebSocketUpgrade::max_message_size` et la sérialisation JSON réelle, que les substituts ne font qu’imiter ; `cargo fmt`, `cargo clippy`, `cargo test` du workspace ; GitHub Actions ; `git status`. Le scénario de 16 étapes de la section « guildes, salons, invitations » (dont les adhésions simultanées) n’a pas été rejoué : `redeem` n’a pas changé. Aucun test unitaire n’a été ajouté.

## Historique — contrat protocole (10 novembre 2026)

Quatre fichiers ont été modifiés dans l’arbre de travail, sans commit ni push. Ce sont des types et des fonctions pures ; les sections suivantes et celle du 11 novembre les branchent en partie.

- `crates/rcord-proto/src/gateway.rs` : structures `MessageUpdate`, `MessageDelete`, `PresenceUpdateEvent`, `TypingStartEvent` ; constructeurs `GatewayFrame::invalid_session(resumable)` (`d` = booléen) et `GatewayFrame::heartbeat(seq)` (`d` = dernière séquence reçue, champ omis si `None`).
- `crates/rcord-proto/src/rest.rs` : `Message.reply_to` (`#[serde(default)]`), `CreateInviteRequest`, `Attachment`, `GuildMember`.
- `crates/rcord-proto/src/voice.rs` : champ `ssrc` sur `VoiceServerUpdate` et `VoiceTokenClaims` ; `VoiceTokenClaims::encode_signed(secret)` et `decode_verified(token, secret, now_secs)`, avec SHA-256 et HMAC-SHA256 écrits dans ce fichier (bibliothèque standard uniquement). Le jeton fait 138 caractères hexadécimaux minuscules : octet de version `01`, puis `user_id`, `guild_id`, `channel_id`, `exp` (u64 big-endian) et `ssrc` (u32 big-endian), puis les 32 octets du HMAC calculé sur `rcord.voice.token.v1` suivi de ces 37 octets. `decode_verified` renvoie `None` si le secret est vide, si l’encodage n’est pas exactement celui-ci, si le HMAC diffère ou si `now_secs >= exp`. Le jeton seul ne garantit pas l’usage unique : le SFU devra mémoriser les jetons déjà présentés.
- `crates/rcord-server/src/error.rs` : `AppError::Forbidden` (HTTP 403, `ProtoError::forbidden()`) et `AppError::TooManyRequests` (HTTP 429, `ProtoError::rate_limited()`). Les exemptions `#[allow(dead_code)]` posées à l’origine ont été retirées le 11 novembre.
- Les commentaires de documentation de `gateway.rs` et `voice.rs` ont été supprimés, à la demande de la mission (aucun commentaire dans ces fichiers).

Ces ajouts cassaient trois littéraux de struct hors du périmètre de cette mission (erreur E0063) ; les trois sont corrigés :

- `crates/rcord-db/src/repos/messages.rs`, `map_message` : corrigé par la section « messages et pièces jointes » (`reply_to` est maintenant écrit et relu).
- `crates/rcord-server/src/api/messages.rs`, `create` : corrigé par la même section.
- `crates/rcord-server/src/api/voice.rs`, `join` : corrigé le 11 novembre (jeton signé, `RCORD_VOICE_TOKEN_SECRET`).

Contrôles réellement exécutés pour ces changements, dans un bac à sable Linux (toolchain stable 1.97) sans accès à crates.io, donc sans serde, axum, sqlx ni thiserror :

- `rustfmt --check --edition 2021` : passe sur les quatre fichiers.
- Compilation des quatre fichiers contre des crates de substitution minimales écrites pour l’occasion, pas contre les vraies dépendances : `cargo clippy --all-targets -- -D warnings` passe. Sans les deux `#[allow(dead_code)]`, il échoue sur « variants `Forbidden` and `TooManyRequests` are never constructed ».
- Les quatre tests unitaires ajoutés dans `voice.rs` passent (vecteurs FIPS 180 et RFC 4231, jeton de référence, rejets). SHA-256, HMAC-SHA256 et 600 jetons ont aussi été comparés à `hashlib` et `hmac` de Python, sans écart.
- Non exécuté : `cargo fmt`, `cargo clippy` et `cargo test` sur le vrai workspace, la sérialisation serde réelle des nouveaux types, GitHub Actions. `git status` n’a pas pu être lancé non plus (pas de shell sur la machine Windows pendant cette session). `docs/protocol/` n’a pas été mis à jour.

## Historique — guildes, salons, invitations (10 novembre 2026)

Cinq fichiers ont été modifiés dans l’arbre de travail, sans commit ni push ; `crates/rcord-db/src/repos/channels.rs` a été relu et laissé tel quel.

- `crates/rcord-db/src/repos/guilds.rs` : `is_member`, `member_permissions`, `list_members`. `member_permissions` renvoie `Permissions::ADMINISTRATOR` pour le propriétaire, `everyone_default()` plus les bits des rôles de la même guilde pour un membre, et un ensemble vide pour un non-membre ou une guilde inconnue. `list_members` sert la route `GET /guilds/{id}/members` depuis le 11 novembre.
- `crates/rcord-db/src/repos/invites.rs` : `redeem`, une transaction qui commence par un `UPDATE … RETURNING` (existence, `expires_at`, `max_uses`, incrément de `uses`), insère le membre puis valide. Si l’utilisateur est déjà membre, la transaction est annulée et l’invitation est renvoyée sans consommer d’utilisation. `get`, `increment_uses` et `guilds::add_member` existent toujours mais le serveur ne les appelle plus.
- `crates/rcord-server/src/api/guilds.rs` : gardes `require_member` et `require_permission` et validation `validated_name`, utilisées aussi par `api/channels.rs` et `api/invites.rs`. Règle appliquée : non-membre ou guilde inconnue → `AppError::NotFound` (404) ; membre sans la permission → `AppError::Forbidden` (403).
- Routes désormais contrôlées : `GET /guilds/{id}`, `GET /guilds/{id}/channels` et `POST /guilds/{id}/invites` exigent l’appartenance ; `POST /guilds/{id}/channels` exige `MANAGE_CHANNELS`, un nom de 1 à 64 caractères après `trim` et, si `parent_id` est fourni, une catégorie de la même guilde ; `POST /guilds` valide le nom de la même façon ; `POST /invites/{code}` passe par `redeem` et répond 404 pour une invitation inconnue, expirée ou épuisée. Les noms sont enregistrés après `trim`.

La limite relevée à l’origine (création d’invitation sans `max_uses` ni `expires_at`) est levée par la section du 11 novembre.

Contrôles réellement exécutés (bac à sable Linux, toolchain stable 1.97, toujours sans accès à crates.io) :

- `rustfmt --check --edition 2021` : passe sur les six fichiers.
- Les fichiers réels ont été compilés contre des substituts de sqlx et d’axum écrits pour l’occasion, pas contre les vraies bibliothèques. Le substitut de sqlx exécute le SQL sur la bibliothèque SQLite du système (3.45.1) après application des six migrations du dépôt. `cargo clippy --all-targets` ne signale rien dans ces fichiers.
- Scénario bout en bout sur ce montage, 16 étapes passées : réponses 404, 403 et 400 de chaque handler, permissions par rôles (rôle d’une autre guilde ignoré), `list_members`, `max_uses`, `expires_at`, ré-adhésion sans consommation, annulation quand l’insertion du membre échoue, et 50 séries de 32 adhésions simultanées sans dépassement de `max_uses` ni erreur.
- Les requêtes SQL, extraites telles quelles des fichiers Rust, passent aussi sur SQLite 3.53.1 via Python.
- Les quatre tests unitaires ajoutés (trois dans `repos/guilds.rs`, un dans `api/guilds.rs`) passent dans ce montage.
- Non exécuté : compilation et tests contre les vrais sqlx 0.8.6 et axum 0.8.9, `cargo fmt`, `cargo clippy` et `cargo test` du workspace, GitHub Actions, `git status`. `docs/protocol/rest-api.md` n’a pas été mis à jour.

## Historique — messages et pièces jointes (10 novembre 2026)

Six fichiers ont été modifiés dans l’arbre de travail, sans commit ni push.

- `crates/rcord-db/src/repos/messages.rs` : `get` (ignore `deleted = 1`) ; `insert`, `get` et `list_before` écrivent et relisent `reply_to`.
- `crates/rcord-db/src/repos/attachments.rs` : `get`, qui renvoie un `StoredAttachment` (dont `stored_name` et le `guild_id` du salon) et ignore les pièces jointes d’un message supprimé.
- `crates/rcord-server/src/api/messages.rs` : `list` et `create` résolvent le salon puis exigent l’appartenance à sa guilde ; le contenu est enregistré après `trim` et doit faire 1 à 4000 caractères ; `reply_to` doit désigner un message non supprimé du même salon (400 sinon) ; `MESSAGE_CREATE` porte `guild_id`. `edit` est réservé à l’auteur, `delete` à l’auteur ou à un membre ayant `MANAGE_MESSAGES` ; les deux exigent aussi l’appartenance et un message du salon de l’URL, puis émettent `MESSAGE_UPDATE` et `MESSAGE_DELETE`. La séquence de ces deux événements est un snowflake neuf, comme `MESSAGE_CREATE` utilise l’identifiant du message.
- `crates/rcord-server/src/storage/local_fs.rs` : `write_bytes` est utilisée (exemption `dead_code` retirée), `read_bytes` et `remove` ajoutées.
- `crates/rcord-server/src/api/uploads.rs` : `upload` remplace `placeholder`. Formulaire `multipart/form-data` avec un champ texte `message_id` et un champ `file` unique ; seul l’auteur du message, encore membre et disposant de `ATTACH_FILES`, peut joindre un fichier. Fichier de 1 octet à 10 Mio, écrit dans `attachment_dir` sous l’identifiant de la pièce jointe, puis ligne insérée par `attachments::insert` ; si l’insertion échoue le fichier est supprimé. La réponse est un `Attachment` dont `url` vaut `/api/v1/attachments/{id}`. `download` sert le fichier aux membres de la guilde, avec `Content-Disposition: attachment` et `X-Content-Type-Options: nosniff`.
- `crates/rcord-server/src/api/mod.rs` : `POST /uploads` pointe sur `upload` avec une limite de corps de 10 Mio + 64 Kio ; nouvelle route `GET /attachments/{attachment_id}`.

Limites à connaître (le 413, la liste des pièces jointes et `MessageCreate.reply_to` ont été traités le 11 novembre) :

- `GET /attachments/{attachment_id}` exige l’en-tête `Authorization` : une balise `<img src>` ne peut pas l’appeler directement, le client doit télécharger le fichier lui-même.
- `Message` n’expose pas ses pièces jointes et aucun événement gateway ne les annonce : le client doit appeler `GET /channels/{id}/messages/{id}/attachments`.
- Aucun type de fichier n’est refusé. Le fichier est lu en entier en mémoire à l’envoi comme au téléchargement.

Contrôles réellement exécutés (même bac à sable Linux, toolchain stable 1.97, sans accès à crates.io) :

- `rustfmt --check --edition 2021` : passe sur les six fichiers.
- Les fichiers réels du serveur (`api/mod.rs` et tous les handlers, `error.rs`, `storage/local_fs.rs`) et tous les dépôts SQL ont été compilés contre des substituts de sqlx, axum, tokio et serde écrits pour l’occasion ; seule une copie de `api/voice.rs` a reçu `ssrc: 0` pour ce montage. Le substitut d’axum reproduit les contraintes d’ordre des extracteurs et de `Send` des handlers ; `cargo clippy --all-targets` ne signale rien dans les fichiers du projet.
- Scénario bout en bout sur ce montage (SQLite 3.45.1 du système, six migrations du dépôt, vrai répertoire temporaire), 15 étapes passées : réponses 404, 403 et 400 de chaque handler de messages, `reply_to`, pagination, contenu des trois événements, envoi et relecture d’un fichier, limite de 10 Mio, nettoyage du fichier quand l’insertion échoue, téléchargement et en-têtes, pièce jointe d’un message supprimé.
- Les requêtes SQL, extraites telles quelles de `messages.rs` et `attachments.rs`, passent aussi sur SQLite 3.53.1 via Python.
- Non exécuté : compilation et tests contre les vrais sqlx 0.8.6, axum 0.8.9 et tokio, en particulier l’extracteur `Multipart` réel et `DefaultBodyLimit` ; `cargo fmt`, `cargo clippy` et `cargo test` du workspace ; GitHub Actions ; `git status`. Aucun test n’a été ajouté dans ces six fichiers. `docs/protocol/` n’a pas été mis à jour.

## Architecture réelle

Workspace Rust 2021, version `0.1.0`, MSRV déclaré `1.84`, neuf packages. Dans le tableau, « package » est le champ `name` des manifests Cargo, pas nécessairement le nom d’un dossier :

| Package Cargo (`name`) | Manifest / emplacement | Rôle et état |
| --- | --- | --- |
| `rcord-proto` | `crates/rcord-proto/Cargo.toml` | Types partagés REST, gateway, voix, permissions et identifiants Snowflake. |
| `rcord-common` | `crates/rcord-common/Cargo.toml` | Configuration d’environnement, logs et utilitaires communs. |
| `rcord-db` | `crates/rcord-db/Cargo.toml` | SQLite/SQLx, pool, migrations et repositories. |
| `rcord-server` | `crates/rcord-server/Cargo.toml` | Serveur Axum : API REST, auth/session, gateway WebSocket (reprise, présence, signalisation vocale), limite de débit, métriques, stockage local. |
| `rcord-voice` | `crates/rcord-voice/Cargo.toml` | SFU UDP : contrôle JSON authentifié, relais RTP par SSRC, estimation TWCC. Ni ICE ni DTLS-SRTP ; aucun client du dépôt ne le parle encore. |
| `rcord-client-core` | `crates/rcord-client-core/Cargo.toml` | Client REST et gateway Rust (heartbeat, reprise, état local). Briques audio testées mais non branchées ; vidéo squelettique. |
| `rcord-cli` | `crates/rcord-cli/Cargo.toml` | CLI de test utilisant `rcord-client-core`, dont `listen` pour suivre le gateway. |
| `rcord-desktop` | `apps/desktop/src-tauri/Cargo.toml` | Pont en ligne de commande vers `RestClient` ; Tauri est désactivé (ligne commentée). Ce package n’est pas un dossier racine `rcord-desktop`. |
| `rcord-loadtest` | `tools/loadtest/Cargo.toml` | Client de charge WebSocket qui s’identifie et mesure des latences, pas une validation de capacité. Ce package n’est pas un dossier racine `rcord-loadtest`. |

L’interface Svelte/Vite se trouve sous `apps/desktop/ui`. Le dépôt contient également six migrations SQL, des tests unitaires dans chaque crate, les tests d’intégration `crates/rcord-server/tests/e2e_mvp.rs`, deux fichiers E2E à la racine qui ne font partie d’aucun package, un benchmark RTP, des scripts et des exemples de déploiement. Scripts et exemples de déploiement n’ont pas été validés sur cible.

## Fonctionnalités présentes — sans présumer de leur complétude

- **API/DB** : comptes avec hash Argon2id, sessions opaques stockées en SQLite, création/liste de guildes, création de salons, historique/création/édition/suppression logique de messages, invitations, pièces jointes et endpoint de profil. Le serveur monte `/health`, `/metrics`, `/gateway` et `/api/v1`.
- **Auth** : le serveur vérifie les sessions non révoquées et non expirées. Format des identifiants et limites de débit : voir la passe du 11 novembre et `docs/protocol/rest-api.md`.
- **Snowflakes** : générateur process-local, worker `1` au serveur, séquence 12 bits. Sa méthode s’appelle désormais `generate()`.
- **Gateway** : identification, reprise de session avec rejeu, présence, événements de guilde, de salon et de message filtrés par guilde, états vocaux et relais de signalisation WebRTC. Détail dans `docs/protocol/gateway.md`.
- **Limite WebSocket** : `RCORD_MAX_WS_CONNECTIONS` est réellement appliquée par sémaphore ; une connexion excédentaire reçoit HTTP 503.
- **Stockage** : le serveur crée les répertoires data et pièces jointes au démarrage ; `local_fs` écrit, relit et supprime les pièces jointes.
- **Interface web** : elle couvre comptes, guildes, invitations, salons, messages et présence. Seuls la restauration de session, le chargement des salons et la voix ont été exercés dans un navigateur ; le reste a été relu et compile, et les routes qu’il appelle sont testées côté serveur.
- **Voix** : entre navigateurs, en pair-à-pair, vérifiée sur une machine. Le SFU UDP fonctionne isolément (tests, essai UDP direct) mais aucun client ne s’y connecte.

## Défauts et limites à connaître avant toute modification

### Client Rust REST — défaut signalé puis non retrouvé

Une version antérieure de cette fiche décrivait `RestClient::headers()` (`crates/rcord-client-core/src/api.rs`) comme plaçant la chaîne littérale `"******"` dans l’en-tête `Authorization`. Le fichier de l’arbre de travail, relu les 10 et 11 novembre, construit `format!("Bearer {token}")` à la ligne 33 : le défaut n’y est pas, et la chaîne `******` venait vraisemblablement d’un masquage de secret à l’affichage. Rien n’a été modifié dans ce fichier à l’époque. Depuis la passe du 11 novembre, `api.rs` a trois tests (en-tête `Authorization`, `Debug` sans jeton, URL de base) et couvre guildes, salons, invitations, messages et voix ; il lui manque les membres, les pièces jointes et `POST /voice/leave`.

### API et persistance

Les défauts de contrôle d’accès relevés à l’origine (appartenance, permissions, auteur, invitations, événements, envoi de fichiers) sont corrigés et couverts par `tests/e2e_mvp.rs` pour le parcours principal. Restent, laissés en l’état :

- `POST /channels/{id}/messages` ne vérifie pas `SEND_MESSAGES`. Les permissions s’appliquent par guilde : il n’existe pas de permissions par salon.
- `guilds::create` insère les deux salons par défaut hors de la transaction de la guilde.
- Pas de route pour modifier ou supprimer un salon, quitter une guilde ou en retirer un membre.
- Jetons de session stockés en clair dans SQLite ; sessions expirées jamais purgées ; CORS permissif (l’authentification passe par un en-tête, pas par un cookie).
- Pièces jointes lues en entier en mémoire, sans quota par utilisateur ni filtrage de type ; `request_log` et `TraceLayer` journalisent les URL, donc les codes d’invitation.
- `GET /metrics` est public et passe par la limite de débit comme les autres routes.
- Limite de débit par adresse IP : derrière un proxy qui n’est pas sur la même machine, tous les clients partagent le seau du proxy. L’inscription n’a pas de limite propre en dehors de ce seau et de la borne de deux hachages simultanés.

### Gateway et session

- Le serveur ne ferme pas une connexion identifiée qui n’envoie jamais de heartbeat.
- Si le canal de diffusion (1024 événements) déborde pour une connexion lente, les événements perdus ne laissent aucune trace : la séquence `s` est attribuée après le filtrage et le client ne voit pas de trou.
- Aucun événement n’annonce l’arrivée d’un membre dans une guilde : la liste des membres de l’interface ne se met à jour qu’à l’ouverture de la guilde.
- Après une reprise refusée, l’interface refait `Identify` mais ne recharge pas l’historique : les messages envoyés pendant la coupure n’apparaissent qu’à la réouverture du salon.
- Relevé à la lecture, non vérifié par un test : la commande `listen` du CLI s’arrête sur une erreur de transport au lieu de se reconnecter, et une trame texte illisible interrompt `GatewayClient`.

### Voix

- Voix web : maillage pair-à-pair, donc petits salons ; pas de relais TURN ; vérifiée sur une seule machine. Hors réseau local il faut renseigner `RCORD_STUN_SERVERS`.
- Le partage d’écran de l’interface est un aperçu local, il n’est pas transmis.
- SFU : ni ICE ni DTLS-SRTP, RTP et feedback RTCP en clair, autorisés par adresse source + SSRC seulement. Aucun client du dépôt ne parle son protocole.
- L’estimation TWCC n’est consommée que par la réponse `PONG` ; le SFU ne filtre aucune couche. `BandwidthEstimator::observe_delay` et les accesseurs `usage`, `received_kbps` et `queue_delay_ms` ne sont appelés que par des tests.
- `rcord-client-core` : les modules audio ne sont reliés ni à une carte son ni au réseau ; `cpal` et Opus ne sont pas dans les dépendances. Modules vidéo squelettiques.
- Un client qui appelle `POST /voice/join` sans connexion gateway voit son état vocal retiré au bout de 60 à 90 secondes.

### Bureau, interface et exploitation

- `rcord-desktop` n’est pas une application Tauri : la dépendance est commentée, il n’y a ni icônes ni `build.rs`, et l’interface web n’appelle pas ses commandes.
- Interface : les champs de nom acceptent 100 caractères alors que le serveur en accepte 64, et le formulaire de création de salon est affiché à tous alors que le serveur exige `MANAGE_CHANNELS` ; dans les deux cas l’erreur du serveur s’affiche.
- Scripts de déploiement, Docker et benchmarks n’ont pas été validés sur cible. `rcord-loadtest` n’a pas été lancé contre un serveur.

## Tests et CI — résultats vérifiés

Workflow `.github/workflows/ci.yml` : `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace --all-targets`, action cargo-deny et audit RustSec. cargo-deny et audit sont `continue-on-error: true`. `Post run Swatinem/rust-cache@v2` est une étape de finalisation du cache GitHub Actions, pas une commande du projet. Ce workflow n’a pas encore tourné sur le commit du 11 novembre.

Sur Windows, le 11 novembre, sur l’arbre committé (détail dans « Contrôles réellement exécutés » plus haut) :

- `cargo fmt --all -- --check` : passe.
- `cargo clippy --workspace --all-targets -- -D warnings` : passe.
- `cargo test --workspace --all-targets` : 136 tests passés, 0 échec, bench `rtp_router` compris en mode test. La politique de contrôle d’application de Windows (OS error 4551) bloque encore par moments un binaire fraîchement compilé ; une relance suffit en général.
- `cargo deny check` : cargo-deny absent. Une installation tentée auparavant avait été bloquée par la même politique Windows. À vérifier sur GitHub Actions/Linux.
- `tests/e2e/text.rs` et `tests/e2e/voice.rs`, à la racine, ne font partie d’aucun package (le workspace racine est virtuel) et restent `#[ignore]` et `unimplemented!` : ils ne valident rien. Les tests d’intégration réellement exécutés sont dans `crates/rcord-server/tests/e2e_mvp.rs`.

Ce que couvrent les tests d’intégration (SQLite en mémoire, serveur réel sur un port éphémère, quatre tests) : inscription, création de guilde, refus avant invitation, invitation, envoi, édition et suppression de message avec réception sur le gateway, contenu de `READY`, `CHANNEL_CREATE`, `GUILD_CREATE`, présence et statut restauré après reconnexion, `/voice/join` avec et sans secret, relais et refus des signaux vocaux, mute, départ par le gateway, par REST et par déconnexion, HTTP 503 au-delà de `max_ws_connections`, HTTP 429 et exemption de `/health`. Ne sont pas couverts par un test du dépôt : `Resume` de bout en bout, l’interface web, le SFU face à un vrai client.

Pour les erreurs GitHub déjà rapportées, Clippy avait d’abord signalé `SnowflakeGenerator::next()` (`should_implement_trait`), puis `max_ws_connections` et les helpers de stockage inutilisés. Ils ont été corrigés sans supprimer le helper futur `write_bytes`. Le code correspondant est sur `origin/main` au commit noté plus haut ; vérifier le statut Actions du commit avant de refaire ces corrections.

## Carte des fichiers pour reprise ciblée

- Workspace/config/CI : `Cargo.toml`, `Cargo.lock`, `.env.example`, `deny.toml`, `.github/workflows/ci.yml`.
- Contrat projet/protocoles : `docs/cahier-des-charges.md`, `docs/architecture.md`, `docs/protocol/{rest-api,gateway,voice}.md`.
- API et auth : `crates/rcord-server/src/api/`, `auth/`, `middleware/`, `error.rs`, `config.rs`.
- DB : `crates/rcord-db/migrations/`, `crates/rcord-db/src/repos/`.
- Gateway : `crates/rcord-server/src/gateway/` (`connection.rs`, `dispatcher.rs`, `presence.rs`, `resume.rs`, `voice_state.rs`), `crates/rcord-proto/src/gateway.rs`.
- Client : `crates/rcord-client-core/src/api.rs`, `gateway.rs`, `state.rs`, `audio/`; CLI dans `crates/rcord-cli/src/main.rs`.
- Voix : `crates/rcord-voice/src/` (`sfu.rs`, `signaling.rs`, `rtp_router.rs`, `twcc.rs`, `bandwidth.rs`), `crates/rcord-proto/src/voice.rs`, `crates/rcord-server/src/api/voice.rs` ; côté web `apps/desktop/ui/src/lib/webrtc.ts`, `store.ts` et `gateway.ts`.
- Desktop : `apps/desktop/ui/src/`, `apps/desktop/src-tauri/`.
- Tests/charge : `crates/*/src` pour les tests unitaires, `crates/rcord-server/tests/e2e_mvp.rs` pour les tests d’intégration, `tests/e2e/` (hors workspace, sans effet), `benches/rtp_router.rs`, `tools/loadtest/`.
- Déploiement : `deploy/`, `tools/scripts/`, `docs/deploy-raspberry-pi.md`.

## Ordre de travail recommandé

1. Fusionner `feat/realtime-voice` dans `main`, pousser, puis lire le résultat de GitHub Actions : ce sera le premier passage de la CI, de cargo-deny et de l’audit RustSec sur ce code.
2. Essayer la voix web entre deux réseaux avec `RCORD_STUN_SERVERS`, et décider d’un relais TURN si des clients derrière des NAT stricts doivent se joindre.
3. Décider du chemin de la voix native : brancher capture, encodage Opus et lecture de `rcord-client-core` sur le SFU, ou y renoncer au profit du pair-à-pair. Tant que ce n’est pas tranché, le SFU et les modules audio restent sans utilisateur.
4. Gateway : fermer les connexions sans heartbeat, annoncer l’arrivée d’un membre, signaler au client un débordement du canal de diffusion.
5. Application de bureau : n’activer Tauri qu’avec icônes et `build.rs` en place, et seulement si `cargo check` passe du premier coup.

## Consignes de reprise

1. Commencer par cette fiche et `git status`; ne pas écraser les changements locaux.
2. Pour une tâche ciblée, lire seulement les sources indiquées dans la carte et leurs dépendances nécessaires ; les résumés ci-dessus remplacent une relecture générale initiale, pas l’inspection des fichiers qu’on modifie.
3. Respecter l’étape prototype : garder les fonctions prévues lorsqu’elles sont délibérées et utiliser au besoin une exemption Clippy ciblée, jamais un `allow` global pour faire taire les diagnostics.
4. Après le changement, exécuter le contrôle le plus pertinent, noter les résultats exacts et les limites de l’environnement dans cette fiche.
5. Le PDF source n’a pas été extrait ni comparé à la documentation Markdown ; rouvrir le document fourni ou demander son extraction uniquement si une tâche dépend de son contenu.
6. Règles posées par l’utilisateur le 11 novembre pour tout code écrit ou modifié : aucun commentaire dans le code (`//`, `/* */`, commentaires de documentation, `<!-- -->`) et aucun stub (`todo!`, `unimplemented!`, fonction factice). Les commentaires déjà présents dans des fichiers non touchés (par exemple `crates/rcord-proto/src/ids.rs`) n’ont pas été retirés.
7. Terminer une tâche par `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, puis `tsc --noEmit` et `vite build` de `apps/desktop/ui` sur une copie hors dépôt, et rapporter les résultats tels quels.
8. Ne pas activer de dépendance native lourde (Tauri, WebView2, WiX, pile WebRTC native) si la compilation locale risque de casser.
