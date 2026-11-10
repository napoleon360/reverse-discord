# État actuel du projet

Dernière synthèse : 10 novembre 2026. Ce document est un point de reprise, pas une preuve de fonctionnement. Le contenu des fichiers textuels du dépôt (sources, configurations, scripts, manifests et documentation) a été parcouru ; `Cargo.lock` a été traité comme inventaire structuré de dépendances. Le PDF source n’a pas pu être extrait dans cet environnement. Cette lecture n’est ni une revue de sécurité exhaustive ni une validation par compilation.

## Résumé exécutif

`rcord` est un projet de plateforme de discussion auto-hébergée, écrite principalement en Rust et destinée notamment au Raspberry Pi 4. Discord est une référence fonctionnelle uniquement : le protocole est propre au projet et le dépôt ne doit pas se connecter aux services Discord.

Le dépôt contient une base de code multi-crates comprenant un protocole partagé, un serveur HTTP/WebSocket, une base SQLite, un binaire vocal/SFU, un cœur client, une CLI, une interface Svelte/Tauri, de la documentation, des scripts de déploiement et des configurations CI. **La présence de ces fichiers ne signifie pas que les parcours complets sont terminés ni validés.**

Évaluation prudente des phases définies dans `docs/cahier-des-charges.md` :

| Phase | État observé |
| --- | --- |
| 0 — Cadrage | Documenté : cahier des charges, architecture, protocole, déploiement et benchmarks décrits. |
| 1 — Socle API | Routes, SQL, auth Argon2id et sessions en base existent, mais le contrôle d’accès aux ressources est incomplet. Non testé dans cette session. |
| 2 — Gateway + client texte | WebSocket, Identify, READY et émission de messages partiels existent ; pas de reprise, filtrage d’événements par membre ni parcours client complet. Test E2E non implémenté. |
| 3 — Voix | Pas encore de voix exploitable : endpoint crée un jeton sans validation SFU, signalisation stub, routeur RTP non configuré et client audio placeholder. Test E2E non implémenté. |
| 4 — Stream | Modules vidéo et composant UI sont surtout des squelettes ; partage d’écran affiché comme V2. Phase non implémentée/validée. |
| 5 — Durcissement | CI/configurations et quelques mécanismes existent, mais aucun bilan complet de sécurité, charge ou résilience n’a été réalisé. |
| 6 — Rapport | Aucune preuve de rapport final dans l’inventaire consulté. |

## Ligne directrice recommandée

1. Stabiliser le socle REST : contrôles d’appartenance et de permissions, validation des données et tests d’intégration pour comptes, guildes, salons, invitations et messages.
2. Terminer le parcours texte : authentification gateway, événements ciblés par utilisateur/salon, reprise de session, puis client/UI connecté de bout en bout.
3. Rendre l’application bureau réellement lançable et relier ses composants au client REST/gateway.
4. Implémenter la voix réelle (signalisation, jetons vérifiés, transport sécurisé, capture/lecture Opus), avec scénario E2E avant de considérer la phase 3 finie.
5. Traiter le partage d’écran, puis durcissement, mesures sur cible Pi et rapport final.

## Vérification effectuée et limites

- Inventaire relu : 147 fichiers UTF-8 hors répertoires générés (`target`, `node_modules`, `dist`, `.git`), en plus du PDF binaire ; cela comprend aussi le fichier de suivi et `Cargo.lock`.
- `Cargo.lock` contient 340 entrées de paquets ; il a été parsé comme fichier de verrouillage, sans analyse manuelle de chaque dépendance transitive.
- Documentation lue : `README.md`, `docs/cahier-des-charges.md`, `docs/architecture.md`, `docs/deploy-raspberry-pi.md`, `docs/benchmarks.md` et les trois documents `docs/protocol/`.
- Points de code vérifiés : entrées serveur/voix/CLI, routeur HTTP, routes API, routeur RTP, signalisation voix, endpoint uploads, points d’entrée client/UI et tests E2E.
- Revue approfondie complémentaire : modèles du protocole, logique auth, routes guild/channels/messages/invites/voice, repositories SQL, gateway serveur/client, stockage, limites, métriques, SFU, composants UI, loadtest, benchmark et configurations de déploiement.
- Le lancement de `cargo test --workspace --all-targets` n’a pas été possible : `cargo` n’est pas disponible dans l’environnement de cette session. Aucun résultat de compilation, test ou benchmark ne doit donc être supposé.
- Le PDF source (424 740 octets) n’a pas pu être extrait : aucun outil d’extraction PDF n’est disponible dans l’environnement. Son contenu n’a donc pas été comparé à `docs/cahier-des-charges.md`.
- Pour une tâche précise, ne lire que les fichiers liés et leurs dépendances nécessaires ; rouvrir les sources concernées avant de modifier le code.

## État fonctionnel constaté

### Éléments effectivement présents

- Workspace Rust 2021, version annoncée `0.1.0`, MSRV configuré à Rust `1.84`.
- Crate de protocole partagé avec modules d’erreur, gateway, identifiants, permissions, REST et voix.
- Base SQLite via SQLx, six migrations versionnées et repositories pour utilisateurs, sessions, guildes, salons, messages, pièces jointes et invitations.
- Serveur Axum : création des dossiers de données, connexion DB, route `/health`, endpoint WebSocket `/gateway` et routes sous `/api/v1`.
- Routes déclarées : inscription/connexion/déconnexion, profil courant, guildes, salons, messages (lecture/création/édition/suppression), invitations, uploads et voice join.
- CLI : commandes `register`, `login`, `guild` et `send`.
- Binaire voix : écoute UDP et boucle de réception ; le routeur RTP lit le SSRC et choisit des destinations configurées.
- Interface bureau Svelte : squelette de navigation et composants pour serveurs, salons, messages, membres, voix, partage d’écran et réglages.
- CI déclarée : formatage, Clippy, tests workspace, cargo-deny et audit RustSec (les deux derniers sont configurés pour continuer même en cas d’échec).

### Limites fonctionnelles confirmées par lecture du code

- **Accès aux ressources** : plusieurs handlers prennent un `AuthUser`, mais n’en vérifient pas l’appartenance à la guilde/salon. Les handlers `get` guild, liste/création de salons et lecture/création de messages ne contrôlent pas l’appartenance ; `edit` et `delete` ignorent l’utilisateur courant et ne vérifient pas l’auteur du message.
- **Invitations** : création sans contrôle visible de propriété/permission sur la guilde ; lecture et incrémentation n’appliquent pas `max_uses` ni `expires_at` pourtant présents en base.
- **Gateway** : le serveur valide le token d’Identify et envoie READY, mais chaque client identifié écoute le même canal global de diffusion. Aucun filtrage de messages par guilde/salon/membre n’est appliqué ; le nom utilisateur de READY est vide. Presence, Resume, dispatcher et limite de connexions sont des stubs/non branchés.
- **Messages** : le REST persiste puis diffuse `MESSAGE_CREATE`; `guild_id` est envoyé à `None`. L’édition/suppression ne vérifie ni canal indiqué dans l’URL, ni auteur/permissions, et aucune diffusion gateway correspondante n’est montrée.
- **Voix** : `/voice/join` ignore l’identité authentifiée après extraction et émet un jeton aléatoire. Le service vocal n’a pas de vérification de jeton ni d’échange de signalisation actif ; la boucle SFU crée un routeur vide sans destinations configurées. Le code est un squelette UDP de relais, pas une implémentation ICE/DTLS-SRTP/WebRTC complète.
- **Client texte** : `GatewayClient` sait s’identifier après HELLO et répondre à HEARTBEAT, et le `RestClient` expose quelques appels, mais aucun écran de l’UI ne les relie en un parcours de chat. Le chargement de canaux et l’envoi depuis le composant Svelte ne sont pas câblés.
- **Dépendances multimédia** : `str0m`, `cpal`, Opus et WebRTC apparaissent comme dépendances prévues dans des commentaires, pas comme dépendances actives des manifests concernés. Les modules audio/vidéo ne peuvent donc pas implémenter à eux seuls le pipeline décrit dans les documents.
- **Outil de charge** : `rcord-loadtest` ouvre des connexions et répond au HELLO par HEARTBEAT, sans Identify, durée/volume de charge configurable ni mesures de résultat. Il ne valide pas actuellement le seuil de 200 clients documenté.
- **Sessions** : insertion, expiration, validation et révocation en base sont présentes ; la fonction de rafraîchissement/touch est un stub et aucun parcours de renouvellement n’est visible.
- **Durcissement** : le rate limiter et les métriques sont placeholders ; le serveur applique une configuration CORS permissive. La configuration annonce une limite WebSocket qui n’est pas utilisée par le handler consulté.
- **Déploiement** : Dockerfile et scripts existent, mais ils n’ont pas été exécutés. Le Dockerfile produit une image serveur par défaut et la commande Compose démarre le même build avec une commande différente pour le service voix ; ce n’est pas une preuve que l’image ou le déploiement fonctionne.

### Tests réellement présents

- Trois tests unitaires repérés : monotonie des snowflakes, permission administrateur et rejet des paquets RTP trop courts.
- Deux tests E2E texte/voix sont annotés `ignore` et leur corps est `unimplemented!` ; ils ne valident donc aucun parcours.
- Aucun résultat de test n’est disponible pour cette synthèse, faute de Cargo dans l’environnement.

### Incomplétudes explicitement visibles dans les sources

- `crates/rcord-voice/src/signaling.rs` indique que la signalisation et la validation de jetons sont un stub.
- `crates/rcord-server/src/api/uploads.rs` renvoie une erreur indiquant que les pièces jointes sont prévues pour V2 ; la route `/uploads` existe mais n’est pas fonctionnelle.
- `crates/rcord-client-core/src/audio/capture.rs` et `audio/opus.rs` exposent seulement des éléments de configuration/constantes annotés phase 3 ; lecture audio également annoncée comme phase 3.
- `crates/rcord-server/src/gateway/resume.rs` est annoté comme travail de reprise de session phase 2.
- `tests/e2e/text.rs` et `tests/e2e/voice.rs` sont ignorés et contiennent `unimplemented!`.
- Le client UI est une maquette : les composants affichent surtout des libellés, le champ de saisie n’a pas de logique d’envoi et `webrtc.ts` crée seulement un `RTCPeerConnection`.
- `apps/desktop/src-tauri/Cargo.toml` décrit une coquille Tauri, mais la dépendance Tauri est commentée ; `src-tauri/src/main.rs` est un binaire stub qui affiche un message et appelle `ping`.
- `crates/rcord-voice/src/rtp_router.rs` possède un test unitaire pour les paquets trop courts, mais cela ne valide pas à lui seul un appel vocal réel.
- Les fichiers de déploiement et de benchmark décrivent des procédures et objectifs ; aucune mesure ni déploiement réel n’a été vérifié ici.

## Inventaire du dépôt

Les chemins ci-dessous sont relatifs à la racine du dépôt. Les descriptions indiquent leur rôle d’après leur contenu consulté ou, lorsque non lu en détail, leur nom et leur emplacement. Un rôle apparent ne vaut pas validation d’implémentation.

### Racine et configuration

- `Cargo.toml` : workspace Rust, membres, versions et dépendances partagées, profils release.
- `Cargo.lock` : verrouillage des versions de dépendances du workspace (340 paquets).
- `Cross.toml` : configuration de compilation croisée.
- `rust-toolchain.toml` : canal stable et composants `rustfmt`/`clippy`.
- `deny.toml` : configuration cargo-deny.
- `.cargo/config.toml` : configuration Cargo du dépôt.
- `.env.example` : variables d’environnement pour HTTP, voix, base, fichiers, sessions, connexions WebSocket et logs. Copier vers `.env` localement, ne pas versionner de secrets.
- `.gitignore` : exclusions Git.
- `LICENSE` : licence du projet (le workspace déclare MIT).
- `README.md` : présentation, crates, démarrage local et liens de déploiement.
- `Cahier des charges — Plateforme de discussion en Rust (type Discord) sur Raspber.pdf` : document source binaire fourni au projet, non extrait ni comparé à la version Markdown.
- `ETAT_PROJET.md` : présent document, à actualiser à la fin de chaque étape.

### Crates Rust — protocole, commun et base de données

- `crates/rcord-proto/Cargo.toml` : manifeste du protocole partagé.
- `crates/rcord-proto/src/lib.rs` : modules et exports publics du protocole.
- `crates/rcord-proto/src/error.rs` : erreurs de protocole.
- `crates/rcord-proto/src/gateway.rs` : trames/opcodes et événements gateway.
- `crates/rcord-proto/src/ids.rs` : identifiants typés et snowflakes.
- `crates/rcord-proto/src/permissions.rs` : permissions.
- `crates/rcord-proto/src/rest.rs` : structures de requêtes/réponses REST.
- `crates/rcord-proto/src/voice.rs` : structures de signalisation vocale.
- `crates/rcord-common/Cargo.toml` : manifeste des utilitaires communs.
- `crates/rcord-common/src/lib.rs` : exports `config`, `logging`, `time`.
- `crates/rcord-common/src/config.rs` : lecture de configuration commune.
- `crates/rcord-common/src/logging.rs` : initialisation des logs.
- `crates/rcord-common/src/time.rs` : utilitaires de temps.
- `crates/rcord-db/Cargo.toml` : manifeste SQLite/SQLx.
- `crates/rcord-db/src/lib.rs` : exports DB et repositories.
- `crates/rcord-db/src/pool.rs` : connexion/pool et migrations DB.
- `crates/rcord-db/src/repos/mod.rs` : modules des repositories.
- `crates/rcord-db/src/repos/users.rs` : accès aux utilisateurs.
- `crates/rcord-db/src/repos/sessions.rs` : accès aux sessions.
- `crates/rcord-db/src/repos/guilds.rs` : accès aux guildes et membres.
- `crates/rcord-db/src/repos/channels.rs` : accès aux salons.
- `crates/rcord-db/src/repos/messages.rs` : accès aux messages.
- `crates/rcord-db/src/repos/attachments.rs` : accès aux pièces jointes.
- `crates/rcord-db/src/repos/invites.rs` : accès aux invitations.
- `crates/rcord-db/migrations/0001_users.sql` : utilisateurs.
- `crates/rcord-db/migrations/0002_sessions.sql` : sessions et révocation/expiration.
- `crates/rcord-db/migrations/0003_guilds_members_roles.sql` : guildes, membres et rôles.
- `crates/rcord-db/migrations/0004_channels.sql` : salons texte/voix/catégories.
- `crates/rcord-db/migrations/0005_messages.sql` : messages, réponses et états édité/supprimé.
- `crates/rcord-db/migrations/0006_attachments_invites.sql` : métadonnées de pièces jointes et invitations.

### Crates Rust — serveur

- `crates/rcord-server/Cargo.toml` : manifeste du serveur.
- `crates/rcord-server/src/main.rs` : initialise logs/configuration et démarre le serveur.
- `crates/rcord-server/src/app.rs` : assemble Axum, DB, routes, middleware et écoute HTTP.
- `crates/rcord-server/src/config.rs` : configuration serveur.
- `crates/rcord-server/src/error.rs` : erreurs applicatives et réponses HTTP.
- `crates/rcord-server/src/state.rs` : état partagé du serveur.
- `crates/rcord-server/src/metrics.rs` : métriques.
- `crates/rcord-server/src/auth/mod.rs` : module auth.
- `crates/rcord-server/src/auth/password.rs` : gestion/hash des mots de passe.
- `crates/rcord-server/src/auth/session.rs` : commentaire de conception sur les jetons opaques ; aucune logique propre dans ce fichier.
- `crates/rcord-server/src/middleware/mod.rs` : modules middleware.
- `crates/rcord-server/src/middleware/auth.rs` : extraction/contrôle d’authentification.
- `crates/rcord-server/src/middleware/rate_limit.rs` : limitation de débit.
- `crates/rcord-server/src/middleware/request_log.rs` : journalisation des requêtes.
- `crates/rcord-server/src/api/mod.rs` : déclaration et montage des routes REST.
- `crates/rcord-server/src/api/auth.rs` : routes d’authentification.
- `crates/rcord-server/src/api/users.rs` : profil utilisateur.
- `crates/rcord-server/src/api/guilds.rs` : guildes.
- `crates/rcord-server/src/api/channels.rs` : salons.
- `crates/rcord-server/src/api/messages.rs` : messages.
- `crates/rcord-server/src/api/invites.rs` : invitations.
- `crates/rcord-server/src/api/uploads.rs` : endpoint uploads actuellement placeholder V2.
- `crates/rcord-server/src/api/voice.rs` : entrée REST pour rejoindre un salon vocal.
- `crates/rcord-server/src/gateway/mod.rs` : upgrade WebSocket.
- `crates/rcord-server/src/gateway/connection.rs` : gestion de connexion WebSocket.
- `crates/rcord-server/src/gateway/dispatcher.rs` : commentaire seulement ; le fan-out observé est actuellement fait par le canal broadcast partagé.
- `crates/rcord-server/src/gateway/presence.rs` : commentaire seulement, pas de gestion de présence.
- `crates/rcord-server/src/gateway/resume.rs` : commentaire seulement, reprise de session annoncée phase 2.
- `crates/rcord-server/src/storage/mod.rs` : module de stockage.
- `crates/rcord-server/src/storage/local_fs.rs` : stockage local sur système de fichiers.

### Crates Rust — voix, client et CLI

- `crates/rcord-voice/Cargo.toml` : manifeste du service voix.
- `crates/rcord-voice/src/main.rs` : démarre le binaire et le bind UDP.
- `crates/rcord-voice/src/lib.rs` : modules voix exportés.
- `crates/rcord-voice/src/sfu.rs` : boucle UDP SFU et routage des datagrammes.
- `crates/rcord-voice/src/rtp_router.rs` : routage RTP par SSRC.
- `crates/rcord-voice/src/signaling.rs` : signalisation actuellement stub.
- `crates/rcord-voice/src/peer.rs` : structure/gestion des pairs.
- `crates/rcord-voice/src/room.rs` : structure/gestion des salons vocaux.
- `crates/rcord-voice/src/bandwidth.rs` : module d’estimation de bande passante/TWCC annoncé.
- `crates/rcord-voice/src/simulcast.rs` : module simulcast.
- `crates/rcord-voice/src/stats.rs` : statistiques vocales.
- `crates/rcord-client-core/Cargo.toml` : manifeste cœur client.
- `crates/rcord-client-core/src/lib.rs` : modules API, audio, gateway, état et vidéo.
- `crates/rcord-client-core/src/api.rs` : client REST.
- `crates/rcord-client-core/src/gateway.rs` : client gateway.
- `crates/rcord-client-core/src/state.rs` : état client.
- `crates/rcord-client-core/src/audio/mod.rs` : modules audio.
- `crates/rcord-client-core/src/audio/capture.rs` : capture micro prévue, actuellement minimaliste/phase 3.
- `crates/rcord-client-core/src/audio/denoise.rs` : commentaire seulement, réduction de bruit prévue V2.
- `crates/rcord-client-core/src/audio/jitter_buffer.rs` : structure contenant uniquement une cible de délai par défaut, pas un tampon de paquets complet.
- `crates/rcord-client-core/src/audio/opus.rs` : paramètres Opus, encodage annoncé phase 3.
- `crates/rcord-client-core/src/audio/playback.rs` : lecture/PLC annoncée phase 3.
- `crates/rcord-client-core/src/audio/vad.rs` : détection minimale par seuil RMS fixe.
- `crates/rcord-client-core/src/video/mod.rs` : modules vidéo.
- `crates/rcord-client-core/src/video/capture.rs` : commentaire de conception seulement, capture native future.
- `crates/rcord-client-core/src/video/decode.rs` : commentaire de conception seulement, pas de décodeur.
- `crates/rcord-client-core/src/video/encode.rs` : commentaire de conception seulement, pas d’encodeur.
- `crates/rcord-cli/Cargo.toml` : manifeste de la CLI.
- `crates/rcord-cli/src/main.rs` : commandes register/login/guild/send.

### Application bureau

- `apps/desktop/src-tauri/Cargo.toml` : manifeste de la coquille Tauri, dépendance Tauri désactivée/commentée.
- `apps/desktop/src-tauri/tauri.conf.json` : configuration Tauri.
- `apps/desktop/src-tauri/src/main.rs` : entrée Rust Tauri.
- `apps/desktop/src-tauri/src/commands.rs` : commande de diagnostic `ping`, intégration client à faire.
- `apps/desktop/ui/package.json` : scripts et dépendances Svelte/Vite/TypeScript.
- `apps/desktop/ui/index.html` : page HTML hôte.
- `apps/desktop/ui/svelte.config.js`, `tsconfig.json`, `vite.config.ts` : configuration frontend.
- `apps/desktop/ui/src/main.ts` : entrée Svelte.
- `apps/desktop/ui/src/App.svelte` : composition principale du shell (serveurs, salons, chat et panneau latéral).
- `apps/desktop/ui/src/lib/api.ts` : client REST frontend, inscription visible.
- `apps/desktop/ui/src/lib/gateway.ts` : ouverture WebSocket gateway.
- `apps/desktop/ui/src/lib/store.ts` : état frontend.
- `apps/desktop/ui/src/lib/webrtc.ts` : initialisation WebRTC minimale.
- `apps/desktop/ui/src/components/ServerList.svelte` : liste/zone serveurs, actuellement squelette.
- `apps/desktop/ui/src/components/ChannelList.svelte` : liste des salons.
- `apps/desktop/ui/src/components/MessageList.svelte` : affichage des messages.
- `apps/desktop/ui/src/components/MessageInput.svelte` : champ de saisie, sans envoi câblé actuellement.
- `apps/desktop/ui/src/components/MemberList.svelte` : panneau membres.
- `apps/desktop/ui/src/components/VoicePanel.svelte` : panneau vocal, actuellement placeholder visuel.
- `apps/desktop/ui/src/components/ScreenShare.svelte` : composant de partage d’écran.
- `apps/desktop/ui/src/components/Settings.svelte` : réglages.

### Tests, benchmarks, outils et déploiement

- `tests/e2e/text.rs` : scénario texte prévu, actuellement ignoré et `unimplemented!`.
- `tests/e2e/voice.rs` : scénario voix prévu, actuellement ignoré et `unimplemented!`.
- `benches/rtp_router.rs` : benchmark Criterion du routeur RTP.
- `tools/loadtest/Cargo.toml`, `tools/loadtest/src/main.rs` : outil de charge WebSocket.
- `tools/scripts/bench-latency.sh` : script de mesure de latence.
- `tools/scripts/cross-build.sh` : compilation croisée des binaires serveur et voix pour ARM64.
- `tools/scripts/deploy-pi.sh` : déploiement vers Raspberry Pi.
- `tools/scripts/netem.sh` : simulation de conditions réseau dégradées.
- `deploy/caddy/Caddyfile` : reverse proxy/TLS Caddy.
- `deploy/docker/Dockerfile.arm64` : image Docker ARM64.
- `deploy/docker/docker-compose.yml` : services server/voice et volume de données.
- `deploy/sysctl/99-rcord.conf` : réglages système Linux.
- `deploy/systemd/rcord-server.service`, `rcord-voice.service` : unités systemd.
- `.github/workflows/ci.yml` : workflow CI Rust et audit de dépendances.
- `data/.gitkeep` : garde le répertoire de données dans le dépôt ; les données réelles ne sont pas incluses.

### Documentation du projet

- `docs/cahier-des-charges.md` : MVP, hors périmètre et phases 0 à 6.
- `docs/architecture.md` : crates, règles d’architecture, parcours vocal et cible Pi 4.
- `docs/protocol/rest-api.md` : endpoints REST annoncés.
- `docs/protocol/gateway.md` : opcodes, format de trame et événements.
- `docs/protocol/voice.md` : protocole vocal/WebRTC annoncé.
- `docs/deploy-raspberry-pi.md` : procédure de déploiement Pi.
- `docs/benchmarks.md` : objectifs et méthodes de mesure de latence, charge et réseau.

## Consignes de reprise pour une IA ou une prochaine étape

1. Lire ce fichier en premier pour connaître l’état de référence.
2. Identifier la demande, puis ouvrir seulement les fichiers directement concernés et leurs dépendances nécessaires.
3. Ne pas relire systématiquement le README, l’architecture ou les protocoles déjà résumés ici ; les consulter uniquement si la tâche en dépend.
4. Ne pas présenter un module, une route ou une maquette comme fonctionnel sans vérifier son comportement et les tests associés.
5. Après chaque étape achevée, remplacer ou actualiser cette synthèse : noter les fichiers concernés, le changement réalisé, la validation réellement exécutée et les limites restantes. Retirer les détails devenus obsolètes pour conserver un point de reprise concis.
