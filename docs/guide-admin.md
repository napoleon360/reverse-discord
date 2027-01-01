# Guide d’administration

Ce guide explique comment compiler, configurer, installer et exploiter une instance rcord. Il décrit le code du dépôt à la fin du jalon J8, mis à jour au jalon J15 (HTTPS partout et durcissement) ; les variables, commandes et défauts cités sont ceux du code.

> **Avertissement.** L’installation sur le Raspberry Pi 4, Caddy, les unités systemd, le pare-feu ufw, le minuteur de sauvegarde, `install-pi.sh`, `deploy-pi.sh`, `backup.sh`, `restore.sh`, Docker et la compilation croisée sont **écrits mais n’ont jamais été exécutés**. Sur le poste de développement (Windows), seuls ont été vérifiés la syntaxe des scripts (`bash -n`), la lecture des fichiers YAML et TOML, `cargo deny check` et la cohérence des variables avec le code. Ce qui a réellement tourné, ce sont les binaires `rcord-server`, `rcord-voice`, `rcord-cli` et `rcord-loadtest` sous Windows, avec les tests du dépôt et les scénarios Chrome décrits dans `ETAT_PROJET.md`. Chaque section concernée le rappelle. Le premier déploiement réel sur un Pi est donc aussi un essai.

## 1. Vue d’ensemble

| Élément | Rôle | Écoute par défaut |
| --- | --- | --- |
| `rcord-server` | API REST (`/api/v1`), gateway WebSocket (`/gateway`), `/health`, `/metrics`, base SQLite, fichiers | TCP `127.0.0.1:8080` (depuis J15 ; HTTP en clair réservé à la machine elle-même) |
| `rcord-voice` | relais média (SFU WebRTC : ICE-lite, DTLS-SRTP) | UDP `0.0.0.0:50000` pour le média, TCP `127.0.0.1:50001` pour le canal de contrôle |
| `rcord-cli` | client en ligne de commande et commandes d’exploitation (`admin`) | — |
| Interface web | fichiers statiques produits par `vite build` (`apps/desktop/ui/dist`) ; `rcord-server` ne les sert pas | servie par Caddy en production |
| Caddy | TLS 1.3, redirection de HTTP vers HTTPS, en-têtes, interface, proxy vers `127.0.0.1:8080` | TCP et UDP 443 (TCP 80 pour la redirection, fermé par défaut au pare-feu) |

Le serveur joint le SFU par le canal de contrôle, signé par HMAC avec le secret vocal mais **non chiffré** : il doit rester sur la boucle locale ou un réseau privé. Les navigateurs envoient leur média au port UDP du SFU, chiffré par DTLS-SRTP.

Le serveur ne lit aucun fichier `.env` : les variables viennent de l’environnement du processus (fichier `EnvironmentFile` de systemd, `env_file` de Docker, ou le shell).

## 2. Prérequis

- Rust stable (le fichier `rust-toolchain.toml` choisit `stable` avec `rustfmt` et `clippy` ; version minimale déclarée 1.91 depuis J62a, exigée par `openmls` 0.9). Aucune bibliothèque système n’est liée : SQLite est embarqué, DTLS et SRTP sont en Rust ; seul `aws-lc-sys` (tiré par `rcgen` pour le certificat DTLS) se compile en C. Sous Windows, MSVC seul a suffi ; la compilation pour le Pi n’a jamais été tentée.
- Node.js et npm pour construire l’interface (`apps/desktop/ui`).
- Pour le Pi : Raspberry Pi OS Lite 64 bits (Debian 12 ou plus), Ethernet, nom de domaine public, redirection des ports 443 (TCP et UDP) et du port média UDP (50000 par défaut) vers le Pi ; sur le PC, l’outil `cross` pour la compilation croisée.

## 3. Compiler

```bash
cargo build --release -p rcord-server -p rcord-voice -p rcord-cli
cd apps/desktop/ui && npm ci && npx vite build
```

Le profil `release` active `lto = "thin"`, `codegen-units = 1` et retire les symboles. Le profil `release-pi` (`--profile release-pi`, LTO complet) existe dans `Cargo.toml` mais aucun script ne l’utilise.

Compilation croisée pour le Pi (`aarch64-unknown-linux-gnu`), **jamais exécutée** (la compilation de `aws-lc-sys` pour `aarch64` n’a jamais été tentée) :

```bash
./tools/scripts/cross-build.sh
```

Le script lance `cross build --release --target aarch64-unknown-linux-gnu -p rcord-server -p rcord-voice -p rcord-cli` et affiche les chemins des trois binaires dans `target/aarch64-unknown-linux-gnu/release/`.

Application de bureau Windows (depuis J14), sur un poste Windows avec Rust, les outils de compilation MSVC et Node.js :

```powershell
.\tools\scripts\build-windows-installer.ps1
```

Le script lance `vite build`, compile `rcord-desktop` en release avec la feature `desktop-gui` par le CLI Tauri (`@tauri-apps/cli`, dépendance de développement de l’interface), puis copie dans `dist\windows\` le binaire portable `rcord.exe` et l’installateur `rcord_1.0.0_x64-setup.exe` (NSIS, pour l’utilisateur courant, avec `uninstall.exe` et l’amorceur de WebView2). Il affiche l’empreinte SHA-256 de chacun, à communiquer aux utilisateurs puisque l’installateur n’est pas signé. Le premier passage télécharge NSIS et l’amorceur de WebView2 dans `%LOCALAPPDATA%\tauri`. Sans la feature (`cargo build --workspace`, et toute la CI Linux), aucune dépendance Tauri n’est compilée : `rcord-desktop` reste le pont en ligne de commande. L’application de bureau se connecte à l’adresse saisie par l’utilisateur ; le serveur l’admet par CORS quelle que soit `RCORD_ALLOWED_ORIGINS`. Pour que le lien du serveur offre aussi la voix et l’écran dans un navigateur, servez-le en HTTPS (Caddy, section 6.3, ou le nom HTTPS de Tailscale) : les navigateurs refusent le micro et l’écran à une page en `http://` hors de `localhost`.

## 4. Variables d’environnement

Les fichiers de référence sont `.env.example` (développement) et `deploy/rcord.env.example` (production). Une valeur mal écrite empêche le démarrage.

### `rcord-server`

| Variable | Défaut du code | Règle |
| --- | --- | --- |
| `RCORD_HTTP_BIND` | `127.0.0.1:8080` (depuis J15) | adresse `ip:port` d’écoute. Quelle qu’elle soit, le serveur ne répond en HTTP clair qu’aux clients de sa propre machine : une requête venue d’une autre machine sans passer par un proxy de confiance qui transmet `X-Forwarded-Proto: https` reçoit 403 (`code` 40030). Une adresse d’écoute hors de la boucle locale est signalée au démarrage (cas de Docker, où Caddy est sur l’hôte) |
| `DATABASE_URL` | `sqlite://data/rcord.db?mode=rwc` | base SQLite (mode WAL) ; chemin absolu Linux : `sqlite:///var/lib/rcord/rcord.db?mode=rwc` ; Windows : `sqlite://C:/chemin/rcord.db?mode=rwc` |
| `RCORD_DATA_DIR` | `./data` | données : avatars (`avatars/`), sauvegardes (`backups/`) |
| `RCORD_ATTACHMENT_DIR` | `<RCORD_DATA_DIR>/attachments` | pièces jointes et miniatures ; les envois fragmentés en cours vivent dans son sous-dossier `sessions/` (J59a) |
| `RCORD_MAX_UPLOAD_MB` | `50` | plafond de l’hébergeur pour un fichier, en Mio, de 1 à 500 ; une autre valeur arrête le démarrage. La taille effective est le plus petit de ce plafond et du réglage « Taille maximale d’un fichier » (section 8). Au-delà de 10 Mio, les fichiers partent par morceaux, avec reprise (section 23) |
| `RCORD_PUBLIC_HOST` | `127.0.0.1` | nom public de l’instance ; `install-pi.sh` exige un nom de domaine |
| `RCORD_VOICE_PUBLIC_PORT` | `50000` | port média annoncé |
| `RCORD_SESSION_TTL_SECS` | `1209600` (14 jours) | durée d’une session |
| `RCORD_MAX_WS_CONNECTIONS` | `200` | plafond de connexions gateway simultanées ; depuis J47d, une socket non identifiée attend dans une salle d’attente (8 par réseau IPv4 ou /64, 3 s pour s’identifier), un compte humain tient 16 sockets au plus (`4014`), et une instance pleine répond `1013` à l’`Identify` |
| `RCORD_BOT_MAX_SHARDS` | `64` | de 1 à 256 ; nombre de connexions (parts) qu’un même robot peut ouvrir avec `shard` (J67b) ; une autre valeur arrête le démarrage. Ces connexions ont leurs propres places, quatre fois ce nombre pour l’instance et deux fois pour les robots d’un même propriétaire : elles ne prennent rien à `RCORD_MAX_WS_CONNECTIONS`. Sur un Raspberry Pi, `4` suffit à presque tous les robots |
| `RCORD_GATEWAY_HEARTBEAT_MS` | `45000` | de 1 000 à 600 000 ; une connexion sans battement pendant deux intervalles est fermée (code 4009) |
| `RCORD_GATEWAY_EVENT_BUFFER` | `1024` | de 16 à 65 536 événements ; une session trop en retard reçoit `Reconnect` puis le code 4010 |
| `RCORD_ATTACHMENT_URL_SECRET` | vide | vide ou 32 octets au moins ; vide, un secret aléatoire est tiré à chaque démarrage et les liens de fichiers meurent au redémarrage |
| `RCORD_ATTACHMENT_URL_TTL_SECS` | `3600` | de 60 à 604 800 ; un lien vaut une à deux fois cette durée |
| `RCORD_VOICE_TOKEN_SECRET` | vide | vide ou 32 octets au moins, **identique pour le serveur et le SFU** ; vide, `POST /voice/join` ne donne aucun jeton, le SFU refuse tout et la voix passe en pair-à-pair. Depuis J9, quand `RCORD_TOTP_SECRET` est vide, il sert aussi de source à la clé qui chiffre les secrets de double authentification : avant de le changer, copier son ancienne valeur dans `RCORD_TOTP_SECRET`, sinon ces secrets deviennent illisibles |
| `RCORD_VOICE_TOKEN_TTL_SECS` | `120` | de 10 à 3 600 secondes |
| `RCORD_TOTP_SECRET` | vide (tiré au hasard par `install-pi.sh` depuis J15) | vide ou 32 octets au moins ; source de la clé AES-256-GCM (HKDF-SHA256) qui chiffre les secrets de double authentification en base ; vide, la clé vient de `RCORD_VOICE_TOKEN_SECRET`. Sans aucun des deux (J15) : aucun secret n’est écrit en clair, la double authentification ne s’active pas (`POST /auth/totp/setup` répond 503) et un bandeau l’annonce en tête du journal ; si la base contient déjà un secret TOTP, le serveur **refuse de démarrer** tant qu’une clé n’est pas posée. Garder l’ancienne valeur dans `RCORD_VOICE_TOKEN_SECRET` quand on règle ce secret pour la première fois : le serveur relit les secrets avec l’une ou l’autre clé et les rechiffre au démarrage. Perdre les deux rend la double authentification illisible (connexion par code de secours ou réinitialisation par l’administrateur) |
| `RCORD_METRICS_TOKEN` | vide (tiré au hasard par `install-pi.sh` depuis J15) | 32 à 512 caractères ASCII imprimables ; jeton `Bearer` qui ouvre `/metrics`, boucle locale comprise depuis J15 (section 12) |
| `RCORD_DB_MMAP_MB` | `128` | de 0 (désactivé) à 16 384 Mio de base projetés en mémoire par connexion SQLite ; à baisser sur un Pi de 1 ou 2 Go |
| `RCORD_VOICE_CONTROL_ADDR` | `127.0.0.1:50001` | `ip:port` ou `nom:port` du canal de contrôle du SFU, résolu à chaque connexion ; vide pour désactiver le SFU |
| `RCORD_STUN_SERVERS` | vide | quatre adresses `stun:` ou `stuns:` au plus, séparées par des virgules, transmises aux navigateurs (aucun serveur tiers par défaut) |
| `RCORD_TURN_URLS` | vide | J48 : quatre adresses `turn:` ou `turns:` au plus (`hôte[:port]`, `?transport=udp` ou `?transport=tcp` facultatif), séparées par des virgules, d’un serveur TURN auto-hébergé (coturn, section 17). Vide avec `RCORD_TURN_SECRET` vide : comportement d’avant J48. L’un sans l’autre empêche le démarrage |
| `RCORD_TURN_SECRET` | vide | J48 : 32 octets au moins, **le même que `static-auth-secret` de coturn**. Il ne quitte jamais le serveur : chaque `POST /voice/join` reçoit un identifiant éphémère `expiration:utilisateur` et son mot de passe `base64(HMAC-SHA1(secret, identifiant))` |
| `RCORD_TURN_TTL_SECS` | `86400` | J48 : durée de validité des identifiants TURN, de 60 à 172 800 s ; elle doit couvrir la durée d’un appel, car coturn refuse le rafraîchissement d’une allocation avec un identifiant expiré |
| `RCORD_GIF_PROVIDER` | vide | J37 puis J48 : `giphy` (avec `RCORD_GIF_API_KEY`) ou `json` (source auto-hébergée, `RCORD_GIF_JSON_URL`) ; vide : recherche dans la bibliothèque et les GIF partagés sur l’instance seulement. Autre valeur : refus de démarrer |
| `RCORD_GIF_API_KEY` | vide | clé de l’API GIPHY |
| `RCORD_GIF_JSON_URL` | vide | J48 : adresse `https://` (sans identifiants ni fragment) d’un point de recherche qui répond `{"results":[{"id","title","url","preview_url","width","height"}]}` aux paramètres `q` et `limit`. Le serveur l’interroge et relaie ses médias (GIF ou WebP) par la garde anti-SSRF : une adresse privée ou locale est refusée, il n’existe aucune dérogation |
| `RCORD_GIF_JSON_MEDIA_HOSTS` | vide | J48 : hôtes (8 au plus, séparés par des virgules) d’où la source JSON peut servir ses médias, en plus de l’hôte de `RCORD_GIF_JSON_URL` ; tout autre média est ignoré |
| `RCORD_GIF_LIBRARY` | `members` | J48 : qui peut importer dans la bibliothèque GIF de l’instance : `members`, `admins` (administrateurs de l’instance) ou `off` (403 `40104`) ; la recherche et la lecture restent ouvertes à tous |
| `RCORD_SUPER_REACTIONS_PER_HOUR` | `20` | J58b : Super Réactions qu’une personne peut ajouter par heure glissante, tous serveurs et messages privés confondus, de 0 à 500 ; `0` les désactive sur l’instance (403 `40141`). Chaque serveur peut abaisser sa propre limite (Paramètres du serveur, Emojis, droit « Gérer le serveur ») ; une fois la limite atteinte, 400 `40140` jusqu’à ce que la plus ancienne sorte de la fenêtre. Retirer une Super Réaction ne rend pas l’unité. Une valeur non entière ou supérieure à 500 empêche le démarrage |
| `RCORD_ALLOWED_ORIGINS` | vide | origines `https://hôte[:port]`, 32 au plus, admises par CORS et à l’ouverture des WebSocket ; en production, la seule origine HTTPS de l’instance (`https://pi.tailnet.ts.net` ou `https://chat.example.org`). Depuis J15, une origine `http://` autre que `http://localhost` ou `http://127.0.0.1` (tout port) empêche le démarrage ; pour le serveur de développement de Vite, ajoutez `http://localhost:1420`. Vide : boucle locale (tout port, `[::1]` compris). L’application de bureau (`http://tauri.localhost` et les deux autres origines Tauri, internes à WebView2) est admise dans tous les cas |
| `RCORD_UI_DIR` | vide | dossier de l’interface construite (celui qui contient `index.html`, par exemple `apps/desktop/ui/dist`) : le serveur la sert alors lui-même sur son port, avec la CSP de l’interface, et l’interface prend ce port comme adresse du serveur ; vide : le serveur ne sert que l’API (cas du Pi, où Caddy sert l’interface). Un dossier sans `index.html` empêche le démarrage |
| `RCORD_TRUSTED_PROXIES` | vide | adresses ou plages CIDR (64 au plus) d’où l’on accepte `X-Forwarded-For` et `X-Forwarded-Proto`, en plus de la boucle locale, et seulement avec le secret du proxy (ligne suivante). Le fichier de production pose `127.0.0.1,::1` (Caddy sur le Pi), Docker `172.31.250.1` |
| `RCORD_PROXY_SECRET` | vide (tiré au hasard par `install-pi.sh` depuis la finalisation de J15) | 32 à 512 caractères ASCII imprimables. Le proxy doit l’envoyer dans `X-Rcord-Proxy-Secret` (le `Caddyfile` fourni le fait par `header_up`) ; sans lui, les en-têtes transmis sont ignorés, même depuis la boucle locale, pour qu’un redirecteur TCP local ne laisse pas le client choisir son adresse. Vide : aucun en-tête transmis n’est lu ; derrière un proxy de la même machine, tous ses clients partagent son adresse (une seule limite de débit pour tous) ; derrière un proxy d’une autre adresse (passerelle du pont Docker), toutes les requêtes reçoivent 403 `40030`. Le serveur l’annonce au démarrage |
| `RCORD_TLS_MODE` | `acme` | lu par `install-pi.sh` seulement (J15) : `acme` (Caddy et un nom de domaine public) ou `tailscale` (certificat de `tailscale cert`), section 6.3 |
| `RCORD_UFW_INTERFACE` | vide | lu par `ufw-rules.sh` seulement (J15) : interface sur laquelle ouvrir 443 et le port média (`tailscale0` pour une instance joignable seulement par le tailnet) ; vide, toutes |
| `RCORD_ENV` | vide | `production` (ou `prod`) : refus de démarrer sans secrets forts, même sur la boucle locale ; `development`, `dev`, `local`, `test` ou vide : règle par défaut (refus seulement hors de la boucle locale). Autre valeur : refus de démarrer (J34) |
| `RCORD_ADMIN_ALLOWLIST` | vide | identifiants numériques des comptes autorisés à administrer, séparés par des virgules (64 au plus). Posée, un compte marqué administrateur mais absent de la liste reçoit 403 `40059` sur `/admin/…` et n’est plus vu comme administrateur par l’interface (J34, `SECURITY.md`) |
| `RCORD_REGISTRATION_MODE` | vide | `open`, `invite_only` ou `closed` : fixe le mode d’inscription depuis l’hôte, au-dessus du réglage du Panneau Admin, qui ne peut plus le changer (403 `40065`) ; vide : réglage de la base (J34) |
| `RCORD_ACCESS_TOKEN_TTL_SECS` | `3600` | durée du jeton d’accès (300 à 604 800 s, jamais plus que `RCORD_SESSION_TTL_SECS`) ; la session elle-même dure `RCORD_SESSION_TTL_SECS` et se prolonge par `POST /auth/refresh` (J34) |
| `RCORD_PUBLIC_URL` | vide | J46b : origine https de l’instance (`https://chat.example.org`, sans chemin ; `http://` admis seulement sur la boucle locale). Source unique de l’adresse de retour OAuth `<RCORD_PUBLIC_URL>/api/v1/connections/<fournisseur>/callback`, du royaume OpenID de Steam et, depuis J57, de l’identifiant client Bluesky `<RCORD_PUBLIC_URL>/api/connections/bluesky/client-metadata.json`. Vide : tous les fournisseurs sauf le domaine indisponibles |
| `RCORD_OAUTH_ENC_KEY` | vide (tirée au hasard par `install-pi.sh` depuis J46b) | vide ou 32 octets au moins (`openssl rand -hex 32`), contrôlée comme les autres secrets au démarrage ; source (HKDF-SHA256) de la clé AES-256-GCM des jetons OAuth, de la clé DPoP de Bluesky et de la clé HMAC des `state`. Vide : tous les fournisseurs OAuth 2.0 et Bluesky indisponibles (aucun jeton n’est jamais gardé en clair), Steam et domaine restent possibles |
| `RCORD_OAUTH_GITHUB_CLIENT_ID`, `RCORD_OAUTH_GITHUB_CLIENT_SECRET` | vides | J46b : application OAuth GitHub (PKCE `S256`) |
| `RCORD_OAUTH_SPOTIFY_CLIENT_ID` | vide | J46b : application Spotify (PKCE `S256`, sans secret ; `RCORD_OAUTH_SPOTIFY_CLIENT_SECRET` est lu mais inutile) |
| `RCORD_OAUTH_TWITCH_CLIENT_ID`, `RCORD_OAUTH_TWITCH_CLIENT_SECRET` | vides | J46b : application Twitch (secret client ; PKCE `S256` en plus depuis J57) |
| `RCORD_OAUTH_STEAM_CLIENT_SECRET` | vide | J46b : clé Web API Steam (pseudo et date de création) ; Steam OpenID n’a pas d’identifiant client |
| `RCORD_OAUTH_RIOT_CLIENT_ID`, `RCORD_OAUTH_RIOT_CLIENT_SECRET` | vides | J49 : application Riot Sign On (RSO) approuvée par Riot (secret client envoyé en HTTP Basic, PKCE `S256`) ; vides, Riot Games n’est pas proposé |
| `RCORD_OAUTH_RIOT_REGION` | `europe` | J49 : grappe de l’API Account de Riot lue pour le Riot ID (`europe`, `americas` ou `asia` ; vide ou espaces valent `europe`, toute autre valeur arrête le démarrage) |
| `RCORD_OAUTH_YOUTUBE_CLIENT_ID`, `RCORD_OAUTH_YOUTUBE_CLIENT_SECRET` | vides | J57 : client OAuth « Application Web » de Google Cloud, YouTube Data API v3 activée (section 16.2) |
| `RCORD_OAUTH_REDDIT_CLIENT_ID`, `RCORD_OAUTH_REDDIT_CLIENT_SECRET` | vides | J57 : application Reddit de type « web app » (secret envoyé en HTTP Basic) |
| `RCORD_OAUTH_REDDIT_USERNAME` | vide | J57 : nom Reddit de l’exploitant, repris dans le User-Agent exigé par Reddit (`web:rcord:<version> (by /u/<nom>)`) ; `u/` ou `/u/` en tête est retiré, un nom invalide arrête le démarrage |
| `RCORD_OAUTH_EPIC_CLIENT_ID`, `RCORD_OAUTH_EPIC_CLIENT_SECRET` | vides | J57 : client Epic Account Services (Epic Developer Portal), politique `basic_profile` |
| `RCORD_OAUTH_BATTLENET_CLIENT_ID`, `RCORD_OAUTH_BATTLENET_CLIENT_SECRET` | vides | J57 : client Battle.net (develop.battle.net) |
| `RCORD_OAUTH_BATTLENET_REGION` | `eu` | J57 : `eu`, `us` ou `apac` ; vide vaut `eu`, toute autre valeur arrête le démarrage. Les trois régions passent par `oauth.battle.net`, seul point d’entrée encore documenté |
| `RCORD_OAUTH_ROBLOX_CLIENT_ID`, `RCORD_OAUTH_ROBLOX_CLIENT_SECRET` | vides | J57 : application OAuth 2.0 de Roblox (Creator Hub), portées `openid profile` |
| `RCORD_OAUTH_X_CLIENT_ID`, `RCORD_OAUTH_X_CLIENT_SECRET` | vides | J57 : application X de type « Web App » (client confidentiel, OAuth 2.0 avec PKCE) |
| `RCORD_OAUTH_TIKTOK_CLIENT_KEY`, `RCORD_OAUTH_TIKTOK_CLIENT_SECRET` | vides | J57 : application TikTok for Developers avec Login Kit (TikTok parle de *client key*, d’où le nom de la première variable) |
| `RCORD_OAUTH_ANILIST_CLIENT_ID`, `RCORD_OAUTH_ANILIST_CLIENT_SECRET` | vides | J57 : client API d’AniList (anilist.co/settings/developer) |
| `RCORD_OAUTH_BLUESKY_ENABLED` | `false` | J57 : `true` active Bluesky (ATProto OAuth, client public sans secret) ; il faut aussi `RCORD_OAUTH_ENC_KEY` et un `RCORD_PUBLIC_URL` en `https://`. Valeurs admises : `true`, `false`, `1`, `0`, `yes`, `no`, `on`, `off` ; toute autre arrête le démarrage |
| `RCORD_STOCKFISH_PATH` | vide | J53b : chemin du binaire Stockfish pour les bots d’échecs de 1350 à 2400 Elo et pour le bilan des parties (section 20) ; vide, `stockfish` est cherché dans le `PATH`, puis dans `/usr/games` et `/usr/local/bin` ; un chemin qui ne désigne pas un fichier désactive ces niveaux |
| `RCORD_CHESS_REVIEW_CONCURRENCY` | `1` | J58-HS-b : bilans de partie d’échecs analysés en même temps, de 1 à 4 ; les autres attendent leur tour (4 bilans au plus en cours ou en attente par personne, 400 `40146` au-delà, et 16 sur l’instance, 400 `40145` au-delà). Une valeur hors bornes ou non entière empêche le démarrage |
| `RCORD_CHESS_REVIEW_DEPTH` | `14` | J58-HS-b : profondeur maximale demandée à Stockfish pour chaque position d’un bilan « Rapide », de 4 à 24 ; le profil « Approfondi » ajoute 6 (24 au plus). Une valeur hors bornes empêche le démarrage |
| `RCORD_CHESS_REVIEW_MOVETIME_MS` | `120` | J58-HS-b : temps de calcul maximal par demi-coup d’un bilan « Rapide », de 20 à 2 000 ms ; « Approfondi » le multiplie par 4 (2 000 ms au plus). Une partie de 300 demi-coups prend donc 36 s environ en « Rapide ». Une valeur hors bornes empêche le démarrage |
| `RCORD_SMTP_HOST` | vide | J55 : relais SMTP d’envoi (`smtp.fournisseur.fr`). Vide : aucun e-mail, l’instance fonctionne sans (pas d’adresse de compte, pas de « Mot de passe oublié ? »). Exige `RCORD_PUBLIC_URL`, seule source des liens des e-mails |
| `RCORD_SMTP_PORT` | `587` | J55 : 587 en STARTTLS (défaut), 465 en TLS direct. Le port 25 est refusé au démarrage |
| `RCORD_SMTP_USER`, `RCORD_SMTP_PASS` | vides | J55 : identifiants du relais, tous deux ou aucun. Gardez-les dans `rcord.env` (droits 600), jamais dans le dépôt |
| `RCORD_SMTP_FROM` | vide | J55 : expéditeur, `rcord <rcord@exemple.fr>` ; obligatoire quand `RCORD_SMTP_HOST` est posé |
| `RCORD_SMTP_TLS` | `starttls` | J55 : `starttls` ou `tls` ; `none` est refusé, le mot de passe du relais ne circule jamais en clair |
| `RCORD_USERNAME_COOLDOWN_DAYS` | `7` | J55 : délai entre deux changements de nom d’utilisateur, de 0 à 365 jours |
| `RCORD_SCHEDULED_MESSAGES_MAX` | `25` | J58a : messages programmés en attente par compte, de 1 à 100 ; au-delà, 400 `40134` |
| `RCORD_BOOSTS_PER_USER` | `2` | J64b : soutiens gratuits par compte, de 0 à 20 ; `0` les désactive |
| `RCORD_BOOST_MIN_ACCOUNT_AGE_HOURS` | `24` | J64b : âge minimal d’un compte pour soutenir un serveur, de 0 à 8 760 heures |
| `RCORD_BOOST_TIERS` | `2,5,10` | J64b : soutiens nécessaires aux trois paliers, croissants, de 1 à 1 000 |
| `RCORD_BOOST_UNLOCK_ALL` | `0` | J64b : `1` ouvre à tous les serveurs les emplacements du dernier palier, sans soutien |
| `RCORD_PUBLIC_WEB_CHANNELS` | `0` | J64b : `1` permet aux serveurs d’ouvrir des salons sur le web (section 26). Repassé à `0`, tous les salons ouverts se ferment au démarrage et restent fermés |
| `RCORD_DNS_RESOLVER` | vide | J46b : `ip` ou `ip:port` du résolveur DNS utilisé pour la vérification de domaine (TXT, puis A et AAAA du fichier `.well-known`) ; vide : premier `nameserver` de `/etc/resolv.conf`, sinon vérification de domaine indisponible (cas de Windows, où `tools/scripts/run-local.ps1` le pose d’après la configuration DNS du système, avec `RCORD_PUBLIC_URL=http://127.0.0.1:<port>` et une `RCORD_OAUTH_ENC_KEY` de développement gardée dans `dev-secrets.env`) |
| `RCORD_OFFICIAL_BOT_PROVISION` | actif | J51d-1 : `0`, `false`, `off` ou `non` empêchent `rcord-server` de créer et de désigner l’application « Nex » au démarrage (section 19) |
| `RCORD_OFFICIAL_BOT_AUTOSTART` | actif (`0` dans `rcord-server.service`) | J51d-1 : mêmes valeurs ; coupé, `rcord-server` ne lance pas Nex lui-même (sous systemd, `nex-rcord.service` s’en charge) |
| `RCORD_NEX_DIR` | vide | J51d-1 : dossier de Nex ; vide, `bots/nex-rcord` cherché depuis le dossier courant puis depuis le binaire |
| `NEX_PYTHON` | vide | J51d-1 : interpréteur Python 3.11 ou plus pour Nex ; vide, `bots/nex-rcord/.venv`, puis `python3`, puis `python` |
| `RUST_LOG` | `info` | filtre des journaux (`tracing`) |

### `rcord-voice`

| Variable | Défaut | Règle |
| --- | --- | --- |
| `RCORD_VOICE_BIND` | `0.0.0.0:50000` | port UDP du média |
| `RCORD_VOICE_CONTROL_BIND` | `127.0.0.1:50001` | écoute du canal de contrôle ; à garder sur la boucle locale ou un réseau privé |
| `RCORD_VOICE_PUBLIC_ADDR` | vide | `ip:port` annoncé aux navigateurs ; sans lui : `RCORD_PUBLIC_HOST` s’il s’agit d’une IP ni locale ni vide, puis l’IP de `RCORD_VOICE_BIND` si elle est précisée, puis l’IP de l’interface par défaut ; le port vient de `RCORD_VOICE_PUBLIC_PORT`, sinon de `RCORD_VOICE_BIND` |
| `RCORD_VOICE_TOKEN_SECRET` | vide | le même que le serveur ; vide, le SFU refuse toute requête et le journalise |
| `RCORD_VOICE_LAYER_MAX_KBPS` | vide | plafond, en kbit/s, d’une couche vidéo relayée (J61a) : nombre entier de 100 à 50 000, vide ou `0` pour ne rien plafonner. Une couche qui dépasse 120 % du plafond pendant deux secondes de suite n’est plus envoyée qu’à la couche la plus basse disponible ; la couche basse reste toujours relayée. Toute autre valeur (`8 Mbit`, `-1`, `60000`) arrête le SFU au démarrage avec un message qui nomme la variable |
| `RCORD_VOICE_EGRESS_MAX_KBPS` | vide | **expérimental, déconseillé : la qualité reçue par des spectateurs peut baisser sans raison visible.** Laissez cette variable vide (ou à `0`) : le relais ne compte alors aucun abonnement et ne répartit rien, et chaque spectateur garde la couche que sa qualité et son propre lien permettent. Réglée, elle plafonne, en kbit/s, le débit vidéo sortant de toute l’instance (J61a), par un nombre entier de 500 à 10 000 000 ; ce débit est réparti entre les abonnements que le relais sert, et un nouveau spectateur commence sur la couche basse. Cette répartition a des défauts connus, non corrigés, dont le détail de sécurité est suivi hors dépôt (SO-008 et SO-009) ; `rcord-voice` le rappelle par un avertissement à son démarrage. Pour ménager une petite machine ou une liaison étroite, préférez `RCORD_VOICE_LAYER_MAX_KBPS`, qui allège chaque vidéo sans rien répartir. Le journal de démarrage affiche `layer_max_kbps` et `egress_max_kbps` |
| `RUST_LOG` | `info` | — |

### `rcord-cli`

`RCORD_URL` (ou `--url`, placé avant la sous-commande) donne l’adresse de l’API, `http://127.0.0.1:8080` par défaut. Les commandes `admin` ouvrent directement la base et lisent la même configuration que le serveur (`DATABASE_URL`, `RCORD_DATA_DIR`, `RCORD_ATTACHMENT_DIR`…). `admin official-bot show | set <application_id> | clear | rotate-token` gère le bot officiel (section 19).

Un jeton ou un mot de passe écrit dans une commande se lit dans la liste des programmes par les autres comptes de la machine et reste dans l’historique du terminal. Écrivez `-` à sa place : `rcord-cli` lit alors le secret sur l’entrée standard, un par ligne, dans l’ordre des arguments (`rcord-cli account password - - -` lit le jeton, l’ancien mot de passe, puis le nouveau). Sous Linux, le fichier d’un `account export --output` n’est lisible que par vous (`0600`).

> **À ne jamais oublier.** `rcord-server` et `rcord-cli` utilisent `sqlite://data/rcord.db` relatif au dossier courant quand `DATABASE_URL` manque, et créent la base si elle n’existe pas. Ne lancez jamais l’un d’eux, même pour un essai rapide, sans `DATABASE_URL`, `RCORD_DATA_DIR` et `RCORD_ATTACHMENT_DIR` choisis : sinon vous ouvrez (et migrez) la base qui se trouve là.

## 5. Développement sous Windows ou Linux

Sous PowerShell (adapter les chemins) :

```powershell
$env:DATABASE_URL = "sqlite://C:/rcord-dev/rcord.db?mode=rwc"
$env:RCORD_DATA_DIR = "C:\rcord-dev\data"
$env:RCORD_ATTACHMENT_DIR = "C:\rcord-dev\data\attachments"
$env:RCORD_VOICE_TOKEN_SECRET = "un-secret-de-trente-deux-caracteres-au-moins"
.\target\release\rcord-voice.exe
.\target\release\rcord-server.exe
```

Chaque binaire se lance dans son propre terminal, avec les mêmes variables. Sous Linux, même chose avec `export`. L’interface de développement se lance par `npm run dev` dans `apps/desktop/ui` (port 1420) ; à l’écran de connexion, « Serveur » vaut `http://127.0.0.1:8080`. Sans `RCORD_ALLOWED_ORIGINS`, CORS admet la boucle locale sur tout port, ce qui suffit.

Avec `RCORD_VOICE_BIND=0.0.0.0:50000` et `RCORD_PUBLIC_HOST=127.0.0.1` (valeurs de `.env.example`), le SFU annonce l’IP de l’interface réseau par défaut. S’il écoute sur `127.0.0.1`, ou pour forcer l’adresse, réglez `RCORD_VOICE_PUBLIC_ADDR=<ip du réseau local>:50000` : Chrome n’émet pas vers un candidat `127.0.0.1`. Les clients de test en Rust (`rcord-loadtest voice`), eux, joignent `127.0.0.1`.

### 5.1 Partager l’instance par un seul port (tunnel HTTP)

Pour faire essayer l’instance à quelqu’un d’extérieur sans ouvrir de port sur la box (redirection de ports de VS Code, tunnel HTTP équivalent) :

```powershell
cd apps\desktop\ui; npm ci; npx vite build; cd ..\..\..
$env:RCORD_UI_DIR = "apps\desktop\ui\dist"
.\target\release\rcord-server.exe
```

Le serveur sert alors l’interface et l’API sur le même port (8080 par défaut) : il suffit de partager ce seul port et l’invité ouvre l’adresse du tunnel, qui doit être en `https://`. Le tunnel ne connaît pas le secret du proxy : depuis la finalisation de J15, ses invités sont tous vus comme la boucle locale (une seule limite de débit pour tous, par exemple 30 connexions puis une toutes les 10 secondes ; adresse de session `127.0.0.0/24` ; pas d’en-tête HSTS). Depuis J15, l’ouverture du gateway compare l’en-tête `Origin` à `Host` : si le tunnel réécrit `Host` (jamais vérifié pour VS Code) et que le gateway répond 403, ajoutez l’origine du tunnel à `RCORD_ALLOWED_ORIGINS`. Un tunnel HTTP ne transporte pas l’UDP : l’invité ne peut pas joindre le SFU, et son navigateur bascule de lui-même, après quatre secondes, sur le **relais média par WebSocket** du serveur (`/api/v1/voice/relay`), qui passe par le même tunnel. Voix, partage d’écran et caméra fonctionnent alors par le serveur, avec plus de latence qu’en direct et une vidéo limitée à 720p à environ 15 images par seconde. Le dock vocal de l’invité affiche « Relais serveur ».

Tout ce que le tunnel expose est joignable par quiconque en connaît l’adresse, selon la visibilité choisie dans l’outil (la redirection de VS Code est privée par défaut ; un invité sans votre compte demande une visibilité publique) : l’interface et l’API. Depuis J15, `/metrics` exige un jeton même depuis la boucle locale : un redirecteur installé sur la même machine qui n’ajoute pas `X-Forwarded-For` (redirection de ports de VS Code, `ssh -L`) fait passer tout client distant pour la boucle locale, ce qui l’ouvrait en J9. Le redirecteur parle au serveur en clair sur la boucle locale ; le tronçon public doit être chiffré par l’outil (les tunnels de VS Code sont en HTTPS ; `ssh -L` chiffre aussi). Ne laissez le tunnel ouvert que le temps de l’essai. Par le relais, le son et l’image traversent `rcord-server` sans chiffrement de bout en bout : seul le HTTPS du tunnel les protège en route. Le relais demande un navigateur doté de WebCodecs pour Opus et VP8 ; seul Chrome a été essayé, et jamais à travers un vrai tunnel.

Pour une vraie liaison directe (meilleure qualité), il faut que l’UDP du SFU soit joignable : redirection du port UDP 50000 de la box vers la machine et `RCORD_VOICE_PUBLIC_ADDR=<adresse publique>:50000`, ou l’installation derrière Caddy décrite en section 6.

Sur un poste dont la stratégie de contrôle d’application bloque au hasard les binaires fraîchement compilés (erreur 4551, « Une stratégie de contrôle d’application a bloqué ce fichier »), il suffit de relier le binaire refusé (supprimer l’exécutable de test refusé dans `target/debug/deps`, ou changer la date du fichier source de la cible) ; ne touchez pas aux réglages de sécurité.

## 6. Installation sur le Raspberry Pi 4

Tout ce qui suit est **écrit, jamais exécuté**. Les fichiers sont décrits en détail dans `docs/deploy-raspberry-pi.md`.

### 6.1 Préparer le Pi

1. `sudo apt install caddy ufw`.
2. SSH par clé seulement : dans `/etc/ssh/sshd_config`, `PasswordAuthentication no` et `PermitRootLogin no` ; `sudo apt install fail2ban` (jail `sshd` par défaut). Ces trois réglages ne sont pas automatisés.

### 6.2 Déployer depuis le PC

```bash
./tools/scripts/deploy-pi.sh pi@<ip>
```

Le script compile les trois binaires avec `cross`, construit l’interface (`npm ci`, `vite build`), retire les fins de ligne CRLF des fichiers texte, copie le tout dans `/tmp/rcord-deploy` sur le Pi et y lance `sudo bash install-pi.sh`. Le premier passage crée `/etc/rcord/rcord.env` (droits `0600 root:root`) avec des secrets tirés de `/dev/urandom` pour `RCORD_VOICE_TOKEN_SECRET`, `RCORD_ATTACHMENT_URL_SECRET`, `RCORD_TOTP_SECRET`, `RCORD_METRICS_TOKEN` et `RCORD_PROXY_SECRET` (les deux suivants depuis J15, le dernier depuis sa finalisation ; un fichier existant où ils sont vides ou absents est complété au passage suivant), puis s’arrête.

Complétez ce fichier sur le Pi :

- `RCORD_TLS_MODE` : `tailscale` ou `acme` (section 6.3) ;
- `RCORD_PUBLIC_HOST` : le nom HTTPS du Pi, `pi.<tailnet>.ts.net` en mode `tailscale`, le nom de domaine en mode `acme` (le script refuse `chat.example.org`, `127.0.0.1` et tout ce qui n’est pas un nom nu) ;
- `RCORD_ALLOWED_ORIGINS=https://<nom>` : la seule origine HTTPS (le script refuse toute autre origine `http://` que `localhost` et `127.0.0.1`) ;
- `RCORD_TRUSTED_PROXIES=127.0.0.1,::1` et `RCORD_PROXY_SECRET` (déjà posés ; le secret doit rester 64 caractères hexadécimaux, `install-pi.sh` le recopie dans le `Caddyfile`) ;
- `RCORD_VOICE_PUBLIC_ADDR=<IP publique>:50000` (mode `acme`) ou `<IP Tailscale du Pi>:50000` (mode `tailscale`, `tailscale ip -4`) : sans elle, le SFU annonce l’IP locale du Pi, injoignable depuis Internet ;
- en mode `tailscale`, `RCORD_UFW_INTERFACE=tailscale0` pour n’ouvrir 443 et le port média que sur le tailnet.

Puis relancez avec le pare-feu :

```bash
./tools/scripts/deploy-pi.sh pi@<ip> --firewall
```

`install-pi.sh` crée l’utilisateur système `rcord` (et `rcord-voice` pour le relais d’une installation neuve), installe binaires et scripts dans `/opt/rcord`, l’interface dans `/opt/rcord/ui`, les unités systemd et `/etc/sysctl.d/99-rcord.conf` (tampons UDP), en mode `tailscale` obtient d’abord le certificat (`rcord-tailscale-cert.service`) et active son minuteur, écrit `/etc/caddy/Caddyfile` (droits `0640 root:caddy`, puisqu’il contient le secret du proxy) avec le nom, le mode TLS et le secret du proxy, le valide, recharge Caddy, applique `ufw-rules.sh` si `--firewall` est donné, puis active et démarre `rcord-voice`, `rcord-server` et `rcord-backup.timer`.

Depuis J51e-2, le même passage installe et met à jour Nex, le bot officiel : `deploy-pi.sh` emporte `nex_rcord`, le SDK `rcord_bot`, `pyproject.toml` et l’unité, et `install-pi.sh` crée l’utilisateur `nex`, `/opt/nex-rcord/venv` avec les dépendances de Nex, `/etc/nex-rcord/nex.env` s’il n’existe pas, puis `nex-rcord.service` (section 19). Il faut `python3-venv` sur le Pi (`sudo apt install python3-venv ffmpeg`). Un échec de cette étape est un avertissement : rcord s’installe et démarre quand même, sans Nex. `sudo systemctl mask nex-rcord` avant le déploiement fait sauter l’étape.

### 6.3 HTTPS sur le Pi : deux façons

Depuis J15, rien ne passe plus en HTTP ou en WebSocket clair, sauf vers `localhost` et `127.0.0.1` : l’application de bureau, l’interface, `rcord-cli` et `rcord-loadtest` refusent une adresse `http://` vers une autre machine, et le serveur refuse les requêtes en clair venues d’une autre machine. Il faut donc un certificat. Les deux façons ci-dessous passent par Caddy, qui termine TLS 1.3 et transmet à `127.0.0.1:8080`. **Rien de cette section n’a été exécuté** : ni Caddy, ni Tailscale, ni le minuteur.

**A. Certificat Tailscale (instance réservée au tailnet).**

1. Console d’administration de Tailscale, page **DNS** : activer **MagicDNS** s’il ne l’est pas.
2. Même page, section **HTTPS Certificates** : **Enable HTTPS**, puis accepter que les noms des machines et le nom DNS du tailnet soient publiés dans le registre public de transparence des certificats (Certificate Transparency). Un nom de machine qui révélerait une information sensible est à changer avant.
3. Sur le Pi, noter son nom complet : `tailscale status --self` ou la console (par exemple `pi.tailnet-1234.ts.net`) et son adresse : `tailscale ip -4`.
4. Dans `/etc/rcord/rcord.env` : `RCORD_TLS_MODE=tailscale`, `RCORD_PUBLIC_HOST=pi.tailnet-1234.ts.net`, `RCORD_ALLOWED_ORIGINS=https://pi.tailnet-1234.ts.net`, `RCORD_VOICE_PUBLIC_ADDR=<IP Tailscale>:50000`, `RCORD_UFW_INTERFACE=tailscale0`.
5. `install-pi.sh` (par `deploy-pi.sh`) exige `tailscale` et `openssl`, crée `/etc/caddy/tls` (`root:caddy`, `0750`), lance une première fois `rcord-tailscale-cert.service`, puis active `rcord-tailscale-cert.timer`.

Le service lance `tailscale cert --cert-file /etc/caddy/tls/rcord.crt --key-file /etc/caddy/tls/rcord.key --min-validity 720h <RCORD_PUBLIC_HOST>`, donne la clé au groupe `caddy` (`0640`) et recharge Caddy. Le minuteur le déclenche chaque jour vers 4 h 10 (± 30 min, rattrapé après une coupure, et 5 minutes après le démarrage) ; une condition (`openssl x509 -checkend 2592000`) n’appelle `tailscale cert` que si le certificat manque ou expire dans moins de 30 jours, pour ne pas approcher des limites de Let’s Encrypt (la documentation de Tailscale prévient qu’un dépassement impose d’attendre jusqu’à 34 heures). **Le renouvellement est à votre charge** : Tailscale ne renouvelle pas un certificat obtenu par `tailscale cert` (90 jours de validité). Vérifiez de temps en temps `systemctl list-timers rcord-tailscale-cert.timer`, `journalctl -u rcord-tailscale-cert` et la date de fin : `openssl x509 -enddate -noout -in /etc/caddy/tls/rcord.crt`. Le Caddyfile charge alors ces fichiers (`import tls_tailscale`).

**B. Caddy et un nom de domaine public.**

1. Un nom de domaine (enregistrement A, et AAAA si l’IPv6 est routée) qui pointe vers la box, et la redirection des ports 443 TCP et UDP et du port média UDP (50000) vers le Pi ; le port 80 aussi si vous voulez la redirection depuis `http://` ou le défi HTTP-01.
2. Dans `/etc/rcord/rcord.env` : `RCORD_TLS_MODE=acme`, `RCORD_PUBLIC_HOST=chat.example.org`, `RCORD_ALLOWED_ORIGINS=https://chat.example.org`, `RCORD_VOICE_PUBLIC_ADDR=<IP publique>:50000`.
3. Caddy obtient et renouvelle seul son certificat Let’s Encrypt (`import tls_acme`), par TLS-ALPN-01 sur le port 443 quand le port 80 est fermé.

**Ce qui reste hors HTTPS, par conception.**

- Le média du SFU : UDP sur le port 50000, chiffré par DTLS-SRTP (pas de TLS, ni besoin).
- Le canal de contrôle serveur ↔ SFU (TCP `127.0.0.1:50001`) : signé par HMAC avec le secret vocal, non chiffré ; il porte les SDP (identifiants ICE, empreintes DTLS). À garder sur la boucle locale. Dans la variante Docker, il traverse le réseau pont privé `172.31.250.0/24` de l’hôte, pas la boucle locale.
- Le tronçon Caddy → `rcord-server` (`127.0.0.1:8080`), en HTTP sur la boucle locale.
- La sonde STUN vers les serveurs de `RCORD_STUN_SERVERS`, en UDP clair, seulement si la variable est posée (vide par défaut).
- La copie de sauvegarde `RCORD_BACKUP_COPY_TO` : un `cp` local ; si le dossier est un partage réseau monté (NFS, SMB), son chiffrement est celui du montage.
- Le port 80, si vous l’ouvrez (`RCORD_ALLOW_HTTP=1`) : Caddy n’y fait que rediriger vers HTTPS, il n’y sert rien d’autre. Fermé par défaut, la redirection est alors injoignable.
- Le repli pair-à-pair de WebRTC, d’un navigateur à l’autre, chiffré par DTLS-SRTP comme le SFU.
- Dans l’application de bureau, `http://tauri.localhost` et `http://ipc.localhost` sont des adresses internes de WebView2 (rien ne passe sur le réseau).

### 6.4 Caddy

`deploy/caddy/Caddyfile` (jamais déployé) :

- deux variantes TLS en extraits (`tls_acme`, `tls_tailscale`), choisies par `install-pi.sh` d’après `RCORD_TLS_MODE`, TLS 1.3 seulement dans les deux cas ;
- un bloc `http://<nom>` qui redirige tout vers `https://` (308) ;
- certificat Let’s Encrypt automatique (mode `acme`) ou fichiers de `tailscale cert` (mode `tailscale`), HTTP/3, compression zstd et gzip ;
- en-têtes : HSTS (`max-age=31536000`), `nosniff`, `no-referrer`, sans en-tête `Server` ; `X-Frame-Options: DENY` et `Permissions-Policy` ne sont posés que si la réponse n’en a pas déjà (`?`), pour que `/plugin-sandbox` garde `SAMEORIGIN` et sa propre liste ;
- `/metrics` et `/metrics/*` répondent 404 ;
- `/api/*`, `/gateway`, `/health` et, depuis J59-HS-b, `/plugin-sandbox` (document du bac à sable des plugins JavaScript, avec sa propre CSP fermée) vont à `127.0.0.1:8080` ;
- depuis J59a, le corps d’un morceau d’envoi fragmenté (`PUT /api/v1/uploads/sessions/{id}/chunks/{index}`) est borné à 6 Mo par `request_body` (le serveur refuse lui-même au-delà de 5 Mio et 64 Kio) ; Caddy ne fixe par défaut aucun délai de lecture du corps ni d’écriture (seulement 1 minute pour les en-têtes et 5 minutes d’inactivité), si bien qu’un morceau lent n’est pas coupé par le mandataire, et `reverse_proxy` transmet le corps en flux sans le mettre en mémoire (relu, non exécuté : Caddy n’a pas été lancé sur ce poste) ;
- le reste sert l’interface (`/opt/rcord/ui`, ou `RCORD_UI_DIR`) avec sa CSP, identique à celle que `rcord-server` pose quand il sert l’interface lui-même (un test le vérifie) : `default-src 'self'; script-src 'self'; style-src 'self'; img-src 'self' data: blob:; media-src 'self' blob:; connect-src 'self'; font-src 'self'; manifest-src 'self'; worker-src 'self'; frame-src https://www.youtube-nocookie.com 'self'; object-src 'none'; frame-ancestors 'none'; base-uri 'self'; form-action 'self'`.

Depuis J15, `img-src` n’admet plus `https:` : l’interface ne charge plus aucune image d’un autre site (une image tierce révélerait l’adresse IP des membres à ce site). Depuis J18, les aperçus de liens ont une miniature, mais elle est téléchargée et ré-encodée par le serveur puis servie par lui (`/api/v1/embeds/thumb/…`) : `img-src` reste `'self' data: blob:`. Seul `frame-src https://www.youtube-nocookie.com` s’ajoute, pour le lecteur vidéo qu’un membre lance lui-même d’un clic, puis `'self'` depuis J59-HS-b, pour le seul document `/plugin-sandbox` des plugins JavaScript isolés (CSP `default-src 'none'`, `connect-src 'none'`, `sandbox allow-scripts`, `frame-ancestors 'self'`). Les avatars, bannières et icônes ne s’envoient qu’en fichiers. L’API pose elle-même sa CSP et ses en-têtes, et HSTS derrière un proxy de confiance en HTTPS.

### 6.5 systemd

| Unité | Contenu |
| --- | --- |
| `rcord-server.service` | utilisateur `rcord`, `EnvironmentFile=/etc/rcord/rcord.env`, `Restart=always` (2 s), écriture seulement dans `/var/lib/rcord` (`StateDirectory`, `0700`), `UMask=0077`, `ProtectSystem=strict`, `NoNewPrivileges`, aucune capacité, filtre d’appels système `@system-service` |
| `rcord-voice.service` | même durcissement, `Restart=always` (1 s), `Nice=-10` ; sur une installation neuve, compte `rcord-voice` et `/etc/rcord/rcord-voice.env` seulement (`rcord-voice.service.d/account.conf`) ; une installation d’avant garde le compte `rcord`, et peut changer si vous le voulez (`deploy-raspberry-pi.md`, « Donner son propre compte au relais vocal ») ; redémarrer le SFU ne coupe pas le texte, mais coupe les appels en cours (les navigateurs refont `/voice/join`) |
| `nex-rcord.service` (J51d-1, `bots/nex-rcord/deploy/`, installé à part) | Nex, le bot officiel : utilisateur `nex`, `After=` et `PartOf=rcord-server.service` (démarre après lui, s’arrête et redémarre avec lui), jeton lu par `LoadCredential=` dans `/var/lib/rcord/official-bot/token`, `MemoryMax=256M`, `TasksMax=64` ; `rcord-server.service` le tire par `Wants=` et garde `RCORD_OFFICIAL_BOT_AUTOSTART=0` (section 19) |
| `rcord-backup.service`, `rcord-backup.timer` | sauvegarde quotidienne à 3 h 30 (± 15 min, rattrapée après une coupure), 7 sauvegardes gardées (section 9) |
| `rcord-tailscale-cert.service`, `rcord-tailscale-cert.timer` | mode `tailscale` seulement (J15) : contrôle quotidien du certificat Tailscale, renouvelé à moins de 30 jours de son échéance, Caddy rechargé (section 6.3) ; désactivés en mode `acme` |

Depuis J47d, les deux unités bornent aussi leurs ressources (`MemoryMax=1G` et `TasksMax=512` pour le serveur, `512M` et `256` pour le SFU) et cachent les autres processus (`ProtectProc=invisible`, `ProcSubset=pid` ; le serveur ne lit que `/proc/self/status`). Comme le reste de cette section, jamais exécuté sur un Pi. `install-pi.sh` avertit si `RCORD_ADMIN_ALLOWLIST` est vide ou si `RCORD_REGISTRATION_MODE` n’est ni `invite_only` ni `closed` ; le modèle `deploy/rcord.env.example` part désormais en `invite_only` (premier compte avec `rcord-cli admin invite`, section 7).

Commandes utiles : `sudo systemctl status rcord-server rcord-voice`, `sudo journalctl -u rcord-server -f`.

### 6.6 Pare-feu

`deploy/ufw-rules.sh` (jamais appliqué) refuse tout en entrée sauf SSH (limité en débit), 443 TCP et UDP, et le port média UDP. Le port 80 reste fermé : Caddy obtient son certificat par TLS-ALPN-01 sur le port 443, et rien n’est servi en clair ; `RCORD_ALLOW_HTTP=1` l’ouvre (défi HTTP-01 et redirection de `http://` vers `https://`). Depuis J15, `RCORD_UFW_INTERFACE` (variable, ou ligne du fichier d’environnement) restreint 443, le port média et le port 80 à une interface, par exemple `tailscale0`. Le script prend le port média dans `RCORD_VOICE_PUBLIC_PORT`, à défaut dans `RCORD_VOICE_PORT`, à défaut dans la ligne `RCORD_VOICE_PUBLIC_PORT=` de `/etc/rcord/rcord.env` (`RCORD_ENV_FILE` pour un autre fichier), à défaut 50000 ; le port SSH vient de `RCORD_SSH_PORT` (22). Le port de contrôle 50001 et le port 8080 ne doivent jamais être ouverts.

### 6.7 Docker

`deploy/docker/docker-compose.yml` (jamais construit) place `server` et `voice` dans deux conteneurs construits par `Dockerfile.arm64`, sur le réseau privé `172.31.250.0/24` :

- variables lues dans `.env` à la racine du dépôt s’il existe (à créer depuis `.env.example`, avec au moins `RCORD_VOICE_TOKEN_SECRET`, `RCORD_PUBLIC_HOST` et `RCORD_VOICE_PUBLIC_ADDR`) ; le fichier est facultatif (`required: false`, Compose 2.24 ou plus récent), pour que `docker compose config` passe sur un dépôt neuf. Cette commande n’a pas été exécutée : Docker n’est pas installé sur le poste de développement ;
- le serveur joint le SFU par `RCORD_VOICE_CONTROL_ADDR=voice:50001`, le SFU écoute son canal de contrôle sur `0.0.0.0:50001`, non publié ;
- le port média `50000/udp` est publié tel quel, l’API seulement sur `127.0.0.1:8080` de l’hôte ;
- la passerelle `172.31.250.1` est déclarée proxy de confiance ; mettez `RCORD_PROXY_SECRET` dans `.env` (64 caractères hexadécimaux, par exemple `openssl rand -hex 32`) et le même dans le `Caddyfile` de l’hôte, à la place de `{$RCORD_PROXY_SECRET}` (ou dans l’environnement du service Caddy) ;
- les données vivent dans le volume `rcord-data` (`/opt/rcord/data`), que le relais n’a pas ; le relais lit `.env` comme le serveur, mais son programme ne garde que ses neuf variables (`env -i`) et tourne sous le compte `65532` ;
- depuis J47d, les deux conteneurs tournent en racine en lecture seule (`read_only`, `/tmp` en `tmpfs`), sans aucune capacité (`cap_drop: ALL`), avec `no-new-privileges`, une mémoire bornée (1 Go pour le serveur, 512 Mo pour le SFU) et un nombre de processus borné ; `.dockerignore` à la racine écarte `.env`, `data/`, `target/`, `node_modules/` et les bases du contexte de construction. Les images de base (`rust:1-bookworm`, `debian:bookworm-slim`) ne sont pas épinglées par empreinte.

```bash
docker compose -f deploy/docker/docker-compose.yml up -d --build
```

Caddy reste à installer sur l’hôte. Depuis J15, le serveur du conteneur voit tout client de l’hôte arriver de la passerelle `172.31.250.1`, qui n’est pas la boucle locale : Caddy transmet `X-Forwarded-Proto: https` et le secret du proxy, et passe ; un client en clair de l’hôte (`rcord-cli`, `curl`, Prometheus sur `127.0.0.1:8080`) reçoit 403 (`code` 40030). **C’est voulu et ne sera pas assoupli** : déclarer la passerelle « locale » ouvrirait le HTTP clair à tout ce qui sort par elle (autre conteneur du pont, Docker sans mandataire en espace utilisateur ou en mode sans racine, où l’adresse d’origine se perd), ce qu’on ne peut pas vérifier ici. Pour un contrôle local : passez par l’adresse HTTPS de Caddy, ou lancez la commande dans le conteneur, où `127.0.0.1` est bien local (`docker compose exec server /opt/rcord/rcord-cli --url http://127.0.0.1:8080 …`). L’image ne contient pas `curl` ; les mesures ne sont donc pas lisibles de l’hôte en variante Docker sans un bloc HTTPS de Caddy dédié, restreint par `remote_ip`, qui relaie `/metrics` avec le jeton.

## 7. Premier administrateur

Depuis J34, seul l’hôte nomme un administrateur, et le premier compte inscrit n’a aucun droit particulier. Inscrivez-vous d’abord par l’interface (avec un code créé par `rcord-cli admin invite --max-uses 1 --ttl-secs 3600` si `RCORD_REGISTRATION_MODE=invite_only`), activez la double authentification dans Paramètres → Mon compte (sans elle, le Panneau Admin reste fermé : 403 `40057`), puis promouvez le compte sur le Pi :

```bash
sudo bash -c 'set -a; . /etc/rcord/rcord.env; set +a; runuser -u rcord -- /opt/rcord/rcord-cli admin promote <nom> --yes'
```

La commande ouvre directement la base (le serveur peut tourner), affiche `<identifiant> admin` et laisse une entrée `host` dans le journal de sécurité (`rcord-cli admin security-log`). Sans `--yes`, elle demande de retaper le nom dans un terminal. `rcord-cli admin demote <nom> --yes` retire le droit. Posez ensuite l’identifiant affiché dans `RCORD_ADMIN_ALLOWLIST` et redémarrez `rcord-server` : un drapeau d’administrateur posé par erreur en base ne suffira plus.

`RCORD_INITIAL_ADMIN` n’existe plus : le serveur l’ignore et l’annonce dans son journal. Aucune route HTTP ne donne ni ne retire le droit d’administration. Les actions destructrices du Panneau Admin demandent de confirmer le mot de passe ou un code TOTP, valable 10 minutes (mode sudo).

Un nouveau compte ne peut plus prendre un nom qu’on confondrait à l’œil avec un autre (« aIice » avec un i majuscule pour « alice »), ni mélanger plusieurs alphabets. Les comptes déjà là gardent leur nom et continuent de se connecter, même quand deux noms se ressemblent. Pour voir ces paires :

```bash
sudo bash -c 'set -a; . /etc/rcord/rcord.env; set +a; runuser -u rcord -- /opt/rcord/rcord-cli admin lookalikes'
```

La commande ouvre la base en lecture seule : elle ne lit que les noms, ne change rien et n’applique aucune mise à jour de la base, même lancée par un `rcord-cli` plus récent que le serveur. Le serveur peut tourner. Si la base est trop ancienne pour elle, elle le dit et s’arrête. Chaque ligne donne deux comptes, avec leur identifiant et leur nom, les lettres accentuées et celles des autres alphabets étant écrites par leur code (`\u{430}`) ; la dernière ligne compte les paires (`paires=0` : aucune). S’il y en a, voyez avec les personnes : l’une d’elles peut changer de nom dans Paramètres → Mon compte.

Un administrateur voit le bouton « Administration » dans le panneau de son compte. Le statut est lu à la connexion : rechargez la page après une promotion.

## 8. Inscriptions, quotas et réglages de l’instance

Panneau « Administration », section « Réglages », ou `rcord-cli admin settings` (sans option : affiche les réglages en JSON) :

| Réglage | Panneau | Option du CLI | Défaut | Bornes |
| --- | --- | --- | --- | --- |
| Mode d’inscription | « Inscriptions » | `--registration-mode open\|invite-only\|closed` | ouvert | — |
| Quota par défaut d’un compte | « Quota par défaut (octets, vide = illimité) » | `--default-quota-bytes <n>\|none` | illimité | positif ou vide |
| Taille maximale d’un fichier | « Taille maximale d’un fichier (octets) » | `--max-file-bytes <n>` | 10 485 760 (10 Mio) | 1 024 à 524 288 000 (500 Mio depuis J12), ramenée au plafond `RCORD_MAX_UPLOAD_MB` (50 Mio par défaut, J59a) : le panneau affiche ce plafond sous le champ |
| Serveurs créés par compte | « Serveurs par utilisateur (vide = illimité) » | `--max-guilds-per-user <n>\|none` | illimité | 0 à 10 000 |
| Conservation des envois non rattachés | « Conservation des envois non rattachés (heures) » | `--upload-retention-hours <n>` | 24 | 1 à 720 |
| Conservation des messages | « Conservation des messages » (jours, ou case « Illimitée ») | `--message-retention-days <n>` ou `none` | illimitée | 1 à 3650 |
| Conservation des fichiers | « Conservation des fichiers » | `--attachment-retention-days <n>` ou `none` | illimitée | 1 à 3650 |
| Conservation du journal d’audit | « Conservation du journal d’audit » | `--audit-retention-days <n>` ou `none` | illimitée | 1 à 3650 |
| Quota de toute l’instance (J15) | « Quota de toute l’instance (octets, vide = illimité) » | `--instance-quota-bytes <n>\|none` | illimité | positif ou vide |
| Aperçus de liens (J18) | case « Aperçus de liens » | `--link-previews true\|false` | activés | — |

Le changement prend effet sans redémarrer le serveur.

**Durées de conservation.** Elles sont illimitées tant que vous ne les réglez pas : une mise à jour ne supprime rien. Une fois réglées, la purge (section 11) supprime **définitivement** les messages de salon et les messages privés plus vieux que la durée, épinglés compris, avec leurs fichiers ; les fichiers rattachés plus vieux que leur propre durée (le message reste) ; les entrées du journal d’audit. Aucune notification ne part vers les clients connectés. Faites une sauvegarde avant de régler une durée pour la première fois. Les journaux du processus (journald) ne sont pas concernés.

**Page de confidentialité.** La section « Page « Confidentialité & Données » » du panneau d’administration enregistre un texte brut de 20 000 caractères au plus (`PUT /api/v1/admin/privacy`). Tout visiteur le lit sans compte, avec les durées de conservation, depuis l’écran de connexion (`GET /api/v1/instance/privacy`). Laissé vide, l’interface affiche un texte par défaut qui décrit ce que le serveur enregistre.

- **Sur invitation** : section « Invitations d’inscription », « Utilisations maximales (vide = illimitées) », « Expiration » (« Jamais », « 1 heure », « 1 jour », « 7 jours », « 30 jours »), « Créer une invitation ». Le code (20 caractères hexadécimaux) est consommé dans la transaction qui crée le compte.
- **Aperçus de liens (J18)** : quand un membre publie un lien `https://`, c’est le serveur qui va chercher le titre, la description et la miniature de la page (trois liens par message, 4 secondes, 512 Kio de HTML, 4 Mio d’image, jamais vers une adresse privée, de bouclage ou de lien local, redirections revérifiées), garde le résultat 24 heures dans la base et la miniature 7 jours dans `<RCORD_DATA_DIR>/embed_thumbs`. Les membres ne contactent donc aucun site tiers en lisant un salon. **Contrepartie à connaître** : c’est l’adresse IP publique du serveur (celle de votre box, même si l’instance n’est jointe que par Tailscale) que voient les sites liés, et n’importe quel membre peut faire visiter par le serveur une adresse de son choix ; pour un lien YouTube, le serveur interroge `www.youtube.com` et `i.ytimg.com`. Le Pi doit pouvoir sortir en HTTPS (port 443) et résoudre les noms ; sans accès sortant, les liens restent de simples liens. Décochez « Aperçus de liens » (ou `rcord-cli admin settings --link-previews false`) pour que le serveur ne sorte jamais : les aperçus déjà en cache cessent aussi d’être joints aux messages.
- **Quotas** : quota du compte, sinon quota par défaut, sinon illimité ; contrôlés sur la taille reçue, avant ré-encodage ; les avatars, bannières, emojis, sons et miniatures ne comptent pas. Depuis J15, « Quota de toute l’instance (octets, vide = illimité) » (`--instance-quota-bytes <n>|none`, `instance_storage_quota_bytes`) borne en plus la somme des pièces jointes de toute l’instance, envois en attente compris : un envoi qui la dépasserait répond 413 à tout le monde.
- **Comptes** (section « Comptes ») : recherche, « Désactiver » / « Réactiver » (un compte désactivé est refusé à la connexion), « Nommer administrateur », « Fermer les sessions », quota propre (« Enregistrer le quota »), « Réinitialiser le mot de passe » (qui désactive aussi la double authentification du compte). Un administrateur ne peut pas supprimer le compte d’un autre.
- **Serveurs** : liste et suppression d’un serveur. **Signalements de l’instance** : tous les signalements, de tous les serveurs.
- **Vue d’ensemble** : comptes, serveurs, messages, disque ; la mémoire du processus n’est lue que sous Linux (`/proc/self/status`), elle affiche « non disponible » ailleurs.

Les limites de débit sont fixes dans le code (par compte et par adresse du client). Les seaux par adresse et les compteurs par action vivent en mémoire et repartent à zéro au redémarrage (les garder en base coûterait une écriture SQLite par requête sur la carte SD). Depuis J15, les compteurs d’authentification sont en base et survivent au redémarrage : depuis J47d, 5 échecs de connexion sur un compte, tous appareils inconnus et toutes adresses confondus, ferment ce compte aux appareils inconnus pour 30 secondes, durée doublée à chaque nouvel échec jusqu’à 15 minutes, même au bon mot de passe ; un appareil déjà connu a son propre compteur et n’est donc pas gêné par un inconnu ; s’y ajoute la limite de connexion par adresse (30 puis une toutes les 10 secondes, une adresse IPv6 publique comptant pour tout son /64, une adresse privée comme celles de Tailscale pour elle seule), 10 échecs du second facteur par 15 minutes et par compte (celui-ci refuse même un bon code tant qu’il est plein : seul qui connaît déjà le mot de passe peut le remplir, et le titulaire doit alors en changer), et 30 inscriptions ouvertes par heure pour toute l’instance dont 10 au plus par réseau public (les 256 adresses d’un même bloc en IPv4, un /48 en IPv6 ; un réseau privé n’a pas cette part), pour qu’un seul réseau ne prenne pas toutes les places (une inscription sur invitation échappe aux deux ; si ce plafond se remplit de façon anormale, passez en mode « sur invitation »). Derrière un proxy, l’adresse du client n’est lue dans `X-Forwarded-For` que si le proxy est sur la boucle locale ou dans `RCORD_TRUSTED_PROXIES`, et qu’il présente `RCORD_PROXY_SECRET`.

## 9. Sauvegarde

```bash
rcord-cli admin backup
```

La commande (ou « Créer une sauvegarde » dans le panneau, ou `POST /api/v1/admin/backup`) écrit un dossier `<RCORD_DATA_DIR>/backups/rcord-<AAAAMMJJ-HHMMSSmmm>/` avec `rcord.db` (copie cohérente par `VACUUM INTO`), `files.tar` (pièces jointes et avatars) et `manifest.json` (date, version du schéma, nombre de fichiers). Elle affiche `<dossier> <octets de la base> <fichiers> <octets de l’archive>`. Elle exige une base sur fichier et peut tourner serveur en marche ; la copie de la base précède l’archive, si bien qu’un fichier ajouté ou supprimé entre les deux peut manquer ou être en trop.

Sur le Pi (jamais exécuté) : `rcord-backup.timer` lance chaque jour `/opt/rcord/backup.sh`, qui appelle `rcord-cli admin backup`, vérifie le dossier produit, garde les `RCORD_BACKUP_KEEP` plus récents (7 dans l’unité) et peut copier le dossier dans `RCORD_BACKUP_COPY_TO`. À la main : `sudo systemctl start rcord-backup.service`. Les dossiers vont dans `/var/lib/rcord/backups/`. Copiez-les hors du Pi : une sauvegarde sur la même carte ou le même disque ne protège pas d’une panne. Les sauvegardes faites avant la mise à jour R2 peuvent contenir des notes de rappel posées sur des messages secrets : la section 13 dit lesquelles supprimer, et quand.

Les secrets de double authentification ne sont pas enregistrés en clair : la base, donc aussi chaque sauvegarde, ne contient que leur version chiffrée en AES-256-GCM par une clé dérivée de `RCORD_TOTP_SECRET` (ou de `RCORD_VOICE_TOKEN_SECRET` si `RCORD_TOTP_SECRET` est vide, voir section 4). Cette clé n’est jamais copiée dans les sauvegardes : gardez `RCORD_TOTP_SECRET` à part, hors du Pi (gestionnaire de mots de passe par exemple), séparément des dossiers de sauvegarde. Sans la même valeur, une base restaurée ne peut plus déchiffrer ces secrets et la double authentification de ses comptes ne fonctionne plus. Protégez quand même les sauvegardes comme la base : elles en contiennent tout le reste, pièces jointes comprises.

## 10. Restauration

Le serveur doit être arrêté. La restauration remplace la base (et retire ses fichiers `-wal` et `-shm`) et les fichiers stockés ; elle refuse une sauvegarde d’un schéma plus récent que le binaire.

```bash
rcord-cli admin restore <dossier de sauvegarde> --yes
```

Sans `--yes`, la commande refuse et rappelle d’arrêter `rcord-server`. Elle affiche `<base restaurée> <fichiers> <version du schéma>`, puis, s’il y en avait, le nombre de salons publics sur le web qu’elle a fermés : une restauration n’en rouvre jamais aucun. Si la sauvegarde contenait votre accord pour un service d’IA extérieur, elle le retire aussi et l’écrit : l’IA reste en pause jusqu’à ce que vous l’acceptiez de nouveau dans le Panneau Admin. Si un serveur résumait ses salons 18+, elle éteint ce réglage, supprime ces résumés et l’écrit aussi. Elle retire enfin tous les accès donnés à des sites par « Se connecter avec rcord » et en écrit le nombre (section 29).

Sur le Pi (jamais exécuté) : `sudo /opt/rcord/restore.sh /var/lib/rcord/backups/rcord-<horodatage> --yes` arrête `rcord-server`, restaure sous l’utilisateur `rcord`, puis redémarre le service ; il reste arrêté si la restauration échoue. Le dossier doit être lisible par l’utilisateur `rcord`.

## 11. Purge

La purge tourne toutes les 30 minutes dans le serveur ; on peut la lancer par « Purger les données expirées », `POST /api/v1/admin/purge` ou :

```bash
rcord-cli admin purge
```

Elle supprime les sessions expirées ou révoquées, les envois jamais rattachés à un message après la durée de conservation réglée, et les fichiers que la base ne référence plus ou les envois interrompus vieux de plus d’une heure. Elle applique aussi les durées de conservation des messages, des fichiers et du journal d’audit quand elles sont réglées (section 8), par lots de 500 lignes. Depuis J18, elle retire aussi les aperçus de liens résolus depuis plus de 7 jours et leurs miniatures. Depuis J19, elle efface les marques du mode lent vieilles de plus de 6 heures (sans compteur dans le rapport). Depuis J20, elle supprime de même les événements de serveur finis depuis plus de 30 jours. `rcord-cli admin purge` affiche les sept compteurs sur une ligne (`expired_sessions=… orphan_uploads=… stray_files=… expired_messages=… expired_attachments=… expired_audit_entries=… expired_link_previews=…`), comme la réponse de `POST /api/v1/admin/purge`. Depuis J9, la purge lancée par le serveur (minuteur ou panneau) retire aussitôt les messages expirés des écrans connectés (`MESSAGE_DELETE_BULK`) ; celle de `rcord-cli`, qui travaille directement sur la base, ne prévient pas les clients, qui verront la disparition au prochain chargement. Après chaque purge périodique, le serveur rend à SQLite la mémoire de cache des connexions libres (`PRAGMA shrink_memory`).

## 12. Supervision

- `GET /health` répond `ok`.
- `GET /metrics` expose au format Prometheus `http_requests_total`, `ws_connections_active`, `messages_dispatched_total`, `voice_join_total`, `gateway_sessions_lagged_total` et `gateway_heartbeat_timeouts_total`. Depuis J15, il exige toujours `Authorization: Bearer` avec `RCORD_METRICS_TOKEN` ou le jeton de session d’un administrateur de l’instance, boucle locale comprise (401 sinon, 403 pour un compte ordinaire) : un Prometheus local interroge `http://127.0.0.1:8080/metrics` avec `bearer_token`. Le `Caddyfile` fourni répond toujours 404 : un Prometheus distant passe par un autre bloc HTTPS de Caddy avec le jeton (le port du serveur ne répond pas en clair à une autre machine depuis J15). Aucun tableau de bord Grafana n’est fourni.
- État du SFU : `rcord-voice status`, lancé avec la même configuration que le SFU (`RCORD_VOICE_CONTROL_BIND`, `RCORD_VOICE_TOKEN_SECRET`) et `RUST_LOG=off`, interroge le SFU en marche et affiche en JSON ses salons, participants, débits estimés et compteurs vidéo. Le SFU écrit aussi un journal de charge toutes les 60 secondes.
- Journaux : chemins masqués (segment après `invites` et, depuis J17, après `invite`, chaînes de requête remplacées par `[REDACTED]`), aucun corps de requête, jeton, mot de passe ni adresse IP. En `RUST_LOG=debug`, sqlx journalise le texte des requêtes SQL, sans les valeurs. Les journaux d’accès de Caddy, eux, ne masquent rien : s’ils sont activés, ils contiennent les codes des liens `/invite/<code>` ouverts.
- Liens d’invitation (J17) : un lien `https://<votre nom>/invite/<code>` affiche le nom du serveur, son icône, sa bannière, le nom de qui invite et deux compteurs (membres, en ligne) à quiconque le détient, sans compte (`GET /api/v1/invites/{code}`, 40 lectures d’un coup puis une toutes les 2 secondes par adresse). Le code (16 caractères hexadécimaux tirés au hasard) est le seul secret : un lien se révoque dans les paramètres du serveur, section « Invitations ». Le `Caddyfile` fourni réécrit `/invite/*` vers `index.html` ; quand `rcord-server` sert lui-même l’interface (`RCORD_UI_DIR`), la page porte en plus des balises Open Graph au nom du serveur.

## 13. Mises à jour et migrations

Relancez `deploy-pi.sh` (ou recompilez et remplacez les binaires). Au démarrage, `rcord-server` applique les migrations en attente ; avant, il copie une base sur fichier par `VACUUM INTO` dans `backups/pre-migration-<ancienne>-to-<nouvelle>-<horodatage>.db`, à côté de la base. Rien n’est copié pour une base neuve ou déjà à jour. La migration `0012` (jalon J6) supprime toutes les sessions, autrefois stockées en clair : chacun se reconnecte une fois. Les migrations publiées ne sont jamais modifiées.

La migration `0021` (jalon J19) ajoute aux salons le sujet, le mode lent et la limite vocale, tous neutres pour les salons existants. Elle change aussi une règle sans toucher aux données : les réglages de permissions d’une catégorie s’appliquent désormais à ses salons. Un serveur dont une catégorie portait déjà des réglages (par exemple « Voir les salons » refusé au rôle de base) voit donc ses salons en hériter dès la mise à jour ; un salon qui doit rester ouvert reçoit un réglage propre qui l’autorise. Rien ne change pour les serveurs dont seuls les salons étaient réglés.

La migration `0022` (jalon J20) ajoute les fils de discussion, les événements de serveur, les notes privées, la gestion des groupes de messages privés, les réglages de confidentialité et les rôles mentionnables, sans changer le comportement de l’existant : chaque compte garde « membres de mes serveurs et amis » pour les messages privés et « tout le monde » pour les demandes d’ami, et chaque rôle reste mentionnable. Deux points à connaître : un groupe créé avant la mise à jour n’a pas de créateur enregistré, donc personne ne peut y retirer un membre (chacun peut le quitter) ; un membre qui choisit « Tout le monde » pour ses messages privés peut être contacté par n’importe quel compte de l’instance, même sans serveur ni ami commun. Les icônes de groupe vont dans le dossier `avatars`, comme les icônes de serveur, et entrent donc dans les sauvegardes.

La migration `0049` (jalon J51d-1) ajoute la marque du compte officiel (`users.is_official`), les refus du bot officiel par serveur (`official_bot_optouts`), les fiches et boutons des messages privés de robots (`dm_message_app_data`) et le contexte des commandes (`application_commands.contexts`, `guild` pour toutes les commandes existantes). Rien ne change pour les comptes, les MP et les commandes existants. Au premier démarrage qui suit, `rcord-server` crée l’application « Nex » et l’ajoute à tous les serveurs (section 19) : si vous faisiez déjà tourner Nex à la main, lisez la section 19 **avant** la mise à jour.

La migration `0070` ajoute une table vide, `voice_departures`, et ne change rien d’autre. Elle retient qui vient de quitter un salon vocal ou d’en être exclu, avec l’heure et rien de plus, pour qu’un appareil coupé à ce moment-là ne ramène pas la personne après un redémarrage du serveur. Chaque ligne est effacée dès que la personne revient d’un clic, sinon au bout de 5 minutes ; le serveur arrêté, elle attend le démarrage suivant. Une sauvegarde prise dans cet intervalle garde une copie de la ligne, comme du reste de la base.

La migration `0073` (R2) remplace cette table par `voice_places` : une ligne par personne assise en vocal ou coupée depuis moins de 5 minutes, avec son appareil et son salon ou son appel, sans heure ni historique. Elle permet à chacun de revenir seul après un redémarrage du serveur, et à personne d’autre. La base, et donc une sauvegarde, dit ainsi qui est en vocal, où et depuis quel appareil au moment de la copie. **Au premier démarrage après cette mise à jour, chaque personne en vocal doit cliquer pour rentrer, une fois** : la table part vide.

La migration `0087` (J66b) ajoute la permission « Utiliser des applications externes ». Elle dit si la réponse d’une application personnelle est visible de tous ; sans elle, la personne qui l’a lancée est seule à la voir.

- `@everyone` la reçoit dans chaque serveur où il peut écrire, comme sur Discord. Un serveur où `@everyone` n’écrit pas ne la reçoit pas.
- **Un salon déjà fermé aux robots le reste.** Quand un réglage de salon refusait « Voir le salon » ou « Envoyer des messages » à un robot, ou à un rôle porté par un robot, la migration y refuse aussi cette permission à `@everyone`.
- **Un salon fermé à « Tout le monde » l’est aussi aux applications personnelles.** La migration `0088` (J66b) refuse cette permission à `@everyone` dans chaque salon et chaque catégorie, quel qu’en soit le genre, où le réglage de `@everyone` refuse déjà « Voir le salon » ou « Envoyer des messages » : salons privés, salons d’équipe, salons en lecture seule. Les membres qui y ont accès s’y servent de leurs applications, mais sont seuls à voir la réponse (un administrateur garde tous les droits). Une équipe rouvre un salon dans *Modifier le salon → Permissions* : autorisez la permission à « Tout le monde » ou à un rôle. Si elle l’avait déjà autorisée depuis `0087`, ce choix est gardé.
- Ces deux migrations ne regardent que les salons présents le jour de la mise à jour. **Un salon privé créé ensuite suit les réglages habituels** : la permission y est ouverte à ceux qui la tiennent de leur rôle, tant que personne ne la refuse dans ce salon.
- Aucune application existante ne devient personnelle : son auteur doit le choisir dans le portail.
- Pour la couper partout sur un serveur : *Paramètres du serveur → Rôles → Tout le monde* (le rôle `@everyone`), puis désactiver « Utiliser des applications externes ». Pour un seul salon : *Modifier le salon → Permissions*. Le journal d’audit nomme les permissions ajoutées et retirées.

La migration `0074` (R2) vide le texte des résumés de salon déjà périmés et le videra désormais dès qu’un message résumé est modifié, supprimé ou purgé.

### Notes de rappel posées sur des messages secrets : effacement définitif

Avant R2, un rappel posé sur un message d’une conversation secrète pouvait porter une note, écrite en clair dans la base. Le serveur refuse désormais ces notes. Au premier démarrage après la mise à jour, il efface celles qui existent. Le rappel lui-même reste, avec sa date ; toutes les autres notes restent. **Cet effacement est sans retour : faites une sauvegarde avant la mise à jour.**

Déroulement :

1. Le serveur retire les notes, réécrit tout le fichier de la base (`VACUUM`) et vide son journal (`rcord.db-wal`), pour que le texte ne soit plus lisible dans les octets de ces fichiers, notes de rappels déjà supprimés comprises.
2. Il ne répond qu’une fois cela fini. Mesuré sur un ordinateur de bureau : 3,2 secondes pour une base de 400 Mo. Raspberry Pi 4 : environ 20 à 40 secondes pour 400 Mo sur un SSD, une à deux minutes sur une carte SD (calculé, non mesuré). `rcord-server.service` n’a pas de délai de démarrage : systemd ne coupe pas cette étape.
3. Place libre nécessaire : une fois la taille de `rcord.db` pour la copie faite avant la migration et une fois pour la réécriture, dans `/var/lib/rcord`, plus une fois dans `/var/tmp`. Sur un seul disque, comptez trois fois la taille de la base. En Docker, les trois sont dans le volume `rcord-data` : `/tmp` y est en mémoire, et `SQLITE_TMPDIR` envoie la copie de travail sur le volume (réglé dans `docker-compose.yml`, jamais essayé).
4. Coupure de courant, disque plein ou base occupée : rien n’est perdu, le serveur fonctionne, écrit `are not erased yet` et recommence au démarrage suivant.
5. Quand c’est fini, il écrit une seule fois dans son journal `the notes of the reminders set on secret messages are gone from the database file`. Pour la retrouver : `sudo journalctl -u rcord-server | grep "secret messages"`.

**Les sauvegardes faites avant cette ligne contiennent encore ces notes.** Le serveur n’en supprime aucune. Quand vous avez vérifié pendant un ou deux jours que tout marche, faites une sauvegarde neuve (`sudo systemctl start rcord-backup.service`), puis supprimez les anciennes :

| Où | Quoi |
| --- | --- |
| `/var/lib/rcord/backups/pre-migration-<ancienne>-to-<nouvelle>-<horodatage>.db` | copies faites toutes seules avant chaque migration ; elles ne sont jamais supprimées toutes seules |
| `/var/lib/rcord/backups/rcord-<horodatage>/` | sauvegardes de `backup.sh`, de `rcord-backup.timer` (3 h 30, les 7 dernières gardées) et de « Créer une sauvegarde » |
| le dossier de `RCORD_BACKUP_COPY_TO`, s’il est réglé dans `/etc/rcord/rcord.env` | copies des mêmes dossiers |
| vos propres copies : autre ordinateur, clé USB, image de la carte SD | à supprimer à la main |

```bash
sudo ls -l --time-style=full-iso /var/lib/rcord/backups
sudo grep RCORD_BACKUP_COPY_TO /etc/rcord/rcord.env
sudo rm /var/lib/rcord/backups/pre-migration-<ancienne>-to-<nouvelle>-<horodatage>.db
sudo rm -r /var/lib/rcord/backups/rcord-<horodatage>
```

Comparez l’heure de chaque copie à celle de la ligne du journal et supprimez-les une par une : gardez toujours au moins une sauvegarde plus récente que cette ligne.

- **Remettre une ancienne sauvegarde fait revenir ces notes.** Le serveur les efface de nouveau, seul, au démarrage suivant. `rcord-cli` applique les migrations mais ne fait pas cet effacement : c’est `rcord-server` qui s’en charge.
- **Limite des supports.** Une carte SD ou un SSD peut garder d’anciens blocs hors de portée du système après une réécriture. Seul l’effacement complet du support, ou un disque chiffré dès le départ, les met hors d’atteinte.
- **Après la mise à jour**, une note ordinaire ou un message supprimé n’est plus lisible par rcord, mais son texte peut rester dans une partie libre du fichier de la base jusqu’à ce que SQLite réutilise cette place. C’était déjà le cas avant.

## 14. Dépannage

| Symptôme | Cause probable |
| --- | --- |
| La voix reste « connexion… » ou échoue, alors que le texte marche | le SFU annonce une adresse injoignable : réglez `RCORD_VOICE_PUBLIC_ADDR` sur l’IP publique (ou l’IP du réseau local en essai), jamais `127.0.0.1` pour un navigateur ; ouvrez le port média UDP sur la box et le pare-feu |
| Rien ne passe sur certains réseaux (entreprise, école) | l’UDP est bloqué : sans TURN, le navigateur bascule seul sur le relais WebSocket du serveur (« Relais serveur » dans le dock) ; avec un coturn joignable en `turns:` sur le port 443 (section 17), la voix et la vidéo passent par lui et l’onglet « Connexion » du dock affiche « via TURN (TLS) ». Si rien ne bascule, il manque WebCodecs au navigateur (essayez Chrome ou Edge récents) |
| Tous les salons passent en « pair-à-pair » | le serveur ne joint pas le SFU : `RCORD_VOICE_CONTROL_ADDR`, `RCORD_VOICE_CONTROL_BIND` ou `RCORD_VOICE_TOKEN_SECRET` diffèrent, ou le secret est vide ; un salon basculé reste en pair-à-pair jusqu’à ce qu’il soit vide |
| Le SFU paraît injoignable avec `RCORD_VOICE_CONTROL_ADDR=localhost:50001` | le nom est résolu à chaque connexion et `localhost` peut donner `::1` d’abord ; préférez `127.0.0.1:50001` |
| Les images et fichiers anciens ne s’ouvrent plus après un redémarrage | `RCORD_ATTACHMENT_URL_SECRET` est vide : l’interface redemande des liens, mais fixez un secret en production |
| L’interface refuse l’API (CORS) | ajoutez l’origine exacte de l’interface à `RCORD_ALLOWED_ORIGINS` ; l’application de bureau n’a pas besoin d’y figurer |
| Toutes les requêtes semblent venir de la même adresse (429), journal « X-Forwarded-For and X-Forwarded-Proto were ignored » | le proxy n’est pas déclaré (ajoutez-le à `RCORD_TRUSTED_PROXIES`) ou n’envoie pas le bon `X-Rcord-Proxy-Secret` : comparez `RCORD_PROXY_SECRET` et la ligne `header_up` du `Caddyfile` installé |
| Le serveur refuse de démarrer | une variable est mal écrite (le message nomme la variable et sa règle) ; depuis J15 aussi : une origine `http://` distante dans `RCORD_ALLOWED_ORIGINS`, ou des secrets TOTP en base sans `RCORD_TOTP_SECRET` ni `RCORD_VOICE_TOKEN_SECRET` |
| 403 `{"code":40030}` (« only answers over HTTPS ») | la requête arrive en HTTP clair d’une autre machine : passez par l’adresse `https://` de Caddy ; derrière un proxy, vérifiez qu’il est dans `RCORD_TRUSTED_PROXIES`, qu’il transmet `X-Forwarded-Proto: https` et le secret du proxy |
| L’application ou l’interface refuse l’adresse du serveur | elle est en `http://` vers une autre machine que `localhost` ou `127.0.0.1` : utilisez l’adresse `https://` (section 6.3) |
| « Trop de tentatives sur ce compte » à la connexion | 5 échecs récents ou plus depuis des appareils inconnus : connectez-vous depuis un appareil où vous l’avez déjà fait, ou attendez la fin du délai (30 secondes à 15 minutes) ; un administrateur peut réinitialiser le mot de passe |
| `rcord-cli admin backup` échoue sur une base en mémoire | la sauvegarde exige une `DATABASE_URL` sur fichier |

## 15. Performances

Les mesures réelles (latences REST et gateway, recherche, mémoire, CPU du SFU, taille des binaires et du paquet de l’interface), leur matériel et leurs commandes sont dans `docs/benchmarks.md`. Elles ont été faites sur le poste de développement Windows : aucune ne vaut pour le Raspberry Pi 4, où elles restent à refaire avec `rcord-loadtest`.

Le serveur lit les 128 premiers Mio du fichier de la base par projection mémoire (`mmap_size`, fixé dans le code). La mémoire résidente de `rcord-server` inclut donc les pages de la base qu’il a parcourues : c’est du cache de fichier que le système reprend au besoin, pas de la mémoire privée.

## 16. Connexions vérifiées (J46b, J49, J57)

Les connexions de profil remplacent les « comptes liés » saisis à la main de J36 (la migration `0043` efface ces anciennes lignes, jamais vérifiées). Chaque connexion est prouvée par le service lui-même. Chaque fournisseur s’active seul, par ses variables : sans elles, il n’apparaît pas dans la grille « Ajouter une connexion » et le démarrage n’est jamais bloqué. Quand aucun n’est actif, Paramètres → Connexions affiche une note discrète qui renvoie à l’administrateur.

- **GitHub** (OAuth 2.0, PKCE `S256`), **Spotify** (OAuth 2.0, PKCE `S256`, sans secret client) et **Twitch** (OAuth 2.0, secret client, PKCE `S256` depuis J57) : déclarez une application chez le fournisseur avec l’adresse de retour `https://<hôte>/api/v1/connections/<github|spotify|twitch>/callback`, puis posez `RCORD_PUBLIC_URL`, `RCORD_OAUTH_ENC_KEY` et les identifiants (section 4). Portées demandées : aucune pour GitHub et Twitch (profil public), `user-read-private user-read-currently-playing` pour Spotify (abonnement Premium, abonnés et titre en cours si l’utilisateur l’affiche comme statut).
- **Steam** (OpenID 2.0) : `RCORD_PUBLIC_URL` et `RCORD_OAUTH_STEAM_CLIENT_SECRET` (clé Web API). Le serveur revérifie chaque assertion auprès de Steam (`check_authentication`) et n’accepte que l’adresse de retour exacte du flux.
- **Riot Games** (Riot Sign On, OAuth 2.0 avec PKCE `S256`, J49) : `RCORD_PUBLIC_URL`, `RCORD_OAUTH_ENC_KEY`, `RCORD_OAUTH_RIOT_CLIENT_ID`, `RCORD_OAUTH_RIOT_CLIENT_SECRET` et, au besoin, `RCORD_OAUTH_RIOT_REGION` (section 4). Portées demandées : `openid offline_access`. Le compte vérifié est lu par `/riot/account/v1/accounts/me` : le `puuid` sert d’identifiant, le profil affiche le Riot ID exact `gameName#tagLine` sans lien. Livré **désactivé** : sans identifiants, Riot Games n’est pas proposé.
- **YouTube, Reddit, Epic Games, Battle.net, Roblox, X, TikTok et AniList** (OAuth 2.0 avec PKCE, J57) et **Bluesky** (OAuth d’ATProto avec PAR, PKCE et DPoP, J57) : prérequis et démarches en section 16.2.
- **Domaine** : aucune clé ; il faut un résolveur DNS (`/etc/resolv.conf` sur le Pi, `RCORD_DNS_RESOLVER` ailleurs). Le serveur lit `_rcord.<domaine>` en TXT (par une connexion TCP au résolveur, bien plus difficile à falsifier qu’un datagramme, et en UDP seulement s’il n’en accepte pas) ou `https://<domaine>/.well-known/rcord-verification.txt`, n’ouvre de connexion que vers des adresses publiques résolues par lui (jamais la boucle locale, le réseau privé ni les métadonnées cloud), en https sur le port 443, 5 s et 4 Kio au plus.

### 16.1 Obtenir l’accès Riot Sign On (J49)

RSO n’est ouvert qu’aux développeurs qui détiennent une clé d’API de niveau production (« Production Level API Key », d’après la section « RSO Integration » de developer.riotgames.com) : une clé de développement ou personnelle ne donne pas accès à `auth.riotgames.com`. Démarche (les intitulés exacts du portail sont à confirmer au moment de la demande) :

1. Sur developer.riotgames.com, enregistrez l’instance comme produit et demandez une clé de production : décrivez l’usage (afficher sur le profil rcord un Riot ID prouvé par Riot) et donnez une politique de confidentialité (la page « Confidentialité & Données » de l’instance, `GET /api/v1/instance/privacy`, convient).
2. Demandez l’intégration Riot Sign On pour ce produit : seule une application approuvée par Riot reçoit un identifiant client RSO et son secret.
3. Faites enregistrer l’adresse de retour exacte `https://<hôte>/api/v1/connections/riot/callback` (même origine que `RCORD_PUBLIC_URL`) et l’authentification du client par « Client Secret Basic » (rcord envoie `client_id:client_secret` en HTTP Basic au point `https://auth.riotgames.com/token`) ; rcord demande les portées `openid` et `offline_access`.
4. Posez `RCORD_OAUTH_RIOT_CLIENT_ID`, `RCORD_OAUTH_RIOT_CLIENT_SECRET` et `RCORD_OAUTH_RIOT_REGION` (grappe la plus proche du serveur : `europe`, `americas` ou `asia` ; les comptes sont identiques dans toutes) dans `/etc/rcord/rcord.env`, puis redémarrez : le journal doit lister `riot` dans `available=`.
5. Essayez avec un vrai compte Riot : Paramètres → Connexions → Riot Games, puis « Actualiser » après un changement de Riot ID. **Non essayé à ce jour** : le flux n’a tourné que contre un faux serveur RSO local (e2e `e2e_j46b_oauth_connections`, scénario Chrome J49).

### 16.2 Fournisseurs ajoutés en J57 : prérequis réels (décembre 2026)

Pour tous : l’adresse de retour à déclarer chez le fournisseur est exactement `https://<hôte>/api/v1/connections/<fournisseur>/callback`, avec `<fournisseur>` parmi `youtube`, `reddit`, `epic`, `battlenet`, `roblox`, `x`, `tiktok`, `anilist` (même origine que `RCORD_PUBLIC_URL`). Posez les variables de la section 4 dans `/etc/rcord/rcord.env`, redémarrez, puis vérifiez que le journal liste le fournisseur dans `available=`. **Aucun de ces fournisseurs n’a été essayé contre un vrai compte** : ils n’ont tourné que contre des faux serveurs locaux (e2e `e2e_j57_extended_connections`, scénario Chrome J57).

| Fournisseur | Où créer l’application | Ce qu’il faut savoir en 2026 | Affiché sur le profil |
| --- | --- | --- | --- |
| YouTube | console.cloud.google.com : projet, **YouTube Data API v3 activée**, écran de consentement, identifiant OAuth « Application Web » | `youtube.readonly` est une portée sensible : tant que l’application est « En test », seuls les testeurs déclarés peuvent se connecter et le jeton de rafraîchissement expire au bout de 7 jours ; pour tous les comptes, il faut la vérification de Google. Un compte Google sans chaîne est refusé proprement (« Aucun profil YouTube à relier ») | titre de la chaîne, lien `https://www.youtube.com/channel/<id>`, abonnés si la chaîne les montre |
| Bluesky | rien à créer : l’identifiant client est l’adresse de `client-metadata.json` servie par rcord | `RCORD_OAUTH_BLUESKY_ENABLED=true`, `RCORD_OAUTH_ENC_KEY` et un `RCORD_PUBLIC_URL` en `https://`, **joignable depuis Internet** sur le port 443 sans numéro de port : le serveur d’autorisation de Bluesky télécharge lui-même `https://<hôte>/api/connections/bluesky/client-metadata.json` (une instance limitée au tailnet ne convient pas) | `@pseudo.bsky.social`, lien `https://bsky.app/profile/<pseudo>` ; l’identifiant gardé est le DID |
| Reddit | reddit.com/prefs/apps, type « web app » | depuis fin 2025, Reddit soumet l’accès à son API à une demande approuvée ; posez `RCORD_OAUTH_REDDIT_USERNAME` pour un User-Agent conforme (`web:rcord:<version> (by /u/<nom>)`) | `u/<nom>`, lien `https://www.reddit.com/user/<nom>` |
| Epic Games | dev.epicgames.com/portal : produit, client « Epic Account Services », politique `basic_profile` | tant que la revue de marque d’Epic n’est pas passée, seuls les membres de votre organisation Epic peuvent se connecter | `displayName`, sans lien (Epic n’a pas de profil public) |
| Battle.net | develop.battle.net (compte avec authentificateur) | pas de revue ; `RCORD_OAUTH_BATTLENET_REGION` (`eu`, `us`, `apac`) est gardée mais toutes passent par `oauth.battle.net` ; Battle.net ne documente pas de révocation : retirez l’accès dans votre compte Battle.net | BattleTag complet `Nom#1234`, sans lien |
| Roblox | create.roblox.com → OAuth 2.0 Apps | identité vérifiée du créateur ; avant la revue de Roblox, l’application est limitée à un petit nombre d’utilisateurs (10 au moment de l’écriture) | `preferred_username` (sinon `nickname`), lien `https://www.roblox.com/users/<id>/profile` |
| X | developer.x.com : projet, application, OAuth 2.0 « Web App » (client confidentiel) | l’offre d’accès à l’API X a changé plusieurs fois (offre gratuite limitée puis paiement à l’usage) : vérifiez que la vôtre autorise `GET /2/users/me` ; rcord ne l’appelle qu’à la liaison et à « Actualiser ». Portées `users.read tweet.read offline.access` (X exige `tweet.read` avec `users.read`) | `@<nom>`, lien `https://x.com/<nom>`, abonnés |
| TikTok | developers.tiktok.com : application, produit Login Kit (web) | une application n’est ouverte au public qu’après la revue de TikTok ; avant, seuls les comptes de test du bac à sable peuvent se connecter. Variable `RCORD_OAUTH_TIKTOK_CLIENT_KEY` (et non `CLIENT_ID`) | `display_name`, sans lien |
| AniList | anilist.co/settings/developer | pas de revue ; jeton valable un an, sans renouvellement ni révocation : après un an, « Actualiser » répond `40095` et il faut relier le compte | nom, lien `https://anilist.co/user/<nom>` |

Chaque connexion a deux interrupteurs : « Afficher sur mon profil » et « Afficher les détails sur mon profil » (abonnés, date d’inscription). « Actualiser » relit le nom, le pseudo, le BattleTag et les détails publics chez le fournisseur (6 fois par minute au plus).

### 16.3 Fournisseurs non proposés : Instagram et Crunchyroll

- **Instagram** : Meta a fermé l’API Instagram Basic Display le 4 décembre 2024, seule API qui permettait à un compte personnel de prouver son identité. Ce qui reste (API Instagram avec connexion Instagram ou Facebook) ne s’ouvre qu’aux comptes professionnels et créateurs, avec revue de Meta : rcord ne propose donc pas Instagram.
- **Crunchyroll** : aucune API publique ni OAuth ouverte aux tiers. AniList, ouvert et sans revue, le remplace pour l’anime.

Sécurité (depuis J57, SEC-024 et SEC-055 de `docs/audit-securite.md` corrigés) :

- **Liaison au navigateur** : sur le web, `POST …/authorize` pose lui-même le cookie de liaison `HttpOnly; SameSite=Lax` (`Secure` en https, chemin `/api/v1/connections/`) et renvoie directement l’adresse du fournisseur : aucun ticket ni lien transférable dans l’URL, la page de départ de J46b n’existe plus. Une page de retour ouverte sans ce cookie refuse le flux (« autre navigateur »).
- **Application de bureau** : son navigateur système n’a pas le cookie ; la page de retour affiche alors un code de 24 caractères (10 minutes, usage unique) que l’utilisateur colle dans rcord. `POST /users/@me/connections/complete` n’accepte ce code qu’avec la session du compte qui a lancé le flux ; un code présenté par un autre compte est brûlé.
- **`state`** : aléatoire, signé (HMAC-SHA256), 10 minutes, consommé atomiquement à la première lecture (valide ou non) ; PKCE `S256` pour tous les fournisseurs OAuth 2.0 (TikTok reçoit le défi en hexadécimal, comme il l’exige) ; `redirect_uri` tirée de `RCORD_PUBLIC_URL` seulement.
- **Chiffrement au repos** : jetons d’accès, de rafraîchissement et clé privée DPoP de Bluesky scellés en AES-256-GCM avec des données associées propres à l’utilisateur, au fournisseur, à la colonne (`access`, `refresh`, `dpop`) et au compte externe ; un chiffré déplacé d’une colonne à l’autre ne s’ouvre plus. Les jetons de J46b (`enc1:`) sont rescellés au démarrage. Aucun jeton n’est renvoyé par l’API, journalisé ni exporté.
- **SSRF** : toute requête vers un fournisseur ou vers l’infrastructure Bluesky (DID, PDS, serveur d’autorisation) part en https sur le port 443, vers des adresses toutes publiques résolues par le serveur et épinglées, sans suivre de redirection, avec des délais courts.
- **Déconnexion** : rcord révoque d’abord le jeton chez le fournisseur quand celui-ci le permet (GitHub, Twitch, YouTube, Reddit, Epic, Roblox, X, TikTok, Bluesky), sans bloquer en cas d’échec, puis efface la ligne.

Débits : 10 lancements par 10 minutes et par compte, 10 codes de bureau par 10 minutes, 30 pages de retour puis une toutes les 5 s par adresse, 10 vérifications de domaine par 10 minutes, 6 actualisations par minute ; 20 connexions par compte dont 5 domaines.

Exploitation :

- Le journal de démarrage écrit `verified account connections available=… unavailable=…` et un avertissement par prérequis manquant.
- Changer `RCORD_OAUTH_ENC_KEY` rend illisibles les jetons déjà enregistrés : « Actualiser » répond alors `40095` et l’utilisateur doit relier son compte. Une restauration de sauvegarde exige la même clé.
- « Afficher Spotify comme statut » interroge Spotify toutes les 30 s pour au plus 200 utilisateurs connectés.
- Déconnecter un compte dans rcord révoque le jeton chez le fournisseur quand c’est possible, puis efface la connexion et ses jetons. Spotify, Riot Games, Battle.net et AniList n’ont pas de révocation utilisable : l’utilisateur retire l’autorisation dans les réglages de son compte chez eux.
- Depuis J57, une connexion ne se termine que dans le navigateur qui l’a lancée, ou par le code affiché à l’application de bureau du même compte (SEC-024 corrigé). Les flux de J46b encore en attente lors de la mise à jour sont effacés par la migration `0058` : il suffit de relancer la connexion.

## 17. Relais TURN auto-hébergé (J48)

Sans TURN, deux navigateurs qui ne se joignent pas directement (UDP bloqué, NAT strict) passent par le relais WebSocket de `rcord-server` : la voix tient, mais le média est relayé en clair par le serveur, sauf dans un appel « Chiffré (expérimental) », dont il ne relaie que des trames qu’il ne peut pas lire. Un serveur TURN comme coturn ajoute un chemin WebRTC qui garde le chiffrement DTLS-SRTP de saut en saut et traverse aussi les réseaux stricts, en UDP, en TCP ou en TLS sur le port 443.

### Configuration de coturn

Dans `/etc/turnserver.conf` (Debian : `sudo apt install coturn`, puis `TURNSERVER_ENABLED=1` dans `/etc/default/coturn`) :

```
listening-port=3478
tls-listening-port=5349
fingerprint
use-auth-secret
static-auth-secret=<le même secret que RCORD_TURN_SECRET>
realm=chat.example.org
cert=/etc/coturn/tls/fullchain.pem
pkey=/etc/coturn/tls/privkey.pem
no-cli
no-multicast-peers
denied-peer-ip=0.0.0.0-0.255.255.255
denied-peer-ip=10.0.0.0-10.255.255.255
denied-peer-ip=100.64.0.0-100.127.255.255
denied-peer-ip=127.0.0.0-127.255.255.255
denied-peer-ip=169.254.0.0-169.254.255.255
denied-peer-ip=172.16.0.0-172.31.255.255
denied-peer-ip=192.0.0.0-192.0.0.255
denied-peer-ip=192.168.0.0-192.168.255.255
denied-peer-ip=198.18.0.0-198.19.255.255
denied-peer-ip=240.0.0.0-255.255.255.255
denied-peer-ip=::1
denied-peer-ip=::ffff:0.0.0.0-::ffff:255.255.255.255
denied-peer-ip=64:ff9b::-64:ff9b::ffff:ffff
denied-peer-ip=fc00::-fdff:ffff:ffff:ffff:ffff:ffff:ffff:ffff
denied-peer-ip=fe80::-febf:ffff:ffff:ffff:ffff:ffff:ffff:ffff
allowed-peer-ip=<adresse annoncée par le SFU (RCORD_VOICE_PUBLIC_ADDR)>
total-quota=100
user-quota=12
```

Puis, dans `/etc/rcord/rcord.env` :

```
RCORD_TURN_URLS=turn:chat.example.org:3478?transport=udp,turns:chat.example.org:5349?transport=tcp
RCORD_TURN_SECRET=<openssl rand -hex 32, recopié dans static-auth-secret>
RCORD_TURN_TTL_SECS=86400
```

Ouvrez 3478 (UDP et TCP), 5349 (TCP) et la plage de relais de coturn (`min-port`/`max-port`, 49152-65535 par défaut, UDP) sur le pare-feu. Pour les réseaux qui ne laissent sortir que le 443, faites écouter coturn en TLS sur une seconde adresse IP au port 443 (Caddy garde le 443 de la première) et ajoutez `turns:turn.example.org:443?transport=tcp`.

### Fonctionnement et sécurité

- Le secret partagé ne quitte jamais le serveur. À chaque `POST /voice/join`, rcord renvoie `turn: { urls, username, credential, ttl_secs, expires_at }` : `username` vaut `<expiration Unix>:<identifiant du compte>` et `credential` `base64(HMAC-SHA1(secret, username))`, le schéma « REST API » de coturn (`use-auth-secret`). coturn refuse tout identifiant expiré ou forgé.
- Les `denied-peer-ip` empêchent qu’un client se serve de coturn pour joindre votre réseau privé, la machine elle-même (boucle locale, y compris par une adresse IPv4 écrite en IPv6), l’adresse de métadonnées `169.254.169.254` des hébergeurs ou un réseau IPv6 local ; gardez toute la liste même si votre version de coturn refuse déjà la boucle locale par défaut. `allowed-peer-ip` rouvre la seule adresse du SFU (utile quand elle est privée, par exemple une IP Tailscale en `100.64.0.0/10`), pour qu’un navigateur derrière un réseau strict joigne le SFU par TURN.
- Si TURN est absent, mal configuré ou injoignable, rien ne change pour l’utilisateur : le client laisse 8 s à WebRTC (4 s sans TURN), puis bascule sur le relais WebSocket du serveur.
- L’onglet « Connexion » du dock affiche « via TURN (UDP|TCP|TLS) » quand la liaison passe par le relais TURN.

## 18. Pièces jointes chiffrées, sauvegarde de clés, onboarding, anti-raid et GIF (J48)

- **Conversations secrètes** : les fichiers sont chiffrés sur l’appareil (AES-256-GCM, clé et IV propres à chaque fichier, transmis dans le message chiffré) avant l’envoi. Le serveur ne voit ni le nom, ni le type, ni le contenu : il stocke un blob `encrypted.bin`, servi en `application/octet-stream` avec `Content-Disposition: attachment`, `nosniff` et une CSP `sandbox`, sans miniature. Ces blobs comptent dans les quotas et la taille maximale habituels (100 Mio au plus côté client).
- **Sauvegarde de clés** : Paramètres → « Chiffrement de bout en bout » télécharge un fichier chiffré par la phrase de passe de l’utilisateur (PBKDF2-SHA256 à 600 000 itérations, AES-256-GCM) qui contient la clé privée, les clés des correspondants et les décisions de confiance. Le serveur ne reçoit jamais ce fichier ; une phrase de passe perdue le rend inutilisable.
- **Accueil (onboarding)** : Paramètres du serveur → « Accueil ». Les rôles proposés ne peuvent donner que l’accès à des salons (aucune permission de modération ou d’administration, même par un réglage de salon, `40103`), ni être gérés par un robot (`40097`), ni dépasser le rôle le plus haut de l’administrateur qui enregistre. Chaque réponse est revérifiée contre cet administrateur : s’il perd ses droits, les rôles ne sont plus attribués.
- **AutoMod** : deux déclencheurs. « Rafales de messages identiques » compare les messages récents d’un auteur sur tout le serveur (empreinte normalisée, trigrammes, seuil de ressemblance) ; « Vague d’arrivées » compte les arrivées par invitation ou par Découvrir (jamais les robots) et ouvre un confinement : invitations suspendues (`40101`), nouveaux arrivants en attente (`40102`, lecture seule), alerte dans un salon de logs. Le confinement se lève seul à son échéance ou par « Lever le confinement » (`DELETE /guilds/{id}/automod/raid`). Le suivi des rafales et des arrivées vit en mémoire : un redémarrage le remet à zéro, pas les confinements en cours.
- **Bibliothèque GIF** : les GIF et WebP animés importés vont dans `<RCORD_DATA_DIR>/emojis/` (`gl_<id>_gif`, `gl_<id>_webp`), sont sauvegardés, purgés et comptés dans le quota de leur auteur, et effacés avec son compte. Un administrateur de l’instance peut retirer n’importe quel GIF de la bibliothèque.

## 19. Nex, bot officiel de l’instance (J51d-1, J51d-2, J51e, J51e-2)

Nex est le bot officiel de l’instance. Depuis J51d-2, il fait seul l’absence, les statistiques, le résumé, l’IA locale, les minuteurs et les rappels datés (`/remind`) ; le client ne garde que ses commandes intégrées (`/status`, `/note`, `/password`, `/diagnostics`, `/shrug`…). Fiches de parité : `docs/parite/echo-vers-nex.md` et `docs/parite/commandes-natives.md` ; comptes rendus : `docs/etat/j51d-1-nex-officiel.md` et `docs/etat/j51d-2-retrait-echo.md`.

### Ce que fait `rcord-server` au démarrage

1. **Désignation** : sans bot désigné, il crée l’application « Nex » (propriétaire : le compte système), son compte robot avec ses intents, et la désigne (`official_bot_application_id` dans les réglages de l’instance). `RCORD_OFFICIAL_BOT_PROVISION=0` l’en empêche ; après `rcord-cli admin official-bot clear`, il ne recrée rien.
2. **Jeton** : stocké haché dans la base ; en clair, seulement dans `<RCORD_DATA_DIR>/official-bot/token` (fichier `0600`, dossier `0750` sous Unix, remplacé d’un bloc). Il n’apparaît dans aucun argument ni aucun journal, et le dossier de données n’est jamais committé. Les sauvegardes (`rcord-cli admin backup`) ne copient pas le dossier `official-bot` : après une restauration, `rcord-server` refait de lui-même le jeton de l’application qu’il a créée (fichier absent ou périmé) ; pour une application désignée par `set`, lancez `rcord-cli admin official-bot rotate-token`.
3. **Serveurs** : Nex est ajouté à chaque serveur, existant ou nouveau, avec un rôle à son nom : voir les salons, écrire, joindre des fichiers, réagir, jamais administrateur. Le propriétaire peut relever ce rôle (un redémarrage ne le rabaisse pas). Un serveur qui expulse, bannit ou désinstalle Nex ne le revoit plus de lui-même ; le réinstaller par son lien lève ce refus.
4. **Lancement** (`RCORD_OFFICIAL_BOT_AUTOSTART`, actif par défaut) : une fois l’écoute ouverte, il lance Nex (`bots/nex-rcord` ou `RCORD_NEX_DIR`, Python de `NEX_PYTHON`, puis `.venv`, puis `python3`, puis `python`), lui passe `RCORD_URL` et `RCORD_BOT_TOKEN` par l’environnement seulement, le relance après un arrêt inattendu (1 s, puis le double, 5 min au plus) et l’arrête avec lui. Sans Python 3.11 ou sans le dossier de Nex, le serveur démarre quand même et l’écrit dans son journal (`the server runs without its official bot`).

Nex porte le badge **OFFICIEL**. Il est le seul robot qui peut envoyer des fiches, des boutons et des fichiers en message privé et y recevoir des commandes ; les autres robots gardent les règles de J50a et J50b.

### Sous Windows et en développement

`tools/scripts/run-local.ps1` prépare l’environnement de Nex (`bots/nex-rcord/run-nex.ps1 -Prepare` : `.venv`, SDK du dépôt, dépendances de `pyproject.toml`, puis la liste « Outils de Nex : ») puis lance `rcord-server`, qui lance Nex. Ses données vont dans `data/nex`, son journal dans `data/nex-logs`. `-NoNex` lance l’instance sans Nex ; `-Check` attend aussi que Nex ait synchronisé ses commandes.

### Sur le Pi (systemd)

`rcord-server.service` garde `RCORD_OFFICIAL_BOT_AUTOSTART=0` : c’est `nex-rcord.service` qui fait tourner Nex, avec son utilisateur et ses limites. `deploy-pi.sh` l’installe et le met à jour (section 6.2) ; détail et installation à la main dans `bots/nex-rcord/README.md`, section 4. Dans `/etc/nex-rcord/nex.env`, laissez `NEX_TOKEN` vide et mettez `NEX_INSTANCE_URL=http://127.0.0.1:8080`. L’unité reçoit le jeton par `LoadCredential=` : systemd lit `/var/lib/rcord/official-bot/token` et l’expose au seul service, l’utilisateur `nex` n’a aucun droit sur `/var/lib/rcord`.

- Au tout premier démarrage, le jeton n’existe pas encore quand `nex-rcord.service` démarre : l’unité échoue, puis réessaie 30 s plus tard, quand `rcord-server` l’a écrit.
- Ne pas faire tourner Nex sur une instance : `sudo systemctl mask nex-rcord` (ou ne pas installer l’unité) ; ajoutez `RCORD_OFFICIAL_BOT_PROVISION=0` dans `/etc/rcord/rcord.env` pour ne pas créer l’application.
- Jamais essayé sur un Pi.

### Dépendances de Nex et musique en ligne (J51e)

Depuis J51e, Nex a trois dépendances Python obligatoires, listées dans `bots/nex-rcord/pyproject.toml` : `yt-dlp`, `Pillow` et `tzdata`. Depuis J51e-2, elles s’installent seules :

- **Sous Windows** : `run-nex.ps1` (donc `run-local.ps1`) les installe dans `bots/nex-rcord/.venv` au premier lancement et les réinstalle dès que `pyproject.toml` change. Hors ligne, un `.venv` à jour démarre sans rien télécharger ; si la mise à jour échoue alors que les trois modules sont là, le script garde les versions en place, l’écrit en jaune et réessaie au lancement suivant. `-NoNex` ne touche pas à l’environnement de Nex.
- **Sur le Pi** : `deploy-pi.sh` emporte Nex, et `install-pi.sh` crée `/opt/nex-rcord/venv`, y installe les trois paquets quand `pyproject.toml` a changé ou qu’un module manque, copie `nex_rcord` et le SDK `rcord_bot` dans `/opt/nex-rcord`, puis installe l’unité (section 6.2 ; détail dans `bots/nex-rcord/README.md`, section 4). Hors ligne, il garde les versions en place si elles sont complètes. Reste à faire une fois, à la main :

```sh
sudo apt install python3-venv ffmpeg fonts-noto-cjk fonts-noto-color-emoji
```

- **Vérifier** : `python -m nex_rcord doctor` (dans `bots/nex-rcord` avec son `.venv`, ou sur le Pi `cd /opt/nex-rcord && sudo -u nex env NEX_YTDLP_JS=aucun venv/bin/python -m nex_rcord doctor`) affiche la version de `yt-dlp`, de `Pillow`, de `tzdata` et de ffmpeg, et l’état du moteur JavaScript ; code 1 s’il manque un paquet. Les deux scripts d’installation l’affichent à chaque passage. Dans rcord, `/config diagnostic` donne la même chose dans le champ « Chaîne média et outils », avec la commande d’installation de ce qui manque.
- **Moteur JavaScript** : sur le Pi, il est désactivé (`NEX_YTDLP_JS=aucun` dans l’unité) et le diagnostic le dit comme un état normal ; ailleurs, le diagnostic signale un moteur absent, parce que certains titres de YouTube peuvent alors manquer.
- **Messages de `/music play` et `/music search`** : un membre lit toujours la cause et le remède (ffmpeg absent, `yt-dlp` absent ou coupé, moteur JavaScript requis mais absent ou désactivé, `yt-dlp` dépassé), en français ou en anglais ; la fin de la sortie de `yt-dlp` va dans le journal de Nex, jamais dans le salon.

- **Ce que cela ouvre** : `/music play` cherche un nom sur YouTube et lit les liens YouTube, SoundCloud et Bandcamp. Nex sort donc vers ces sites en HTTPS (port 443) ; aucun port entrant de plus. Pour l’interdire : `NEX_YTDLP=aucun` dans `/etc/nex-rcord/nex.env`.
- **Garde-fous** : `yt-dlp` tourne sans interpréteur de commandes, en liste d’arguments, extracteurs limités ; les adresses privées, locales et de métadonnées sont refusées à chaque redirection ; un titre est plafonné à `NEX_MUSIC_MAX_MINUTES` (180 par défaut), une playlist à 50 titres, deux extractions à la fois.
- **Limites de l’unité** : `MemoryHigh=384M`, `MemoryMax=512M`, `TasksMax=128`, `NEX_YTDLP_JS=aucun` (le moteur JavaScript est incompatible avec `MemoryDenyWriteExecute=true` ; détail dans le README de Nex, « Limites de l’unité et ffmpeg »).
- **À tenir à jour** : YouTube change souvent. Si la musique en ligne cesse de marcher (`/music play` parle alors d’un `yt-dlp` dépassé), mettez-le à jour : `sudo /opt/nex-rcord/venv/bin/python -m pip install --upgrade yt-dlp`, puis `sudo systemctl restart nex-rcord`.
- **Vocaux temporaires** : le rôle de départ de Nex n’est pas élargi. Dès qu’un serveur règle un salon hub, Nex a besoin de **Gérer les salons**, **Gérer les permissions** et **Déplacer des membres** ; `/config diagnostic` nomme ce qui manque, sur le serveur ou sur la catégorie du hub, et un refus (403) à la création prévient le membre par MP, le salon du journal du staff (une fois par heure) et le journal de Nex. Sans hub, rien n’est demandé.
- **Volume** : la migration v10 de la base de Nex (précédée de sa sauvegarde) double le volume enregistré de chaque serveur, pour que 100 % soit le niveau d’origine ; rien ne change à l’oreille.
- **Compteur « en ligne »** : `GET /guilds/{id}/counts` donne à tout membre d’un serveur, robot compris, le nombre de membres et le nombre de membres connectés non invisibles, sans aucune identité.
- **Activité pour `{game}`** : `GET /guilds/{id}/members/{user_id}/activities` rend à un membre du serveur, et parmi les robots au seul bot officiel, l’activité qu’une personne partage sur les serveurs (rien si elle est invisible ou ne la partage pas ; 403 pour tout autre robot). Nex ne s’en sert que pour nommer un salon vocal temporaire dont le modèle contient `{game}` : retirez `{game}` du modèle pour qu’il ne la lise jamais.
- Jamais essayé sur un Pi : ni la musique en ligne, ni le rendu des cartes, ni la tenue en mémoire sous ces limites.

### `rcord-cli admin official-bot`

| Commande | Effet |
| --- | --- |
| `show` | état en JSON : désignation, application, compte robot, présence du fichier de jeton (jamais son contenu) |
| `set <application_id>` | désigne une application active existante ; le badge passe à son robot |
| `clear` | retire la désignation et le badge ; `rcord-server` ne recrée plus Nex de lui-même |
| `rotate-token` | nouveau jeton, haché en base et réécrit dans le fichier ; relancez ensuite `rcord-server` (ou `nex-rcord.service`) |

Ces commandes ouvrent la base directement et marchent serveur arrêté.

### Vous faisiez déjà tourner Nex à la main

L’ancien `rcord-cli` ne connaît pas `official-bot`, et `deploy-pi.sh` redémarre `rcord-server` aussitôt installé : la désignation se fait donc après la mise à jour, le provisionnement coupé entre-temps pour qu’aucun second Nex ne soit créé.

1. **Avant la mise à jour**, ajoutez `RCORD_OFFICIAL_BOT_PROVISION=0` à `/etc/rcord/rcord.env` (sous Windows, à l’environnement de `rcord-server`). Si l’instance avait des absences ou du temps vocal à reprendre, prenez aussi une sauvegarde avec le `rcord-cli` **encore installé** (section « Retrait des tables d’Echo » ci-dessous) : la mise à jour les supprime.
2. Mettez à jour (`deploy-pi.sh`). Désignez votre application Nex avec le nouveau CLI, puis écrivez son jeton dans le dossier de données ; l’ancien jeton cesse de marcher :

   ```bash
   sudo bash -c 'set -a; . /etc/rcord/rcord.env; set +a; runuser -u rcord -- /opt/rcord/rcord-cli admin official-bot set <application_id>'
   sudo bash -c 'set -a; . /etc/rcord/rcord.env; set +a; runuser -u rcord -- /opt/rcord/rcord-cli admin official-bot rotate-token'
   ```

   `<application_id>` est l’identifiant de l’application Nex (Portail Développeur).
3. Retirez `RCORD_OFFICIAL_BOT_PROVISION=0`. Dans `/etc/nex-rcord/nex.env` (ou `bots/nex-rcord/.env`), videz `NEX_TOKEN` et mettez `NEX_INSTANCE_URL=http://127.0.0.1:8080` ; réinstallez le SDK du dépôt dans l’environnement de Nex et remplacez l’unité par celle de ce jalon (README de Nex, section 4).
4. `sudo systemctl daemon-reload`, puis `sudo systemctl restart rcord-server` : Nex suit. Sous Windows, arrêtez l’ancien `run-nex.ps1` : `run-local.ps1` lance Nex. Un même jeton ne tourne qu’une fois (Nex s’arrête avec le code 3).

Les données de Nex (`nex.db`) sont gardées ; Nex les migre en v9 au démarrage, après une copie.

5. Reprenez les absences et le temps vocal depuis la sauvegarde de l’étape 1 (section suivante).

### Retrait des tables d’Echo (J51d-2) et reprise dans Nex

La migration `0050` supprime les tables `user_afk`, `user_afk_mentions` et `user_voice_stats`, rend leur présence d’avant aux comptes encore absents et renomme les clés de l’IA locale (`instance_ai_*`, valeurs gardées) ; la description de l’application de Nex perd le mot « compagnon » (« aide, absences, minuteurs, modération et outils du serveur »). Avant de l’appliquer, `rcord-server` copie la base dans `backups/pre-migration-0049-to-0050-<horodatage>.db`, à côté de `rcord.db` (`/var/lib/rcord/backups/` sur le Pi). Cette copie, ou une sauvegarde prise **avant** la mise à jour, est la seule source de `migrate-echo` : la base en service n’a plus ces tables.

Attention : toute commande du **nouveau** `rcord-cli` qui ouvre la base, `admin backup` compris, applique d’abord les migrations. Une sauvegarde prise après la mise à jour n’a donc plus les tables d’Echo ; prenez-la avec le binaire encore installé, ou servez-vous de la copie automatique.

Sous systemd (Pi) :

1. Avant `deploy-pi.sh`, avec le `rcord-cli` encore installé :

   ```bash
   sudo bash -c 'set -a; . /etc/rcord/rcord.env; set +a; runuser -u rcord -- /opt/rcord/rcord-cli admin backup'
   ```

   La commande affiche le dossier de la sauvegarde (`/var/lib/rcord/backups/rcord-<horodatage>`). `set -a` charge `DATABASE_URL` depuis `/etc/rcord/rcord.env` : sans elle, le CLI ouvrirait une autre base.
2. Mettez à jour (`deploy-pi.sh`). Au démarrage, `rcord-server` copie la base, applique `0050` et l’écrit dans son journal (`database saved before applying migrations`).
3. Importez dans Nex, puis supprimez la copie confiée à `nex` (elle contient les empreintes des sessions et des jetons) :

   ```bash
   sudo install -m 600 -o nex -g nex /var/lib/rcord/backups/rcord-<horodatage>/rcord.db /var/lib/nex-rcord/echo-source.db
   sudo systemctl stop nex-rcord
   sudo runuser -u nex -- bash -c 'cd /opt/nex-rcord && venv/bin/python -m nex_rcord migrate-echo --source /var/lib/nex-rcord/echo-source.db --data-dir /var/lib/nex-rcord'
   sudo rm /var/lib/nex-rcord/echo-source.db
   sudo systemctl start nex-rcord
   ```

   Sans sauvegarde à l’étape 1, remplacez la source par la copie automatique : `/var/lib/rcord/backups/pre-migration-0049-to-0050-<horodatage>.db`.

Sous Windows, en développement : la copie automatique est dans `data\backups\` ; donnez toujours `DATABASE_URL` explicitement à une commande `rcord-cli`, sinon elle ouvre et migre `data\rcord.db`.

`python -m nex_rcord migrate-echo --source <copie> [--data-dir <dossier de Nex>]` copie dans Nex les absences en cours, leurs mentions de salon et le temps vocal des 35 derniers jours, en lisant la copie en lecture seule. Une seconde exécution ne copie rien ; une base déjà migrée est refusée (code 2) avec un message qui demande la copie d’avant la mise à jour. Minuteurs et taux de change restés dans les navigateurs ne sont pas repris : le client les efface à son premier lancement, `/timer` et `/rate definir` les recréent dans Nex. Détail et codes de sortie : `bots/nex-rcord/README.md`, section « Reprendre les données d’Echo ». Jamais essayée sur une base de production.

### IA de `/ask` et `/recap ia`

L’IA locale se règle dans le Panneau Admin (« IA locale de l’instance ») ou par `rcord-cli admin instance-ai --enabled true --endpoint <adresse> --model <modèle>` (nommée `admin companion-ai` avant J51d-2). Nex lit ce réglage (`GET /official-bot/ai`, jamais de clé) et appelle le service avec la bibliothèque standard Python, avec la même règle que l’instance : seule une adresse locale ou privée est acceptée (nom résolu puis épinglé, aucune redirection), 15 s et 64 Kio au plus. Sans IA réglée, `/ask` l’explique et `/config diagnostic` le signale. Depuis J65b, si ce moteur transmet à un service extérieur, `/ask` et `/recap ia` restent en pause jusqu’à votre accord dans le Panneau Admin (section 28) ; ensuite, le pied de chaque réponse dit que la question ou les messages résumés ont quitté l’instance.

**IA externe (option, J51e-2).** Par défaut, `/ask` n’utilise que l’IA de l’instance ci-dessus. Vous pouvez autoriser à la place un fournisseur externe compatible OpenAI pour `/ask` seulement, par l’environnement de Nex (pas par le Panneau Admin : la clé ne passe ni par la base de rcord ni par son API) :

```sh
NEX_AI_EXTERNAL_URL=https://api.mistral.ai/v1/chat/completions
NEX_AI_EXTERNAL_MODEL=mistral-small-latest
NEX_AI_EXTERNAL_KEY=<clé>
```

- **Où** : `/etc/nex-rcord/nex.env` sur le Pi (`0600 root`), sinon `bots/nex-rcord/.env` ou l’environnement de `rcord-server`, qui transmet à Nex les variables `NEX_*` sauf `NEX_TOKEN`. Les trois réglages vont ensemble ; `NEX_AI_EXTERNAL_KEY_FILE=<fichier>` remplace la clé en clair (sous systemd : `LoadCredential=`, exemple dans le README de Nex). Redémarrez Nex ; un réglage refusé l’arrête avec le code 2 et un message sans la clé.
- **Fournisseurs** : OpenAI (`https://api.openai.com/v1/chat/completions`), Mistral (`https://api.mistral.ai/v1/chat/completions`), Anthropic par sa couche de compatibilité OpenAI (`https://api.anthropic.com/v1/chat/completions`), ou tout point d’accès au même format. Nex envoie `model`, `messages`, `max_tokens` (700) et `stream: false`, sans température. Donnez l’adresse entière : une adresse qui s’arrête à `/v1` est appelée telle quelle. Pour Anthropic : cette couche est présentée par sa documentation comme un moyen de tester et de comparer, pas comme une solution de production ; une clé rattachée à toute l’organisation exige un en-tête `anthropic-workspace-id` que Nex n’envoie pas (prenez une clé d’un espace de travail) ; les modèles récents raisonnent par défaut, ce qui entame les 700 jetons.
- **Règles appliquées** : `https://` et certificat vérifié, obligatoires ; seule l’adresse réglée ici est appelée, jamais une adresse fournie par un membre ; toutes les adresses du nom doivent être publiques, ce qui refuse les adresses privées, locales, link-local et de métadonnées (`169.254.169.254`), puis la connexion est épinglée sur l’adresse vérifiée, sans redirection ; 30 s au plus pour l’échange entier, 64 Kio de réponse au plus. La clé ne part que dans l’en-tête `Authorization: Bearer` : jamais dans un argument de commande, un journal, un message d’erreur ni `/config diagnostic`, qui affiche seulement l’hôte et le modèle.
- **Ce que voient les membres** : chaque réponse dit « Réponse d’une IA externe (hôte), choisie par l’administrateur : votre question a quitté l’instance. » Seule la question part (1 000 caractères au plus), sans pseudo ni identifiant. `/recap ia` reste local : les messages d’un salon ne sont jamais envoyés à un fournisseur. Prévenez vos membres et vérifiez les conditions du fournisseur avant d’activer l’option.
- **Revenir en arrière** : retirez les trois variables et redémarrez Nex.
- Jamais essayée contre un vrai fournisseur : les tests passent par un faux serveur local (refus de TLS non vérifié, en-tête, 401, 403, 429, délai, taille).

## 20. Activités et applications embarquées (J52)

Les activités natives (tableau blanc, Watch Together, puis les mini-jeux) ne demandent aucun réglage : elles se lancent depuis la barre vocale, le « + » du compositeur ou le panneau Activités. Les sessions vivent en mémoire : un redémarrage de `rcord-server` les ferme.

### Approuver une application tierce

Un développeur déclare son application dans Paramètres → Développeur → son application → onglet « Activité » (adresse d’entrée en `https://`, description, nombre de joueurs). Elle reste invisible tant que vous ne l’avez pas approuvée.

1. Panneau Admin → « Applications embarquées (activités) » : la liste montre le nom, le propriétaire, l’adresse exacte et l’état (en attente, approuvée, refusée).
2. Ouvrez l’adresse dans un onglet à part et vérifiez à qui elle appartient : une application approuvée s’affiche chez vos membres, voit le pseudo et l’avatar des participants de ses sessions et leur adresse IP, comme tout site visité.
3. « Approuver » demande votre confirmation sudo. L’origine `https://` exacte rejoint alors la directive `frame-src` de la CSP ; la liste « Origines autorisées » en bas du panneau montre ce qui est servi.
4. « Refuser » écarte une demande en attente ; « Révoquer » retire l’origine d’une application approuvée et ferme aussitôt ses sessions. Si le développeur change l’adresse, l’application repasse en attente.

Les membres dont rcord était déjà ouvert au moment de l’approbation voient « Rechargez rcord pour ouvrir cette application » : la page garde la politique reçue à son chargement.

Les applications embarquées s’ouvrent dans le client web seulement. `rcord.exe` garde une CSP figée et affiche « Disponible dans le client web » ; les activités natives y marchent.

### Derrière Caddy

La CSP dynamique est posée par `rcord-server`. Deux réglages vont ensemble depuis J52 :

- `RCORD_UI_DIR=/opt/rcord/ui` dans l’environnement de `rcord-server` (déjà dans `deploy/systemd/rcord-server.service`) : le serveur sert `index.html` avec la politique à jour ;
- le `Caddyfile` fourni sert lui-même les fichiers statiques (`/assets/…`) et transmet les documents de l’interface à `rcord-server` ; si celui-ci répond 404 (pas de `RCORD_UI_DIR`), Caddy sert `index.html` avec sa politique statique, sans application tierce.

Après une mise à jour depuis une version antérieure : copiez le nouveau `Caddyfile`, rechargez Caddy (`sudo systemctl reload caddy`), redémarrez `rcord-server`, puis vérifiez :

```sh
curl -sI https://votre-instance.example/ | grep -i content-security-policy
```

La ligne doit lister `frame-src https://www.youtube-nocookie.com 'self'` suivi des origines approuvées. Depuis J59-HS-b, `curl -sI https://votre-instance.example/plugin-sandbox` doit répondre 200 avec une CSP qui commence par `default-src 'none'` et finit par `sandbox allow-scripts` ; une réponse 404 ou la CSP de l’interface signifie que l’ancien `Caddyfile` est encore chargé, et aucun plugin JavaScript ne démarre (état « En attente » dans l’onglet des plugins).

### Mini-jeux en solo, bots d’échecs et Stockfish (J53b)

Chaque mini-jeu se joue seul : Puissance 4 et les échecs contre un bot, Sketch & Guess en entraînement chronométré, le Quiz à son rythme. Les bots de Puissance 4 (Facile à Maître) et les bots d’échecs 400 et 800 Elo sont calculés par `rcord-server` lui-même. Les niveaux 1350, 1500, 1800, 2000 et 2400 Elo demandent Stockfish, un moteur libre (GPLv3) que rcord lance comme un programme séparé, sans l’embarquer.

Installation :

- sur le Pi, `install-pi.sh` installe le paquet `stockfish` s’il manque (`apt-get install stockfish`) et ne s’arrête pas si l’installation échoue ; il affiche le binaire retenu ;
- ailleurs, installez une version récente de Stockfish, puis mettez-le dans le `PATH` ou posez `RCORD_STOCKFISH_PATH` (sous Windows : chemin complet de `stockfish.exe`) ; `tools/scripts/run-local.ps1 -Check` indique s’il le trouve.

Au démarrage, `rcord-server` vérifie que le binaire parle UCI et lit la plage d’Elo qu’il accepte (`UCI_Elo`). Le journal indique `stockfish answers: chess bots from 1350 Elo and game reviews use it` (ou l’avertissement `this chess engine has no UCI_LimitStrength or UCI_Elo option: stockfish levels stay disabled, game reviews still use it` pour un moteur sans limite de force), ou la raison de l’échec. Sans Stockfish, ces niveaux restent visibles mais grisés avec « Nécessite Stockfish sur le serveur » ; un niveau hors de la plage du moteur installé est marqué « Hors de la plage du moteur installé ».

Limites appliquées à chaque calcul :

- `Threads 1` et `Hash 16` (Mo), `UCI_LimitStrength` et `UCI_Elo` bornés par le moteur ;
- `movetime` de 500 ms sans pendule ; avec une pendule, le trentième du temps restant, entre 50 et 500 ms ;
- deux calculs de bots au plus en même temps sur l’instance ; un coup qui attend plus de 6 s une place, ou un moteur qui ne répond pas dans le délai, compte comme un échec : le bot réessaie une fois, puis la partie est annulée sur « le moteur du bot n’a pas répondu », sans carte de score ;
- chaque calcul de bot lance son propre processus Stockfish, fermé à la fin du calcul et tué s’il dépasse son délai (temps de réflexion plus 4 s) ;
- Stockfish ne reçoit que la position en notation FEN calculée par rcord, jamais un pseudo ni un message ; chaque coup proposé est revérifié avant d’être joué.

Bilan de partie (J58-HS-b) : à la fin d’une partie d’échecs archivée, un joueur ou un membre qui voit le salon peut demander un bilan (précision, classification de chaque coup, explications, PGN annoté). Il est calculé une fois, enregistré dans `chess_game_reviews`, puis relu depuis SQLite sans relancer Stockfish. Garde-fous :

- `RCORD_CHESS_REVIEW_CONCURRENCY` bilans au plus en même temps (1 par défaut), chacun avec un seul processus Stockfish gardé le temps de la partie (`Threads 1`, `Hash 16`, `MultiPV 3`) ; s’ajoute donc aux deux calculs de bots ;
- les bots en partie passent d’abord : avant chaque position, le bilan attend que plus aucun bot ne calcule (5 s au plus) ;
- profondeur `RCORD_CHESS_REVIEW_DEPTH` et temps `RCORD_CHESS_REVIEW_MOVETIME_MS` par demi-coup, 300 demi-coups analysés au plus par partie ; deux demandes pour la même partie partagent le même calcul ; 10 lancements par personne et par 10 minutes ;
- un moteur qui ne répond pas est relancé une fois, puis le bilan passe en échec (`engine_failed`) ; à l’arrêt du service, le calcul en cours s’arrête en moins de 3 s et les bilans non terminés sont marqués interrompus (`interrupted`), relançables au redémarrage ;
- sans Stockfish, le bilan reste disponible sans évaluation (`engine_unavailable`) : ouverture, matériel, phases et PGN.

Le service `rcord-server` est limité à 1 Go de mémoire (`MemoryMax`), processus Stockfish compris.

Les quiz importés par un hôte et les mots personnalisés de Sketch & Guess restent en mémoire, le temps de la session : ils ne sont jamais écrits sur disque. Les banques intégrées (`data/games/sketch_fr.json`, 300 mots et plus, et `data/games/trivia_fr.json`, 150 questions) sont compilées dans `rcord-server`.

## 21. E-mail, passkeys et connexion par QR Code (J55)

### E-mail sortant

L’e-mail est facultatif. Sans `RCORD_SMTP_HOST`, l’instance ne demande ni ne garde aucune adresse ; la réinitialisation d’un mot de passe passe alors par le Panneau Admin (fiche du membre, « Réinitialiser le mot de passe »).

Pour l’activer, passez par un relais d’envoi authentifié sur le port 587 (STARTTLS) ou 465 (TLS) : celui de votre fournisseur d’accès ou de messagerie, ou un service d’envoi transactionnel. N’envoyez jamais directement sur le port 25 depuis une adresse IP résidentielle ou depuis le Pi : ces adresses figurent sur les listes de blocage, la plupart des fournisseurs ferment ce port, et vos e-mails finiraient en indésirables. rcord refuse d’ailleurs `RCORD_SMTP_PORT=25` au démarrage.

Sur le domaine de `RCORD_SMTP_FROM`, publiez :

- **SPF** : un enregistrement TXT qui autorise le relais (`v=spf1 include:<domaine du relais> -all`, selon la documentation du relais) ;
- **DKIM** : la clé publique fournie par le relais, qui signe vos envois ;
- **DMARC** : un enregistrement TXT `_dmarc` (`v=DMARC1; p=quarantine; rua=mailto:postmaster@<votre domaine>`), à durcir en `p=reject` une fois les rapports propres.

Tous les liens des e-mails (confirmation d’adresse, réinitialisation) sont construits à partir de `RCORD_PUBLIC_URL`, jamais de l’en-tête `Host` d’une requête. Le jeton voyage dans le fragment (`#token=…`), qui n’atteint ni le serveur ni ses journaux ; la page n’agit qu’après un clic, jamais à l’ouverture du lien. Les adresses et les jetons ne sont jamais écrits dans les journaux : un envoi raté laisse seulement `an e-mail could not be delivered` et la catégorie de l’erreur.

### Passkeys (WebAuthn)

Les passkeys exigent une adresse publique fixe. L’identifiant de la partie de confiance (RP ID) est l’hôte de `RCORD_PUBLIC_URL` (`https://chat.exemple.fr` donne `chat.exemple.fr`) ; les origines admises sont `https://<RCORD_PUBLIC_HOST>` et l’origine exacte de `RCORD_PUBLIC_URL`. Changer d’hôte plus tard rend inutilisables toutes les passkeys déjà enregistrées : choisissez-le une fois pour toutes.

- Une adresse IP dans `RCORD_PUBLIC_URL` désactive les passkeys (WebAuthn ne les admet pas) ; `tools/scripts/run-local.ps1` pose `http://127.0.0.1:<port>`, donc pas de passkey en développement sauf avec `RCORD_PUBLIC_URL=http://localhost:<port>` et une page ouverte sur `localhost`.
- Sans `RCORD_PUBLIC_URL`, hors production, l’instance accepte `localhost` sur tout port, pour le développement seulement.
- Dans `rcord.exe`, les passkeys passent par Windows Hello (`webauthn.dll`) ; l’application refuse toute demande dont le RP ID ne couvre pas l’hôte du serveur connecté.

Une passkey vérifiée connecte seule, sans mot de passe ni code TOTP ; elle sert aussi à confirmer une action sensible. Dix passkeys au plus par compte. Une réinitialisation de mot de passe ne retire ni la double authentification ni les passkeys.

### Connexion par QR Code

Le QR Code de l’écran de connexion vaut 2 minutes et ne contient qu’un jeton de 256 bits ; le secret qui récupère la session reste dans la page qui l’a affiché. Seules des empreintes SHA-256 sont en base. L’approbation se fait depuis Paramètres → Appareils d’un appareil déjà connecté, avec l’avertissement contre l’hameçonnage, et laisse une alerte de sécurité dans le compte système.

## 22. Résumés de conversations, groupes inactifs et alertes de connexion (J58c)

### Résumés de conversations

Les résumés « Sujets récents » utilisent l’IA de l’instance, la même que `/ask` de Nex (section 19). Sans elle, les serveurs voient l’option grisée avec son explication et rien n’est envoyé nulle part.

1. Réglez l’IA dans le Panneau Admin (« IA locale de l’instance » : adresse, modèle, puis « Activer l’IA de l’instance (/ask, /recap et résumés) ») ou par `rcord-cli admin instance-ai --enabled true --endpoint http://<machine>:11434 --model <modèle>`.
2. Les propriétaires et gestionnaires de chaque serveur activent ensuite « Résumés de conversations » dans Paramètres du serveur → Vue d’ensemble (`MANAGE_GUILD`). Un salon peut en être exclu par « Résumer ce salon » dans ses paramètres ; les salons Spoiler, les fils, les messages privés et les conversations secrètes ne sont jamais résumés. L’extrait d’une alerte AutoMod publiée dans un salon résumé n’est jamais envoyé à l’IA.

**Salons 18+ : exclus au départ.** Leur texte n’est pas envoyé à l’IA tant que l’équipe du serveur n’a pas coché « Résumer aussi les salons 18+ » dans le même écran. Ce réglage est éteint partout, y compris sur les serveurs qui utilisaient déjà les résumés.

- **À la mise à jour, les résumés déjà écrits des salons 18+ sont supprimés**, même si vous cochez la case ensuite : seuls les messages écrits après sont résumés.
- Décocher la case, ou marquer un salon 18+ sans elle, supprime aussi ses résumés ; l’écran le dit avant.
- Restaurer une sauvegarde remet la case à « éteint » et supprime les résumés qu’elle avait permis ; `rcord-cli` l’écrit à la fin. Les autres résumés restent.
- Un compte protégé ne voit ni la case ni sa ligne du journal d’audit, même s’il gère le serveur.
- `/recap ia` de Nex n’envoie jamais les messages d’un salon 18+ à l’IA, case cochée ou non.
- Un salon qui n’est plus 18+ garde son passé pour lui : ni les résumés ni `/recap ia` n’envoient à l’IA ce qui y a été écrit avant.
- Pour un salon démarqué avant la version de la base `0085`, rcord reprend cette date dans le journal d’audit du serveur (version `0089`). **Si le journal ne contient plus ce changement**, parce qu’il a été purgé ou que le serveur vient d’une sauvegarde sans lui, rcord ne peut pas savoir que le salon était 18+ : son passé n’est pas protégé. Dans ce cas, marquez le salon 18+, puis démarquez-le : tout ce qui a été écrit jusque-là est alors tenu à l’écart de l’IA.

**L’IA peut tourner sur une autre machine que le Pi.** Un Raspberry Pi 4 fait tourner rcord sans difficulté mais n’a pas la puissance d’un modèle de langage utile. Installez plutôt Ollama, llama.cpp (`llama-server`), LM Studio ou vLLM sur un PC du réseau local doté d’une carte graphique, et donnez son adresse privée à rcord (`http://192.168.1.20:11434` par exemple). Le serveur appelle `<adresse>/v1/chat/completions` au format compatible OpenAI et demande une réponse au format `json_schema` strict : vérifiez que votre serveur accepte ce champ `response_format` (un serveur qui le refuse fait échouer chaque appel, `outcome="status"` dans le journal ; une réponse qui ne suit pas le schéma donne `outcome="malformed"`). Pour Ollama, faites-le écouter sur le réseau (`OLLAMA_HOST=0.0.0.0`) et limitez l’accès au port 11434 au seul Pi par le pare-feu de la machine. Seule une adresse privée est acceptée (boucle locale, RFC 1918, lien local, `.lan`, `.local`…) : rcord n’appelle jamais lui-même un service sur Internet. **La machine appelée peut, elle, transmettre plus loin** : un modèle Ollama dont le nom finit par `-cloud` ou `:cloud` tourne chez ollama.com, et un relais (LiteLLM, par exemple) peut appeler un service en ligne. Depuis J65b, le Panneau Admin dit où partent les messages, et rien ne part vers un service extérieur avant votre accord : en attendant, aucune conversation n’est résumée, les résumés déjà écrits restent lisibles et les salons affichent « En pause » (section 28).

Charge et sécurité :

- une demande à la fois, 4 en attente au plus ; 3 s pour se connecter, 25 s pour la réponse ; une IA lente ou arrêtée ne bloque ni les messages ni le reste du serveur, la rafale est simplement retentée au passage suivant (toutes les 30 s) ;
- les messages partent dans un bloc JSON délimité par un jeton tiré au hasard, avec une consigne qui interdit d’y obéir ; la réponse doit être exactement `{ topic, summary }`, sinon elle est jetée ;
- les spoilers sont masqués avant l’envoi et les mentions remplacées par `@membre`, `#salon` ou `@rôle` ;
- le journal du serveur ne garde que l’usage, l’issue, la durée et la taille de chaque appel (`instance AI call purpose="channel_summary" outcome="ok" …`), jamais le texte.

Réglages (Panneau Admin, « IA locale de l’instance », partie « Résumés de conversations », ou `rcord-cli admin instance-ai`) :

| Réglage | Option de `rcord-cli` | Défaut | Bornes |
| --- | --- | --- | --- |
| Fenêtre d’une rafale (minutes) | `--summary-window-minutes` | 60 | 10 à 1 440 |
| Messages au-delà desquels la fenêtre devient une rafale | `--summary-burst-messages` | 25 | 10 à 500 |
| Conservation des résumés (jours) | `--summary-retention-days` | 30 | 1 à 365 |

Un résumé dont un message est modifié ou supprimé est régénéré, ou supprimé si ses messages ne forment plus une rafale. Trois signalements « Signaler un résumé inexact », ou le signalement d’un modérateur, le retirent ; chaque retrait est inscrit au journal d’audit du serveur. Désactiver les résumés d’un serveur ou d’un salon supprime ceux qui existaient.

### Groupes inactifs

Chaque membre peut quitter d’un coup jusqu’à 100 groupes sans message depuis 30, 60 ou 90 jours (Accueil, bouton en sablier à côté de « Messages privés »), avec ou sans message de départ dans chaque groupe. Rien à régler côté instance ; l’appel est limité à 10 départs groupés par 10 minutes et par compte.

### Alertes de connexion des amis

Un membre peut demander à être averti quand un ami se connecte (clic droit sur l’ami, ou Paramètres → Notifications). Le serveur garde la liste (100 amis au plus) et la synchronise entre les appareils ; il prévient par la connexion ouverte, ou par une notification poussée si aucun client n’est ouvert et que la personne a autorisé les notifications poussées sur un appareil. Les alertes sont muettes pendant les 2 minutes qui suivent le démarrage du serveur, pour qu’un redémarrage ne déclenche pas une avalanche. L’ami suivi n’en sait rien.

## 23. Gros fichiers : envoi fragmenté avec reprise (J59a)

Un fichier de plus de 10 Mio part en morceaux de 4 Mio, trois à la fois, dans une session qui survit à une coupure réseau, à un rechargement de la page et à un redémarrage du serveur. Rien n’est jamais chargé en entier en mémoire, ni par le client, ni par le serveur : mesuré sur le vrai binaire, un envoi de 300 Mio fait passer la mémoire résidente de 38 à 39 Mio.

- **Monter le plafond.** Posez `RCORD_MAX_UPLOAD_MB` (50 par défaut, 500 au plus) dans `/etc/rcord/rcord.env`, redémarrez `rcord-server`, puis réglez « Taille maximale d’un fichier » dans le Panneau Admin (ou `rcord-cli admin settings --max-file-bytes <octets>`). Tant que le plafond de l’hébergeur n’est pas relevé, un réglage plus haut est ramené à 50 Mio, pour les membres comme pour les robots.
- **Quotas.** L’ouverture d’un envoi réserve toute sa taille sur le quota du compte et sur celui de l’instance ; l’annulation, l’expiration ou l’échec la rendent. Le serveur vérifie aussi l’espace libre du disque (taille du fichier plus 64 Mio de marge).
- **Disque.** Les envois en cours sont des fichiers `<id>_part` dans `<RCORD_ATTACHMENT_DIR>/sessions/`, taillés à leur taille finale dès l’ouverture. Ils ne font pas partie des sauvegardes. Une session sans nouveau morceau depuis 2 heures, ou ouverte depuis 24 heures, est supprimée par le balayage périodique ; au démarrage, les fichiers sans session sont effacés et une finalisation interrompue repasse en attente.
- **Limites.** 10 envois en cours par compte, 30 ouvertures par 10 minutes, 3 000 morceaux par 2 minutes, 60 finalisations par 10 minutes.
- **Conversations secrètes.** Un gros fichier y est chiffré sur l’appareil, morceau par morceau (format « RCF2 », voir `docs/protocol/rest-api.md`) : le serveur ne stocke que le chiffré. Ce type d’envoi ne reprend pas après un rechargement de la page, car la clé du fichier ne quitte jamais la mémoire de l’onglet ; il est alors à relancer.
- **Compression vidéo côté client.** Pas encore proposée (voir `ETAT_PROJET.md`, section 11).

## 24. Marketplace des mods (J59-HS-c)

Les membres partagent leurs thèmes, packs de sons et plugins JavaScript isolés dans un catalogue propre à l’instance (Paramètres › Personnalisation CSS & Modding local › Marketplace). Chaque archive `.rcordmod` est relue par le serveur à l’envoi (le validateur de J59-HS-a, lecture ZIP bornée en Rust pur), puis par chaque appareil avant toute installation, avec son empreinte SHA-256, qui ne change jamais pour une version donnée.

- **Variables** (dans `/etc/rcord/rcord.env`, puis redémarrer `rcord-server`) : `RCORD_MARKETPLACE_ENABLED` (`true` par défaut) ouvre ou ferme le catalogue ; `RCORD_MARKETPLACE_ALLOW_JS_PLUGINS` (`true`) accepte ou refuse les plugins JavaScript ; `RCORD_MARKETPLACE_REQUIRE_APPROVAL` (`false`) envoie aussi les thèmes et packs de sons en revue ; `RCORD_MARKETPLACE_MAX_MODS_PER_USER` (20, de 1 à 500) et `RCORD_MARKETPLACE_PUBLISH_PER_DAY` (10 envois par 24 heures, de 1 à 200) bornent chaque compte. Une valeur invalide arrête le démarrage avec le nom de la variable.
- **Fermer le Marketplace.** Avec `RCORD_MARKETPLACE_ENABLED=false`, le catalogue, les fiches, les téléchargements, les publications et les avis répondent 403 `40154` ; l’onglet l’annonce. Les révocations continuent d’atteindre les appareils, les auteurs voient encore « Mes créations » et peuvent retirer leurs mods.
- **Revue.** Un plugin JavaScript passe toujours par la revue, quel que soit le réglage. Ouvrez Panneau Admin › Marketplace des mods › File de revue (confirmation sudo demandée, même pour lire) : le manifeste, les permissions et chaque fichier texte s’affichent en texte brut, jamais interprétés. « Approuver (Vérifié) » publie la version avec le badge Vérifié ; « Refuser » exige un motif, que l’auteur lit dans « Mes créations ».
- **Coupure d’urgence.** Mods publiés › Révoquer, avec un motif : le mod sort du catalogue et de la sélection, ses téléchargements répondent 403 `40157`, ses signalements ouverts sont classés comme traités, et l’événement `MOD_REVOKED` part vers tous les comptes connectés (vers son seul auteur s’il n’a jamais été public). Chaque appareil qui l’a installé le désactive aussitôt, met un plugin en quarantaine définitive, retient ses empreintes pour refuser une réimportation et affiche une notification avec le motif ; un appareil hors ligne le fait à sa prochaine ouverture. Si un appareil ne peut pas faire ce contrôle (serveur injoignable, page plus ancienne que le serveur), il l’affiche, réessaie seul et ne démarre aucun plugin JavaScript d’ici là. Un mod révoqué reste listé avec le badge Révoqué ; ni son auteur ni la suppression de son compte ne l’effacent, pour que la révocation atteigne chaque appareil. Une révocation ne s’annule pas, sauf par la restauration d’une sauvegarde plus ancienne (voir « Stockage et sauvegarde ») : l’auteur doit publier un autre mod.
- **Mod retiré par son auteur.** Quand l’auteur retire un mod qui a été public, ou supprime son compte, le mod quitte le catalogue, la sélection et « Mes créations », et ses archives sont effacées ; il reste dans Mods publiés avec le badge « Retiré par son auteur », sans « Mettre en avant », et ses signalements restent dans l’onglet Signalements. « Révoquer » reste possible : la révocation part vers tous les comptes connectés comme pour un mod publié, puisque des appareils l’ont encore installé. Ses avis sont effacés ; il reste compté dans le quota de mods de son auteur (`RCORD_MARKETPLACE_MAX_MODS_PER_USER`), pour qu’un compte ne puisse pas remplir la liste de mods retirés, et son identifiant de manifeste reste réservé. Un mod qui n’a jamais été public est effacé et libère sa place.
- **Signalements.** Le bouton Signaler de chaque fiche (motif obligatoire, un signalement par compte et par mod) alimente l’onglet Signalements, filtré sur les signalements ouverts ; « Marquer comme traité » ou « Classer sans suite » les classe, et le filtre « Tous » garde l’historique.
- **Sélection de l’instance.** « Mettre en avant » place un mod publié en tête du catalogue, 8 au plus.
- **Journal.** Chaque décision réussie de l’administration, chaque accès refusé à ces routes et chaque action des personnes (publication, version, retrait, avis, signalement) est inscrit au journal de sécurité, avec l’identifiant du mod.
- **Limites.** Archive de 16 Mio au plus, 20 versions par mod, résumé de 140 caractères, notes de version de 1 000, avis et motifs de 500 ; 5 publications par heure, 60 téléchargements et 60 installations par 10 minutes, 20 avis par 10 minutes, 10 signalements par heure, 60 synchronisations par 10 minutes par compte (un appareil au rythme le plus rapide du client, une toutes les 20 s, n’en utilise que la moitié).
- **Stockage et sauvegarde.** Les archives sont rangées dans `<RCORD_DATA_DIR>/marketplace/` sous un nom tiré des seuls identifiants (`<mod>-<version>_rcordmod`), hors de la racine web, et servies par une route authentifiée en `application/octet-stream`, `attachment` et `nosniff`. Le serveur recalcule leur SHA-256 à chaque lecture : un fichier modifié sur le disque répond 503 et laisse une erreur dans le journal. `rcord-cli admin backup` les range dans l’archive des fichiers sous `marketplace/` et `rcord-cli admin restore` les remet en place ; au démarrage, le serveur signale dans son journal les archives absentes du dossier, hors mods révoqués (dont les téléchargements sont coupés) et hors mods retirés par leur auteur (dont les archives sont effacées). Une restauration remet la base dans l’état de la sauvegarde : un mod révoqué après la sauvegarde redevient public, et les appareils qui n’avaient pas encore reçu sa révocation ne la recevront plus ; après une restauration, révoquez de nouveau chacun de ces mods. Les appareils qui l’avaient reçue gardent le mod bloqué et ses empreintes.
- **Suppression d’un compte.** Ses avis, signalements et installations sont effacés, ainsi que ses mods qui n’ont jamais été publics ; un appareil qui avait installé l’un de ses mods le voit « retiré du Marketplace par son auteur » et en garde la copie locale. Ses mods révoqués et ceux qui ont été publics restent, vidés de leur résumé et de leur description et sans fichier, avec leurs empreintes ; ceux qui ont été publics sont marqués « Retiré par son auteur » et peuvent encore être révoqués. L’export de données du compte contient ses mods, ses avis, ses signalements et ses installations.

## 25. Candidatures, adresses de serveur et Guide du serveur (J64a)

- **Rien à activer.** Tout se règle serveur par serveur, dans Paramètres du serveur. Les serveurs existants gardent leur entrée sur invitation.
- **Candidatures.** Les réponses ne sont lues que par l’équipe du serveur et leur auteur. Elles ne sont ni dans le journal d’audit, ni dans les journaux de `rcord-server`. Le ménage périodique ferme une candidature sans réponse après 30 jours et efface tout 30 jours après la décision. Une sauvegarde garde ce que la base contenait à sa date.
- **Adresses.** `/invite/<adresse>` passe par la règle Caddy `/invite/*` déjà en place : aucun changement de configuration. Une adresse coupée, remplacée ou dont le serveur a été supprimé reste réservée 30 jours.
- **Limites.** 200 candidatures en attente par serveur, 20 par compte, 10 envois par heure ; 10 changements d’adresse par 10 minutes, 30 essais par jour, 5 anciennes adresses gardées au plus par serveur.

## 26. Soutiens, styles de rôles et pages publiques (J64b)

- **Soutiens.** Gratuits, 2 par compte. Ils ouvrent des emplacements d’emojis, d’autocollants et de sons ; un serveur sans soutien garde ce qu’il avait. Sur une petite instance entre amis, `RCORD_BOOST_UNLOCK_ALL=1` ouvre tout.
- **Pages publiques : fermées par défaut.** Tant que `RCORD_PUBLIC_WEB_CHANNELS` ne vaut pas `1`, aucune page n’existe et aucun serveur ne peut en ouvrir. Une fois permises, chaque serveur choisit, salon par salon.
- **Avant de dire oui.** Ce qui paraît sur une page peut être lu par tout le web et copié par les moteurs de recherche ; une fermeture ne rappelle pas ces copies. Vous restez responsable de ce que votre instance publie. Une instance joignable seulement par Tailscale ne montre ses pages qu’aux appareils de votre réseau.
- **Ce qui ne protège pas une page.** Le règlement, l’accueil et la candidature d’un serveur ne protègent pas ses pages publiques : elles se lisent sans compte. Le nom et le sujet du salon y paraissent dès l’ouverture.
- **Caddy.** `install-pi.sh` réécrit le Caddyfile à chaque mise à jour : rien à faire. Un Caddyfile tenu à la main (Docker, autre machine) doit recevoir `/public /public/* /robots.txt` à la fin de sa ligne `@backend path` (modèle : `deploy/caddy/Caddyfile`), puis `sudo systemctl reload caddy`. Pour vérifier : `curl -sI https://votre-instance.example/public/essai` doit répondre `404` avec `x-robots-tag: noindex`. Sans cette ligne, une page ouverte paraît, mais une adresse refusée ou fermée affiche l’application au lieu de répondre 404 avec `noindex` : un moteur de recherche apprend plus tard qu’une page a fermé.
- **Qui paraît.** Seuls les messages d’un membre encore présent, écrits depuis une application qui lui montrait la marque « Public sur le web ». Une personne qui part ou que vous expulsez emporte ses messages ; ils reviennent sur la page si elle revient. Une application ancienne, un robot, un message programmé ou transféré ne publient rien.
- **Sauvegarde restaurée.** Une ancienne sauvegarde ramène les messages supprimés depuis. `rcord-cli admin restore` et `restore.sh` ferment donc tous ses salons publics : rouvrez-les un par un dans Paramètres du serveur → Pages publiques, après avoir relu leur contenu. Une base recopiée à la main ne passe pas par cette fermeture : mettez alors `RCORD_PUBLIC_WEB_CHANNELS=0` avant de redémarrer.
- **Trop de visites.** Au-delà de la limite commune, une page répond 429 avec une phrase en français. Une part est gardée pour les premières visites de chaque adresse : quelques adresses pressées ne ferment plus les pages aux autres.
- **Adresses du plan du site.** Prises dans `RCORD_PUBLIC_URL`, sinon `https://` suivi de `RCORD_PUBLIC_HOST`.
- **Tout couper d’un coup.** `RCORD_PUBLIC_WEB_CHANNELS=0`, puis redémarrez `rcord-server`.

## 27. Statistiques des serveurs (J65a)

- **Éteintes par défaut, serveur par serveur.** Aucun réglage d’instance. Une personne qui a « Gérer le serveur » ouvre *Paramètres du serveur*, « Statistiques », puis « Commencer à compter ». « Arrêter le comptage » efface tout ce qui avait été compté. Tant que le serveur compte, chaque membre lit dans *Paramètres du serveur*, « Vue d’ensemble », que le serveur compte son activité et combien de jours les chiffres sont gardés.
- **Ce qui est gardé.** Des nombres par jour, par salon, par heure et par code d’invitation, sans aucune colonne qui désigne une personne. Durée au choix du serveur : 30, 90, 180 (au départ) ou 365 jours ; le ménage passe une fois par jour. Le nombre d’auteurs et de personnes en vocal vaut pour tout le serveur et s’affiche arrondi au multiple de 5 inférieur ; un salon vocal temporaire, qui porte le nom d’un membre, est compté dans « Autres salons ».
- **La seule trace d’une personne.** Pour savoir si les gens venus par une invitation restent, `guild_invite_waits` garde « telle personne, tel serveur, tel jour, tel code ». La ligne part à son départ, à la suppression de son compte et, au plus tard, à la fin du septième jour (UTC) qui suit celui de son arrivée, ou au redémarrage si l’instance était arrêtée ce jour-là. Elle ne sort par aucune route ni aucun journal, sauf dans l’export de la personne elle-même. Le code d’une candidature en attente est gardé de la même façon jusqu’à la décision. **Vos sauvegardes de la base contiennent ces lignes** comme le reste : appliquez-leur la même durée que d’habitude.
- **Les auteurs du jour ne sont écrits nulle part.** Ils restent en mémoire, sous une empreinte dont la clé change chaque jour et n’est jamais écrite. Après un redémarrage dans la journée, le nombre d’auteurs du jour est le plus grand des deux comptes, donc parfois trop petit.
- **Écritures.** Les compteurs restent en mémoire et s’écrivent en une fois toutes les 5 minutes, au changement de jour et à l’arrêt propre du service : aucun envoi de message n’attend le disque. Une coupure de courant perd au plus les 5 dernières minutes de comptage. La liste des serveurs qui comptent est relue à chaque écriture : si elle n’a pas pu être lue au démarrage, le comptage reprend au passage suivant, 15 secondes plus tard, et ce qui a été écrit entre-temps n’est pas compté.
- **Horloge et arrêts.** Les jours sont ceux d’UTC. Un jour où l’instance est restée arrêtée du début à la fin n’a aucune mesure, et l’écran le dit ; un arrêt de quelques heures donne simplement un jour plus calme.

## 28. AutoMod par l’IA de l’instance (J65b)

- **Éteint par défaut, à deux niveaux.** L’administrateur permet d’abord l’AutoMod par l’IA dans le Panneau Admin, « IA locale de l’instance », « Permettre l’AutoMod par l’IA dans les serveurs ». Chaque équipe écrit ensuite ses règles (trois au plus par serveur), qui arrivent éteintes, puis les active une à une dans *Paramètres du serveur*, « Sécurité & AutoMod ». Une mise à jour de rcord n’active rien.
- **Ce que l’IA lit.** Les nouveaux messages et les messages modifiés des personnes, dans les salons couverts par une règle active : leur texte, le titre d’une publication de forum, la question et les réponses d’un sondage. Jamais un message privé, de groupe ou secret, un fichier, une image, un message transféré, un message de robot, une carte d’activité ou de résultat de partie écrite par rcord, ni les messages des personnes qui gèrent le serveur. Le nom de l’auteur, du salon et du serveur ne partent pas ; une mention devient « @membre », « @rôle » ou « #salon ». Un passage caché en spoiler est lu, puisque chacun peut l’ouvrir.
- **Où partent les messages.** L’écran le dit en clair : « Sur la machine du serveur », « Sur le réseau privé » (les adresses 100.64.0.0/10 d’un réseau privé virtuel comprises), « Service extérieur » ou « Non vérifié » quand le moteur ne répond pas ; dans ce dernier cas rcord ne lui envoie rien, pour aucun usage. rcord reconnaît un modèle Ollama exécuté dans le nuage à son nom, puis à la réponse de `/api/show`. **Il connaît l’adresse qu’il appelle, pas ce que cette machine fait ensuite** : si elle relaie vers un service en ligne, cochez « Ce moteur transmet à un service extérieur ». La vérification est refaite avant un envoi dès qu’elle a plus d’une minute, à chaque ouverture de cet écran et à chaque changement d’adresse ou de modèle. Un modèle remplacé sur place par un modèle du nuage, sous le même nom, peut donc recevoir des textes pendant une minute au plus avant que rcord le voie. Si le moteur est occupé et ne répond pas à cette question, rcord garde ce qu’il en savait pendant 10 minutes pour `/ask`, `/recap`, les résumés, « Essayer » et la lecture après publication ; avant une publication, il ne s’y fie pas et suit le choix de l’équipe. Tant que l’IA sert, rcord refait cette question d’avance, sans faire attendre les messages.
- **Service extérieur : rien ne part sans votre accord.** Tant que vous n’avez pas accepté l’envoi, tout est en pause : `/ask`, la version IA de `/recap`, les résumés de conversations et l’AutoMod par l’IA. Cela vaut aussi pour une instance déjà réglée vers un service extérieur avant cette version, et quand un modèle local est remplacé par un modèle qui tourne ailleurs. L’écran le dit et propose « Accepter l’envoi vers ce service » ; un clic suffit, rien n’est effacé en attendant. Les membres lisent « en pause », et Nex répond que l’accord de l’administrateur est attendu. Pour l’AutoMod, l’équipe de chaque serveur accepte ensuite à son tour, règle par règle. Changer d’adresse, de modèle ou de case efface votre accord ; un nouvel accord redemande celui des équipes. Une sauvegarde restaurée ne ramène pas un accord : `rcord-cli admin restore` le retire et vous le redonnez, mais une base recopiée à la main le garde. L’accord vaut pour l’hôte que le moteur annonce : s’il se met à envoyer les messages à un autre service, tout s’arrête et l’écran vous le redemande. Un moteur qui n’annonce aucun hôte (déclaré par la case, ou reconnu au nom de son modèle) ne peut pas être suivi de cette façon. Après cette mise à jour, un accord déjà donné est redemandé une fois. L’IA externe de `/ask` réglée dans l’environnement de Nex (section 19) est un autre réglage : poser ses variables vaut accord.
- **Pour interdire tout envoi par Ollama**, lancez-le avec `OLLAMA_NO_CLOUD=1`. Selon sa documentation, les modèles du nuage n’acceptent pas les réponses structurées que rcord demande : ils risquent de ne rendre aucun verdict utilisable.
- **Attente et pannes.** Une règle qui bloque fait attendre chaque message, 2 secondes au plus ; les deux autres lisent après la publication, 5 secondes au plus, un message à la fois. Sans réponse à temps, le message est publié, sauf si l’équipe a choisi « Bloquer aussi quand l’IA ne répond pas ». Après plusieurs échecs de suite, le serveur concerné laisse l’IA au repos 30 secondes ; une personne seule ne peut pas le provoquer.
- **Partage entre les personnes et les serveurs.** L’IA lit deux textes à la fois au plus. Avant publication : un message à la fois par personne, un seul très long texte (plus de 1 000 caractères) à la fois par serveur, et un seul créneau par serveur dès que plusieurs serveurs s’en servent. Après publication : un message à la fois pour l’instance, chaque serveur à son tour, 8 messages en attente par personne et 16 par serveur ; cette lecture cède sa place dès qu’un message attend d’être publié, puis reprend plus tard. Au-delà, ou si le tour ne vient pas à temps, le message suit le choix de l’équipe et la règle l’affiche « l’IA avait trop de textes à lire ». Un très long texte, ou tout texte quand plusieurs serveurs se servent de l’IA, passe d’une règle à l’autre au lieu d’en occuper deux à la fois : avec plusieurs règles qui bloquent et un modèle qui répond en plus d’une seconde, les dernières règles n’ont pas le temps de lire. Réunissez alors vos consignes dans une seule règle. **Le prix de « laisser passer »** : une personne qui le veut peut faire publier un texte sans qu’il soit lu, en envoyant un très long texte ou beaucoup de messages à la suite. Avec « Bloquer aussi », ces messages sont refusés.
- **Sur un Raspberry Pi**, faites tourner l’IA sur une autre machine (section « Résumés de conversations »). Un modèle qui met plus de 2 secondes à répondre ne convient pas au blocage avant publication.
- **Ce qui est gardé.** L’alerte, avec sa raison et sa certitude, est un message du salon choisi par l’équipe. Les nombres d’une règle restent en mémoire et repartent de zéro au redémarrage, sauf les faux positifs. Le journal du serveur note l’usage, l’issue, la durée et la taille d’un appel (`purpose="automod"`), jamais un texte, une consigne ou une raison.
- **En ligne de commande** : `rcord-cli admin instance-ai --automod true|false`, `--external true|false` et `--confirm-external`. La commande affiche le réglage et l’endroit où tourne le moteur ; sans option, elle ne change rien. Le serveur en tient compte dès le message suivant ; un écran déjà ouvert le montre à sa prochaine ouverture.
- **Tout couper d’un coup** : éteignez « Permettre l’AutoMod par l’IA » ; les verdicts en cours sont jetés. Les règles restent écrites et reprennent si vous le permettez de nouveau.
- **La qualité des verdicts dépend du modèle** et n’a pas été mesurée : essayez chaque règle avec « Essayer », et commencez par une alerte seule.

## 29. Se connecter avec rcord (J66a)

- **Rien à activer.** Toute personne qui crée une application dans *Paramètres → Développeurs* peut enregistrer des adresses de retour dans l’onglet « OAuth2 » et proposer « Se connecter avec rcord » sur son site. Chaque personne accepte ou refuse elle-même.
- **Ce qui est gardé.** L’accord (compte, application, droits, dates) et l’empreinte des jetons. Le ménage habituel efface les codes et les connexions finis. Aucun jeton, code, secret, `state` ni adresse e-mail n’est écrit dans les journaux.
- **Adresse de l’instance.** Les adresses annoncées aux sites viennent de `RCORD_PUBLIC_URL`, sinon de `RCORD_PUBLIC_HOST` en HTTPS. Vérifiez-les : `curl -s https://votre-instance.example/.well-known/oauth-authorization-server`.
- **Caddy.** `install-pi.sh` réécrit le Caddyfile à chaque mise à jour : rien à faire. Dans un Caddyfile tenu à la main, la ligne à recopier est :

    ```
    @backend path /api/* /gateway /health /plugin-sandbox /public /public/* /robots.txt /.well-known/*
    ```

    puis `sudo systemctl reload caddy`. Sans elle, le reste marche ; seul un logiciel qui cherche les adresses par `/.well-known/` peut ne pas les trouver.
- **Couper les accès d’une personne** : suspendre son compte ou changer son mot de passe (Panneau Admin ou `rcord-cli`) retire aussitôt tous les accès donnés à des sites. Rétablir le compte ne les ramène pas.
- **Couper une application** : suspendre le compte de son propriétaire retire tous les accès qu’elle avait reçus ; les personnes devront accepter de nouveau.
- **Sauvegarde restaurée.** `rcord-cli admin restore` et `restore.sh` effacent tous les accès donnés aux sites et affichent leur nombre : une ancienne sauvegarde ne rend pas un accès révoqué depuis.

## 30. Applications personnelles (J66b)

- **Rien à activer.** L’auteur d’une application choisit dans *Paramètres → Développeurs*, « Installations possibles », si une personne peut l’installer pour elle. Chacun installe et retire les siennes dans *Paramètres → Connexions*, « Applications personnelles » (50 au plus).
- **Ce que l’application reçoit** : la commande qu’on lui envoie, l’identité publique de la personne, les identifiants du salon et du serveur. Ni historique, ni membres, ni noms de salon ou de serveur, ni conversation secrète.
- **Ce qu’elle écrit est jugé comme un message de la personne** : droits, mode lent, exclusion, règlement, AutoMod et ses sanctions, filtres de Nex. Dans le salon de vérification, Nex ne prend pas la réponse d’une application pour le code : la personne doit l’écrire elle-même.
- **Modérer une réponse revient à modérer la personne** : bannir en supprimant les messages récents efface aussi ses réponses, un signalement et le journal d’audit la nomment, la recherche « de : » les trouve. Le message, lui, garde le nom du robot.
- **Couper une application** : suspendre le compte de son propriétaire la retire à toutes les personnes. Bannir son robot d’un serveur empêche aussi de s’y servir d’elle, même s’il n’en est pas membre : cliquez sur le nom du robot au-dessus d’une de ses réponses, puis « Bannir ».
- **Sauvegarde restaurée.** `rcord-cli admin restore` et `restore.sh` effacent les applications installées par les personnes et affichent leur nombre : une ancienne sauvegarde ne ramène pas une application retirée depuis. Chacun réinstalle les siennes.
